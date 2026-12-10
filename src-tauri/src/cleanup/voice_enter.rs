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
fn fold(c: char) -> char {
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

fn is_word_char(c: char) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;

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
