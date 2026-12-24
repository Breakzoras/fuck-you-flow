//! Question marks from wording alone. Speech recognition hears words and
//! never intonation, so a spoken question usually arrives with a period. The
//! rules here are the high-confidence rows of docs/QUESTION-RULES.md: a
//! sentence gets `;` (Greek) or `?` (English) only when its words make it a
//! question; yes/no questions without any lexical cue are an accepted miss.

use super::deterministic::looks_greek;

// ---------- Greek ----------

const WH_EL: &[&str] = &[
    "ποιος", "ποια", "ποιο", "ποιοι", "ποιες", "ποιον", "ποιαν", "ποιου", "ποιας", "ποιων", "ποιους", "ποιανού", "ποιανής",
    "ποιανών", "ποιανούς", "τίνος", "τίνων", "πόσος", "πόση", "πόσο", "πόσου", "πόσης", "πόσοι", "πόσες", "πόσα", "πόσων",
    "πόσους", "τι", "πού", "πώς", "πότε", "γιατί",
];
const PREP_EL: &[&str] = &["σε", "με", "για", "από", "μέχρι", "ως", "έως", "προς", "κατά", "χωρίς", "μετά", "πριν", "εναντίον"];
/// Vocatives and discourse openers that may precede the question word.
const OPENERS_EL: &[&str] = &["λοιπόν", "και", "αλλά", "ε", "ρε", "βρε", "μα", "τελικά", "εντάξει", "ναι", "όχι", "οκ", "οκέι", "τώρα", "άρα"];
/// Second-person matrix verbs that make an indirect question a real one.
const MATRIX_2P_EL: &[&str] = &["ξέρεις", "ξέρετε", "θυμάσαι", "θυμάστε", "καταλαβαίνεις", "κατάλαβες", "βλέπεις", "είδες", "άκουσες", "έμαθες"];
const MATRIX_2P_PHRASES_EL: &[&[&str]] = &[
    &["μου", "λες"], &["μου", "λέτε"], &["μπορείς", "να", "μου", "πεις"], &["μπορείτε", "να", "μου", "πείτε"],
    &["θέλεις", "να", "μάθεις"], &["έχεις", "ιδέα"], &["έχεις", "καταλάβει"],
];
/// G10 matrices: a first- or third-person or negated verb of knowing or
/// asking. The question after one of them is reported, and the sentence ends
/// with a full stop (docs/QUESTION-RULES.md, section 1.8).
const REPORTING_EL: &[&[&str]] = &[
    &["δεν", "ξέρω"], &["δε", "ξέρω"], &["ξέρω"], &["δεν", "θυμάμαι"], &["δε", "θυμάμαι"], &["αναρωτιέμαι"], &["απορώ"],
    &["μου", "είπε"], &["με", "ρώτησε"], &["είναι", "ζήτημα"], &["εξαρτάται"], &["δεν", "έχει", "σημασία"], &["δε", "έχει", "σημασία"],
];
const TAGS_EL: &[&[&str]] = &[
    &["έτσι", "δεν", "είναι"], &["δεν", "είναι", "έτσι"], &["ή", "όχι"], &["δεν", "νομίζεις"], &["δε", "νομίζεις"],
    &["δεν", "συμφωνείς"], &["δε", "συμφωνείς"],
];
/// Exclamative collocations: sentence-initial τι or πόσο followed by these is
/// an exclamation ("Τι ωραία!"), never a question.
const EXCL_TI_EL: &[&str] = &["ωραία", "ωραίο", "ωραίος", "όμορφα", "καλά", "κρίμα", "υπέροχα", "φοβερό", "χαρά", "βλακεία", "ντροπή", "θαυμάσια", "κι", "και"];
const EXCL_POSO_EL: &[&str] = &["σε", "χαίρομαι", "μου", "ωραία", "όμορφα", "καλά", "πολύ", "λυπάμαι", "μάλλον"];
/// G19: sentence-initial γιατί followed by one of these means "because"
/// ("Γιατί άμα το δεις, θα καταλάβεις."). Only words that never open a
/// real "why" question: clause openers, a first- or third-person opinion,
/// and sentence adverbs of certainty or attitude ("Γιατί 100% θα το βρεις.").
const BECAUSE_NEXT_EL: &[&str] = &[
    "άμα", "αν", "εάν", "όταν", "όσο", "επειδή", "αλλιώς", "νομίζω", "θεωρώ", "νιώθω", "πιστεύω", "απλά", "απλώς", "πρακτικά",
    "βασικά", "προφανώς", "νόμιζα", "νόμιζε", "νομίζει", "νομίζουμε", "πίστευα", "πιστεύει", "πιστεύουμε", "θεωρεί", "θεωρούμε",
    "σίγουρα", "100%", "δυστυχώς", "ευτυχώς", "όντως", "ειλικρινά", "ξεκάθαρα", "μάλλον", "πιθανότατα", "πιθανώς", "λογικά",
    "ουσιαστικά", "οποιοδήποτε", "οποιαδήποτε", "οποιοσδήποτε", "οποιονδήποτε",
    // 3 October 2026, from Lu's history: every "Γιατί" sentence opening with
    // one of these was "because" ("Γιατί θα είναι έτοιμο αύριο."), while the
    // real questions opened with other verbs, να or a number.
    "θα", "και", "κι", "είμαι", "είμαστε", "θέλω", "είδα", "δες", "κοίτα", "άκου",
    // 5 October 2026, from Lu's history: "Γιατί υπάρχει ...", "Γιατί μπορεί να
    // ...", "Γιατί ήθελα ...", "Γιατί έχω ..." gave the reason for the sentence
    // before, every time.
    "υπάρχει", "υπάρχουν", "υπήρχε", "υπήρχαν", "μπορεί", "ήθελα", "θέλαμε", "θέλουμε", "έχω",
];
/// Adverbs that may stand between γιατί and the word that makes it "because"
/// ("Γιατί τώρα είμαι κουρασμένος.", "Γιατί πολύ απλά δεν χωράει.").
const BECAUSE_ADVERBS_EL: &[&str] = &["τώρα", "πολύ", "τόσο", "γενικά", "συνήθως"];
/// Object pronouns that may stand between γιατί and its verb ("Γιατί σε είδα").
const OBJECT_PRONOUNS_EL: &[&str] = &[
    "το", "τα", "τον", "την", "τη", "τους", "τις", "του", "της", "μου", "σου", "μας", "σας", "με", "σε",
];
/// A first-person opinion anywhere in a γιατί sentence makes it "because".
const OWN_OPINION_EL: &[&str] = &["νομίζω", "πιστεύω", "θεωρώ", "νιώθω", "φοβάμαι", "υποθέτω"];
/// 15 November 2026: a hedge further into a γιατί sentence makes it "because"
/// too ("Γιατί πρέπει μάλλον να ..."): a why question asks for a reason and
/// does not guess at it. "απλά" is left out: it also sits in real questions
/// ("Γιατί δεν το κάνεις απλά;").
const HEDGES_EL: &[&str] = &["μάλλον", "πιθανότατα", "πιθανώς", "προφανώς", "πρακτικά", "ουσιαστικά"];
/// 24 December 2026: more words further into a γιατί sentence that make it
/// "because": "φαντάζομαι" guesses at a reason, and "οπότε" draws a conclusion
/// from one ("Γιατί είναι άδειο, οπότε χωράει κι άλλο."). A question word
/// after "οπότε" asks on its own, so the mark stays.
const GUESS_EL: &str = "φαντάζομαι";
const CONCLUSION_EL: &str = "οπότε";
/// Hedges that grade an adjective right after a copula ("Γιατί είναι
/// πρακτικά αδύνατο;"), where they say nothing about the speaker.
const DEGREE_HEDGES_EL: &[&str] = &["πρακτικά", "ουσιαστικά"];
const COPULAS_EL: &[&str] = &["είναι", "ήταν", "είσαι", "ήσουν", "γίνεται", "φαίνεται"];
/// Particles that may stand in front of a verb ("Τι να σου πω", "Πότε θα έρθει").
const VERB_PARTICLES_EL: &[&str] = &["να", "θα", "δεν", "δε", "μην", "μη"];
/// Endings of a second-person verb: "απαντάς", "έκανες", "ξέρεις", "έρχεσαι", "κάνετε".
const SECOND_PERSON_ENDINGS_EL: &[&str] = &["εις", "είς", "ας", "άς", "ες", "ές", "ετε", "είτε", "άτε", "ατε", "σαι", "στε"];
/// The end of a sentence saying the speaker does not know ("Πού πάει, δεν το
/// ξέρω."). The question in front of it is one the speaker reports.
const UNKNOWING_EL: &[&[&str]] = &[
    &["δεν", "ξέρω"], &["δε", "ξέρω"], &["δεν", "το", "ξέρω"], &["δε", "το", "ξέρω"], &["δεν", "τα", "ξέρω"], &["δεν", "ξέρουμε"],
    &["δεν", "το", "ξέρουμε"], &["δεν", "θυμάμαι"], &["δε", "θυμάμαι"], &["δεν", "το", "θυμάμαι"], &["δεν", "έχω", "ιδέα"],
    &["δε", "έχω", "ιδέα"], &["ιδέα", "δεν", "έχω"], &["εξαρτάται"], &["δεν", "με", "νοιάζει"],
];
/// Words that may close such an end: a vocative or a softener ("δεν ξέρω ρε φίλε").
const TRAILERS_EL: &[&str] = &["ρε", "βρε", "φίλε", "μπρο", "μαλάκα", "εγώ", "ακόμα", "καθόλου", "αλήθεια", "ειλικρινά", "πραγματικά"];
/// "Ξέρεις τι," with a comma after it opens what follows, as "you know what,"
/// does, and asks nothing. 24 December 2026: so do "Τι ξέρω," (a shrug, "what
/// do I know") and "Τι θέλω να πω," ("what I mean is"). The rest decides.
const KNOW_WHAT_EL: &[&[&str]] = &[
    &["ξέρεις", "τι"], &["ξέρετε", "τι"], &["τι", "ξέρω"], &["τι", "ξέρω", "εγώ"], &["τι", "θέλω", "να", "πω"],
    &["τι", "θέλω", "να", "πω", "με", "αυτό"], &["τι", "θέλω", "να", "πω", "μ'", "αυτό"], &["τι", "εννοώ"], &["τι", "εννοώ", "με", "αυτό"],
];
/// The same openers with no comma: "Τι θέλω να πω είναι ότι ..." states.
const I_MEAN_IS_EL: &[&[&str]] = &[&["τι", "θέλω", "να", "πω", "είναι"], &["τι", "εννοώ", "είναι"]];
/// 24 December 2026: the listener is told that something is not understood
/// ("Γιατί άλλαξε το χρώμα, δεν το καταλαβαίνω."). As the last part of a
/// sentence it is a statement, and the question in front of it takes the mark.
const PUZZLED_EL: &[&[&str]] = &[
    &["δεν", "καταλαβαίνω"], &["δεν", "το", "καταλαβαίνω"], &["δεν", "σε", "καταλαβαίνω"], &["δεν", "σε", "πιάνω"], &["δεν", "κατάλαβα"],
    &["δεν", "το", "κατάλαβα"], &["δεν", "έχω", "καταλάβει"], &["δεν", "το", "έχω", "καταλάβει"], &["δεν", "μπορώ", "να", "καταλάβω"],
    &["δεν", "μπορώ", "να", "το", "καταλάβω"], &["δεν", "μπορώ", "να", "σε", "καταλάβω"],
];
/// Words that may follow one of them and change nothing.
const PUZZLED_TRAILERS_EL: &[&str] = &["αυτό", "εδώ", "πέρα", "τώρα", "τίποτα"];
/// Words in -ω that are not verbs, so they never make a first-person present.
const NOT_VERBS_IN_OMEGA_EL: &[&str] = &["πάνω", "κάτω", "έξω", "μέσω", "πίσω", "ίσω", "εγώ", "εδώ"];
/// Answer words that, in front of γιατί, make it "because": "Όχι, γιατί θέλω
/// να μείνει τοπικό." gives the reason for the answer.
const ANSWER_BEFORE_BECAUSE_EL: &[&str] = &["όχι", "ναι"];
/// Words that open a piece which carries on the sentence before it. A voice
/// that rose before such a piece paused in the middle of a sentence.
const CONTINUES_EL: &[&str] = &[
    "και", "κι", "αλλά", "όμως", "ή", "που", "ότι", "πως", "να", "γιατί", "επειδή", "οπότε", "άρα", "αν", "άμα", "όταν", "ώστε",
    "ενώ", "μέχρι", "δηλαδή", "για", "σε", "στο", "στον", "στη", "στην", "στα", "στους", "στις", "με", "από", "χωρίς",
];
const CONTINUES_EN: &[&str] = &["and", "but", "or", "so", "because", "that", "which", "who", "then", "to", "with", "for", "of", "if", "when"];
/// Words a sentence cannot stop on: a pause mark after one of them simply goes
/// ("από το; αρχείο" -> "από το αρχείο").
const JOINERS_EL: &[&str] = &[
    "ο", "η", "το", "οι", "τα", "τον", "την", "τη", "του", "της", "των", "τους", "τις", "ένα", "ένας", "μια", "μία", "ενός",
    "μιας", "σε", "στο", "στον", "στη", "στην", "στα", "στους", "στις", "στου", "στης", "με", "για", "από", "προς", "ως",
    "χωρίς", "οποίο", "οποία", "οποίος", "οποίοι", "οποίες", "οποίου", "οποίας", "οποίων", "να", "θα", "ότι", "που", "πως",
    "και",
];
const IDIOMS_EL: &[&[&str]] = &[
    &["πού", "και", "πού"], &["πώς", "και", "πώς"], &["πού", "να", "ξέρω"], &["πού", "να", "το", "ξέρω"], &["πού", "να", "ξέρεις"],
    &["πού", "να", "σου", "τα", "λέω"], &["πού", "να", "σας", "τα", "λέω"], &["πώς", "όχι"],
];
/// "Τι να σου πω, δεν ξέρω, ..." opens a statement with a shrug: 7 of 7 such
/// sentences in Lu's history got a wrong ";" (4 October 2026). Said alone,
/// "Τι να σου πω;" is still a question.
const SHRUG_OPENERS_EL: &[&[&str]] = &[&["τι", "να", "σου", "πω"], &["τι", "να", "σας", "πω"], &["τι", "να", "πω"]];

/// Orders: imperatives that never sound the same as another form of the verb
/// (the past of "φτιάχνω" is "έφτιαξε", the order "φτιάξε"). A sentence whose
/// last part opens with one tells the listener to do something, and a voice
/// rising at its end asks nothing. The teacher took back such a ";" in every
/// run of December 2026 (shapes: "δες το και πες μου;", "τι μένει ακόμα,
/// λέγε;"); 30 such sentences stood in Lu's history on 10 December.
const ORDERS_EL: &[&str] = &[
    "δες", "πες", "κάνε", "κάν'", "φτιάξε", "φτιάξ'", "στείλε", "στείλ'", "γράψε", "γράψ'", "δώσε", "δώσ'", "βάλε", "βάλ'", "πάρε",
    "πάρ'", "φέρε", "φέρ'", "κλείσε", "κλείσ'", "σβήσε", "σβήσ'", "ψάξε", "ψάξ'", "δείξε", "δείξ'", "πέσ'", "τρέξε", "βρες", "μπες",
    "βγες", "έλα", "ελάτε", "άκου", "ακούστε", "κοίτα", "λέγε", "βοήθα", "θυμήσου", "πάτα", "φύγε", "κάτσε", "μείνε", "ξεκίνα",
    "σταμάτα", "ρώτα", "απάντα", "προχώρα", "γύρνα", "σκέψου", "κάντε", "δείτε", "πείτε", "στείλτε", "φτιάξτε", "γράψτε", "βάλτε",
    "δώστε", "πάρτε", "κοιτάξτε", "κάντο", "βάλτο", "δώστο", "στείλτο", "φτιάξτο", "πάρτο", "φέρτο",
];
/// Orders that are also the past or the imperfect of the same verb ("άνοιξε"
/// is "open" and "it opened"). They count only when they stand alone after a
/// comma ("..., συνέχισε;").
const ORDERS_ALONE_EL: &[&str] = &[
    "συνέχισε", "άνοιξε", "ανέβασε", "διάβασε", "άλλαξε", "πρόσθεσε", "έλεγξε", "κοίταξε", "δοκίμασε", "εξήγησε", "διόρθωσε",
    "περίμενε", "πήγαινε", "τσέκαρε",
];
/// Object pronouns that follow a verb only when it is an order ("άνοιξέ μου").
const AFTER_ORDER_EL: &[&str] = &["μου", "σου", "μας", "σας", "το", "τα", "τον", "την", "τη", "τους", "τις"];

/// True when `part` (a sentence, or the part of one after its last comma)
/// opens with an order, after at most two openers ("Λοιπόν, έλα να ...").
fn opens_with_order(part: &str) -> bool {
    let all = words(part);
    let mut skip = 0;
    while skip < 2 && skip + 1 < all.len() && OPENERS_EL.contains(&all[skip].as_str()) {
        skip += 1;
    }
    let mut w = &all[skip..];
    // "για πες μου", "για δείξε": this για only softens the order after it
    if w.first().is_some_and(|f| f == "για") && w.get(1).is_some_and(|n| ORDERS_EL.contains(&n.as_str())) {
        w = &w[1..];
    }
    let Some(first) = w.first() else { return false };
    if ORDERS_EL.contains(&first.as_str()) {
        return true;
    }
    // alone, or with nothing but pronouns after it ("άνοιξε το μου"): the past
    // of the verb never ends on them
    if ORDERS_ALONE_EL.contains(&first.as_str()) && w[1..].iter().all(|t| AFTER_ORDER_EL.contains(&t.as_str())) {
        return true;
    }
    // A verb with a second accent carries the pronoun after it: "άνοιξέ μου",
    // "διάβασέ το". Greek puts the pronoun after the verb only in an order.
    let accents = first.chars().filter(|c| "άέήίόύώΐΰ".contains(*c)).count();
    accents >= 2 && w.get(1).is_some_and(|next| AFTER_ORDER_EL.contains(&next.as_str()))
}

/// A Greek sentence closed with ";" whose last part is an order. Returns the
/// sentence as it should read: with a full stop, or, when the words before the
/// order make a question of their own ("Τι άλλο έχουμε, πες;"), with the
/// question mark moved to them ("Τι άλλο έχουμε; πες."; capitals come later).
fn order_not_question(sentence: &str) -> Option<String> {
    let body = sentence.trim_end_matches(|c: char| matches!(c, ';' | '?'));
    match body.rfind(',') {
        Some(at) => {
            let (head, tail) = (&body[..at], &body[at + 1..]);
            if !opens_with_order(tail) {
                return None;
            }
            // "Πώς μπαίνει, δεν ξέρω, βρες τρόπο.": reported, so nothing asks
            if is_question_so_far(head) && !opens_with_order(head) && !reported_by_its_end(head) {
                Some(format!("{} {}.", with_mark_in_place(head), tail.trim()))
            } else {
                Some(format!("{body}."))
            }
        }
        None => opens_with_order(body).then(|| format!("{body}.")),
    }
}

/// True when `part` only tells the listener that something is not understood
/// ("δεν σε πιάνω", "δεν το καταλαβαίνω αυτό ρε φίλε").
fn puzzled(part: &str) -> bool {
    let all = words(part);
    let w = skip_openers(&all);
    PUZZLED_EL.iter().any(|p| {
        starts_with_phrase(w, p) && w[p.len()..].iter().all(|t| PUZZLED_TRAILERS_EL.contains(&t.as_str()) || TRAILERS_EL.contains(&t.as_str()))
    })
}

/// A Greek question by its words, `body` without its end mark, with the ";" on
/// the part that asks. When its last part is an order or says that something
/// is not understood, the mark goes in front of that part: "Γιατί άλλαξε το
/// χρώμα, δεν το καταλαβαίνω" reads "Γιατί άλλαξε το χρώμα; δεν το
/// καταλαβαίνω." (capitals come later).
fn with_mark_in_place(body: &str) -> String {
    let body = body.trim_end_matches(|c: char| c == ',' || c.is_whitespace());
    if let Some(at) = body.rfind(',') {
        let (head, tail) = (&body[..at], &body[at + 1..]);
        if puzzled(tail) && is_question_so_far(head) {
            return format!("{} {}.", with_mark_in_place(head), tail.trim());
        }
    }
    order_not_question(body).unwrap_or_else(|| format!("{body};"))
}

// ---------- English ----------

const WH_EN: &[&str] = &["who", "whom", "whose", "what", "which", "when", "where", "why", "how"];
const PREP_EN: &[&str] = &["to", "in", "for", "at", "by", "from", "with", "about", "on"];
const AUX_EN: &[&str] = &[
    "do", "does", "did", "am", "is", "are", "was", "were", "have", "has", "had", "can", "could", "will", "would", "shall",
    "should", "may", "might", "must", "isn't", "aren't", "wasn't", "weren't", "don't", "doesn't", "didn't", "can't",
    "couldn't", "won't", "wouldn't", "shouldn't", "haven't", "hasn't", "hadn't",
];
const SUBJ_EN: &[&str] = &["i", "you", "he", "she", "it", "we", "they", "there", "this", "that"];
const OPENERS_EN: &[&str] = &["so", "and", "but", "okay", "ok", "well", "now", "then", "also"];
const BLOCK_FRAMES_EN: &[&[&str]] = &[
    &["i", "wonder"], &["i'm", "not", "sure"], &["i", "don't", "know"], &["i", "know"], &["nobody", "knows"], &["it", "depends"],
    &["that's", "why"], &["this", "is", "how"], &["here", "is", "what"], &["no", "matter"], &["whatever"], &["whoever"],
    &["whenever"], &["wherever"], &["however"], &["tell", "me"], &["let", "me", "know"], &["ask"], &["asked"], &["explain"],
    &["show", "me"], &["remember", "to"], &["find", "out"], &["figure", "out"],
];

/// Spoken punctuation for the cases wording cannot decide: "ερωτηματικό" or
/// "question mark" at the end of a sentence becomes the mark, and the word
/// disappears. Same for "θαυμαστικό" / "exclamation mark". Inside a sentence
/// that goes on, behind an article and an adjective, it is a noun and stays
/// ("ένα μεγάλο ερωτηματικό και δίπλα ένα βέλος", 24 December 2026).
pub fn spoken_marks(text: &str) -> String {
    static SPOKEN: once_cell::sync::Lazy<fancy_regex::Regex> = once_cell::sync::Lazy::new(|| {
        // After an article ("το ερωτηματικό", "a question mark") the word is a
        // noun in a sentence about punctuation, so it stays.
        fancy_regex::Regex::new(r"(?i)[\s,]*(?<!\b(?:το|στο|του|ένα|τα|a|the)\s)\b(ερωτηματικό|ερωτηματικο|question mark|θαυμαστικό|θαυμαστικο|exclamation mark)\b[.!?;]*(?=\s|$)").unwrap()
    });
    let greek = looks_greek(text);
    super::replace_all_or_keep(&SPOKEN, text, |caps: &fancy_regex::Captures<'_, str>| {
        let word = caps.get(1).map(|m| m.as_str().to_lowercase()).unwrap_or_default();
        if let (Some(all), Some(noun)) = (caps.get(0), caps.get(1)) {
            let goes_on = all.end() == noun.end() && text[all.end()..].trim_start().chars().next().is_some_and(|c| c.is_lowercase());
            let before = words(&text[..noun.start()]);
            let described = matches!(before.as_slice(), [.., article, adjective]
                if matches!(article.as_str(), "ένα" | "το" | "στο" | "του") && adjective.ends_with(['ο', 'ό']));
            if goes_on && described {
                return all.as_str().to_string();
            }
        }
        if word.starts_with("θαυμ") || word.starts_with("exclam") {
            "!".to_string()
        } else if greek || word.starts_with("ερωτ") {
            ";".to_string()
        } else {
            "?".to_string()
        }
    })
    .to_string()
}

/// Whisper also writes `;` for a pause inside a Greek sentence, with the next
/// word in lower case ("το στέλνεις; να το ελέγχεις"). Capitalizing after it made a
/// false question and a false new sentence (65 of 1037 real dictations, 27
/// September 2026). Such a `;` stays only when the words before it make a
/// question; otherwise it becomes a comma, or goes after a word a sentence
/// cannot stop on. See docs/QUESTION-RULES.md, section 5.
pub fn soften_inner_semicolons(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut sentence = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let ends = ends_sentence(&chars, i);
        if c == ';' && ends {
            let next_letter = chars[i + 1..].iter().find(|ch| !ch.is_whitespace());
            if next_letter.map(|ch| ch.is_lowercase()).unwrap_or(false) && !is_question_so_far(&sentence) {
                let last = words(&sentence).pop().unwrap_or_default();
                if !JOINERS_EL.contains(&last.as_str()) {
                    sentence.push(',');
                }
                continue;
            }
        }
        sentence.push(c);
        if ends {
            out.push_str(&sentence);
            sentence.clear();
        }
    }
    out.push_str(&sentence);
    out
}

/// G10 for the voice: true when the last sentence of `text`, or the part of it
/// after its last comma, opens with a reporting verb ("δεν ξέρω", "αναρωτιέμαι")
/// and a question word or αν follows within four words ("Δεν ξέρω ακόμα πού
/// θα πάμε."). A rising voice at the end of such a sentence does not make it a
/// question. Without a question word after it ("Δεν ξέρω;") nothing is decided
/// here.
pub fn reported_question(text: &str) -> bool {
    let body = text.trim().trim_end_matches(|c: char| matches!(c, '.' | '!' | '?' | ';' | '…'));
    let chars: Vec<(usize, char)> = body.char_indices().collect();
    let start = chars
        .windows(2)
        .filter(|w| matches!(w[0].1, '.' | '!' | '?' | ';') && w[1].1.is_whitespace())
        .map(|w| w[1].0)
        .last()
        .unwrap_or(0);
    let sentence = &body[start..];
    let clause = sentence.rfind(',').map(|at| &sentence[at + 1..]).unwrap_or(sentence);
    let all = words(clause);
    let mut skip = 0;
    while skip < 2 && skip + 1 < all.len() && OPENERS_EL.contains(&all[skip].as_str()) {
        skip += 1;
    }
    let w = &all[skip..];
    REPORTING_EL
        .iter()
        .any(|p| starts_with_phrase(w, p) && w.iter().skip(p.len()).take(4).any(|t| t == "αν" || WH_EL.contains(&t.as_str())))
}

/// True when `next`, the piece heard after a pause, carries on the sentence
/// the piece before it was in: it opens with a lower-case letter, with a
/// joining word ("και", "που", "για"), or with a relative ("το οποίο"). A voice
/// that rose before it paused mid-sentence, and that rise asks nothing: 7 of
/// the 9 false question marks of 1 October sat at such a pause.
pub fn continues_sentence(next: &str) -> bool {
    let t = next.trim_start();
    if t.chars().next().is_some_and(|c| c.is_lowercase()) {
        return true;
    }
    let w = words(t);
    let Some(first) = w.first() else { return false };
    CONTINUES_EL.contains(&first.as_str())
        || CONTINUES_EN.contains(&first.as_str())
        || w.get(1).is_some_and(|second| second.starts_with("οποί"))
}

/// True when `text` stops on a word no sentence can end on ("τα οποία", "στο"):
/// the speaker paused mid-phrase, so a rising voice there asks nothing.
pub fn ends_on_joiner(text: &str) -> bool {
    let body = text.trim().trim_end_matches(|c: char| matches!(c, '.' | '!' | '?' | ';' | '…' | ','));
    words(body).last().is_some_and(|last| JOINERS_EL.contains(&last.as_str()) || last.starts_with("οποί"))
}

/// G20 for the voice: true when the last sentence of `text` corrects itself
/// ("Δεν είναι η Τρίτη, είναι η Τετάρτη."): the part after its last comma
/// opens, after at most two openers, with the same word that follows δεν or δε
/// in the part just before it. The voice rises on the corrected word for
/// emphasis, and the sentence is a statement. Found on 29 September 2026: the
/// only two sentences of this shape among 145 marks the voice had added in
/// six days were both statements.
pub fn corrective_contrast(text: &str) -> bool {
    let body = text.trim().trim_end_matches(|c: char| matches!(c, '.' | '!' | '?' | ';' | '…'));
    let chars: Vec<(usize, char)> = body.char_indices().collect();
    let start = chars
        .windows(2)
        .filter(|w| matches!(w[0].1, '.' | '!' | '?' | ';') && w[1].1.is_whitespace())
        .map(|w| w[1].0)
        .last()
        .unwrap_or(0);
    let parts: Vec<&str> = body[start..].split(',').collect();
    if parts.len() < 2 {
        return false;
    }
    let last = words(parts[parts.len() - 1]);
    let before = words(parts[parts.len() - 2]);
    let mut skip = 0;
    while skip < 2 && skip + 1 < last.len() && OPENERS_EL.contains(&last[skip].as_str()) {
        skip += 1;
    }
    let Some(verb) = last.get(skip) else { return false };
    before.windows(2).any(|w| (w[0] == "δεν" || w[0] == "δε") && &w[1] == verb)
}

/// A question by its words: the whole sentence so far, or the part after its
/// last comma ("Δεν ξέρω τι λες, για ποιο αρχείο μιλάς"). A part that opens
/// with γιατί after a comma is "because" (G17), so it does not count.
fn is_question_so_far(sentence: &str) -> bool {
    let tail = after_last_comma(sentence);
    greek_question(&words(sentence), false) || (tail.first().map(|w| w != "γιατί").unwrap_or(false) && greek_question(&tail, false))
}

/// `greek_question` on a whole sentence, with two shapes only its commas
/// show (15 November 2026): a "Ξέρεις τι," in front is left out and the rest
/// decides, and a question reported by a "δεν ξέρω" at the end is a statement.
fn greek_sentence_question(sentence: &str, ends_with_bang: bool) -> bool {
    if let Some(rest) = after_know_what(sentence) {
        return greek_sentence_question(rest, ends_with_bang);
    }
    greek_question(&words(sentence), ends_with_bang) && !reported_by_its_end(sentence) && !announces_what_follows(sentence)
}

/// G22 (11 December 2026): true when `sentence` ends on "το εξής", "τα εξής"
/// or "ως εξής" ("Λοιπόν, τι κατάλαβα, κατάλαβα τα εξής."). Such a sentence
/// announces what comes next, and a question word near its start asks nothing.
/// "στο εξής" ("from now on") is left out: "Τι θα κάνουμε από εδώ και στο
/// εξής;" asks. A second-person verb anywhere keeps the question ("Τι γνώμη
/// έχεις για το εξής;"); object pronouns such as σας do not count as one.
fn announces_what_follows(sentence: &str) -> bool {
    let w = words(sentence);
    let n = w.len();
    if n < 3 || w[n - 1] != "εξής" || !matches!(w[n - 2].as_str(), "το" | "τα" | "ως") {
        return false;
    }
    !w.iter().any(|t| !OBJECT_PRONOUNS_EL.contains(&t.as_str()) && second_person(t))
}

/// The rest of `sentence` after a "Ξέρεις τι," that opens it ("Ξέρεις τι, μια
/// μικρή διόρθωση."). None without the comma: "Ξέρεις τι θέλω;" asks.
fn after_know_what(sentence: &str) -> Option<&str> {
    // the first or second comma: an opener may have its own ("Λοιπόν, ξέρεις τι, ...")
    let (comma, _) = sentence.match_indices(',').take(2).find(|(at, _)| {
        let head = words(&sentence[..*at]);
        let w = skip_openers(&head);
        KNOW_WHAT_EL.iter().any(|p| w.len() == p.len() && starts_with_phrase(w, p))
    })?;
    let rest = &sentence[comma + 1..];
    (!words(rest).is_empty()).then_some(rest)
}

/// 15 November 2026: true when `sentence` opens with a question word and its
/// last part after a comma says the speaker does not know ("Πού παρκάρει το
/// φορτηγό, δεν το ξέρω."): the question is reported, and the sentence ends with
/// a full stop. It still asks when a second-person verb follows the question
/// word ("Ποιο διαλέγεις, δεν ξέρω;") or a part in between asks on its own
/// ("Τι έγινε, μήπως χάθηκε, δεν ξέρω;", "Πώς μπαίνει, μπορείς να το
/// στήσεις, δεν το ξέρω;").
fn reported_by_its_end(sentence: &str) -> bool {
    let body = sentence.trim().trim_end_matches(|c: char| matches!(c, '.' | '!' | '?' | ';' | '…'));
    let parts: Vec<&str> = body.split(',').collect();
    if parts.len() < 2 {
        return false;
    }
    let mut end = words(parts[parts.len() - 1]);
    while end.len() > 1 && end.last().is_some_and(|t| TRAILERS_EL.contains(&t.as_str())) {
        end.pop();
    }
    let end = skip_openers(&end);
    if !UNKNOWING_EL.iter().any(|f| end.len() == f.len() && starts_with_phrase(end, f)) {
        return false;
    }
    let first = words(parts[0]);
    let w = skip_openers(&first);
    let after_wh = match w.first() {
        Some(f) if WH_EL.contains(&f.as_str()) => 1,
        Some(f) if PREP_EL.contains(&f.as_str()) && w.get(1).is_some_and(|t| WH_EL.contains(&t.as_str())) => 2,
        _ => return false,
    };
    if verb_slot(&w[after_wh..]).is_some_and(second_person) {
        return false;
    }
    // a part in between that asks, or speaks to the listener ("μπορείς να το
    // ετοιμάσεις"), makes the whole sentence a request
    !parts[1..parts.len() - 1].iter().any(|p| {
        let w = words(p);
        greek_question(&w, false) || verb_slot(skip_openers(&w)).is_some_and(second_person)
    })
}

/// For the voice: true when the last sentence of `text` is a statement by a
/// shape only its commas show: "Ξέρεις τι," in front of a statement, or a
/// question reported by a "δεν ξέρω" at its end ("Πού παρκάρει το φορτηγό,
/// δεν το ξέρω."). A voice that rises there asks nothing.
pub fn statement_by_its_commas(text: &str) -> bool {
    let sentence = last_sentence(text);
    if !looks_greek(sentence) {
        return false;
    }
    after_know_what(sentence).is_some_and(|rest| !greek_sentence_question(rest, false)) || reported_by_its_end(sentence)
}

/// The last sentence of `text`, without the mark that ends it.
fn last_sentence(text: &str) -> &str {
    let body = text.trim().trim_end_matches(|c: char| matches!(c, '.' | '!' | '?' | ';' | '…'));
    let start = body
        .char_indices()
        .collect::<Vec<_>>()
        .windows(2)
        .filter(|w| matches!(w[0].1, '.' | '!' | '?' | ';') && w[1].1.is_whitespace())
        .map(|w| w[1].0)
        .last()
        .unwrap_or(0);
    &body[start..]
}

/// `all` without up to two discourse openers in front ("Λοιπόν, ...").
fn skip_openers(all: &[String]) -> &[String] {
    let mut skip = 0;
    while skip < 2 && skip + 1 < all.len() && OPENERS_EL.contains(&all[skip].as_str()) {
        skip += 1;
    }
    &all[skip..]
}

/// The word where the verb of `w` stands: the first word after the particles
/// να, θα, δεν and object pronouns ("να σου πω" gives "πω").
fn verb_slot(w: &[String]) -> Option<&str> {
    let mut i = 0;
    while i < 4 && w.get(i).is_some_and(|t| VERB_PARTICLES_EL.contains(&t.as_str()) || OBJECT_PRONOUNS_EL.contains(&t.as_str())) {
        i += 1;
    }
    w.get(i).map(String::as_str)
}

/// A Greek word with a second-person verb ending ("απαντάς", "έκανες").
/// A sentence built on one speaks to the listener.
fn second_person(word: &str) -> bool {
    word.chars().count() >= 3
        && word.chars().all(super::deterministic::is_greek_letter)
        && SECOND_PERSON_ENDINGS_EL.iter().any(|e| word.ends_with(e))
}

/// 15 November 2026: true when a sentence-final "ή όχι" closes a "whether
/// or not" clause: an αν, άμα or εάν stands before it, after the opening word
/// ("Να δοθεί η επιλογή άμα θέλει ήχο ή όχι."). An αν that opens the sentence
/// is a condition and the question after it stays ("Αν βρέξει, θα πάμε ή
/// όχι;"), and so does a sentence whose verb speaks to the listener ("Θες να
/// δεις αν ανοίγει ή όχι;").
fn whether_or_not(all: &[String]) -> bool {
    let w = skip_openers(all);
    w.len() > 3
        && w[1..w.len() - 2].iter().any(|t| matches!(t.as_str(), "αν" | "άμα" | "εάν"))
        && !verb_slot(w).is_some_and(second_person)
}

/// Adds a question mark to every sentence whose wording makes it a question.
pub fn mark_questions(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 4);
    let mut sentence = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        sentence.push(c);
        if ends_sentence(&chars, i) {
            out.push_str(&question_form(&sentence));
            sentence.clear();
        }
    }
    if !sentence.trim().is_empty() {
        out.push_str(&question_form(&sentence));
    }
    out
}

/// True when the mark at `i` ends a sentence: a full stop, question or
/// exclamation mark or an ellipsis, with a space or the end of the text after
/// it. An ellipsis with a lower-case word after it ends nothing: the sentence
/// goes on after the pause ("Πού θα το... βάλουμε;").
fn ends_sentence(chars: &[char], i: usize) -> bool {
    let c = chars[i];
    if !matches!(c, '.' | '!' | '?' | ';' | '…') || !(i + 1 == chars.len() || chars[i + 1].is_whitespace()) {
        return false;
    }
    let ellipsis = c == '…' || (c == '.' && i >= 2 && chars[i - 1] == '.' && chars[i - 2] == '.');
    !(ellipsis && chars[i + 1..].iter().find(|ch| !ch.is_whitespace()).is_some_and(|ch| ch.is_lowercase()))
}

fn words(sentence: &str) -> Vec<String> {
    sentence
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’' && c != '%').to_lowercase().replace('’', "'"))
        .filter(|w| !w.is_empty())
        .collect()
}

fn starts_with_phrase(words: &[String], phrase: &[&str]) -> bool {
    words.len() >= phrase.len() && words.iter().zip(phrase.iter()).all(|(w, p)| w == p)
}

fn ends_with_phrase(words: &[String], phrase: &[&str]) -> bool {
    words.len() >= phrase.len() && words[words.len() - phrase.len()..].iter().zip(phrase.iter()).all(|(w, p)| w == p)
}

fn greek_question(all: &[String], ends_with_bang: bool) -> bool {
    if all.is_empty() {
        return false;
    }
    // G5: άραγε anywhere
    if all.iter().any(|w| w == "άραγε") {
        return true;
    }
    // G8a: sentence-final multiword tag. "ή όχι" that closes a "whether or
    // not" clause is no tag (G21).
    if TAGS_EL.iter().any(|t| ends_with_phrase(all, t) && all.len() > t.len() && !(t[..] == ["ή", "όχι"] && whether_or_not(all))) {
        return true;
    }
    // vocative / discourse openers before the question word
    let mut skip = 0;
    while skip < 2 && skip + 1 < all.len() && OPENERS_EL.contains(&all[skip].as_str()) {
        skip += 1;
    }
    let w = &all[skip..];
    let Some(first) = w.first() else { return false };
    // G4, G6, G7
    if first == "μήπως" || starts_with_phrase(w, &["μπας", "και"]) || starts_with_phrase(w, &["λες", "να"]) || starts_with_phrase(w, &["λέτε", "να"]) {
        return w.len() >= 2;
    }
    // G15 and idiom blockers
    if starts_with_phrase(w, &["τι", "κι", "αν"]) || starts_with_phrase(w, &["τι", "και", "αν"]) || starts_with_phrase(w, &["πόσο", "μάλλον"]) {
        return false;
    }
    if IDIOMS_EL.iter().any(|p| starts_with_phrase(w, p)) {
        return false;
    }
    if SHRUG_OPENERS_EL.iter().any(|p| starts_with_phrase(w, p) && w.len() > p.len()) {
        return false;
    }
    // G23: "Τι θέλω να πω είναι ότι ..." and "Τι ξέρω ποιο θα διαλέξει ..."
    if I_MEAN_IS_EL.iter().any(|p| starts_with_phrase(w, p)) {
        return false;
    }
    if starts_with_phrase(w, &["τι", "ξέρω"]) && w.get(2).is_some_and(|n| n == "αν" || WH_EL.contains(&n.as_str())) {
        return false;
    }
    // G1, G2, G3: question word first, or after a preposition
    let wh_at = if WH_EL.contains(&first.as_str()) {
        Some(0)
    } else if PREP_EL.contains(&first.as_str()) && w.len() >= 2 && WH_EL.contains(&w[1].as_str()) {
        Some(1)
    } else {
        None
    };
    if let Some(at) = wh_at {
        let wh = w[at].as_str();
        let next = w.get(at + 1).map(|s| s.as_str());
        // G19: "Γιατί άμα ..." / "Γιατί νομίζω ..." is "because", also with an
        // adverb or two in between ("Γιατί τόσο θα κοιμηθώ.")
        if wh == "γιατί" && at == 0 && because_after_why(&w[1..], skip > 0 && matches!(all[skip - 1].as_str(), "και" | "κι"), true) {
            return false;
        }
        // "Γιατί δεν ξέρω ..." gives a reason; "Γιατί δεν έρχεσαι;" stays a question.
        if wh == "γιατί" && at == 0 && starts_with_phrase(&w[1..], &["δεν", "ξέρω"]) {
            return false;
        }
        // "Όχι, γιατί θέλω ..." answers with a reason. "Ναι, γιατί;" alone is a question.
        if wh == "γιατί" && at == 0 && skip > 0 && ANSWER_BEFORE_BECAUSE_EL.contains(&all[skip - 1].as_str()) && w.len() > 1 {
            return false;
        }
        // G14: exclamatives with τι / πόσο
        if wh == "τι" && (ends_with_bang || next.map(|n| EXCL_TI_EL.contains(&n)).unwrap_or(false)) {
            return false;
        }
        if wh == "πόσο" && (ends_with_bang || next.map(|n| EXCL_POSO_EL.contains(&n)).unwrap_or(false)) {
            return false;
        }
        // "τι λες" alone is a common question; longer "τι λες ..." is ambiguous
        if wh == "τι" && next == Some("λες") && w.len() > 2 {
            return false;
        }
        return true;
    }
    // G9: second-person knowing/asking verb, then a question word or αν within four tokens
    let matrix_len = if MATRIX_2P_EL.contains(&first.as_str()) {
        Some(1)
    } else {
        MATRIX_2P_PHRASES_EL.iter().find(|p| starts_with_phrase(w, p)).map(|p| p.len())
    };
    if let Some(n) = matrix_len {
        return w.iter().skip(n).take(4).any(|t| t == "αν" || WH_EL.contains(&t.as_str()));
    }
    false
}

/// G19: true when the words after a sentence-initial γιατί make it "because".
/// The word right after it (behind at most two adverbs) is one of
/// BECAUSE_NEXT_EL. 29 October 2026, from Lu's history: also when that word
/// sits behind object pronouns ("Γιατί σε είδα ...", "Γιατί το λέω ..."), when
/// the first verb is a first-person present ("Γιατί το βρίσκω ...", "Γιατί
/// κοιτάω ..."), and when the speaker gives an opinion of their own later in
/// the sentence ("Γιατί έχει μείνει πίσω και νομίζω ότι ..."). A why question
/// asks about someone else and rarely says what the asker thinks. After
/// "Και" the first-person verb asks ("Και γιατί το βρίσκω κλειστό;"):
/// every "Και γιατί" sentence in Lu's history was a question.
fn because_after_why(rest: &[String], after_and: bool, hedge_counts: bool) -> bool {
    let mut k = 0;
    while k < 2 && rest.get(k).is_some_and(|a| BECAUSE_ADVERBS_EL.contains(&a.as_str())) {
        k += 1;
    }
    if rest.get(k).is_some_and(|n| BECAUSE_NEXT_EL.contains(&n.as_str())) {
        return true;
    }
    // "Γιατί κάτι μου λέει ότι ..." tells a hunch
    if starts_with_phrase(rest, &["κάτι", "μου", "λέει"]) {
        return true;
    }
    let mut v = 0;
    while v < 2 && rest.get(v).is_some_and(|p| OBJECT_PRONOUNS_EL.contains(&p.as_str())) {
        v += 1;
    }
    if v > 0 && rest.get(v).is_some_and(|n| BECAUSE_NEXT_EL.contains(&n.as_str())) {
        return true;
    }
    if !after_and && rest.get(v).is_some_and(|n| first_person_present(n)) && rest.len() > v + 1 {
        return true;
    }
    // 5 November 2026: also behind an adverb ("Γιατί γενικά λέω ...") and,
    // after an adverb only, behind δεν ("Γιατί γενικά δεν είμαι ..."). A
    // plain "Γιατί δεν είμαι ..." can ask, so it keeps its mark.
    if k > 0 && !after_and {
        let mut p = k;
        if rest.get(p).is_some_and(|n| n == "δεν" || n == "δε") {
            p += 1;
        }
        while p < k + 3 && rest.get(p).is_some_and(|n| OBJECT_PRONOUNS_EL.contains(&n.as_str())) {
            p += 1;
        }
        if rest.get(p).is_some_and(|n| first_person_present(n) || n == "είμαι" || n == "είμαστε") && rest.len() > p + 1 {
            return true;
        }
    }
    // "Γιατί δεν ..." and "Γιατί να ..." keep asking, opinion or not.
    let asks = rest.first().is_some_and(|f| matches!(f.as_str(), "δεν" | "δε" | "να" | "μην"));
    if asks {
        return false;
    }
    if rest.iter().skip(1).any(|t| OWN_OPINION_EL.contains(&t.as_str())) {
        return true;
    }
    // 15 November 2026: a hedge further in ("Γιατί αυτό πρακτικά είναι ...",
    // "Γιατί πρέπει μάλλον να ..."), unless a second-person verb asks the
    // listener ("Γιατί μου έστειλες κάτι μάλλον λάθος;").
    let hedged = rest.iter().enumerate().skip(1).any(|(i, t)| {
        HEDGES_EL.contains(&t.as_str()) && !(DEGREE_HEDGES_EL.contains(&t.as_str()) && COPULAS_EL.contains(&rest[i - 1].as_str()))
    });
    let guessed = rest.iter().skip(1).any(|t| t == GUESS_EL);
    let concluded = rest
        .iter()
        .skip(1)
        .position(|t| t == CONCLUSION_EL)
        .is_some_and(|at| !rest[at + 2..].iter().any(|t| WH_EL.contains(&t.as_str())));
    hedge_counts && (hedged || guessed || concluded) && !verb_slot(rest).is_some_and(second_person)
}

/// For the voice: true when a γιατί among `words` (lower case, no marks) can
/// ask. One of the first three words can ("Εσύ γιατί δεν ήρθες"), and so can
/// the last word, one behind "και", and one with a να or a second-person verb
/// after it ("Στο δεύτερο σχέδιο, γιατί έβαλες μπλε"). Any other γιατί further
/// in gives the reason. Checked on the 36 long sentences of the history that
/// ended on ";" with no other question word (24 December 2026): 9 keep the
/// mark and 27 lose it, and only two of those 27 can be read as questions.
pub fn why_can_ask(words: &[String]) -> bool {
    words.iter().enumerate().any(|(i, w)| {
        w == "γιατί"
            && (i <= 2
                || i + 1 == words.len()
                || words[i - 1] == "και"
                || words[i + 1] == "να"
                || verb_slot(&words[i + 1..]).is_some_and(second_person))
    })
}

/// G19 for the voice: true when the last sentence of `text` opens with a
/// γιατί that means "because" ("Γιατί έχει μείνει πίσω και νομίζω ότι ...").
/// A voice that rises at its end does not make it a question.
pub fn because_sentence(text: &str) -> bool {
    because_in_last_sentence(text, true)
}

/// G19 for a mark the engine or the voice already wrote. A hedge alone
/// ("μάλλον", "πρακτικά") keeps that mark: "Γιατί είναι μάλλον ακριβό;" asks.
/// The hedge only stops a mark from being added (22 November 2026 review).
fn because_sentence_strict(text: &str) -> bool {
    because_in_last_sentence(text, false)
}

fn because_in_last_sentence(text: &str, hedge_counts: bool) -> bool {
    let body = text.trim().trim_end_matches(|c: char| matches!(c, '.' | '!' | '?' | ';' | '…'));
    let start = body
        .char_indices()
        .collect::<Vec<_>>()
        .windows(2)
        .filter(|w| matches!(w[0].1, '.' | '!' | '?' | ';') && w[1].1.is_whitespace())
        .map(|w| w[1].0)
        .last()
        .unwrap_or(0);
    let all = words(&body[start..]);
    let mut skip = 0;
    while skip < 2 && skip + 1 < all.len() && OPENERS_EL.contains(&all[skip].as_str()) {
        skip += 1;
    }
    all.get(skip).is_some_and(|w| w == "γιατί") && because_after_why(&all[skip + 1..], skip > 0 && matches!(all[skip - 1].as_str(), "και" | "κι"), hedge_counts)
}

/// A first-person singular present verb: a Greek word of three letters or
/// more ending in an unaccented -ω ("λέω", "βλέπω", "κοιτάω"). The few adverbs
/// with that ending are left out.
fn first_person_present(word: &str) -> bool {
    // 5 November 2026: also the accented -ώ ("κατανοώ", "μπορώ") and the
    // middle voice in -μαι ("λέγομαι", "θυμάμαι"), both missed before.
    let n = word.chars().count();
    ((word.ends_with('ω') || word.ends_with('ώ')) && n >= 3 && !NOT_VERBS_IN_OMEGA_EL.contains(&word))
        || (word.ends_with("μαι") && n >= 5)
}

/// The words after the last comma of the sentence, the only place a tag
/// question can sit. Empty when the sentence has no comma.
fn after_last_comma(sentence: &str) -> Vec<String> {
    match sentence.rfind(',') {
        Some(at) => words(&sentence[at + 1..]),
        None => Vec::new(),
    }
}

fn english_question(all: &[String], tail: &[String], ends_with_bang: bool) -> bool {
    if all.is_empty() {
        return false;
    }
    // E4a: tag at the end, set off by a comma ("You did it, right", "You do
    // care, don't you"). The comma is what makes it a tag: `words` drops
    // punctuation, and looking at the last words alone turned plain statements
    // into questions ("You are right?", "This is it?", "The problem was that?").
    if all.len() >= 3 {
        let right_tag = tail.len() == 1 && tail[0] == "right";
        let aux_tag = tail.len() == 2 && AUX_EN.contains(&tail[0].as_str()) && SUBJ_EN.contains(&tail[1].as_str());
        if right_tag || aux_tag {
            return true;
        }
    }
    let mut skip = 0;
    while skip < 2 && skip + 1 < all.len() && OPENERS_EN.contains(&all[skip].as_str()) {
        skip += 1;
    }
    let w = &all[skip..];
    let Some(first) = w.first() else { return false };
    // E6: embedding frames
    if BLOCK_FRAMES_EN.iter().any(|f| starts_with_phrase(w, f)) {
        return false;
    }
    // E7: exclamatives
    if starts_with_phrase(w, &["what", "a"]) || starts_with_phrase(w, &["what", "an"]) {
        return false;
    }
    if first == "how" && ends_with_bang {
        return false;
    }
    if starts_with_phrase(w, &["any", "idea"]) {
        return true;
    }
    // E1, E2, E8
    let wh_at = if WH_EN.contains(&first.as_str()) {
        Some(0)
    } else if PREP_EN.contains(&first.as_str()) && w.len() >= 2 && WH_EN.contains(&w[1].as_str()) {
        Some(1)
    } else {
        None
    };
    if let Some(at) = wh_at {
        // "how nice" with nothing verbal after it reads as an exclamation
        if w[at] == "how" && w.len() == 2 {
            return false;
        }
        let _ = at;
        return true;
    }
    // E3: auxiliary + pronoun subject
    if AUX_EN.contains(&first.as_str()) && w.len() >= 2 && SUBJ_EN.contains(&w[1].as_str()) {
        return true;
    }
    false
}

fn question_form(sentence: &str) -> String {
    let trimmed = sentence.trim_end();
    let trailing_ws = &sentence[trimmed.len()..];
    let last = trimmed.chars().last();
    // keep whatever mark the engine wrote itself. An ellipsis gives way to the
    // question mark: in Lu's history a question that trailed off before the
    // next sentence was a real one 4 times in 6 (8 October 2026).
    if matches!(last, Some(';') | Some('?')) {
        // 5 November 2026: a mark the voice or the engine put on a γιατί that
        // means "because" is the one exception. The teacher took such marks
        // back in Lu's history again and again. With two commas or more after
        // the γιατί, a real question can close the sentence ("Όχι γιατί θα το
        // ετοιμάσω, γι' αυτό ρωτάω, τελειώσαμε;"), so the mark stays.
        let after_why = trimmed.to_lowercase().find("γιατί").map(|at| trimmed.to_lowercase()[at..].matches(',').count()).unwrap_or(0);
        if looks_greek(trimmed) && after_why <= 1 && because_sentence_strict(trimmed) {
            let body = trimmed.trim_end_matches(|c: char| matches!(c, ';' | '?'));
            return format!("{body}.{trailing_ws}");
        }
        // 10 December 2026: an order is no question, whatever the voice did.
        if trimmed.ends_with(';') && looks_greek(trimmed) {
            if let Some(fixed) = order_not_question(trimmed) {
                return format!("{fixed}{trailing_ws}");
            }
        }
        return sentence.to_string();
    }
    let greek = looks_greek(trimmed);
    let bang = last == Some('!');
    let is_q = if greek { greek_sentence_question(trimmed, bang) } else { english_question(&words(trimmed), &after_last_comma(trimmed), bang) };
    if !is_q {
        return sentence.to_string();
    }
    // The mark follows the same rule as `greek_question_marks`: any Greek
    // letter makes it ";". Deciding by the majority of letters left a Latin
    // "?" right after Greek words in a mixed sentence (5 dictations, all time,
    // counted 29 October 2026). Which words make it a question still follows
    // the majority.
    let mark = if trimmed.chars().any(super::deterministic::is_greek_letter) { ';' } else { '?' };
    // A dictation cut off on a comma gave ",;" (24 December 2026).
    let body = trimmed.trim_end_matches(|c: char| matches!(c, '.' | '!' | '?' | ';' | '…' | ',') || c.is_whitespace());
    if greek {
        return format!("{}{trailing_ws}", with_mark_in_place(body));
    }
    format!("{body}{mark}{trailing_ws}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_order_keeps_no_question_mark() {
        // invented sentences of the shapes the teacher found
        assert_eq!(mark_questions("Άνοιξέ μου το αρχείο;"), "Άνοιξέ μου το αρχείο.");
        assert_eq!(mark_questions("δες το και πες μου;"), "δες το και πες μου.");
        assert_eq!(mark_questions("Ξεκινάμε αύριο, λέγε;"), "Ξεκινάμε αύριο, λέγε.");
        assert_eq!(mark_questions("Λοιπόν, έλα να δούμε τη σελίδα;"), "Λοιπόν, έλα να δούμε τη σελίδα.");
        assert_eq!(mark_questions("Τα κοίταξα όλα, συνέχισε;"), "Τα κοίταξα όλα, συνέχισε.");
        assert_eq!(mark_questions("Φτιάξ' το εσύ, δείξ' το μου;"), "Φτιάξ' το εσύ, δείξ' το μου.");
        // the question in front of the order keeps its mark
        assert_eq!(mark_questions("Τι άλλο μένει, πες;"), "Τι άλλο μένει; πες.");
        assert_eq!(mark_questions("Πού είναι τα κουτιά, δείξ' τα μου;"), "Πού είναι τα κουτιά; δείξ' τα μου.");
    }

    /// 24 December 2026: the mark this step adds itself goes in front of an
    /// order at the end, as it already did for a mark the engine wrote.
    #[test]
    fn an_added_mark_stays_in_front_of_an_order() {
        assert_eq!(q("Πού είναι τα κουτιά, δείξε μου."), "Πού είναι τα κουτιά; δείξε μου.");
        assert_eq!(q("Πού είναι το κλειδί, άνοιξε το μου."), "Πού είναι το κλειδί; άνοιξε το μου.");
        assert_eq!(q("Πόσα έμειναν τελικά, για πες."), "Πόσα έμειναν τελικά; για πες.");
        // reported, and then an order: nothing asks
        assert_eq!(q("Πώς μπαίνει η βίδα, δεν ξέρω, βρες τρόπο."), "Πώς μπαίνει η βίδα, δεν ξέρω, βρες τρόπο.");
        // a past tense that looks like an order asks nothing of the listener
        assert_eq!(q("Τι έγινε χθες, άνοιξε το μαγαζί."), "Τι έγινε χθες, άνοιξε το μαγαζί;");
        // two questions keep one mark at the end
        assert_eq!(q("Πού πάει το λεωφορείο, πού σταματάει."), "Πού πάει το λεωφορείο, πού σταματάει;");
    }

    #[test]
    fn an_added_mark_stays_in_front_of_i_do_not_understand() {
        assert_eq!(q("Γιατί άλλαξε το χρώμα, δεν το καταλαβαίνω."), "Γιατί άλλαξε το χρώμα; δεν το καταλαβαίνω.");
        assert_eq!(q("Τι εννοείς με το μπλε, δεν σε πιάνω ρε φίλε."), "Τι εννοείς με το μπλε; δεν σε πιάνω ρε φίλε.");
        assert_eq!(
            q("Ποιο κουτί λες, δεν σε καταλαβαίνω, δείξε μου."),
            "Ποιο κουτί λες; δεν σε καταλαβαίνω. δείξε μου."
        );
        // more than that after it: the sentence stays as it was
        assert_eq!(q("Τι λέει εδώ, δεν καταλαβαίνω τα γράμματα του γιατρού."), "Τι λέει εδώ, δεν καταλαβαίνω τα γράμματα του γιατρού;");
    }

    #[test]
    fn a_dictation_that_stops_on_a_comma_gets_a_clean_mark() {
        assert_eq!(q("Τι άλλο έμεινε από τη λίστα,"), "Τι άλλο έμεινε από τη λίστα;");
        assert_eq!(q("Τι άλλο έμεινε, φέρ' το,"), "Τι άλλο έμεινε; φέρ' το.");
        assert_eq!(q("Πήραμε ψωμί, γάλα,"), "Πήραμε ψωμί, γάλα,");
    }

    /// G23: invented sentences of the shapes found on 24 December 2026.
    #[test]
    fn a_shrug_or_i_mean_opener_leaves_a_statement() {
        for s in [
            "Τι ξέρω, έτσι μου φαίνεται καλύτερο.",
            "Τι ξέρω εγώ, μπορεί να βρέξει αύριο.",
            "Τι ξέρω ποιο χρώμα θα διαλέξουν, αλλά σίγουρα όχι αυτό.",
            "Τι θέλω να πω, η αυλή είναι μικρή για τόσα τραπέζια.",
            "Τι θέλω να πω είναι ότι η αυλή είναι μικρή.",
            "Τι εννοώ, το τραπέζι χωράει έξι άτομα.",
        ] {
            assert_eq!(q(s), s, "{s}");
        }
        assert_eq!(q("Τι ξέρω."), "Τι ξέρω;");
        assert_eq!(q("Τι ξέρω για αυτόν τον προμηθευτή."), "Τι ξέρω για αυτόν τον προμηθευτή;");
        assert_eq!(q("Τι θέλω να πω με αυτό."), "Τι θέλω να πω με αυτό;");
        assert_eq!(q("Τι ξέρω, πώς θα το ανεβάσουμε στον τρίτο."), "Τι ξέρω, πώς θα το ανεβάσουμε στον τρίτο;");
    }

    #[test]
    fn greek_because_with_a_hunch_a_guess_or_a_conclusion() {
        for s in [
            "Γιατί κάτι μου λέει ότι θα αργήσουν τα έπιπλα.",
            "Γιατί το συνεργείο έρχεται τον Μάρτιο, φαντάζομαι.",
            "Γιατί είναι άδειο το ράφι, οπότε χωράνε κι άλλα βιβλία.",
        ] {
            assert_eq!(q(s), s, "{s}");
        }
        assert_eq!(q("Γιατί έκλεισε το μαγαζί, οπότε πού θα πάμε."), "Γιατί έκλεισε το μαγαζί, οπότε πού θα πάμε;");
        // a mark the engine wrote stays
        assert_eq!(q("Γιατί έφυγε νωρίς, φαντάζομαι;"), "Γιατί έφυγε νωρίς, φαντάζομαι;");
    }

    #[test]
    fn a_question_mark_that_is_a_thing_stays_a_word() {
        let s = "Βάλε ένα μεγάλο ερωτηματικό και δίπλα ένα βέλος.";
        assert_eq!(spoken_marks(s), s);
        // spoken as a mark, also after a noun in -ο
        assert_eq!(spoken_marks("Πάμε στο σχολείο ερωτηματικό."), "Πάμε στο σχολείο;");
        assert_eq!(spoken_marks("Θα το φέρεις ερωτηματικό και μετά φεύγουμε."), "Θα το φέρεις; και μετά φεύγουμε.");
    }

    /// G22: invented sentences of the shape found on 11 December 2026.
    #[test]
    fn a_sentence_that_announces_what_follows_keeps_its_full_stop() {
        for s in [
            "Λοιπόν, τι κατάλαβα από τη συνάντηση, κατάλαβα τα εξής.",
            "Και τι εννοώ με όλο αυτό, εννοώ το εξής.",
            "Τι έγινε στη συνάντηση, έγινε ως εξής.",
            "Λοιπόν, τι ζητάω από σας στο έργο, ζητάω από σας τα εξής.",
        ] {
            assert_eq!(q(s), s, "{s}");
        }
    }

    #[test]
    fn a_real_question_near_the_following_keeps_its_mark() {
        assert_eq!(q("Τι ώρα φεύγουμε αύριο."), "Τι ώρα φεύγουμε αύριο;");
        assert_eq!(q("Μπορείς να μου πεις τι έγινε."), "Μπορείς να μου πεις τι έγινε;");
        // "στο εξής" means "from now on"
        assert_eq!(q("Τι θα κάνουμε από εδώ και στο εξής."), "Τι θα κάνουμε από εδώ και στο εξής;");
        // a second-person verb asks the listener about what follows
        assert_eq!(q("Τι γνώμη έχεις για το εξής."), "Τι γνώμη έχεις για το εξής;");
        assert_eq!(q("Τι σκέφτεσαι για το εξής."), "Τι σκέφτεσαι για το εξής;");
    }

    #[test]
    fn a_question_after_an_order_or_a_lookalike_verb_keeps_its_mark() {
        assert_eq!(mark_questions("Πες μου, θα έρθεις αύριο;"), "Πες μου, θα έρθεις αύριο;");
        // the past of the same verb: it opened
        assert_eq!(mark_questions("Άνοιξε το παράθυρο το πρωί;"), "Άνοιξε το παράθυρο το πρωί;");
        assert_eq!(mark_questions("Μου το στέλνεις;"), "Μου το στέλνεις;");
        assert_eq!(mark_questions("Τι κάνεις εκεί;"), "Τι κάνεις εκεί;");
        // English keeps its own marks
        assert_eq!(mark_questions("Can you send it?"), "Can you send it?");
    }

    fn q(s: &str) -> String {
        mark_questions(s)
    }

    /// 8 October 2026: an ellipsis now stays in the text. One with a small
    /// letter after it is a pause inside the sentence, never its end.
    #[test]
    fn an_ellipsis_before_a_small_letter_does_not_end_the_sentence() {
        assert_eq!(q("Πού θα το... βάλουμε τελικά."), "Πού θα το... βάλουμε τελικά;");
        assert_eq!(q("Πού… θα πάμε."), "Πού… θα πάμε;");
        assert_eq!(q("Τι είναι αυτό... Δεν ξέρω."), "Τι είναι αυτό; Δεν ξέρω.");
        assert_eq!(q("Θα δούμε... πότε έρχεται."), "Θα δούμε... πότε έρχεται.");
        assert_eq!(soften_inner_semicolons("Πήγα... στο σπίτι; και μετά έφυγα."), "Πήγα... στο σπίτι, και μετά έφυγα.");
    }

    /// A question mostly in Latin letters with Greek words in it gets the
    /// Greek mark, as `greek_question_marks` gives it to an engine-written "?".
    #[test]
    fn a_mixed_sentence_with_greek_letters_gets_the_greek_mark() {
        assert_eq!(q("Did you check the new release notes για αύριο"), "Did you check the new release notes για αύριο;");
        assert_eq!(q("Did you check the new release notes"), "Did you check the new release notes?");
    }

    #[test]
    fn greek_question_words_get_the_mark() {
        assert_eq!(q("Τι μπορούμε να κάνουμε σε αυτό το κομμάτι."), "Τι μπορούμε να κάνουμε σε αυτό το κομμάτι;");
        assert_eq!(q("Ξέρεις τι παρατηρώ!"), "Ξέρεις τι παρατηρώ;");
        assert_eq!(q("Πώς σου φαίνεται. Πάμε για καφέ."), "Πώς σου φαίνεται; Πάμε για καφέ.");
        assert_eq!(q("Σε ποιον το έδωσες."), "Σε ποιον το έδωσες;");
        assert_eq!(q("Λοιπόν, τι κάνουμε τώρα."), "Λοιπόν, τι κάνουμε τώρα;");
        assert_eq!(q("Γιατί"), "Γιατί;");
        assert_eq!(q("Μήπως είδες το κλειδί."), "Μήπως είδες το κλειδί;");
        assert_eq!(q("Λες να έρθει."), "Λες να έρθει;");
        assert_eq!(q("Γιατί άραγε αργεί τόσο."), "Γιατί άραγε αργεί τόσο;");
        assert_eq!(q("Είναι ωραία εδώ, έτσι δεν είναι."), "Είναι ωραία εδώ, έτσι δεν είναι;");
        assert_eq!(q("Θυμάσαι πού το έβαλες."), "Θυμάσαι πού το έβαλες;");
        assert_eq!(q("Μπορείς να μου πεις πότε φεύγει."), "Μπορείς να μου πεις πότε φεύγει;");
        assert_eq!(q("Ξέρεις αν έρχεται."), "Ξέρεις αν έρχεται;");
        assert_eq!(q("Τι λες."), "Τι λες;");
    }

    #[test]
    fn greek_lookalikes_stay_statements() {
        for s in [
            "Πως θα έρθω το είπα.", "Που να ήξερες.", "Αυτό που σου είπα.", "Είπε πως θα έρθει.",
            "Μου είπε τι ώρα είναι.", "Πες μου πώς το έκανες.", "Δεν ξέρω αν θα έρθει.", "Δεν ήρθα γιατί έβρεχε.",
            "Τι ωραία!", "Πόσο σε αγαπώ!", "Τι κι αν έβρεχε, βγήκαμε.", "Πού και πού πάω.", "Πόσο μάλλον τώρα.",
            "Ποτέ δεν το είπα.", "Όσο περιμένω, διαβάζω.", "Φοβάμαι μήπως βρέξει.", "Ναι.",
        ] {
            assert_eq!(q(s), s, "{s}");
        }
        // the engine's own question mark is kept as is
        assert_eq!(q("Τι κάνεις;"), "Τι κάνεις;");
    }

    /// 4 October 2026: "Τι να σου πω, δεν ξέρω, γενικά βλέπω ..." is a shrug
    /// in front of a statement.
    #[test]
    fn a_shrug_opener_leaves_a_statement() {
        for s in [
            "Τι να σου πω, δεν ξέρω, γενικά βλέπω καλή συμπεριφορά μέχρι τώρα.",
            "Τι να πω, είναι πάρα πολλές οι παρατηρήσεις μου.",
            "Τι να σας πω ρε παιδιά, βάλτε όσα θέλετε.",
        ] {
            assert_eq!(q(s), s, "{s}");
        }
        assert_eq!(q("Τι να σου πω."), "Τι να σου πω;");
        assert_eq!(q("Τι να σου πω για το ταξίδι."), "Τι να σου πω για το ταξίδι.");
        assert_eq!(q("Τι να κάνουμε τώρα."), "Τι να κάνουμε τώρα;");
    }

    /// 27 September 2026: "Γιατί άμα το δεις από κοντά, ..." got a
    /// question mark. γιατί opening a sentence is often "because".
    #[test]
    fn greek_because_is_not_why() {
        for s in [
            "Γιατί άμα το δεις από κοντά, θα καταλάβεις.", "Γιατί νομίζω ότι αργεί πολύ.", "Γιατί αλλιώς θα χαθεί η σειρά.",
            "Και γιατί όταν τρέχει, κολλάει όλο το σύστημα.", "Γιατί απλά δεν υπάρχει χρόνος.",
        ] {
            assert_eq!(q(s), s, "{s}");
        }
        assert_eq!(q("Γιατί δεν ήρθες χθες."), "Γιατί δεν ήρθες χθες;");
        assert_eq!(q("Γιατί να το κάνω τώρα."), "Γιατί να το κάνω τώρα;");
        assert_eq!(q("Γιατί το έστειλες έτσι."), "Γιατί το έστειλες έτσι;");
    }

    /// 28 September 2026: "Γιατί 100% θα ..." got a question mark. A word of
    /// certainty, a past or third-person opinion, or "any" after γιατί is
    /// 3 October 2026: the openings that made "because" sentences questions
    /// in Lu's history, and the real questions that must stay.
    #[test]
    fn greek_because_after_an_answer_or_with_a_reason_word() {
        assert_eq!(q("Όχι, γιατί θέλουμε να μείνει τοπικό."), "Όχι, γιατί θέλουμε να μείνει τοπικό.");
        assert_eq!(q("Γιατί θα είναι έτοιμο αύριο."), "Γιατί θα είναι έτοιμο αύριο.");
        assert_eq!(q("Γιατί και αυτό είναι προτεραιότητα."), "Γιατί και αυτό είναι προτεραιότητα.");
        assert_eq!(q("Γιατί δεν ξέρω αν θα προλάβω."), "Γιατί δεν ξέρω αν θα προλάβω.");
        assert_eq!(q("Γιατί είμαι κουρασμένος σήμερα."), "Γιατί είμαι κουρασμένος σήμερα.");
        // still questions
        assert_eq!(q("Ναι, γιατί."), "Ναι, γιατί;");
        assert_eq!(q("Γιατί δεν έρχεσαι μαζί μας."), "Γιατί δεν έρχεσαι μαζί μας;");
        assert_eq!(q("Γιατί να το κάνουμε τώρα."), "Γιατί να το κάνουμε τώρα;");
    }

    /// 29 October 2026: "Γιατί ... και νομίζω ότι ..." got a question mark.
    /// An opinion of the speaker's own, a first-person present verb, or a
    /// "because" word behind an object pronoun makes γιατί "because".
    #[test]
    fn greek_because_with_an_own_opinion_or_a_first_person_verb() {
        for s in [
            "Γιατί έχει μείνει πίσω το σχέδιο και νομίζω ότι θα αργήσει κι άλλο.",
            "Γιατί αλλάζει ο καιρός, πιστεύω ότι θα βρέξει.",
            "Γιατί το λέω, γιατί η προθεσμία λήγει αύριο.",
            "Γιατί το βρίσκω μπερδεμένο το σημείωμα.",
            "Γιατί κοιτάω τη λίστα και λείπουν δύο ονόματα.",
            "Γιατί σε είδα χθες στο γραφείο.",
            "Γιατί σας ρωτάω, γιατί αλλάζουμε σχέδιο αύριο.",
        ] {
            assert_eq!(q(s), s, "{s}");
        }
        // still questions
        assert_eq!(q("Γιατί δεν το κλείνεις, νομίζω ότι είναι εύκολο."), "Γιατί δεν το κλείνεις, νομίζω ότι είναι εύκολο;");
        assert_eq!(q("Γιατί το ξέχασες."), "Γιατί το ξέχασες;");
        assert_eq!(q("Γιατί με βάζεις να περιμένω."), "Γιατί με βάζεις να περιμένω;");
        assert_eq!(q("Γιατί έχει τόσο κόσμο εδώ."), "Γιατί έχει τόσο κόσμο εδώ;");
        assert_eq!(q("Γιατί πάνω και όχι κάτω."), "Γιατί πάνω και όχι κάτω;");
        assert_eq!(q("Γιατί έχουμε ακόμα ανοιχτές δουλειές."), "Γιατί έχουμε ακόμα ανοιχτές δουλειές;");
        assert_eq!(q("Και γιατί το βρίσκω κλειστό, ενώ το άνοιξα."), "Και γιατί το βρίσκω κλειστό, ενώ το άνοιξα;");
    }

    /// 5 November 2026: in 20 days of Lu's history about one γιατί mark in
    /// three was "because". Accented -ώ verbs, -μαι verbs and an adverb in
    /// front of the verb slipped past the rule, and a mark the engine wrote
    /// itself was always kept.
    #[test]
    fn greek_because_with_more_first_person_verbs() {
        for s in [
            "Γιατί κατανοώ ότι το μαγαζί κλείνει νωρίς.",
            "Γιατί λέγομαι Νίκος στο χαρτί.",
            "Γιατί γενικά δεν είμαι τύπος που μιλάει πολύ.",
            "Γιατί γενικά βλέπω ότι αργεί.",
            "Γιατί θυμάμαι ότι το είχαμε κλείσει.",
        ] {
            assert_eq!(q(s), s, "{s}");
        }
        // a mark the engine wrote on "because" goes
        assert_eq!(q("Γιατί νομίζω ότι θα βρέξει; Πάρε ομπρέλα."), "Γιατί νομίζω ότι θα βρέξει. Πάρε ομπρέλα.");
        assert_eq!(q("Γιατί κατανοώ ότι αργεί;"), "Γιατί κατανοώ ότι αργεί.");
        // with two commas after it, a real question may close the sentence
        assert_eq!(q("Όχι γιατί θα το ετοιμάσω, γι' αυτό ρωτάω, τελειώσαμε;"), "Όχι γιατί θα το ετοιμάσω, γι' αυτό ρωτάω, τελειώσαμε;");
        // still questions
        assert_eq!(q("Γιατί δεν ήρθες;"), "Γιατί δεν ήρθες;");
        assert_eq!(q("Γιατί δεν είμαι καλός."), "Γιατί δεν είμαι καλός;");
        assert_eq!(q("Γιατί γενικά δεν έρχεσαι."), "Γιατί γενικά δεν έρχεσαι;");
        assert_eq!(q("Γιατί εγώ να το πληρώσω."), "Γιατί εγώ να το πληρώσω;");
        assert_eq!(q("Γιατί μπορώ."), "Γιατί μπορώ;");
        assert_eq!(q("Γιατί εδώ και όχι εκεί."), "Γιατί εδώ και όχι εκεί;");
        assert_eq!(q("Και γιατί θυμάμαι μόνο το πρώτο."), "Και γιατί θυμάμαι μόνο το πρώτο;");
    }

    #[test]
    fn a_piece_that_carries_on_the_sentence() {
        assert!(continues_sentence("και μετά αποφασίζουμε."));
        assert!(continues_sentence("Και μετά αποφασίζουμε."));
        assert!(continues_sentence("Το οποίο ανοίγει τη λίστα."));
        assert!(continues_sentence("Για το δεύτερο κουμπί."));
        assert!(continues_sentence("and then we decide."));
        assert!(!continues_sentence("Θα το δούμε αύριο."));
        assert!(!continues_sentence("Μετά ας πούμε για το άλλο."));
        assert!(!continues_sentence(""));
        assert!(ends_on_joiner("Τους δίνουμε συστήματα τα οποία."));
        assert!(ends_on_joiner("Πάμε στο"));
        assert!(!ends_on_joiner("Θέλω ένα κουμπί εδώ."));
    }

    /// "because" too. A plain number stays a question.
    #[test]
    fn greek_because_with_certainty_is_not_why() {
        for s in [
            "Γιατί 100% θα βρεις κι άλλα.", "Γιατί σίγουρα θα αργήσει λίγο.", "Γιατί δυστυχώς έκλεισε νωρίς.",
            "Γιατί μάλλον θα βρέξει αύριο.", "Γιατί οποιοδήποτε άλλο θα κάνει το ίδιο.", "Γιατί νόμιζα ότι το είχες στείλει.",
        ] {
            assert_eq!(q(s), s, "{s}");
        }
        assert_eq!(q("Γιατί 100 ευρώ για αυτό."), "Γιατί 100 ευρώ για αυτό;");
        assert_eq!(q("Γιατί νόμιζες ότι έφυγα."), "Γιατί νόμιζες ότι έφυγα;");
    }

    /// 5 October 2026: "Γιατί υπάρχει ...", "Γιατί ήθελα ...", and "because"
    /// behind an adverb ("Γιατί τόσο θα ...") still got a question mark.
    #[test]
    fn greek_because_with_a_reason_verb_or_after_an_adverb() {
        for s in [
            "Γιατί υπάρχει αρκετός χώρος στον δίσκο.", "Γιατί υπήρχαν λάθη στο αρχείο.", "Γιατί μπορεί να αργήσει το τρένο.",
            "Γιατί ήθελα να το δεις από κοντά.", "Γιατί έχω ραντεβού στις πέντε.", "Γιατί τόσο θα κρατήσει η συνάντηση.",
            "Γιατί τώρα είμαι στο γραφείο.", "Γιατί πολύ απλά δεν χωράει.",
        ] {
            assert_eq!(q(s), s, "{s}");
        }
        // still questions
        assert_eq!(q("Γιατί τόσο."), "Γιατί τόσο;");
        assert_eq!(q("Γιατί τώρα έφυγες."), "Γιατί τώρα έφυγες;");
        assert_eq!(q("Γιατί δεν θα υπάρχει πακέτο."), "Γιατί δεν θα υπάρχει πακέτο;");
        assert_eq!(q("Γιατί είναι τόσο αργό."), "Γιατί είναι τόσο αργό;");
    }

    /// 15 November 2026: "ή όχι" after an αν or άμα closes a "whether or not"
    /// clause inside a statement.
    #[test]
    fn whether_or_not_inside_a_statement_is_no_tag() {
        for s in [
            "Να μπει στις ρυθμίσεις η επιλογή άμα θέλει κάποιος ήχο ή όχι.",
            "Δεν ξέρουμε αν θα ανοίξει το μαγαζί την Κυριακή ή όχι.",
            "Όλα θα κριθούν από το αν θα βρέξει ή όχι.",
        ] {
            assert_eq!(q(s), s, "{s}");
        }
        // still questions
        assert_eq!(q("Θα έρθεις στο τραπέζι ή όχι."), "Θα έρθεις στο τραπέζι ή όχι;");
        assert_eq!(q("Αν βρέξει, θα πάμε ή όχι."), "Αν βρέξει, θα πάμε ή όχι;");
        assert_eq!(q("Μήπως να ρωτήσουμε εάν έχει θέση ή όχι."), "Μήπως να ρωτήσουμε εάν έχει θέση ή όχι;");
        assert_eq!(q("Ξέρεις αν ανοίγει σήμερα ή όχι."), "Ξέρεις αν ανοίγει σήμερα ή όχι;");
        assert_eq!(q("Θες να δεις αν δουλεύει ή όχι."), "Θες να δεις αν δουλεύει ή όχι;");
    }

    /// 15 November 2026: "Ξέρεις τι," with a comma opens a statement, as
    /// "you know what," does. The rest of the sentence decides.
    #[test]
    fn you_know_what_with_a_comma_opens_a_statement() {
        for s in ["Ξέρεις τι, μια μικρή αλλαγή στο κείμενο.", "Ξέρετε τι, αφήστε το για αύριο.", "Λοιπόν, ξέρεις τι, πάμε από την άλλη μεριά."] {
            assert_eq!(q(s), s, "{s}");
        }
        // still questions
        assert_eq!(q("Ξέρεις τι, πού το έβαλες τελικά."), "Ξέρεις τι, πού το έβαλες τελικά;");
        assert_eq!(q("Ξέρεις τι θέλω."), "Ξέρεις τι θέλω;");
        assert_eq!(q("Ξέρεις τι."), "Ξέρεις τι;");
    }

    /// 15 November 2026: a question word at the start and "δεν ξέρω" at the
    /// end after a comma report a question the speaker cannot answer.
    #[test]
    fn a_question_reported_by_its_end_is_a_statement() {
        for s in [
            "Πού παρκάρει το φορτηγό το βράδυ, δεν το ξέρω.",
            "Πότε ανοίγει ξανά το γραφείο, δεν έχω ιδέα.",
            "Τι θα πει ο πελάτης, δεν ξέρω ρε φίλε.",
            "Πώς θα βγει, είμαι λίγο αγχωμένος, δεν ξέρω.",
            "Πόσο θα κοστίσει, εξαρτάται.",
            "Σε ποιον το έδωσε, δεν θυμάμαι.",
        ] {
            assert_eq!(q(s), s, "{s}");
        }
        // still questions: a second-person verb, or a part in between that asks
        assert_eq!(q("Ποιο διαλέγεις τελικά, δεν ξέρω."), "Ποιο διαλέγεις τελικά, δεν ξέρω;");
        assert_eq!(q("Τι έγινε με το πακέτο, μήπως χάθηκε, δεν ξέρω."), "Τι έγινε με το πακέτο, μήπως χάθηκε, δεν ξέρω;");
        assert_eq!(q("Και πώς το ανεβάζουμε, μπορείς να μου το ετοιμάσεις, δεν το ξέρω."), "Και πώς το ανεβάζουμε, μπορείς να μου το ετοιμάσεις, δεν το ξέρω;");
        assert_eq!(q("Πού παρκάρει το φορτηγό το βράδυ."), "Πού παρκάρει το φορτηγό το βράδυ;");
        assert_eq!(q("Πού παρκάρει το φορτηγό, δεν ξέρω, εσύ ξέρεις."), "Πού παρκάρει το φορτηγό, δεν ξέρω, εσύ ξέρεις;");
    }

    /// 15 November 2026: a hedge further into a γιατί sentence ("μάλλον",
    /// "πρακτικά") makes it "because".
    #[test]
    fn greek_because_with_a_hedge_further_in() {
        for s in [
            "Γιατί το σχέδιο μάλλον θα αλλάξει ξανά.",
            "Γιατί πρέπει μάλλον να ξαναγράψουμε τον οδηγό.",
            "Γιατί αυτό το κουμπί πρακτικά ανοίγει όλο το μενού.",
        ] {
            assert_eq!(q(s), s, "{s}");
        }
        // still questions
        assert_eq!(q("Γιατί είναι πρακτικά αδύνατο να μπει."), "Γιατί είναι πρακτικά αδύνατο να μπει;");
        assert_eq!(q("Γιατί μου έστειλες κάτι που είναι μάλλον λάθος."), "Γιατί μου έστειλες κάτι που είναι μάλλον λάθος;");
        assert_eq!(q("Γιατί δεν το κλείνεις μάλλον."), "Γιατί δεν το κλείνεις μάλλον;");
        assert_eq!(q("Γιατί το έστειλες απλά έτσι."), "Γιατί το έστειλες απλά έτσι;");
        // a mark the engine wrote stays: the hedge only stops one being added
        for s in [
            "Γιατί είναι μάλλον ακριβό;",
            "Γιατί αυτό είναι προφανώς λάθος;",
            "Γιατί ο Νίκος μάλλον δεν θα έρθει;",
        ] {
            assert_eq!(q(s), s, "{s}");
        }
    }

    #[test]
    fn spoken_marks_replace_the_word() {
        assert_eq!(spoken_marks("Θα πάρει πολύ ώρα ακόμα ερωτηματικό."), "Θα πάρει πολύ ώρα ακόμα;");
        assert_eq!(spoken_marks("Θα πάρει πολύ ώρα ακόμα, ερωτηματικό"), "Θα πάρει πολύ ώρα ακόμα;");
        assert_eq!(spoken_marks("Είσαι σίγουρος ερωτηματικό Πάμε."), "Είσαι σίγουρος; Πάμε.");
        assert_eq!(spoken_marks("Τέλεια θαυμαστικό"), "Τέλεια!");
        assert_eq!(spoken_marks("Are you sure question mark"), "Are you sure?");
        assert_eq!(spoken_marks("Το ερωτηματικό είναι σημείο στίξης."), "Το ερωτηματικό είναι σημείο στίξης.");
        assert_eq!(spoken_marks("Δεν καταλαβαίνει το ερωτηματικό."), "Δεν καταλαβαίνει το ερωτηματικό.");
    }

    #[test]
    fn english_questions_and_lookalikes() {
        assert_eq!(q("What do you think."), "What do you think?");
        assert_eq!(q("Do you have a minute."), "Do you have a minute?");
        assert_eq!(q("Isn't it late."), "Isn't it late?");
        assert_eq!(q("To whom did you send it."), "To whom did you send it?");
        assert_eq!(q("You did it, right."), "You did it, right?");
        assert_eq!(q("You do care, don't you."), "You do care, don't you?");
        assert_eq!(q("Why"), "Why?");
        assert_eq!(q("So, where are we."), "So, where are we?");
        for s in [
            "I think so.", "Do the dishes.", "Have a seat.", "I wonder what time it is.", "Tell me what you want.",
            "What a day!", "How nice!", "That's why I left.", "The man who called.", "Okay.",
        ] {
            assert_eq!(q(s), s, "{s}");
        }
    }

    /// A tag question needs its comma. Without one the last words are just the
    /// end of a statement, and a question mark there lands in the user's text.
    #[test]
    fn english_tags_need_their_comma() {
        for s in [
            "You are right.", "That is right.", "Turn right.", "This is it.", "The problem was that.",
            "I think that is it.", "Well, you are right.", "Yes, this is it.", "Right, so that was it.",
        ] {
            assert_eq!(q(s), s, "{s}");
        }
        assert_eq!(q("You did it, right."), "You did it, right?");
        assert_eq!(q("You do care, don't you."), "You do care, don't you?");
        assert_eq!(q("It was late, wasn't it."), "It was late, wasn't it?");
        assert_eq!(q("Well, she is here, isn't she."), "Well, she is here, isn't she?");
    }

    #[test]
    fn reported_questions_are_found_in_the_last_sentence_or_after_the_last_comma() {
        assert!(reported_question("Δεν ξέρω ακόμα πού θα πάμε."));
        assert!(reported_question("Το έστειλα χθες. Δεν ξέρω αν το είδε."));
        assert!(reported_question("Καλά, αναρωτιέμαι γιατί άργησε τόσο."));
        assert!(reported_question("Μου είπε πότε ανοίγει το γραφείο."));
        assert!(!reported_question("Δεν ξέρω."));
        assert!(!reported_question("Δεν ξέρω, πού πάμε μετά;"));
        assert!(!reported_question("Δεν ξέρω αν έρχεται. Εσύ θα έρθεις."));
        assert!(!reported_question("Ξέρεις πού είναι;"));
        assert!(!reported_question("I don't know where it is."));
    }

    #[test]
    fn a_sentence_that_corrects_itself_is_found_by_the_repeated_word() {
        assert!(corrective_contrast("Δεν είναι η Τρίτη που είπαμε, είναι η Τετάρτη το πρωί."));
        assert!(corrective_contrast("Λοιπόν, δεν θέλω το μπλε πουκάμισο, θέλω το άσπρο με τις ρίγες."));
        assert!(corrective_contrast("Το είπα ήδη. Δε μένει στην Αθήνα, αλλά μένει στη Λάρισα με τους γονείς του."));
        // different words, one part only, or the negation in an earlier sentence
        assert!(!corrective_contrast("Δεν σου αρέσει το φαγητό εδώ, θέλεις να πάμε κάπου αλλού."));
        assert!(!corrective_contrast("Δεν είναι η Τρίτη που είπαμε."));
        assert!(!corrective_contrast("Δεν είναι η Τρίτη. Μετά, είναι η Τετάρτη το πρωί."));
        assert!(!corrective_contrast("Είναι η Τρίτη, είναι η Τετάρτη."));
    }
}
