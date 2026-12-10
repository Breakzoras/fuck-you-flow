//! "Press enter" said at the very end of a dictation (0.9.25).
//!
//! The phrase is taken off the text and the app presses Enter once the words
//! are in, so a chat message can be sent without touching the keyboard. Only
//! the end of the whole dictation counts: the same words in the middle of a
//! sentence are ordinary text. On 10 December 2026 none of 5,379 dictations in
//! the developer's own history ended this way, so the phrase does not steal
//! endings people already say.

/// The phrases, written without accents and in lower case, as `fold` leaves
/// the text. Longer ones first, so "πάτα το enter" is not read as "enter".
const PHRASES: &[&str] = &[
    "πατα το enter",
    "πατα το εντερ",
    "πατησε το enter",
    "πατησε το εντερ",
    "πατησε enter",
    "πατησε εντερ",
    "πατα enter",
    "πατα εντερ",
    "press enter",
    "hit enter",
];

/// A word in front of the phrase that only joined it to the sentence
/// ("..., και πάτα enter"). It goes with the phrase.
const JOINERS: &[&str] = &["και", "and"];

/// One character in lower case and without its Greek accent, so the phrase is
/// found however the engine wrote it ("Πάτα Enter", "ΠΑΤΑ ENTER").
pub(super) fn fold(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'ά' => 'α',
        'έ' => 'ε',
        'ή' => 'η',
        'ί' | 'ϊ' | 'ΐ' => 'ι',
        'ό' => 'ο',
        'ύ' | 'ϋ' | 'ΰ' => 'υ',
        'ώ' => 'ω',
        'ς' => 'σ',
        c => c,
    }
}

pub(super) fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '\''
}

/// Takes "press enter" off the end of `text`. Returns the text without it and
/// whether it was there. Text without the phrase comes back unchanged.
pub fn strip_enter_command(text: &str) -> (String, bool) {
    let chars: Vec<char> = text.chars().collect();
    // Skip what the cleanup put after the phrase: a full stop, a space.
    let mut end = chars.len();
    while end > 0 && (chars[end - 1].is_whitespace() || ".!;?,…".contains(chars[end - 1])) {
        end -= 1;
    }
    let folded: Vec<char> = chars[..end].iter().map(|&c| fold(c)).collect();
    // "πάτα  enter" with two spaces is still the phrase.
    let squeeze = |s: &[char]| -> String {
        let mut out = String::new();
        for &c in s {
            if c.is_whitespace() {
                if !out.ends_with(' ') {
                    out.push(' ');
                }
            } else {
                out.push(c);
            }
        }
        out
    };
    for phrase in PHRASES {
        let words = phrase.split(' ').count();
        // Walk back over `words` words to find where the phrase would start.
        let mut start = end;
        let mut seen = 0;
        while start > 0 && seen < words {
            while start > 0 && chars[start - 1].is_whitespace() {
                start -= 1;
            }
            while start > 0 && !chars[start - 1].is_whitespace() {
                start -= 1;
            }
            seen += 1;
        }
        if seen < words || squeeze(&folded[start..end]) != *phrase {
            continue;
        }
        // The phrase must stand on its own: "xpress enter" is not it.
        if start > 0 && is_word_char(chars[start - 1]) {
            continue;
        }
        let mut keep = start;
        // Drop a joining "και" and the comma or dash in front of it.
        let before: String = chars[..keep].iter().collect();
        let trimmed = before.trim_end();
        let last_word: String = trimmed.chars().rev().take_while(|c| !c.is_whitespace()).collect::<Vec<_>>().into_iter().rev().collect();
        let last_folded: String = last_word.chars().map(fold).collect();
        if JOINERS.contains(&last_folded.as_str()) {
            keep = trimmed.chars().count() - last_word.chars().count();
        }
        let mut rest: String = chars[..keep].iter().collect();
        loop {
            let t = rest.trim_end().trim_end_matches([',', ':', '-', '–']).trim_end().to_string();
            if t == rest {
                break;
            }
            rest = t;
        }
        return (rest, true);
    }
    (text.to_string(), false)
}

/// The phrases that end one chat message and start the next (0.9.25),
/// written as `fold` leaves them. None of the developer's 5,384 dictations
/// held either (10 December 2026).
const BREAKS: &[&str] = &["νεο μηνυμα", "new message"];

/// Where `phrase` stands at `at` in the folded text, words apart by any run of
/// spaces: the end of the match.
pub(super) fn match_at(folded: &[char], at: usize, phrase: &str) -> Option<usize> {
    let mut i = at;
    for (n, word) in phrase.split(' ').enumerate() {
        if n > 0 {
            let s = i;
            while i < folded.len() && folded[i].is_whitespace() {
                i += 1;
            }
            if i == s {
                return None;
            }
        }
        for w in word.chars() {
            if folded.get(i) != Some(&w) {
                return None;
            }
            i += 1;
        }
    }
    Some(i)
}

/// Splits a dictation where "νέο μήνυμα" or "new message" was said, so each
/// part goes as a message of its own. The phrase counts only where it stands
/// apart from the sentence: after the start, a punctuation mark, or "και" after
/// one; before the end or a punctuation mark. "Σου έστειλα νέο μήνυμα
/// χθες" stays one message. Returns the messages and whether the phrase also
/// closed the dictation, which asks for an Enter after the last one. Text
/// without the phrase comes back as one message.
pub fn split_messages(text: &str) -> (Vec<String>, bool) {
    let chars: Vec<char> = text.chars().collect();
    let folded: Vec<char> = chars.iter().map(|&c| fold(c)).collect();
    let punct = |c: char| ".,;:!?…-–".contains(c);
    let mut cuts: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let found = BREAKS.iter().find_map(|p| match_at(&folded, i, p));
        let Some(end) = found.filter(|_| i == 0 || !is_word_char(chars[i - 1])) else {
            i += 1;
            continue;
        };
        if end < chars.len() && is_word_char(chars[end]) {
            i += 1;
            continue;
        }
        // Before: the start, a mark, or a joining "και"/"and" after one.
        let before: String = chars[..i].iter().collect();
        let b = before.trim_end();
        let last: String = b.chars().rev().take_while(|c| !c.is_whitespace()).collect::<Vec<_>>().into_iter().rev().collect();
        let last_folded: String = last.chars().map(fold).collect();
        let after_joiner = || JOINERS.contains(&last_folded.as_str()) && b[..b.len() - last.len()].trim_end().ends_with(punct);
        let apart_before = b.is_empty() || b.ends_with(punct) || after_joiner();
        // After: the end or a mark. A capital is not enough: "νέο μήνυμα
        // Μαρίας" is a name that follows, and cutting there sends a message.
        let next = chars[end..].iter().find(|c| !c.is_whitespace());
        let apart_after = next.is_none_or(|&c| punct(c));
        if apart_before && apart_after {
            cuts.push((i, end));
            i = end;
        } else {
            i += 1;
        }
    }
    if cuts.is_empty() {
        return (vec![text.to_string()], false);
    }
    let tidy_end = |s: &str| -> String {
        let mut t = s.trim_end().to_string();
        let last: String = t.chars().rev().take_while(|c| !c.is_whitespace()).collect::<Vec<_>>().into_iter().rev().collect();
        let last_folded: String = last.chars().map(fold).collect();
        if JOINERS.contains(&last_folded.as_str()) {
            t = t[..t.len() - last.len()].to_string();
        }
        loop {
            let u = t.trim_end().trim_end_matches([',', ':', ';', '-', '–']).trim_end().to_string();
            if u == t {
                break t;
            }
            t = u;
        }
    };
    let tidy_start = |s: &str| -> String {
        let t = s.trim_start_matches(|c: char| c.is_whitespace() || punct(c));
        let mut it = t.chars();
        match it.next() {
            Some(f) => f.to_uppercase().collect::<String>() + it.as_str(),
            None => String::new(),
        }
    };
    let mut out = Vec::new();
    let mut from = 0;
    for &(s, e) in &cuts {
        let piece: String = chars[from..s].iter().collect();
        // The first message keeps its start as it is: it may carry on an
        // earlier part of the dictation, or capitals may be switched off.
        let piece = if from == 0 { tidy_end(piece.trim_start()) } else { tidy_end(&tidy_start(&piece)) };
        if !piece.is_empty() {
            out.push(piece);
        }
        from = e;
    }
    let tail: String = chars[from..].iter().collect();
    let tail = tidy_start(&tail);
    let closes = tail.trim_matches(|c: char| c.is_whitespace() || punct(c)).is_empty();
    if !closes {
        out.push(tail.trim_end().to_string());
    }
    (out, closes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_message_splits_where_it_stands_apart() {
        let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(split_messages("Καλημέρα. Νέο μήνυμα. Έρχομαι στις πέντε."), (v(&["Καλημέρα.", "Έρχομαι στις πέντε."]), false));
        assert_eq!(split_messages("Καλημέρα, νέο μήνυμα, έρχομαι στις πέντε."), (v(&["Καλημέρα", "Έρχομαι στις πέντε."]), false));
        assert_eq!(split_messages("Ναι, και νέο μήνυμα: τα λέμε."), (v(&["Ναι", "Τα λέμε."]), false));
        assert_eq!(split_messages("Hi there. New message. See you at five."), (v(&["Hi there.", "See you at five."]), false));
        assert_eq!(split_messages("Ένα. Νέο μήνυμα. Δύο. Νέο μήνυμα. Τρία."), (v(&["Ένα.", "Δύο.", "Τρία."]), false));
        // At the end it also sends the last one.
        assert_eq!(split_messages("Καλημέρα, νέο μήνυμα."), (v(&["Καλημέρα"]), true));
        // At the start it only goes away.
        assert_eq!(split_messages("Νέο μήνυμα. Έρχομαι."), (v(&["Έρχομαι."]), false));
        assert_eq!(split_messages("Νέο μήνυμα."), (Vec::<String>::new(), true));
        // A first message that carries on an earlier part keeps its small letter.
        assert_eq!(split_messages("και το ψωμί. Νέο μήνυμα. Τα λέμε."), (v(&["και το ψωμί.", "Τα λέμε."]), false));
    }

    #[test]
    fn new_message_inside_a_sentence_is_ordinary_text() {
        let keep = [
            "Σου έστειλα νέο μήνυμα χθες.",
            "Έχεις νέο μήνυμα στο Viber;",
            "Γράψε ένα νέο μήνυμα για τον Γιώργο.",
            "I got a new message from her.",
            "Το νέο μηνυματάκι ήρθε.",
            "Πήρα τηλέφωνο και νέο μήνυμα, όχι απάντηση.",
            "Ναι, νέο μήνυμα Μαρίας ήρθε.",
            "",
        ];
        for t in keep {
            assert_eq!(split_messages(t), (vec![t.to_string()], false), "{t}");
        }
    }

    #[test]
    fn the_phrase_at_the_end_is_taken_off() {
        assert_eq!(strip_enter_command("Τα λέμε αύριο, πάτα enter."), ("Τα λέμε αύριο".to_string(), true));
        assert_eq!(strip_enter_command("Τα λέμε αύριο. Πάτα Enter."), ("Τα λέμε αύριο.".to_string(), true));
        assert_eq!(strip_enter_command("Στείλε το αρχείο και πάτα έντερ"), ("Στείλε το αρχείο".to_string(), true));
        assert_eq!(strip_enter_command("Ok, send it. Press enter."), ("Ok, send it.".to_string(), true));
        assert_eq!(strip_enter_command("ΠΑΤΗΣΕ ΤΟ ENTER"), (String::new(), true));
        assert_eq!(strip_enter_command("Done, hit  enter!"), ("Done".to_string(), true));
    }

    #[test]
    fn the_phrase_alone_leaves_nothing_to_paste() {
        assert_eq!(strip_enter_command("Πάτα enter."), (String::new(), true));
        assert_eq!(strip_enter_command("press enter"), (String::new(), true));
    }

    #[test]
    fn the_same_words_elsewhere_are_ordinary_text() {
        let keep = [
            "Αν πατήσεις enter, φεύγει το μήνυμα.",
            "Press enter to continue, then wait.",
            "Το enter δεν δουλεύει.",
            "Πάτα το κουμπί.",
            "We need an express enter.",
            "Enter.",
            "",
        ];
        for t in keep {
            assert_eq!(strip_enter_command(t), (t.to_string(), false), "{t}");
        }
    }
}
