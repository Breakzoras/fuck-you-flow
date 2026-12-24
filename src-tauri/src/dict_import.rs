//! Bringing in the dictionary of another dictation app.
//!
//! Somebody who comes from another app has already taught it their names, and
//! typing them all again here is the reason not to move. The other apps write
//! their lists in half a dozen shapes (a CSV of one or two columns, several
//! kinds of JSON, plain text) and Wispr Flow keeps its list in a database on
//! the same computer. Each is read here into one shape, compared with what the
//! Dictionary already holds, and shown before anything is written.
//!
//! What the user has here always wins: a word that already has a rule keeps
//! it, and a rule they switched off is never brought back by a file.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cleanup::dictionary::fold;
use crate::db::{Db, DictionaryRule};

/// The `source` of a rule that came from another app. It never leaves this
/// computer with the shared corrections (`sharing::shareable`): the yes given
/// there was about words taught to this app.
pub const SOURCE: &str = "import";

const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;
const MAX_WRONG_CHARS: usize = 80;
const MAX_CORRECT_CHARS: usize = 300;

/// One line of somebody's dictionary, whatever file it came from.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// A word the other app was told to know. It has no misheard form.
    Word(String),
    Pair { wrong: String, correct: String, case_sensitive: bool },
    /// A row of our own export, kept as it was.
    Own(Box<DictionaryRule>),
}

#[derive(Debug, Default, PartialEq)]
pub struct Parsed {
    pub entries: Vec<Entry>,
    /// Text shortcuts of the other app, which are not corrections.
    pub snippets: u32,
    /// Switched off or deleted over there.
    pub off: u32,
    /// Rows that could not be understood.
    pub unreadable: u32,
}

/// Where the list comes from, as the page asks for it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    File(String),
    Wispr,
}

/// A rule that stays out because the same word already has another one here.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Conflict {
    pub wrong: String,
    pub theirs: String,
    pub ours: String,
    /// Ours is switched off, which is also an answer.
    pub off: bool,
}

/// What an import would do, or did.
#[derive(Debug, Default, Serialize)]
pub struct Plan {
    pub add: Vec<DictionaryRule>,
    /// Already here.
    pub same: u32,
    pub conflicts: Vec<Conflict>,
    /// Corrections of a word the user has left standing in several of their
    /// own dictations. Such a rule would change words that were right.
    pub real_words: Vec<String>,
    /// Single words with nothing of a name in them. The recognizer is helped
    /// by names only; an ordinary word in its prompt pulls it off course.
    pub plain: u32,
    pub snippets: u32,
    pub off: u32,
    pub unreadable: u32,
}

/// One line, one space between words, nothing around it.
fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A word on its own is worth keeping when it reads as a name: up to three
/// words, a capital or a digit in each.
fn is_name(term: &str) -> bool {
    let words: Vec<&str> = term.split_whitespace().collect();
    (1..=3).contains(&words.len()) && words.iter().all(|w| w.chars().any(|c| c.is_uppercase() || c.is_ascii_digit()))
}

// ----- reading -----

/// The text of a file. Excel saves "CSV" in the Windows code page of the
/// computer (Greek is 1253) and "Unicode text" as UTF-16, so neither may be
/// taken for a broken file.
fn decode(bytes: &[u8]) -> String {
    let wide = |le: bool| {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|b| if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) }).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xFF, 0xFE, ..] => wide(true),
        [0xFE, 0xFF, ..] => wide(false),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => match std::str::from_utf8(bytes) {
            Ok(t) => t.to_string(),
            Err(_) => decode_code_page(bytes, code_page_for(bytes, own_code_page())),
        },
    }
}

/// The code page a file was saved in. A Greek file opened on a computer set to
/// a Western one is common (English Windows, Greek user), and read with that
/// page every word turns into accented Latin. Western words never hold three
/// such letters in a row; a Greek word nearly always does.
fn code_page_for(bytes: &[u8], own: u32) -> u32 {
    let greek = bytes.split(|b| *b < 0xA2).any(|run| run.len() >= 3);
    if own == 1252 && greek { 1253 } else { own }
}

#[cfg(windows)]
fn own_code_page() -> u32 {
    unsafe { windows::Win32::Globalization::GetACP() }
}

#[cfg(not(windows))]
fn own_code_page() -> u32 {
    0
}

#[cfg(windows)]
fn decode_code_page(bytes: &[u8], page: u32) -> String {
    use windows::Win32::Globalization::{MultiByteToWideChar, MULTI_BYTE_TO_WIDE_CHAR_FLAGS};
    let mut out = vec![0u16; bytes.len()];
    let n = unsafe { MultiByteToWideChar(page, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut out)) };
    if n <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    String::from_utf16_lossy(&out[..n as usize])
}

#[cfg(not(windows))]
fn decode_code_page(bytes: &[u8], _page: u32) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Reads any of the known shapes. `txt` marks a plain text file, where a comma
/// stands between words; in a CSV it stands between a word and its correction.
pub fn parse(bytes: &[u8], txt: bool) -> Result<Parsed, String> {
    let text = decode(bytes);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("import_empty".into());
    }
    let parsed = if trimmed.starts_with('{') || trimmed.starts_with('[') {
        parse_json(&serde_json::from_str(trimmed).map_err(|_| "import_broken".to_string())?)
    } else if trimmed.contains('\0') {
        return Err("import_unknown".into());
    } else if txt {
        parse_text(trimmed)
    } else {
        parse_csv(trimmed)
    };
    if parsed == Parsed::default() {
        return Err("import_unknown".into());
    }
    Ok(parsed)
}

fn pair_or_word(wrong: &str, correct: &str, case_sensitive: bool) -> Option<Entry> {
    let (wrong, correct) = (tidy(wrong), tidy(correct));
    match (wrong.is_empty(), correct.is_empty()) {
        (true, true) => None,
        (false, true) => Some(Entry::Word(wrong)),
        (true, false) => Some(Entry::Word(correct)),
        _ if wrong == correct => Some(Entry::Word(correct)),
        _ => Some(Entry::Pair { wrong, correct, case_sensitive }),
    }
}

/// Plain text: one entry per line or per comma, "heard -> right" for a pair.
fn parse_text(text: &str) -> Parsed {
    let mut out = Parsed::default();
    for line in text.lines() {
        let arrow = ["->", "=>", "→", "\t"].iter().find_map(|a| line.split_once(a));
        match arrow {
            Some((w, c)) => out.entries.extend(pair_or_word(w, c, false)),
            None => out.entries.extend(line.split([',', ';']).filter_map(|w| pair_or_word(w.trim().trim_matches('"'), "", false))),
        }
    }
    out
}

/// The rows of a CSV with quoted fields, doubled quotes and line breaks inside
/// quotes.
fn csv_rows(text: &str, sep: char) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut field, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if field.trim().is_empty() => {
                field.clear();
                quoted = true;
            }
            c if quoted => field.push(c),
            c if c == sep => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            c => field.push(c),
        }
    }
    row.push(field);
    rows.push(row);
    rows.retain(|r| r.iter().any(|f| !f.trim().is_empty()));
    rows
}

/// The names the apps give to the two sides of a correction, and to a word
/// that stands alone. Compared without case, spaces and underscores.
const WRONG_KEYS: &[&str] = &["wrong", "from", "sources", "source", "original", "find", "heard", "misheard", "incorrect", "trigger", "triggers", "input", "λάθος"];
const RIGHT_KEYS: &[&str] = &["correct", "to", "replacement", "replacewith", "replace", "corrected", "with", "output", "σωστό"];
const WORD_KEYS: &[&str] = &["term", "word", "phrase", "text", "name", "value", "vocabulary", "words", "λέξη"];

/// What an app may say about an entry, in a JSON field or a CSV column.
const SNIPPET_FLAGS: &[&str] = &["issnippet", "snippet"];
const OFF_FLAGS: &[&str] = &["isdeleted", "deleted", "disabled"];
const CASE_FLAGS: &[&str] = &["casesensitive", "matchcase"];
const YES: &[&str] = &["1", "true", "yes", "y", "ναι"];
const NO: &[&str] = &["0", "false", "no", "n", "όχι"];

fn key_name(k: &str) -> String {
    k.chars().filter(|c| !matches!(c, ' ' | '_' | '-')).flat_map(char::to_lowercase).collect()
}

fn parse_csv(text: &str) -> Parsed {
    // Excel on a Greek or German Windows writes semicolons. Every line is
    // asked: the first may be a word on its own, with no separator at all.
    let sep = [',', ';', '\t'].into_iter().max_by_key(|s| text.lines().filter(|l| l.contains(*s)).count()).unwrap_or(',');
    let mut rows = csv_rows(text, sep);
    let mut out = Parsed::default();
    let Some(head) = rows.first().map(|r| r.iter().map(|f| key_name(f.trim())).collect::<Vec<_>>()) else { return out };
    let at = |keys: &[&str]| head.iter().position(|h| keys.contains(&h.as_str()));
    let (snippet, off, on, case) = (at(SNIPPET_FLAGS), at(OFF_FLAGS), at(&["enabled", "active"]), at(CASE_FLAGS));
    let (mut left, mut right) = (0, 1);
    let two = at(WRONG_KEYS).or_else(|| at(WORD_KEYS)).zip(at(RIGHT_KEYS));
    let mut named = false;
    if let Some((w, c)) = two {
        (left, right, named) = (w, c, true);
        rows.remove(0);
    } else if head.iter().filter(|h| !h.is_empty()).count() == 1 && WORD_KEYS.contains(&head[0].as_str()) && rows.len() > 1 {
        rows.remove(0);
    }
    for r in rows {
        // Three columns without names: nothing says which two are the pair.
        if !named && r.iter().skip(2).any(|f| !f.trim().is_empty()) {
            out.unreadable += 1;
            continue;
        }
        let get = |i: usize| r.get(i).map(String::as_str).unwrap_or("");
        let said = |i: Option<usize>, words: &[&str]| named && i.is_some_and(|i| words.contains(&get(i).trim().to_lowercase().as_str()));
        if said(snippet, YES) {
            out.snippets += 1;
            continue;
        }
        if said(off, YES) || said(on, NO) {
            out.off += 1;
            continue;
        }
        match pair_or_word(get(left), get(right), said(case, YES)) {
            Some(e) => out.entries.push(e),
            None => out.unreadable += 1,
        }
    }
    out
}

/// The lists inside a JSON file that hold dictionary entries.
const LIST_KEYS: &[&str] = &["dictionary", "replacements", "vocabulary", "customwords", "customvocabulary", "terms", "words", "items", "entries", "rules", "corrections"];
const SNIPPET_KEYS: &[&str] = &["snippets", "shortcuts"];

fn parse_json(v: &Value) -> Parsed {
    let mut out = Parsed::default();
    match v {
        Value::Array(list) => list.iter().for_each(|i| read_item(i, &mut out)),
        _ => read_lists(v, 0, &mut out),
    }
    out
}

fn read_lists(v: &Value, depth: u8, out: &mut Parsed) {
    let Value::Object(map) = v else { return };
    let mut found = false;
    for (k, inner) in map {
        let Value::Array(list) = inner else { continue };
        let k = key_name(k);
        if LIST_KEYS.contains(&k.as_str()) {
            found = true;
            list.iter().for_each(|i| read_item(i, out));
        } else if SNIPPET_KEYS.contains(&k.as_str()) {
            out.snippets += list.len() as u32;
        }
    }
    // An app's whole settings file keeps the list a level or two further in.
    if !found && depth < 3 {
        map.values().for_each(|inner| read_lists(inner, depth + 1, out));
    }
}

fn read_item(v: &Value, out: &mut Parsed) {
    if let Value::String(s) = v {
        match pair_or_word(s, "", false) {
            Some(e) => out.entries.push(e),
            None => out.unreadable += 1,
        }
        return;
    }
    // Our own export first: nothing about the rule is lost.
    if v.get("match_mode").is_some() {
        if let Ok(rule) = serde_json::from_value::<DictionaryRule>(v.clone()) {
            out.entries.push(Entry::Own(Box::new(rule)));
            return;
        }
    }
    let Value::Object(map) = v else {
        out.unreadable += 1;
        return;
    };
    let map: HashMap<String, &Value> = map.iter().map(|(k, v)| (key_name(k), v)).collect();
    let flag = |names: &[&str]| names.iter().any(|n| map.get(*n).is_some_and(|v| v.as_bool() == Some(true) || v.as_i64() == Some(1)));
    if flag(SNIPPET_FLAGS) {
        out.snippets += 1;
        return;
    }
    if flag(OFF_FLAGS) || map.get("enabled").and_then(|v| v.as_bool()) == Some(false) {
        out.off += 1;
        return;
    }
    // One side may be a list: several misheard forms of one word.
    let strings = |keys: &[&str]| -> Vec<String> {
        keys.iter()
            .find_map(|k| match map.get(*k) {
                Some(Value::String(s)) if !s.trim().is_empty() => Some(vec![s.clone()]),
                Some(Value::Array(a)) => Some(a.iter().filter_map(|x| x.as_str()).map(str::to_string).collect()),
                _ => None,
            })
            .unwrap_or_default()
    };
    let right = strings(RIGHT_KEYS).into_iter().next().unwrap_or_default();
    let mut wrong = strings(WRONG_KEYS);
    if wrong.is_empty() {
        wrong = strings(WORD_KEYS);
    }
    let case_sensitive = flag(CASE_FLAGS);
    let before = out.entries.len();
    if wrong.is_empty() {
        out.entries.extend(pair_or_word("", &right, case_sensitive));
    }
    out.entries.extend(wrong.iter().filter_map(|w| pair_or_word(w, &right, case_sensitive)));
    if out.entries.len() == before {
        out.unreadable += 1;
    }
}

// ----- Wispr Flow -----

/// Wispr Flow's own database, when it is installed on this computer.
pub fn wispr_file() -> Option<PathBuf> {
    let file = dirs::config_dir()?.join("Wispr Flow").join("flow.sqlite");
    file.is_file().then_some(file)
}

/// Reads the list without writing anything there: the file is opened for
/// reading only, also while Wispr Flow is running.
pub fn read_wispr(file: &Path) -> anyhow::Result<Parsed> {
    use rusqlite::{Connection, OpenFlags};
    let conn = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    conn.busy_timeout(std::time::Duration::from_secs(2))?;
    let mut out = Parsed::default();
    let mut st = conn.prepare("SELECT phrase, replacement, isDeleted, isSnippet FROM Dictionary")?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let text = |i: usize| r.get::<_, Option<String>>(i).ok().flatten().unwrap_or_default();
        let on = |i: usize| r.get::<_, Option<i64>>(i).ok().flatten().unwrap_or(0) != 0;
        if on(2) {
            out.off += 1;
        } else if on(3) {
            out.snippets += 1;
        } else {
            // The misheard word it noted for itself (`observedSource`) stays
            // out: it was never the user's correction and may be a real word.
            match pair_or_word(&text(0), &text(1), false) {
                Some(e) => out.entries.push(e),
                None => out.unreadable += 1,
            }
        }
    }
    Ok(out)
}

/// Reads `from`; the errors are keys the page translates.
pub fn read(from: &Origin) -> Result<Parsed, String> {
    match from {
        Origin::Wispr => {
            let file = wispr_file().ok_or("import_gone")?;
            let parsed = read_wispr(&file).map_err(|e| {
                tracing::warn!("import: the Wispr Flow list was not read: {e}");
                "import_wispr_failed".to_string()
            })?;
            if parsed == Parsed::default() {
                return Err("import_empty".into());
            }
            Ok(parsed)
        }
        Origin::File(path) => {
            let path = Path::new(path);
            let meta = std::fs::metadata(path).map_err(|_| "import_gone")?;
            if meta.len() > MAX_FILE_BYTES {
                return Err("import_too_big".into());
            }
            let bytes = std::fs::read(path).map_err(|_| "import_gone")?;
            let txt = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt"));
            parse(&bytes, txt)
        }
    }
}

// ----- comparing -----

/// What counts as "the same word already has a rule". A rule for the whole
/// text ("exact") or for one app stands apart from the ordinary one.
type Slot = (String, bool, String);

fn slot(r: &DictionaryRule) -> Slot {
    (fold(&tidy(&r.wrong)), r.match_mode == "exact", r.app_scope.clone().unwrap_or_default())
}

struct Known {
    slots: HashMap<Slot, Vec<DictionaryRule>>,
    /// Correct forms the recognizer already gets as names, or that the user
    /// switched off.
    names: HashSet<String>,
}

impl Known {
    fn new(rules: &[DictionaryRule]) -> Self {
        let mut k = Known { slots: HashMap::new(), names: HashSet::new() };
        rules.iter().for_each(|r| k.add(r));
        k
    }

    fn add(&mut self, r: &DictionaryRule) {
        if r.use_as_hint || !r.enabled {
            self.names.insert(fold(&tidy(&r.correct)));
        }
        self.slots.entry(slot(r)).or_default().push(r.clone());
    }

    /// The rule here that already speaks for the word of `r`. Two rules that
    /// both mind capitals ("App" and "app") are two different words.
    fn holder(&self, r: &DictionaryRule) -> Option<&DictionaryRule> {
        self.slots.get(&slot(r))?.iter().find(|o| !(o.case_sensitive && r.case_sensitive) || tidy(&o.wrong) == tidy(&r.wrong))
    }
}

fn new_rule(wrong: String, correct: String, case_sensitive: bool, hint: bool) -> DictionaryRule {
    let now = crate::db::ts_now();
    DictionaryRule {
        id: crate::db::new_id(),
        match_mode: if wrong.contains(' ') { "phrase" } else { "whole_word" }.into(),
        language: crate::cleanup::dictionary::script_language(&wrong),
        wrong,
        correct,
        case_sensitive,
        app_scope: None,
        enabled: true,
        use_as_hint: hint,
        source: SOURCE.into(),
        created_at: now.clone(),
        updated_at: now,
        apply_count: 0,
        last_applied_at: None,
    }
}

/// A row of our own export, made safe to insert again. The number of times it
/// fired belongs to the computer it came from as much as to this one, so it
/// stays; the id is new.
fn own_rule(r: DictionaryRule) -> DictionaryRule {
    let now = crate::db::ts_now();
    DictionaryRule {
        id: crate::db::new_id(),
        match_mode: if matches!(r.match_mode.as_str(), "whole_word" | "phrase" | "exact") { r.match_mode } else { "whole_word".into() },
        // The ready-made dictionary knows its rows by their id. With a new one
        // the row is no longer its own, and must not claim to be.
        source: if matches!(r.source.as_str(), "user" | "suggested") { r.source } else { SOURCE.into() },
        created_at: if r.created_at.is_empty() { now.clone() } else { r.created_at },
        updated_at: now,
        ..r
    }
}

/// Decides what comes in. `real_word` answers whether the user has left a word
/// standing in their own dictations often enough for it to be a word of theirs.
pub fn plan(parsed: Parsed, here: &[DictionaryRule], real_word: impl Fn(&str) -> bool) -> Plan {
    let mut out = Plan { snippets: parsed.snippets, off: parsed.off, unreadable: parsed.unreadable, ..Default::default() };
    let mut known = Known::new(here);
    // The rows of our own export lived together in one Dictionary, so they are
    // asked against the rules here and never against each other: "WebDoc" that
    // minds capitals and "webdoc" that does not are both kept.
    let before = Known::new(here);
    let mut own_seen = HashSet::new();
    // The pairs first: a word that is also the right side of a pair is already
    // covered by it.
    let (words, pairs): (Vec<Entry>, Vec<Entry>) = parsed.entries.into_iter().partition(|e| matches!(e, Entry::Word(_)));
    for entry in pairs.into_iter().chain(words) {
        // Our own export was already lived with; only another app's pairs are asked about.
        let theirs = matches!(entry, Entry::Pair { .. });
        let own = matches!(entry, Entry::Own(_));
        let rule = match entry {
            Entry::Own(r) => {
                if r.wrong.trim().is_empty() || r.correct.trim().is_empty() {
                    out.unreadable += 1;
                    continue;
                }
                own_rule(*r)
            }
            Entry::Pair { wrong, correct, case_sensitive } => {
                if wrong.chars().count() > MAX_WRONG_CHARS || correct.chars().count() > MAX_CORRECT_CHARS {
                    out.unreadable += 1;
                    continue;
                }
                let hint = is_name(&correct);
                new_rule(wrong, correct, case_sensitive, hint)
            }
            Entry::Word(term) => {
                if known.names.contains(&fold(&term)) {
                    out.same += 1;
                    continue;
                }
                if !is_name(&term) || term.chars().count() > MAX_WRONG_CHARS {
                    out.plain += 1;
                    continue;
                }
                // Both sides the same and minding capitals: the row changes no
                // text, it only puts the name in front of the recognizer. Case
                // blind, a name like "Signal" would capitalize every "signal".
                new_rule(term.clone(), term, true, true)
            }
        };
        if own && !own_seen.insert((rule.wrong.clone(), rule.correct.clone(), rule.language.clone(), rule.match_mode.clone(), rule.app_scope.clone(), rule.case_sensitive, rule.enabled)) {
            out.same += 1;
            continue;
        }
        if let Some(ours) = if own { before.holder(&rule) } else { known.holder(&rule) } {
            if ours.correct.trim() == rule.correct.trim() || rule.wrong == rule.correct {
                out.same += 1;
            } else {
                out.conflicts.push(Conflict { wrong: rule.wrong, theirs: rule.correct, ours: ours.correct.clone(), off: !ours.enabled });
            }
            continue;
        }
        if theirs && fold(&rule.wrong) != fold(&rule.correct) && real_word(&rule.wrong) {
            out.real_words.push(format!("{} -> {}", rule.wrong, rule.correct));
            continue;
        }
        known.add(&rule);
        out.add.push(rule);
    }
    out
}

/// Reads `from` and compares it with the Dictionary as it is now.
pub fn preview(db: &Db, from: &Origin) -> Result<Plan, String> {
    let parsed = read(from)?;
    let here = db.list_rules().map_err(|e| e.to_string())?;
    let texts = db.kept_texts().map_err(|e| e.to_string())?;
    Ok(plan(parsed, &here, |w| crate::learning::is_a_word_of_theirs(&texts, w)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn csv(t: &str) -> Vec<Entry> {
        parse(t.as_bytes(), false).unwrap().entries
    }
    fn pair(w: &str, c: &str) -> Entry {
        Entry::Pair { wrong: w.into(), correct: c.into(), case_sensitive: false }
    }
    fn word(w: &str) -> Entry {
        Entry::Word(w.into())
    }
    fn ours(wrong: &str, correct: &str) -> DictionaryRule {
        let mut r = new_rule(wrong.into(), correct.into(), false, true);
        r.source = "user".into();
        r
    }
    fn run(entries: Vec<Entry>, here: &[DictionaryRule]) -> Plan {
        plan(Parsed { entries, ..Default::default() }, here, |_| false)
    }

    #[test]
    fn our_own_export_keeps_every_row_of_one_word() {
        let row = |w: &str, c: &str, case: bool, lang: &str, on: bool| {
            let mut r = ours(w, c);
            (r.case_sensitive, r.enabled) = (case, on);
            r.language = Some(lang.into());
            Entry::Own(Box::new(r))
        };
        let file = || vec![row("webdoc", "WebDoc", false, "en", false), row("webdoc", "WebDoc", false, "en", true), row("WebDoc", "Web doc", true, "en", true), row("webdoc", "Webdoc", false, "el", true)];
        assert_eq!(run(file(), &[]).add.len(), 4);
        // The same row twice comes in once, and a rule that is here already wins.
        let twice = run(file().into_iter().chain(file()).collect(), &[]);
        assert_eq!((twice.add.len(), twice.same), (4, 4));
        let here = run(file(), &[]).add;
        assert_eq!(run(file(), &here).add.len(), 0);
    }

    #[test]
    fn a_csv_is_read_with_or_without_names_on_its_columns() {
        assert_eq!(csv("Zorblax\nkorvin app,KorvinApp\n"), vec![word("Zorblax"), pair("korvin app", "KorvinApp")]);
        assert_eq!(csv("original,replacement\nzor blax,Zorblax"), vec![pair("zor blax", "Zorblax")]);
        // The other way round, with a third column nobody asked for.
        assert_eq!(
            csv("Replacement,Case Sensitive,Original\nZorblax,yes,zor blax"),
            vec![Entry::Pair { wrong: "zor blax".into(), correct: "Zorblax".into(), case_sensitive: true }]
        );
        // What is switched off or deleted there stays off here.
        let p = parse("phrase,replacement,isDeleted,isSnippet,enabled\na1,Aa1,1,0,1\nb1,Bb1,0,true,1\nc1,Cc1,0,0,false\nd1,Dd1,0,0,1".as_bytes(), false).unwrap();
        assert_eq!((p.entries, p.off, p.snippets), (vec![pair("d1", "Dd1")], 2, 1));
        // The separator shows on the second line only.
        assert_eq!(csv("Zorblax\nζορ;Zor"), vec![word("Zorblax"), pair("ζορ", "Zor")]);
        assert_eq!(csv("word\nZorblax"), vec![word("Zorblax")]);
        // A single row that happens to say "word" is a word.
        assert_eq!(csv("word"), vec![word("word")]);
    }

    #[test]
    fn a_csv_from_excel_keeps_its_quotes_semicolons_and_greek() {
        assert_eq!(csv("ζορ μπλαξ;Zorblax\r\n\"a \"\"b\"\"; c\";D"), vec![pair("ζορ μπλαξ", "Zorblax"), pair("a \"b\"; c", "D")]);
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend("Zorblax".as_bytes());
        assert_eq!(parse(&bom, false).unwrap().entries, vec![word("Zorblax")]);
        let mut utf16 = vec![0xFF, 0xFE];
        utf16.extend("ζορ\tZor".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(parse(&utf16, false).unwrap().entries, vec![pair("ζορ", "Zor")]);
        #[cfg(windows)]
        assert_eq!(decode_code_page(&[0xE6, 0xEF, 0xF1], 1253), "ζορ");
        // the same file on an English Windows, and what must stay as it was
        assert_eq!(code_page_for(&[0xE6, 0xEF, 0xF1, b';', b'Z'], 1252), 1253);
        assert_eq!(code_page_for(b"caf\xE9;Caf\xE9 Zorblax", 1252), 1252);
        assert_eq!(code_page_for(&[0xE6, 0xEF, 0xF1], 1251), 1251);
    }

    #[test]
    fn three_columns_without_names_are_counted_and_left_out() {
        let p = parse(b"a,b,c\nzor,Zorblax", false).unwrap();
        assert_eq!((p.entries, p.unreadable), (vec![pair("zor", "Zorblax")], 1));
    }

    #[test]
    fn plain_text_holds_words_and_arrows() {
        let p = parse("Zorblax, Korvin Labs\nζορ -> Zor".as_bytes(), true).unwrap();
        assert_eq!(p.entries, vec![word("Zorblax"), word("Korvin Labs"), pair("ζορ", "Zor")]);
    }

    #[test]
    fn the_json_of_the_other_apps_is_read() {
        let read = |t: &str| parse(t.as_bytes(), false).unwrap();
        // VoiceInk
        let v = read(r#"{"format":"voiceink.dictionary","schemaVersion":1,"vocabulary":[{"term":"Zorblax","createdAt":"x"}],"replacements":[{"sources":["zor blax","zoor"],"replacement":"Zorblax"}]}"#);
        assert_eq!(v.entries.len(), 3);
        assert!(v.entries.contains(&word("Zorblax")) && v.entries.contains(&pair("zoor", "Zorblax")));
        // FluidVoice
        let f = read(r#"{"replacements":[{"from":["korvin"],"to":"KorvinApp","caseSensitive":true}],"customWords":["Quibbly"]}"#);
        assert!(f.entries.contains(&Entry::Pair { wrong: "korvin".into(), correct: "KorvinApp".into(), case_sensitive: true }));
        assert!(f.entries.contains(&word("Quibbly")));
        // Handy keeps its list inside its settings.
        assert_eq!(read(r#"{"settings":{"model":"x","custom_words":["Quibbly"]}}"#).entries, vec![word("Quibbly")]);
        // A list of pairs under other names.
        assert_eq!(read(r#"[{"Original":"zoor","Replacement":"Zorblax"}]"#).entries, vec![pair("zoor", "Zorblax")]);
        // Shortcuts and rows switched off are counted, never brought in.
        let s = read(r#"{"snippets":[{"a":1}],"items":[{"from":"a","to":"b","enabled":false},{"from":"zoor","to":"Zor"}]}"#);
        assert_eq!((s.snippets, s.off, s.entries.len()), (1, 1, 1));
    }

    #[test]
    fn a_file_that_is_no_dictionary_says_so() {
        assert_eq!(parse(b"  \n", false), Err("import_empty".into()));
        assert_eq!(parse(b"{ broken", false), Err("import_broken".into()));
        assert_eq!(parse(br#"{"window":{"width":3}}"#, false), Err("import_unknown".into()));
        assert_eq!(parse(b"PK\x03\x04\0\0\0", false), Err("import_unknown".into()));
    }

    #[test]
    fn importing_our_own_export_twice_adds_nothing_the_second_time() {
        let mut a = ours("zor blax", "Zorblax");
        a.match_mode = "phrase".into();
        let mut off = ours("quib", "Quibbly");
        off.enabled = false;
        // Two spellings that both mind capitals are two rules.
        let (mut big, mut small) = (ours("Korv", "Korvin"), ours("korv", "κορβ"));
        big.case_sensitive = true;
        small.case_sensitive = true;
        let mut pack = ours("τζεισον", "JSON");
        pack.source = "pack".into();
        let file = serde_json::to_vec(&serde_json::json!({ "dictionary": [a, off, big, small, pack] })).unwrap();
        let first = plan(parse(&file, false).unwrap(), &[], |_| true);
        assert_eq!(first.add.len(), 5, "{first:?}");
        assert!(!first.add[1].enabled, "a rule switched off stays off");
        assert_eq!((first.add[0].source.as_str(), first.add[4].source.as_str()), ("user", SOURCE));
        assert_eq!(first.add[0].match_mode, "phrase");
        let second = plan(parse(&file, false).unwrap(), &first.add, |_| false);
        assert_eq!((second.add.len(), second.same), (0, 5));
    }

    #[test]
    fn a_word_that_has_a_rule_here_keeps_it_also_when_switched_off() {
        let mut off = ours("Ζορ", "Zor");
        off.enabled = false;
        let here = [off, ours("korvinos", "Korvin")];
        let p = run(vec![pair("ζορ", "Zorblax"), pair("korvinos", "Korvin"), pair("KORVINOS", "Corvin")], &here);
        assert!(p.add.is_empty());
        assert_eq!(p.same, 1);
        assert_eq!(p.conflicts[0], Conflict { wrong: "ζορ".into(), theirs: "Zorblax".into(), ours: "Zor".into(), off: true });
        assert_eq!(p.conflicts.len(), 2);
    }

    #[test]
    fn a_word_alone_becomes_a_name_for_the_recognizer_and_changes_no_text() {
        let p = run(vec![word("Signal"), word("Zorblax"), word("σήμερα"), word("Zorblax"), word("Korvin")], &[ours("κορβιν", "Korvin")]);
        assert_eq!(p.add.iter().map(|r| r.correct.as_str()).collect::<Vec<_>>(), ["Signal", "Zorblax"]);
        assert_eq!((p.plain, p.same), (1, 2));
        let engine = crate::cleanup::dictionary::DictionaryEngine::new(p.add, vec![]);
        assert_eq!(engine.apply("a signal from Signal", "en").text, "a signal from Signal");
        assert_eq!(engine.hint_terms(10).len(), 2);
    }

    #[test]
    fn a_pair_works_in_a_dictation_right_away() {
        let p = run(vec![pair("ζορ μπλαξ", "Zorblax")], &[]);
        assert_eq!(p.add[0].match_mode, "phrase");
        let engine = crate::cleanup::dictionary::DictionaryEngine::new(p.add, vec![]);
        assert_eq!(engine.apply("Άνοιξε το Ζορ  μπλαξ τώρα.", "el").text, "Άνοιξε το Zorblax τώρα.");
    }

    #[test]
    fn a_correction_of_the_users_own_everyday_word_stays_out() {
        let entries = vec![pair("app", "up"), pair("openlab", "OpenLab")];
        let p = plan(Parsed { entries, ..Default::default() }, &[], |_| true);
        assert_eq!(p.real_words, ["app -> up"]);
        assert_eq!(p.add.len(), 1, "a change of capitals only is a spelling, never a wrong word");
    }

    #[test]
    fn what_came_from_another_app_is_never_shared() {
        let p = run(vec![pair("zoor", "Zorblax")], &[]);
        assert!(crate::sharing::shareable(&p.add).is_empty());
    }

    /// A made-up list in the shape Wispr Flow 1.x keeps on disk, still open
    /// for writing as it is while that app runs.
    #[test]
    fn the_list_of_wispr_flow_is_read_from_its_own_file() {
        let dir = std::env::temp_dir().join(format!("fyf-wispr-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("flow.sqlite");
        let live = rusqlite::Connection::open(&file).unwrap();
        live.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE Dictionary (id TEXT, phrase TEXT, replacement TEXT, isDeleted INTEGER, source TEXT, isSnippet INTEGER, observedSource TEXT);
             INSERT INTO Dictionary VALUES ('1','Zorblax',NULL,0,'manual',0,NULL), ('2','korvin app','KorvinApp',0,'manual',0,NULL),
               ('3','Gone',NULL,1,'manual',0,NULL), ('4','my mail','someone@example.com',0,'manual',1,NULL), ('5','Quibbly','',0,'user_edits',0,'quickly');",
        )
        .unwrap();
        let p = read_wispr(&file).unwrap();
        assert_eq!(p, Parsed { entries: vec![word("Zorblax"), pair("korvin app", "KorvinApp"), word("Quibbly")], snippets: 1, off: 1, unreadable: 0 });
        drop(live);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
