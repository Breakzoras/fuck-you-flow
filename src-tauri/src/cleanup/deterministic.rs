//! Rule-based cleanup that is always available and never invents content.
//! Greek and English. Everything here is reversible: the raw transcript is kept.

use once_cell::sync::Lazy;
use fancy_regex::Regex;

use crate::settings::CleanupIntensity;

#[derive(Debug, Clone)]
pub struct DetOptions {
    pub intensity: CleanupIntensity,
    pub remove_fillers: bool,
    pub resolve_self_corrections: bool,
    pub auto_punctuate: bool,
    /// The target's style wants a final full stop. Chat apps do not: there a
    /// single trailing period goes, while question marks stay, because a
    /// question in a chat is still a question.
    pub trailing_period: bool,
    pub auto_capitalize: bool,
    pub language: String,
}

#[derive(Debug, Clone, Default)]
pub struct DetResult {
    pub text: String,
    pub applied: Vec<String>,
}

/// Filler words that carry no meaning in dictation. Whole-word, case-insensitive.
/// Kept conservative: "like", "so", "well" are NOT here because they are often meaningful.
/// "em" is also "them" ("beat em ups", 2 October 2026): it goes only as a pause
/// with its comma, see `EM_PAUSE`.
const FILLERS_EN: &[&str] = &["um", "umm", "uh", "uhh", "uhm", "erm", "er", "ehm", "ah", "hmm", "mmm", "mm"];
const FILLERS_EL: &[&str] = &["ε", "εε", "εεε", "εεεε", "εεεεε", "εεεεεε", "εμ", "εμμ", "μμ", "μμμ", "αα", "ααα", "χμ", "χμμ"];
/// Phrases removed only at Normal/Strong intensity.
const FILLER_PHRASES_EN: &[&str] = &["you know", "i mean", "sort of", "kind of"];
const FILLER_PHRASES_EL: &[&str] = &["ας πούμε", "να πούμε", "ξέρω γω", "πώς το λένε", "πώς να το πω"];
/// Only at Strong intensity (these are sometimes meaningful).
const FILLER_STRONG_EN: &[&str] = &["like", "basically", "actually", "literally"];
const FILLER_STRONG_EL: &[&str] = &["βασικά", "δηλαδή", "λοιπόν", "ρε"];

static WS: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").unwrap());
/// A dot glued to a small letter after it opens a domain ending (".ai",
/// ".com", ".onion") and keeps the space in front of it: "όνομα σε .gr" came
/// out as "όνομα σε.gr" (2 October 2026). A dot followed by a space, another
/// mark, a capital or the end of the text is a full stop and loses the space.
static SPACE_BEFORE_PUNCT: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+([,;:!?…]|\.(?!\p{Ll}))").unwrap());
/// A mark the engine doubled (",,", "??"). Three or more dots are an ellipsis
/// and have their own rules below; two dots are one full stop.
static DOUBLE_PUNCT: Lazy<Regex> = Lazy::new(|| Regex::new(r"([,;:!?])\1+|(?<!\.)\.\.(?!\.)").unwrap());
/// One ellipsis, or several in a row with or without spaces between them.
static ELLIPSIS_RUN: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?:\.{3,}|…)(?:\s*(?:\.{3,}|…))*").unwrap());
/// An ellipsis right after a mark that already stops ("έτοιμο. ... Πάμε"):
/// the pause of a filler that went ("Εμ..."), or a pause after a comma.
static ELLIPSIS_AFTER_MARK: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?<!\.)([.!?;,])\s+(?:\.{3,}|…)").unwrap());
static REPEAT_WORD: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\b(\p{L}{2,})\s+\1\b").unwrap());
/// A stutter with a pause between the two copies: "από; από", "κάποια... κάποια".
/// The pause mark goes further down and the two copies used to stay glued
/// together (7 dictations, 28 September to 3 October 2026). Lower case only, so
/// "Τι; Τι λες;" keeps its echo.
static STUTTER_ACROSS_PAUSE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\b(\p{Ll}\p{L}*)\s*(?:;|\.{3,}|…)(?:\s*(?:\.{3,}|…))*\s+\1\b").unwrap());
/// Joining words said twice in a row ("σε σε", "από από"): never meant, at any
/// intensity. Words that can also stand as a pronoun ("το", "τα", "με") are left
/// out, because "δώσ' το το κλειδί" and "βοήθησέ με με αυτό" double them on
/// purpose; so are "ένα ένα" and "μία μία" (one by one, 4 October 2026). Lower
/// case only: after the same word a capital opens a name or an abbreviation
/// ("ο Ο.Η.Ε.").
static DOUBLED_JOINER: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"\b(σε|στο|στον|στη|στην|στα|στους|στις|για|από|προς|να|θα|ότι|που|και|ο|η|οι)\s+\1\b").unwrap()
});

/// "Tuesday, no, Friday" / "Τρίτη, όχι, Παρασκευή" -> keep the corrected word.
/// Pattern: <word(s)> <sep> <corrector> <sep> <word(s)>. We only resolve when the
/// replacement is 1..=3 words to avoid eating whole sentences.
// One word before and one word after the corrector. Articles that get doubled
// ("την την Παρασκευή") are collapsed by the repeated-word rule right after.
// The word taken back is never "no" or "yes" itself: "No, no, I really mean
// it" says no twice for emphasis, and it used to lose "No, no," (9 December
// 2026). A doubled corrector may carry a comma between its two halves.
static SELF_CORR_EN: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(?!(?:no|yes|nope)\b)(\p{L}+),\s*(?:no,?\s+no|no|correction),\s*(\p{L}+)\b").unwrap()
});
static SELF_CORR_EL: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(?!(?:όχι|ναι)\b)(\p{L}+),\s*(?:όχι,?\s+όχι|διόρθωση),\s*(\p{L}+)\b").unwrap()
});
/// An apostrophe the engine put after a Latin word inside Greek ("Claud' του",
/// "skype' όμως"), as if it were a cut Greek word ("απ' όλα"). The dictionary
/// then fixed the word and left the mark ("Claude' του", 17 dictations from
/// 2 November to 8 December 2026). A Greek word before the mark keeps it.
static LATIN_ELISION: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?<=\p{Latin})['’](?=\s+\p{Greek})").unwrap());

pub fn clean(input: &str, o: &DetOptions) -> DetResult {
    let mut applied = Vec::new();
    let mut text = input.trim().to_string();
    if text.is_empty() || o.intensity == CleanupIntensity::Off {
        return DetResult { text, applied };
    }

    // Whisper sometimes emits bracketed noise tags or leading dashes.
    let before = text.clone();
    text = strip_noise_tags(&text);
    if text != before {
        applied.push("removed noise tags".into());
    }

    let before = text.clone();
    text = drop_piece_openers(&text);
    if text != before {
        applied.push("joined a sentence cut in two".into());
    }

    if o.remove_fillers {
        let before = text.clone();
        text = remove_fillers(&text, &o.intensity, &o.language);
        if text != before {
            applied.push("removed fillers".into());
        }
    }

    if o.resolve_self_corrections && o.intensity != CleanupIntensity::Light {
        let before = text.clone();
        text = resolve_self_corrections(&text);
        if text != before {
            applied.push("resolved self-correction".into());
        }
    }

    if o.intensity == CleanupIntensity::Strong {
        let before = text.clone();
        text = super::replace_all_or_keep(&REPEAT_WORD, &text, "$1").to_string();
        if text != before {
            applied.push("removed repeated word".into());
        }
    }

    if looks_greek(&text) {
        let before = text.clone();
        text = super::replace_all_or_keep(&STUTTER_ACROSS_PAUSE, &text, "$1").to_string();
        text = super::replace_all_or_keep(&DOUBLED_JOINER, &text, "$1").to_string();
        if text != before {
            applied.push("removed a stutter".into());
        }
    }

    // spacing and punctuation normalization
    let before = text.clone();
    text = normalize_spacing(&text);
    if text != before {
        applied.push("normalized spacing".into());
    }
    let before = text.clone();
    text = super::replace_all_or_keep(&LATIN_ELISION, &text, "").to_string();
    if text != before {
        applied.push("apostrophe after a Latin word".into());
    }
    let before = text.clone();
    text = spoken_slash(&text);
    if text != before {
        applied.push("spoken slash".into());
    }

    if looks_greek(&text) {
        let before = text.clone();
        text = join_carried_on_sentences(&text);
        if text != before {
            applied.push("joined a sentence the engine stopped".into());
        }
        // Whisper often writes a Latin "?" in Greek sentences; Greek uses ";".
        // Only in the sentences written in Greek: an English sentence inside
        // a Greek dictation keeps its "?" (it used to get a ";").
        let before = text.clone();
        text = greek_question_marks(&text);
        if text != before {
            applied.push("greek question mark".into());
        }
        let before = text.clone();
        text = super::questions::soften_inner_semicolons(&text);
        if text != before {
            applied.push("pause mark inside a sentence".into());
        }
    }

    if o.auto_punctuate {
        let before = text.clone();
        text = super::questions::mark_questions(&super::questions::spoken_marks(&text));
        if text != before {
            applied.push("question mark".into());
        }
    }

    if o.auto_capitalize {
        let before = text.clone();
        text = capitalize_sentences(&text);
        if text != before {
            applied.push("capitalized".into());
        }
        if looks_greek(&text) {
            let before = text.clone();
            text = lower_inner_function_words(&text);
            if text != before {
                applied.push("lower case inside a sentence".into());
            }
        }
    }

    if o.auto_punctuate && o.trailing_period {
        let before = text.clone();
        text = ensure_terminal_punctuation(&text, &o.language);
        if text != before {
            applied.push("added final punctuation".into());
        }
    } else {
        // chat style: drop a single trailing period that Whisper added
        let before = text.clone();
        text = strip_single_trailing_period(&text);
        if text != before {
            applied.push("dropped trailing period".into());
        }
    }

    DetResult { text, applied }
}

fn strip_noise_tags(text: &str) -> String {
    static TAGS: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\s*[\[\(](?:music|applause|laughter|noise|silence|blank_audio|inaudible|μουσική|γέλια|χειροκρότημα|ήχος|σιωπή)[^\]\)]*[\]\)]\s*").unwrap());
    // Subtitle credits Whisper learned from videos and writes after a pause.
    // Nobody dictates them, so they go wherever they appear.
    static CREDITS: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\s*(?:υπότιτλοι\s+authorwave|subtitles by the amara\.org community)\.?").unwrap());
    // The credit sometimes comes back cut short as a last lone word. Removed
    // only after a credit was found, so a sentence that really ends in
    // "υπότιτλοι" keeps it.
    static CREDIT_TAIL: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\s+υπότιτλο[ιί]?\.?\s*$").unwrap());
    let mut t = super::replace_all_or_keep(&TAGS, text, " ").to_string();
    if CREDITS.is_match(&t).unwrap_or(false) {
        t = super::replace_all_or_keep(&CREDITS, &t, " ").to_string();
        t = super::replace_all_or_keep(&CREDIT_TAIL, &t, "").to_string();
    }
    let t = t.trim_start_matches(|c: char| c == '-' || c == '–' || c == ' ');
    t.to_string()
}

/// A long dictation is heard in pieces while it is spoken. When a cut falls
/// inside a sentence, the engine opens the next piece with "..." glued to its
/// first word ("στο... ...σπίτι", "αρχεία, ...τα"). The later rules made that
/// "στο.σπίτι" and "αρχεία.τα" (11 of 1054 real dictations, 27 September
/// 2026). The opening mark goes before those rules run, and the closing mark
/// of the piece before it ("στο...") goes too: both mark the cut, and the
/// phrase runs on across it. Only before a lower-case word: before a capital
/// the pause stays.
fn drop_piece_openers(text: &str) -> String {
    static OPENER: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?:\.{3,}|…)?(^|\s)(?:\.{3,}|…)(?=\p{Ll})").unwrap());
    super::replace_all_or_keep(&OPENER, text, "$1").trim_start().to_string()
}

fn word_list_regex(words: &[&str]) -> Regex {
    let alts: Vec<String> = words.iter().map(|w| fancy_regex::escape(w).into_owned()).collect();
    // Word boundary that understands Greek: not preceded/followed by a letter.
    Regex::new(&format!(r"(?i)(?:^|(?<=[^\p{{L}}]))(?:{})(?:$|(?=[^\p{{L}}]))", alts.join("|"))).unwrap()
}

static FILLERS_LIGHT: Lazy<Regex> = Lazy::new(|| {
    let mut all: Vec<&str> = Vec::new();
    all.extend(FILLERS_EN);
    all.extend(FILLERS_EL);
    word_list_regex(&all)
});
static FILLERS_LIGHT_EL: Lazy<Regex> = Lazy::new(|| word_list_regex(FILLERS_EL));
static EM_PAUSE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)(?:^|(?<=[^\p{L}]))em(?=\s*,)").unwrap());

/// The English hesitation words are real words in languages the first screen
/// offers: "er" is "is" in Danish and Norwegian, "he" in German and "there" in
/// Dutch; "um" is "a" and "em" is "in" in Portuguese (4 October 2026). They go
/// from English, from Greek (which mixes English in) and while the language is
/// unknown.
fn english_fillers_apply(language: &str) -> bool {
    let l = language.trim().to_ascii_lowercase();
    l.is_empty() || l == "auto" || l == "el" || l == "en" || l.starts_with("en-") || l.starts_with("en_")
}
static FILLERS_NORMAL: Lazy<Regex> = Lazy::new(|| {
    let mut all: Vec<&str> = Vec::new();
    all.extend(FILLER_PHRASES_EN);
    all.extend(FILLER_PHRASES_EL);
    word_list_regex(&all)
});
static FILLERS_STRONG: Lazy<Regex> = Lazy::new(|| {
    let mut all: Vec<&str> = Vec::new();
    all.extend(FILLER_STRONG_EN);
    all.extend(FILLER_STRONG_EL);
    word_list_regex(&all)
});

/// A filler that opens a sentence hands its capital to the word after it, so
/// the sentence still opens with one where nothing else would set it: "κλπ. Ε,
/// όχι" kept "όχι" small once the case after "κλπ." was left to the engine
/// (4 October 2026). After ";" it keeps it: in Greek that mark is often a
/// pause of the voice in the middle of a sentence ("viral; Εμ, με domain").
fn pass_on_capital(text: &str, fillers: &Regex) -> String {
    static OPENING: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?:^|(?<=[.!?…]\s))(\p{Lu}\p{L}*)([\s,]+)(\p{Ll})").unwrap());
    super::replace_all_or_keep(&OPENING, text, |c: &fancy_regex::Captures<'_, str>| {
        let word = &c[1];
        let whole = fillers.find(word).ok().flatten().is_some_and(|m| m.start() == 0 && m.end() == word.len());
        if whole { format!("{word}{}{}", &c[2], c[3].to_uppercase()) } else { c[0].to_string() }
    })
    .to_string()
}

fn remove_fillers(text: &str, intensity: &CleanupIntensity, language: &str) -> String {
    let mut t = if english_fillers_apply(language) {
        let t = super::replace_all_or_keep(&EM_PAUSE, text, "").to_string();
        let t = pass_on_capital(&t, &FILLERS_LIGHT);
        super::replace_all_or_keep(&FILLERS_LIGHT, &t, "").to_string()
    } else {
        let t = pass_on_capital(text, &FILLERS_LIGHT_EL);
        super::replace_all_or_keep(&FILLERS_LIGHT_EL, &t, "").to_string()
    };
    if matches!(intensity, CleanupIntensity::Strong) {
        t = super::replace_all_or_keep(&FILLERS_NORMAL, &t, "").to_string();
    }
    if matches!(intensity, CleanupIntensity::Strong) {
        t = super::replace_all_or_keep(&FILLERS_STRONG, &t, "").to_string();
    }
    // a filler often leaves ", ," or " , " behind
    static ORPHAN_COMMA: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s*,\s*,+").unwrap());
    static LEADING_COMMA: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(?:\s*[,;:.!?])+\s*").unwrap());
    static COMMA_BEFORE_END: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s*,\s*([.!?;])").unwrap());
    // a filler that opened a sentence ("… changelog. Ε, what") leaves its
    // comma right after the full stop
    static COMMA_AFTER_END: Lazy<Regex> = Lazy::new(|| Regex::new(r"([.!?;])\s*,\s*").unwrap());
    t = super::replace_all_or_keep(&ORPHAN_COMMA, &t, ",").to_string();
    t = super::replace_all_or_keep(&LEADING_COMMA, &t, "").to_string();
    t = super::replace_all_or_keep(&COMMA_BEFORE_END, &t, "$1").to_string();
    t = super::replace_all_or_keep(&COMMA_AFTER_END, &t, "$1 ").to_string();
    t
}

fn resolve_self_corrections(text: &str) -> String {
    let t = super::replace_all_or_keep(&SELF_CORR_EN, text, "$2").to_string();
    super::replace_all_or_keep(&SELF_CORR_EL, &t, "$2").to_string()
}

fn normalize_spacing(text: &str) -> String {
    let t = super::replace_all_or_keep(&WS, text.trim(), " ").to_string();
    // An ellipsis the engine wrote stays, once, where it was. It marks a
    // pause, a thought left unfinished or one taken back ("με το... να
    // στήσουμε"). Folding it into a full stop made a sentence break nobody
    // said (102 of 1037 real dictations, 27 September 2026), and dropping it
    // joined two thoughts into one ("με το να στήσουμε", 8 October 2026):
    // until then none of the 216 dictations whose transcript held one kept it.
    let t = super::replace_all_or_keep(&ELLIPSIS_AFTER_MARK, &t, "$1").to_string();
    let t = super::replace_all_or_keep(&ELLIPSIS_RUN, &t, |c: &fancy_regex::Captures<'_, str>| {
        if c[0].starts_with('…') { "…" } else { "..." }
    })
    .to_string();
    let t = super::replace_all_or_keep(&SPACE_BEFORE_PUNCT, &t, "$1").to_string();
    let t = super::replace_all_or_keep(&DOUBLE_PUNCT, &t, |c: &fancy_regex::Captures<'_, str>| {
        c.get(1).map(|m| m.as_str().to_string()).unwrap_or_else(|| ".".to_string())
    })
    .to_string();
    // ensure a space after sentence punctuation when followed by a letter; for the
    // period only when an uppercase letter follows, so "example.com" and
    // "file.bin" stay intact
    static AFTER_PUNCT: Lazy<Regex> = Lazy::new(|| Regex::new(r"([!?;,])(\p{L})|(\.)(\p{Lu})").unwrap());
    let t = super::replace_all_or_keep(&AFTER_PUNCT, &t, "$1$3 $2$4").to_string();
    // "ό,τι" is one Greek word that is written with a comma inside it; the
    // rule above just split it. Only the accented ό exists in that word.
    static O_TI: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?<!\p{L})([όΌ]), ([τΤ]ι)(?!\p{L})").unwrap());
    let t = super::replace_all_or_keep(&O_TI, &t, "$1,$2").to_string();
    // repair URLs and domains damaged by the previous rule ("example. com")
    static DOMAIN_FIX: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)\b([a-z0-9-]+)\. (com|gr|io|net|org|eu|ai|dev|app|co|uk|de|fr|info)\b").unwrap());
    super::replace_all_or_keep(&DOMAIN_FIX, &t, "$1.$2").to_string()
}

/// Words that carry a sentence on: prepositions, an article or pronoun in an
/// object case, a relative, "that". Where two pieces of the voice meet, the
/// engine sometimes writes a full stop and opens the next piece with one of
/// these in lower case ("ένα πιο ομαλό πέρασμα. στο animation"). All 34 such
/// stops in Lu's history sat inside a sentence that went on (5 October 2026);
/// a new sentence after such a stop opened with a verb or a subject instead.
const CARRY_ON_EL: &[&str] = &[
    "σε", "στο", "στον", "στη", "στην", "στα", "στους", "στις", "στου", "στης", "με", "από", "για", "προς", "χωρίς", "μέχρι",
    "κατά", "τον", "την", "τη", "τους", "τις", "του", "της", "των", "όπου", "που", "ώστε", "ότι",
];

/// Drops the full stop described above, so the sentence goes on in lower case.
/// A stop that closes an abbreviation ("π.χ. τον") stays, and a capital after
/// the stop is the engine's own new sentence, left alone.
fn join_carried_on_sentences(text: &str) -> String {
    static STOP: Lazy<Regex> = Lazy::new(|| {
        Regex::new(&format!(r"(?<=[\p{{L}}\p{{N}}])\. (?=(?:{})(?!\p{{L}}))", CARRY_ON_EL.join("|"))).unwrap()
    });
    super::replace_all_or_keep(&STOP, text, |c: &fancy_regex::Captures<'_, str>| {
        let at = c.get(0).map(|m| m.start()).unwrap_or(0);
        if ends_in_known_abbreviation(&text[..at]) { ". ".to_string() } else { " ".to_string() }
    })
    .to_string()
}

/// Abbreviations that announce what comes next, written here without their
/// last full stop. The sentence always goes on after them, so that full stop
/// ends nothing.
const LEADING_ABBREVIATIONS: &[&str] = &["π.χ", "πχ", "δηλ", "βλ", "e.g", "i.e", "vs", "cf"];
/// Abbreviations that close a list. A list may close the sentence or not, and
/// the engine shows which: in Lu's history it wrote a capital after one 22
/// times, each a new sentence, and a small letter 4 times, each a sentence
/// going on ("κλπ. να μπαίνει", 4 October 2026). After them the next word
/// keeps the case the engine gave it.
const LIST_ABBREVIATIONS: &[&str] = &["κλπ", "κτλ", "κ.λπ", "κ.τ.λ", "etc"];

/// True when `before` (the text up to a full stop) ends in one of the
/// abbreviations above, standing as a word of its own.
fn ends_in_known_abbreviation(before: &str) -> bool {
    let lower = before.to_lowercase();
    LEADING_ABBREVIATIONS.iter().chain(LIST_ABBREVIATIONS).any(|a| {
        lower.strip_suffix(a).is_some_and(|head| !head.chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '.'))
    })
}

fn capitalize_sentences(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut capitalize_next = true;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if capitalize_next && c.is_alphabetic() {
            let rest: String = std::iter::once(c).chain(chars.clone().take_while(|x| !x.is_whitespace())).collect();
            if starts_with_web_address(&rest) {
                out.push(c);
                capitalize_next = false;
                continue;
            }
            for u in c.to_uppercase() {
                out.push(u);
            }
            capitalize_next = false;
            continue;
        }
        if c == '.' || c == '!' || c == '?' || c == ';' {
            // Greek question mark is ';' but also used as semicolon in English text.
            // Only treat as sentence end when followed by whitespace.
            if c == '.' && out.ends_with('.') {
                // the last dot of an ellipsis: the word after it keeps the
                // case the engine gave it ("με το... να", "Γράφεις... Πρώτα")
                capitalize_next = false;
            } else if c == '.' && ends_in_known_abbreviation(&out) {
                // "π.χ. ένα κουμπί": the full stop belongs to the abbreviation
                // (3 of 3 such dictations got a capital, 1 October 2026).
                capitalize_next = false;
            } else if matches!(chars.peek(), Some(' ') | None) && c != ';' {
                capitalize_next = true;
            } else if c == ';' && matches!(chars.peek(), Some(' ')) && looks_greek(text) {
                capitalize_next = true;
            }
        } else if c == '\n' {
            capitalize_next = true;
        } else if !c.is_whitespace() && c != '"' && c != '«' && c != '(' && c != '\'' && c != '“' {
            capitalize_next = false;
        }
        out.push(c);
    }
    out
}

/// Greek articles, prepositions, conjunctions and particles. None of them is
/// ever a name, so inside a sentence they are always written in lower case.
/// One-letter words (ο, η) are left out: a capital one can be a label.
const INNER_LOWER_EL: &[&str] = &[
    "το", "τα", "τον", "την", "τη", "του", "της", "των", "τους", "τις", "οι", "ένα", "ένας", "μια", "μία", "με", "σε", "στο",
    "στον", "στη", "στην", "στα", "στους", "στις", "για", "από", "προς", "και", "κι", "αλλά", "να", "θα", "δεν", "δε", "μην",
    "μη", "που", "πως", "ότι", "αν", "άμα", "όταν", "αυτό", "αυτά", "αυτή", "όμως", "έτσι",
];

/// A long dictation is heard in pieces, and a piece can open with a capital
/// although the sentence goes on ("θα το δούμε αύριο αλλά Για την ώρα ...").
/// A word of the list above with a capital right after a lower-case letter or
/// a comma goes back to lower case (14 of 1142 real dictations, 29 September
/// 2026). After a full stop or a question mark nothing changes.
fn lower_inner_function_words(text: &str) -> String {
    static INNER: Lazy<Regex> = Lazy::new(|| {
        let caps: Vec<String> = INNER_LOWER_EL
            .iter()
            .map(|w| {
                let mut c = w.chars();
                let first: String = c.next().map(|f| f.to_uppercase().collect()).unwrap_or_default();
                fancy_regex::escape(&format!("{first}{}", c.as_str())).into_owned()
            })
            .collect();
        Regex::new(&format!(r"(?<=[\p{{Ll}},]) ({})(?!\p{{L}})", caps.join("|"))).unwrap()
    });
    super::replace_all_or_keep(&INNER, text, |c: &fancy_regex::Captures<'_, str>| format!(" {}", c[1].to_lowercase())).to_string()
}

/// The next part of a long dictation, when the part before it stopped in the
/// middle of a sentence: a function word that opens it goes back to lower
/// case, as it would inside one recording ("πάμε μετά" + "Στο σπίτι").
/// Names and every other word keep their capital.
pub(crate) fn lower_continuing_start(text: &str) -> String {
    let joined = lower_inner_function_words(&format!("x {text}"));
    match joined.strip_prefix("x ") {
        Some(rest) => rest.to_string(),
        None => text.to_string(),
    }
}

/// The text closes a sentence: it ends on a full stop, "!", "?" or ";".
/// An ellipsis or a comma leaves the sentence open.
pub(crate) fn ends_sentence(text: &str) -> bool {
    let t = text.trim_end();
    if t.ends_with("..") || t.ends_with('…') {
        return false;
    }
    matches!(t.chars().last(), Some('.' | '!' | '?' | ';'))
}

pub(crate) fn is_greek_letter(c: char) -> bool {
    ('\u{0370}'..='\u{03FF}').contains(&c) || ('\u{1F00}'..='\u{1FFF}').contains(&c)
}

/// Every "?" closing a sentence that has Greek letters becomes ";"; one closing
/// an English sentence stays.
fn greek_question_marks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut sentence_greek = false;
    for c in text.chars() {
        if c == '?' {
            out.push(if sentence_greek { ';' } else { '?' });
            sentence_greek = false;
            continue;
        }
        if matches!(c, '.' | '!' | ';' | '\n') {
            sentence_greek = false;
        } else if is_greek_letter(c) {
            sentence_greek = true;
        }
        out.push(c);
    }
    out
}

/// "κάθετος" said before a word in Latin letters is a slash: "example.com
/// κάθετος docs" is "example.com/docs", "πήγαινε στο κάθετος settings" is
/// "πήγαινε στο /settings". Before a Greek word it is the adjective and stays.
fn spoken_slash(text: &str) -> String {
    static GLUED: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)([A-Za-z0-9_\-./]+)\s+κάθετος\s+(?=[A-Za-z0-9])").unwrap());
    static LOOSE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)(^|\s)κάθετος\s+(?=[A-Za-z0-9])").unwrap());
    let glued = super::replace_all_or_keep(&GLUED, text, "$1/").into_owned();
    super::replace_all_or_keep(&LOOSE, &glued, "$1/").into_owned()
}

/// A web address at the start of a sentence keeps its small letters
/// ("example.com" used to become "Example.com").
fn starts_with_web_address(rest: &str) -> bool {
    static ADDRESS: Lazy<Regex> = Lazy::new(|| Regex::new(r"^[a-z0-9][a-z0-9\-]*(?:\.[a-z0-9\-]+)*\.[a-z]{2,}(?:/\S*)?[,.;:!?)]*$").unwrap());
    let token: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
    ADDRESS.is_match(&token).unwrap_or(false)
}

pub fn looks_greek(text: &str) -> bool {
    let greek = text.chars().filter(|c| ('\u{0370}'..='\u{03FF}').contains(c) || ('\u{1F00}'..='\u{1FFF}').contains(c)).count();
    let latin = text.chars().filter(|c| c.is_ascii_alphabetic()).count();
    greek > latin
}

fn ensure_terminal_punctuation(text: &str, _language: &str) -> String {
    // A dictation that stops on a comma ("…, ίσως,") ended as ",." (10 of
    // 1037 real dictations, 27 September 2026). The comma gives way to the stop.
    let t = text.trim_end().trim_end_matches(',').trim_end();
    if t.is_empty() {
        return t.to_string();
    }
    let last = t.chars().last().unwrap();
    if matches!(last, '.' | '!' | '?' | ';' | ':' | '…' | '"' | '»' | ')' | ']' | '}') {
        return t.to_string();
    }
    // Do not add punctuation to a single token (a URL, a filename, a number, one word)
    if !t.contains(' ') {
        return t.to_string();
    }
    format!("{t}.")
}

fn strip_single_trailing_period(text: &str) -> String {
    let t = text.trim_end();
    if t.ends_with('.') && !t.ends_with("..") {
        let body = &t[..t.len() - 1];
        // keep the period if there is another sentence break inside (multi-sentence text)
        if body.contains(". ") || body.contains("! ") || body.contains("? ") {
            return t.to_string();
        }
        return body.to_string();
    }
    t.to_string()
}

pub fn word_count(text: &str) -> u64 {
    text.split_whitespace().filter(|w| w.chars().any(|c| c.is_alphanumeric())).count() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_english_sentence_keeps_its_question_mark() {
        assert_eq!(greek_question_marks("Τι κάνεις? Did the train leave early? Ναι"), "Τι κάνεις; Did the train leave early? Ναι");
        assert_eq!(greek_question_marks("Is it done? Ναι, έγινε. Πότε έρχεσαι?"), "Is it done? Ναι, έγινε. Πότε έρχεσαι;");
    }

    #[test]
    fn a_spoken_slash_before_latin_letters() {
        assert_eq!(spoken_slash("άνοιξε το example.com κάθετος docs αύριο"), "άνοιξε το example.com/docs αύριο");
        assert_eq!(spoken_slash("πήγαινε στο κάθετος settings πρώτα"), "πήγαινε στο /settings πρώτα");
        // the adjective stays
        assert_eq!(spoken_slash("ο κάθετος άξονας"), "ο κάθετος άξονας");
    }

    #[test]
    fn a_web_address_keeps_small_letters_at_a_sentence_start() {
        assert_eq!(capitalize_sentences("κοίτα. example.com είναι η σελίδα"), "Κοίτα. example.com είναι η σελίδα");
        assert_eq!(capitalize_sentences("εκεί. και μετά"), "Εκεί. Και μετά");
    }

    fn opts(intensity: CleanupIntensity) -> DetOptions {
        DetOptions { intensity, remove_fillers: true, resolve_self_corrections: true, auto_punctuate: true, trailing_period: true, auto_capitalize: true, language: "auto".into() }
    }

    #[test]
    fn removes_fillers_greek_and_english() {
        let r = clean("εε θέλω να πάω, εμ, στο σπίτι", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "Θέλω να πάω, στο σπίτι.");
        let r = clean("um I think uh we should go", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "I think we should go.");
    }

    /// 26 September 2026: "…changelog. Ε, what the fuck" came out as
    /// "…changelog., what the fuck": the filler went, its comma stayed.
    #[test]
    fn a_filler_that_opens_a_sentence_takes_its_comma_along() {
        let r = clean("Διόρθωσέ το changelog. Ε, what the fuck, ρε φίλε", &opts(CleanupIntensity::Normal));
        assert!(!r.text.contains(".,"), "{}", r.text);
        assert!(r.text.contains("changelog. "), "{}", r.text);
        let r = clean("Πάμε. Εμ, τώρα λοιπόν", &opts(CleanupIntensity::Normal));
        assert!(!r.text.contains(".,"), "{}", r.text);
    }

    #[test]
    fn resolves_self_corrections() {
        let r = clean("we meet on Tuesday, no, Friday at noon", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "We meet on Friday at noon.");
        let r = clean("we meet on Tuesday, no, no, Friday at noon", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "We meet on Friday at noon.");
        // a no said twice for emphasis is no correction
        let r = clean("no, no, I really want the blue one", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "No, no, I really want the blue one.");
        let r = clean("όχι, όχι, όχι, το εννοώ", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "Όχι, όχι, όχι, το εννοώ.");
        let r = clean("θα έρθω την Τρίτη όχι την Παρασκευή", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "Θα έρθω την Τρίτη όχι την Παρασκευή.");
    }

    #[test]
    fn light_mode_keeps_meaningful_words() {
        let r = clean("basically I mean the OpenClaw server is like fine", &opts(CleanupIntensity::Light));
        assert_eq!(r.text, "Basically I mean the OpenClaw server is like fine.");
        let r = clean("basically I mean the OpenClaw server is like fine", &opts(CleanupIntensity::Strong));
        assert_eq!(r.text, "The OpenClaw server is fine.");
    }

    #[test]
    fn an_apostrophe_after_a_latin_word_in_greek_goes() {
        let r = clean("το Claud' του φίλου μου και απ' όλα", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "Το Claud του φίλου μου και απ' όλα.");
        // English keeps its own apostrophes
        let r = clean("the users' data and that's it", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "The users' data and that's it.");
    }

    /// "ό,τι" is one Greek word written with a comma. The space-after-comma rule
    /// split it into "ό, τι" in 19 of 19 dictations that held it, 13 to 23
    /// September 2026.
    #[test]
    fn the_greek_word_o_ti_keeps_its_comma_closed() {
        let r = clean("κάνε ό,τι θες, Ό,τι πεις", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "Κάνε ό,τι θες, Ό,τι πεις.");
        let r = clean("ό,τι να είναι", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "Ό,τι να είναι.");
    }

    /// Whisper learned "Υπότιτλοι AUTHORWAVE" from subtitled videos and writes
    /// it after a pause. Alone it was already treated as silence; tacked onto a
    /// real dictation it went into the text (7, 12 and 18 September 2026).
    #[test]
    fn a_subtitle_credit_after_real_words_is_dropped() {
        let r = clean("να ετοιμάσουμε; Υπότιτλοι AUTHORWAVE", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "Να ετοιμάσουμε;");
        let r = clean("θα το θέσω ως παράδειγμα.\n Υπότιτλοι AUTHORWAVE\n Υπότιτλο", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "Θα το θέσω ως παράδειγμα.");
        let r = clean("οι υπότιτλοι της ταινίας ήταν καλοί", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "Οι υπότιτλοι της ταινίας ήταν καλοί.");
    }

    #[test]
    fn keeps_urls_and_numbers() {
        let r = clean("go to oneclickclaw.io and pay 3.14 euros", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "Go to oneclickclaw.io and pay 3.14 euros.");
        let r = clean("ggml-large-v3-q5_0.bin", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "Ggml-large-v3-q5_0.bin".to_string().replacen("Ggml", "Ggml", 1));
    }

    #[test]
    fn questions_get_their_mark_through_the_full_cleanup() {
        let o = opts(CleanupIntensity::Normal);
        assert_eq!(clean("τι μπορούμε να κάνουμε σε αυτό το κομμάτι.", &o).text, "Τι μπορούμε να κάνουμε σε αυτό το κομμάτι;");
        assert_eq!(clean("what do you think.", &o).text, "What do you think?");
        assert_eq!(clean("Πάμε για καφέ.", &o).text, "Πάμε για καφέ.");
    }

    /// 27 September 2026: "όταν ανοίγεις... παλιά αρχεία" came out as
    /// "Όταν ανοίγεις. Παλιά αρχεία", a sentence break nobody said.
    #[test]
    fn a_pause_inside_a_sentence_is_not_a_full_stop() {
        let o = opts(CleanupIntensity::Normal);
        assert_eq!(clean("όταν ανοίγεις... παλιά αρχεία, κράτα αντίγραφο", &o).text, "Όταν ανοίγεις... παλιά αρχεία, κράτα αντίγραφο.");
        assert_eq!(clean("πήγα στο... ... στο γραφείο", &o).text, "Πήγα στο γραφείο.");
        assert_eq!(clean("I was… thinking about it", &o).text, "I was… thinking about it.");
        // before a capital the next sentence keeps it, after the same pause
        assert_eq!(clean("Περίμενε... Τώρα πάμε", &o).text, "Περίμενε... Τώρα πάμε.");
    }

    /// 8 October 2026: the ellipsis went in every one of 216 dictations that
    /// had one. "με το... να στήσουμε" became "με το να στήσουμε", two
    /// thoughts read as one, and "Γράφεις... Πρώτα" became "Γράφεις. Πρώτα",
    /// an unfinished sentence shown as a finished one.
    #[test]
    fn an_ellipsis_stays_where_the_engine_wrote_it() {
        let o = opts(CleanupIntensity::Normal);
        assert_eq!(clean("Όχι, κάτσε. Γράφεις... Πρώτα απ' όλα δες το αρχείο", &o).text, "Όχι, κάτσε. Γράφεις... Πρώτα απ' όλα δες το αρχείο.");
        assert_eq!(
            clean("να το συνδέσουμε με το... να στήσουμε και ένα δεύτερο πρόγραμμα", &o).text,
            "Να το συνδέσουμε με το... να στήσουμε και ένα δεύτερο πρόγραμμα."
        );
        assert_eq!(clean("θα το δούμε… αύριο ίσως", &o).text, "Θα το δούμε… αύριο ίσως.");
        assert_eq!(clean("και μετά θα δούμε...", &o).text, "Και μετά θα δούμε...");
        assert_eq!(clean("we could try the old... no, the other one", &o).text, "We could try the old... no, the other one.");
        // several in a row are one, with or without spaces between them
        assert_eq!(clean("περίμενε... ... τώρα", &o).text, "Περίμενε... τώρα.");
        assert_eq!(clean("περίμενε.... τώρα", &o).text, "Περίμενε... τώρα.");
        // a question goes on across the pause and is marked at its end
        assert_eq!(clean("πού θα το... βάλουμε τελικά", &o).text, "Πού θα το... βάλουμε τελικά;");
        // a question that trails off before the next sentence gets its mark
        assert_eq!(clean("Τι είναι αυτό... Δεν το καταλαβαίνω", &o).text, "Τι είναι αυτό; Δεν το καταλαβαίνω.");
        // right after a mark that already stops, the pause adds nothing
        assert_eq!(clean("Τελείωσε το πρώτο. Εμ... Τώρα το δεύτερο", &o).text, "Τελείωσε το πρώτο. Τώρα το δεύτερο.");
        assert_eq!(clean("Θέλει ρύθμιση; ... Μετά το βλέπουμε", &o).text, "Θέλει ρύθμιση; Μετά το βλέπουμε.");
        // two dots are one full stop, as before
        assert_eq!(clean("Τελείωσε.. Πάμε", &o).text, "Τελείωσε. Πάμε.");
    }

    /// 27 September 2026: a piece of a long dictation that starts inside a
    /// sentence opens with "..." glued to its first word, and "στο... ...σπίτι"
    /// came out as "στο.σπίτι".
    #[test]
    fn a_piece_that_opens_inside_a_sentence_joins_without_a_stop() {
        let o = opts(CleanupIntensity::Normal);
        assert_eq!(clean("θα το στείλω στο... ...γραφείο αύριο το πρωί", &o).text, "Θα το στείλω στο γραφείο αύριο το πρωί.");
        assert_eq!(clean("έλεγξε τα αρχεία, ...τα οποία άλλαξαν χθες", &o).text, "Έλεγξε τα αρχεία, τα οποία άλλαξαν χθες.");
        assert_eq!(clean("we moved it to the… …shared folder", &o).text, "We moved it to the shared folder.");
        // at the very start, also with the filler rules off
        let mut plain = opts(CleanupIntensity::Normal);
        plain.remove_fillers = false;
        assert_eq!(clean("...και μετά κλείνουμε", &plain).text, "Και μετά κλείνουμε.");
        // before a capital the pause stays, once
        assert_eq!(clean("Περίμενε... ...Τώρα πάμε", &o).text, "Περίμενε... Τώρα πάμε.");
    }

    /// 27 September 2026: Whisper wrote "μόνο σου; να το ελέγχεις" for a pause
    /// and the cleanup made it "μόνο σου; Να το ελέγχεις".
    #[test]
    fn the_engines_pause_semicolon_inside_a_greek_sentence() {
        let o = opts(CleanupIntensity::Normal);
        assert_eq!(clean("θέλω να το στέλνεις μόνο σου; να το ελέγχεις πρώτα", &o).text, "Θέλω να το στέλνεις μόνο σου, να το ελέγχεις πρώτα.");
        assert_eq!(clean("ψάξε μέσα από το; αρχείο τους", &o).text, "Ψάξε μέσα από το αρχείο τους.");
        // a real question keeps its mark and the next sentence its capital
        assert_eq!(clean("δεν ξέρω τι λες, για ποιο αρχείο μιλάς; πες μου", &o).text, "Δεν ξέρω τι λες, για ποιο αρχείο μιλάς; Πες μου.");
        assert_eq!(clean("μήπως φταίει το δίκτυο; και μετά ξαναδοκίμασε", &o).text, "Μήπως φταίει το δίκτυο; Και μετά ξαναδοκίμασε.");
        // "γιατί" after a comma is "because", no question there
        assert_eq!(clean("έμεινα μέσα, γιατί έβρεχε; και μετά βγήκα", &o).text, "Έμεινα μέσα, γιατί έβρεχε, και μετά βγήκα.");
        // English keeps its semicolons
        assert_eq!(clean("it works; we ship it", &o).text, "It works; we ship it.");
    }

    /// 5 October 2026: "ένα πιο ομαλό πέρασμα. στο animation" came out as
    /// "... πέρασμα. Στο animation", a sentence break nobody said.
    #[test]
    fn a_full_stop_before_a_small_word_that_carries_on_goes() {
        let o = opts(CleanupIntensity::Normal);
        assert_eq!(clean("θέλω ένα πιο ομαλό πέρασμα. στο animation του μενού", &o).text, "Θέλω ένα πιο ομαλό πέρασμα στο animation του μενού.");
        assert_eq!(clean("βάλε πιο γενικούς όρους. όπου βοηθάνε τον αναγνώστη", &o).text, "Βάλε πιο γενικούς όρους όπου βοηθάνε τον αναγνώστη.");
        assert_eq!(clean("θα έρχονται όλοι με τα προγράμματα. τους οποίους μετράμε", &o).text, "Θα έρχονται όλοι με τα προγράμματα τους οποίους μετράμε.");
        // a new sentence keeps its stop and gets its capital
        assert_eq!(clean("δεν δουλεύει πάντως. συνεχίζει να κολλάει", &o).text, "Δεν δουλεύει πάντως. Συνεχίζει να κολλάει.");
        // an abbreviation keeps its full stop
        assert_eq!(clean("βάλε κάτι μικρό, π.χ. τον διακόπτη", &o).text, "Βάλε κάτι μικρό, π.χ. τον διακόπτη.");
        // a capital after the stop is the engine's own new sentence
        assert_eq!(clean("τελείωσε το κομμάτι. Στο επόμενο πάμε αύριο", &o).text, "Τελείωσε το κομμάτι. Στο επόμενο πάμε αύριο.");
    }

    #[test]
    fn a_dictation_that_stops_on_a_comma_ends_with_one_stop() {
        let o = opts(CleanupIntensity::Normal);
        assert_eq!(clean("θα το δούμε αύριο, ίσως,", &o).text, "Θα το δούμε αύριο, ίσως.");
        assert_eq!(clean("we check it, then,", &o).text, "We check it, then.");
    }

    #[test]
    fn greek_question_mark_capitalizes_next_sentence() {
        let r = clean("τι κάνεις; είμαι καλά", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "Τι κάνεις; Είμαι καλά.");
    }

    #[test]
    fn chat_style_drops_single_trailing_period() {
        let mut o = opts(CleanupIntensity::Normal);
        o.auto_punctuate = false;
        let r = clean("τα λέμε αύριο.", &o);
        assert_eq!(r.text, "Τα λέμε αύριο");
        let r = clean("Πρώτη πρόταση. Δεύτερη πρόταση.", &o);
        assert_eq!(r.text, "Πρώτη πρόταση. Δεύτερη πρόταση.");
    }

    #[test]
    fn latin_question_mark_becomes_greek() {
        let r = clean("Τι κάνεις? Είμαι καλά", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "Τι κάνεις; Είμαι καλά.");
        let r = clean("What time is it?", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "What time is it?");
    }

    #[test]
    fn single_letter_greek_filler_and_english_em() {
        let r = clean("Ε, Ε, Ε. Νομίζω ότι, Ε, πρέπει να φύγουμε", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "Νομίζω ότι, πρέπει να φύγουμε.");
        let r = clean("Em, I think we should, ah, deploy tonight", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "I think we should, deploy tonight.");
    }

    #[test]
    fn a_greek_stutter_keeps_one_copy() {
        let n = opts(CleanupIntensity::Normal);
        assert_eq!(clean("Δεν άκουσα ήχο από; από το δεύτερο κουμπί", &n).text, "Δεν άκουσα ήχο από το δεύτερο κουμπί.");
        assert_eq!(clean("Πήγα σε σε ένα μαγαζί", &n).text, "Πήγα σε ένα μαγαζί.");
        assert_eq!(clean("Θέλω κάποια... κάποια αρχεία", &n).text, "Θέλω κάποια αρχεία.");
        // meant doublings stay
        assert_eq!(clean("Πάμε σιγά σιγά", &n).text, "Πάμε σιγά σιγά.");
        assert_eq!(clean("Δώσ' το το κλειδί", &n).text, "Δώσ' το το κλειδί.");
        assert_eq!(clean("Τι; Τι λες;", &n).text, "Τι; Τι λες;");
    }

    /// 4 October 2026: the joining-word rule took one copy of doublings that
    /// Greek means ("ένα ένα", a pronoun "με" before the preposition "με") and,
    /// without regard to case, a letter of an abbreviation after an article.
    #[test]
    fn meant_greek_doublings_keep_both_copies() {
        let n = opts(CleanupIntensity::Normal);
        assert_eq!(clean("Τα πήρα ένα ένα", &n).text, "Τα πήρα ένα ένα.");
        assert_eq!(clean("Τις έλεγξα μία μία", &n).text, "Τις έλεγξα μία μία.");
        assert_eq!(clean("Βοήθησέ με με αυτό", &n).text, "Βοήθησέ με με αυτό.");
        let r = clean("Μίλησε η Η. Παπαδοπούλου σήμερα", &n).text;
        assert!(r.contains("η Η. Παπαδοπούλου"), "{r}");
        // the stutters stay fixed
        assert_eq!(clean("Πάμε για για καφέ", &n).text, "Πάμε για καφέ.");
        assert_eq!(clean("Το είδα στο στο κινητό", &n).text, "Το είδα στο κινητό.");
    }

    fn lang(language: &str) -> DetOptions {
        DetOptions { language: language.into(), ..opts(CleanupIntensity::Normal) }
    }

    /// 4 October 2026: the English hesitation list ran for every language and
    /// took real words: Danish and Norwegian "er" (is), German "er" (he),
    /// Dutch "er" (there), Portuguese "um" (a) and "em" (in).
    #[test]
    fn english_fillers_stay_out_of_other_languages() {
        assert_eq!(clean("det er godt", &lang("da")).text, "Det er godt.");
        assert_eq!(clean("det er fint i dag", &lang("no")).text, "Det er fint i dag.");
        assert_eq!(clean("er kommt morgen", &lang("de")).text, "Er kommt morgen.");
        assert_eq!(clean("er is koffie", &lang("nl")).text, "Er is koffie.");
        assert_eq!(clean("fico em casa um dia", &lang("pt")).text, "Fico em casa um dia.");
        // English and Greek still lose them
        assert_eq!(clean("um I think uh we should go", &lang("en")).text, "I think we should go.");
        assert_eq!(clean("um θέλω να πάμε", &lang("el")).text, "Θέλω να πάμε.");
    }

    /// 2 October 2026: "beat em ups" came out as "beat ups". "em" is a pause
    /// only with its comma.
    #[test]
    fn em_goes_only_as_a_pause() {
        assert_eq!(clean("I love beat em ups", &lang("en")).text, "I love beat em ups.");
        assert_eq!(clean("Em, I think we can go", &lang("en")).text, "I think we can go.");
    }

    #[test]
    fn normal_keeps_repeated_words() {
        let r = clean("this is is a test", &opts(CleanupIntensity::Normal));
        assert_eq!(r.text, "This is is a test.");
    }

    #[test]
    fn normal_preserves_meaning() {
        for text in ["Θέλω καφέ όχι τσάι.", "Θα έρθω μάλλον αύριο.",
            "Θέλω να πούμε κάτι.", "Πάμε σιγά σιγά.", "This is kind of important."] {
            assert_eq!(clean(text, &opts(CleanupIntensity::Normal)).text, text);
        }
        assert_eq!(clean("Τρίτη, διόρθωση, Παρασκευή", &opts(CleanupIntensity::Normal)).text, "Παρασκευή");
        assert_eq!(clean("  γεια?  ", &opts(CleanupIntensity::Off)).text, "γεια?");
    }

    #[test]
    fn a_function_word_inside_a_sentence_loses_its_capital() {
        let o = opts(CleanupIntensity::Normal);
        assert_eq!(clean("Θα το στείλω σήμερα αλλά Για την ώρα περιμένουμε.", &o).text, "Θα το στείλω σήμερα αλλά για την ώρα περιμένουμε.");
        assert_eq!(clean("Φέραμε τα ποτήρια, Τα πιάτα και το ψωμί.", &o).text, "Φέραμε τα ποτήρια, τα πιάτα και το ψωμί.");
        assert_eq!(clean("Άνοιξε το report Και πες μου τι βλέπεις.", &o).text, "Άνοιξε το report και πες μου τι βλέπεις.");
        // names, sentence starts and one-letter words keep their capital
        for text in ["Πήγαμε στη Θεσσαλονίκη με τον Νίκο.", "Τελείωσε. Και μετά φύγαμε.", "Το σχέδιο τύπου Α δουλεύει.", "Έφτασε; Για πόσο θα μείνει;"] {
            assert_eq!(clean(text, &o).text, text);
        }
    }

    /// 1 October 2026: "..., π.χ. ένα κουμπί" came out as "..., π.χ. Ένα κουμπί".
    #[test]
    fn the_word_after_an_abbreviation_that_announces_it_keeps_its_small_letter() {
        let o = opts(CleanupIntensity::Normal);
        assert_eq!(clean("Θέλω κάτι απλό, π.χ. ένα κουμπί στη μέση.", &o).text, "Θέλω κάτι απλό, π.χ. ένα κουμπί στη μέση.");
        assert_eq!(clean("Βάλε μια σκούρα απόχρωση, δηλ. κάτι κοντά στο μπλε.", &o).text, "Βάλε μια σκούρα απόχρωση, δηλ. κάτι κοντά στο μπλε.");
        assert_eq!(clean("We need a fallback, e.g. a cached copy of the page.", &o).text, "We need a fallback, e.g. a cached copy of the page.");
        // The abbreviation itself still opens a sentence with a capital.
        assert_eq!(clean("π.χ. αυτό το κουμπί δεν φαίνεται.", &o).text, "Π.χ. αυτό το κουμπί δεν φαίνεται.");
        // A name after it keeps the capital it came with.
        assert_eq!(clean("Ρώτα κάποιον, π.χ. τον Νίκο.", &o).text, "Ρώτα κάποιον, π.χ. τον Νίκο.");
    }

    #[test]
    fn a_full_stop_that_only_looks_like_such_an_abbreviation_still_ends_the_sentence() {
        let o = opts(CleanupIntensity::Normal);
        // "devs" ends in "vs"
        assert_eq!(clean("I spoke with the devs. they will ship on Monday.", &o).text, "I spoke with the devs. They will ship on Monday.");
    }

    /// 4 October 2026: "Πάσχα, κλπ. να μπαίνει" came out as "κλπ. Να μπαίνει",
    /// 4 times in one day. After a list the engine's own case decides.
    #[test]
    fn after_a_list_abbreviation_the_engine_case_stays() {
        let o = opts(CleanupIntensity::Normal);
        assert_eq!(clean("Όταν έχει Χριστούγεννα, Πάσχα κλπ. να μπαίνει το θέμα.", &o).text, "Όταν έχει Χριστούγεννα, Πάσχα κλπ. να μπαίνει το θέμα.");
        assert_eq!(clean("Πήραμε καρέκλες, τραπέζια κλπ. Μετά βάψαμε τον τοίχο.", &o).text, "Πήραμε καρέκλες, τραπέζια κλπ. Μετά βάψαμε τον τοίχο.");
        assert_eq!(clean("Bring chairs, tables etc. and some cups.", &o).text, "Bring chairs, tables etc. and some cups.");
        // a filler that opened the next sentence hands over its capital
        assert_eq!(clean("Βάλε τίτλο, ενότητα κλπ. Ε, όχι, δεν θέλω πλαίσιο.", &o).text, "Βάλε τίτλο, ενότητα κλπ. Όχι, δεν θέλω πλαίσιο.");
        // after a pause of the voice (";") the sentence goes on
        let r = clean("Θέλω κάτι πιασάρικο, κάτι viral; Εμ, με διαθέσιμο domain, φυσικά.", &o).text;
        assert!(r.contains("viral, με διαθέσιμο"), "{r}");
    }

    /// 2 October 2026: a domain ending said on its own ("σε .gr") lost the
    /// space in front of it and stuck to the word before ("σε.gr").
    #[test]
    fn a_domain_ending_said_on_its_own_keeps_the_space_before_it() {
        let o = opts(CleanupIntensity::Normal);
        assert_eq!(clean("θέλω ένα όνομα σε .gr ή σε .io για το μαγαζί", &o).text, "Θέλω ένα όνομα σε .gr ή σε .io για το μαγαζί.");
        assert_eq!(clean("βρήκα δύο ελεύθερα σε .net, σε .org. Μετά τα κλείνουμε", &o).text, "Βρήκα δύο ελεύθερα σε .net, σε .org. Μετά τα κλείνουμε.");
        assert_eq!(clean("we could take the name on .dev or .app", &o).text, "We could take the name on .dev or .app.");
        // a full stop with a space in front still loses that space
        assert_eq!(clean("έφτασε το πακέτο . μετά φύγαμε", &o).text, "Έφτασε το πακέτο. Μετά φύγαμε.");
        assert_eq!(clean("the build is done .", &o).text, "The build is done.");
        assert_eq!(clean("έκλεισε .Το άλλο μένει", &o).text, "Έκλεισε. Το άλλο μένει.");
        // a domain written in one piece stays in one piece
        assert_eq!(clean("άνοιξε το example.com τώρα", &o).text, "Άνοιξε το example.com τώρα.");
    }

    /// Replays real dictations kept outside the repository. FYF_REPLAY_IN holds
    /// one raw transcript per line as a JSON string; the cleaned text of each
    /// goes to FYF_REPLAY_OUT in the same order. Run it on two commits and diff
    /// the outputs to see every text a cleanup change would touch.
    #[test]
    #[ignore]
    fn replay_history() {
        let (Ok(input), Ok(output)) = (std::env::var("FYF_REPLAY_IN"), std::env::var("FYF_REPLAY_OUT")) else { return };
        let o = opts(CleanupIntensity::Normal);
        let cleaned: Vec<String> = std::fs::read_to_string(input)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<String>(line).unwrap())
            .map(|raw| serde_json::to_string(&clean(&raw, &o).text).unwrap())
            .collect();
        std::fs::write(output, cleaned.join("\n")).unwrap();
    }

    /// Offline check of the seam between two parts of a long dictation: each
    /// input line is a JSON pair [first part raw, next part raw]; the output
    /// line is the pair as it would be written. Data stays outside the repo.
    #[test]
    #[ignore]
    fn replay_seam() {
        let (Ok(input), Ok(output)) = (std::env::var("FYF_SEAM_IN"), std::env::var("FYF_SEAM_OUT")) else { return };
        let first = DetOptions { trailing_period: false, ..opts(CleanupIntensity::Normal) };
        let next = opts(CleanupIntensity::Normal);
        let lines: Vec<String> = std::fs::read_to_string(input)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<(String, String)>(line).unwrap())
            .map(|(a, b)| {
                let a = clean(&a, &first).text;
                let mut b = clean(&b, &next).text;
                if !ends_sentence(&a) {
                    b = lower_continuing_start(&b);
                }
                serde_json::to_string(&(a, b)).unwrap()
            })
            .collect();
        std::fs::write(output, lines.join("\n")).unwrap();
    }

    #[test]
    fn a_part_that_goes_on_opens_in_lower_case() {
        assert_eq!(lower_continuing_start("Θα πάρουμε ψωμί από τον φούρνο."), "θα πάρουμε ψωμί από τον φούρνο.");
        assert_eq!(lower_continuing_start("Και μετά φεύγουμε."), "και μετά φεύγουμε.");
        // names and ordinary words keep their capital
        assert_eq!(lower_continuing_start("Γιώργος ήρθε."), "Γιώργος ήρθε.");
        assert_eq!(lower_continuing_start("Claude, άνοιξέ το."), "Claude, άνοιξέ το.");
        assert_eq!(lower_continuing_start(""), "");
    }

    #[test]
    fn which_endings_close_a_sentence() {
        assert!(ends_sentence("Τελείωσε. "));
        assert!(ends_sentence("Έρχεσαι;"));
        assert!(ends_sentence("Done!"));
        assert!(!ends_sentence("και μετά,"));
        assert!(!ends_sentence("πάμε στο..."));
        assert!(!ends_sentence("πάμε στο…"));
        assert!(!ends_sentence("αλλά"));
    }

    #[test]
    fn off_is_identity_except_trim() {
        let r = clean("  εε γεια  ", &DetOptions { intensity: CleanupIntensity::Off, remove_fillers: false, resolve_self_corrections: false, auto_punctuate: false, trailing_period: false, auto_capitalize: false, language: "el".into() });
        assert_eq!(r.text, "εε γεια");
    }
}
