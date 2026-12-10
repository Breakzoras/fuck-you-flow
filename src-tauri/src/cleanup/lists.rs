//! Lists said aloud (0.9.25): "θέλω τρία πράγματα, πρώτον γάλα, δεύτερον ψωμί,
//! τρίτον τυρί" becomes an intro line and a numbered list, one item a line.
//!
//! Only the words that announce an item count, in order, and at least the
//! first two: "πρώτον" alone is an ordinary word. None of the developer's
//! 5,384 dictations held "πρώτον" and "δεύτερον" together (10 December 2026),
//! so nothing he already says turns into a list by surprise.

use super::voice_enter::{fold, is_word_char, match_at};

/// The words for item one, two, three..., written as `fold` leaves them.
const MARKERS: &[&[&str]] = &[
    &["πρωτον", "firstly", "number one", "number 1"],
    &["δευτερον", "secondly", "number two", "number 2"],
    &["τριτον", "thirdly", "number three", "number 3"],
    &["τεταρτον", "fourthly", "number four", "number 4"],
    &["πεμπτον", "fifthly", "number five", "number 5"],
    &["εκτον", "sixthly", "number six", "number 6"],
    &["εβδομον", "seventhly", "number seven", "number 7"],
    &["ογδοον", "eighthly", "number eight", "number 8"],
    &["ενατον", "ninthly", "number nine", "number 9"],
    &["δεκατον", "tenthly", "number ten", "number 10"],
];

/// A joining word at the end of an item, before the next marker.
const JOINERS: &[&str] = &["και", "and"];

/// Where the marker for item `k` (0-based) stands first, at or after `from`:
/// (start, end) in characters.
fn find_marker(chars: &[char], folded: &[char], k: usize, from: usize) -> Option<(usize, usize)> {
    (from..chars.len()).find_map(|i| {
        if i > 0 && is_word_char(chars[i - 1]) {
            return None;
        }
        let end = MARKERS[k].iter().find_map(|m| match_at(folded, i, m))?;
        if end < chars.len() && is_word_char(chars[end]) {
            return None;
        }
        Some((i, end))
    })
}

fn tidy_item(s: &str) -> String {
    let mut t = s.trim_start_matches(|c: char| c.is_whitespace() || ",:;.-–".contains(c)).trim_end().to_string();
    loop {
        let before = t.clone();
        t = t.trim_end_matches([',', ';', ':', '.', '-', '–']).trim_end().to_string();
        let last: String = t.chars().rev().take_while(|c| !c.is_whitespace()).collect::<Vec<_>>().into_iter().rev().collect();
        let last_folded: String = last.chars().map(fold).collect();
        if JOINERS.contains(&last_folded.as_str()) && last.len() < t.len() {
            t = t[..t.len() - last.len()].trim_end().to_string();
        }
        if t == before {
            break;
        }
    }
    let mut it = t.chars();
    match it.next() {
        Some(f) => f.to_uppercase().collect::<String>() + it.as_str(),
        None => String::new(),
    }
}

/// The text with a spoken list written as one, or `None` when it holds no list.
pub fn spoken_list(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let folded: Vec<char> = chars.iter().map(|&c| fold(c)).collect();
    let mut found: Vec<(usize, usize)> = Vec::new();
    let mut from = 0;
    for k in 0..MARKERS.len() {
        match find_marker(&chars, &folded, k, from) {
            Some((s, e)) => {
                found.push((s, e));
                from = e;
            }
            None => break,
        }
    }
    if found.len() < 2 {
        return None;
    }
    let mut items: Vec<String> = Vec::new();
    for (n, &(_, e)) in found.iter().enumerate() {
        let stop = found.get(n + 1).map(|&(s, _)| s).unwrap_or(chars.len());
        items.push(chars[e..stop].iter().collect());
    }
    // The last item runs to the end of its sentence; what follows is text again.
    let last = items.pop().unwrap_or_default();
    let lc: Vec<char> = last.chars().collect();
    let cut = (0..lc.len()).find(|&i| {
        ".!?".contains(lc[i]) && lc.get(i + 1).is_some_and(|c| c.is_whitespace()) && lc[i + 1..].iter().find(|c| !c.is_whitespace()).is_some_and(|c| c.is_uppercase())
    });
    let (last_item, after) = match cut {
        Some(i) => (lc[..=i].iter().collect::<String>(), lc[i + 1..].iter().collect::<String>().trim().to_string()),
        None => (last, String::new()),
    };
    items.push(last_item);
    let items: Vec<String> = items.iter().map(|s| tidy_item(s)).collect();
    if items.iter().any(|s| s.is_empty()) {
        return None;
    }
    let intro: String = chars[..found[0].0].iter().collect();
    let mut intro = intro.trim_end().trim_end_matches([',', ';', '-', '–']).trim_end().to_string();
    let last: String = intro.chars().rev().take_while(|c| !c.is_whitespace()).collect::<Vec<_>>().into_iter().rev().collect();
    if JOINERS.contains(&last.chars().map(fold).collect::<String>().as_str()) {
        intro = intro[..intro.len() - last.len()].trim_end().trim_end_matches(',').to_string();
    }
    let mut out = String::new();
    if !intro.is_empty() {
        out.push_str(&intro);
        if !intro.ends_with([':', '.', '!', '?']) {
            out.push(':');
        }
        out.push('\n');
    }
    let list: Vec<String> = items.iter().enumerate().map(|(i, s)| format!("{}. {}", i + 1, s)).collect();
    out.push_str(&list.join("\n"));
    if !after.is_empty() {
        out.push('\n');
        out.push_str(&after);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spoken_list_becomes_a_numbered_one() {
        assert_eq!(
            spoken_list("Θέλω τρία πράγματα, πρώτον γάλα, δεύτερον ψωμί και τρίτον τυρί.").as_deref(),
            Some("Θέλω τρία πράγματα:\n1. Γάλα\n2. Ψωμί\n3. Τυρί")
        );
        assert_eq!(spoken_list("Πρώτον, πλύνε τα πιάτα. Δεύτερον, βγάλε τον σκύλο.").as_deref(), Some("1. Πλύνε τα πιάτα\n2. Βγάλε τον σκύλο"));
        assert_eq!(
            spoken_list("Two things: firstly the logo, secondly the colours. Then we ship.").as_deref(),
            Some("Two things:\n1. The logo\n2. The colours\nThen we ship.")
        );
        assert_eq!(spoken_list("Number one milk, number two bread").as_deref(), Some("1. Milk\n2. Bread"));
    }

    #[test]
    fn ordinals_that_announce_no_list_are_left_alone() {
        for t in [
            "Πρώτον, δεν συμφωνώ καθόλου.",
            "Δεύτερον και τελευταίο, τα λέμε αύριο.",
            "Δεύτερον το είπες εσύ, πρώτον εγώ.",
            "Ήρθε πρώτος και δεύτερος ο Γιώργος.",
            "First we eat, second we talk.",
            "",
        ] {
            assert_eq!(spoken_list(t), None, "{t}");
        }
    }
}
