//! The dictation state machine. One async task owns it; everything else sends
//! messages. Every step has a timeout or a cancel path so the app never sits in
//! "recording" or "processing" forever.
//!
//! IDLE -> (hotkey down) -> RECORDING -> (hotkey up) -> PROCESSING (VAD, ASR)
//!      -> CLEANING (rules, dictionary, snippets) -> INSERT -> SUCCESS -> IDLE

use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use tauri::Emitter;
use tokio::sync::mpsc;

use crate::asr::{transcribe_in_chosen_languages, TranscriptionRequest};
use crate::audio::AudioCapture;
use crate::cleanup::dictionary::{build_hint_prompt, DictionaryEngine};
use crate::cleanup::snippets::SnippetEngine;
use crate::cleanup::{run_deterministic, CleanupOptions};
use crate::context::{AppCategory, AppContext};
use crate::db::{Db, HistoryEntry};
use crate::engine::EngineManager;
use crate::hotkey::{ChordId, HotkeyEvent, CAPTURE_ESCAPE};
use crate::insertion::{self, InsertOptions, InsertOutcome};
use crate::overlay::{self, OverlayPayload, OverlayState};
use crate::settings::{InsertionMethod, LanguageMode, LanguageModeSetting, Settings};

#[derive(Debug)]
pub enum PipelineMsg {
    Hotkey(HotkeyEvent),
    /// Start or stop from the UI (dashboard test button, tray).
    Toggle,
    Cancel,
    PasteLast,
    /// Re-run insertion of a given history entry (or the last one).
    PasteHistory(String),
    /// The same, picked in the quick history window: it goes into the window
    /// the list came up over.
    QuickPaste(String),
    /// Re-transcribe the last recovery audio after a failure.
    Retry,
    /// The current part of a dictation reached its length limit. It carries
    /// the number of the recording it belongs to, so a message still queued
    /// from a recording that has since ended cannot cut into the next one.
    LimitReached(u64),
    SettingsChanged,
    Shutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Ptt,
    HandsFree,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Idle,
    Recording,
    Processing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineSnapshot {
    pub phase: Phase,
    pub hands_free: bool,
    pub last_error: Option<String>,
    pub last_transcript: Option<String>,
    pub mic_open: bool,
    /// A real microphone that was just plugged in and that the user never
    /// chose or turned down: Home asks whether to use it (0.9.25).
    #[serde(default)]
    pub new_mic: Option<String>,
}

pub struct Shared {
    pub settings: Arc<RwLock<Settings>>,
    pub db: Arc<Db>,
    pub audio: AudioCapture,
    pub engine: Arc<EngineManager>,
    pub dict: Arc<RwLock<DictionaryEngine>>,
    pub snippets: Arc<RwLock<SnippetEngine>>,
    pub snapshot: Arc<Mutex<PipelineSnapshot>>,
    pub tx: mpsc::UnboundedSender<PipelineMsg>,
}

/// What a paste the target did not take is saved as. The words are on the
/// clipboard ("copied") unless the insertion layer says the rescue copy failed
/// too: then they are only in History, and saving that as "copied" hid a lost
/// dictation among the normal ones (3 October 2026, the taskbar as target).
/// A paste that most probably landed but could not be confirmed (see
/// `InsertOutcome::PasteUnconfirmed`).
pub const STATUS_LIKELY: &str = "likely";

/// The dictations that count in statistics, milestones and "paste last".
/// Keep it in step with the `status IN (...)` lists in db.rs.
pub fn status_is_counted(status: &str) -> bool {
    matches!(status, "success" | "copied" | STATUS_LIKELY)
}

fn not_taken_status(message: &str) -> (&'static str, OverlayState) {
    if message.ends_with("_no_clipboard") {
        ("failed", OverlayState::Failed)
    } else {
        ("copied", OverlayState::TargetChanged)
    }
}

struct Session {
    mode: Mode,
    started: Instant,
    ctx: AppContext,
    cancel: bool,
    segments: Arc<Mutex<Segmenter>>,
    /// Which recording this is (`SESSION_GEN`).
    gen: u64,
    /// Seconds already handed over by earlier parts of the same dictation.
    part_offset: f32,
    /// The earlier part still being written, which this one must follow.
    prev_part: Option<tokio::task::JoinHandle<PartOutcome>>,
}

/// What a part of a long dictation tells the part after it, so the last part
/// can report a problem that happened while the user was still talking.
#[derive(Default)]
struct PartOutcome {
    /// Pieces that failed twice and are missing from the text.
    missed: usize,
    /// A part whose words were not written at all, kept for Retry.
    lost: Option<(Vec<f32>, AppContext)>,
    /// This part was cut at the limit in the middle of a sentence, so the
    /// next part goes on in lower case instead of opening a new sentence.
    open_end: bool,
}

/// This part's news on top of what the parts before it reported.
fn carry(before: PartOutcome, missed: usize, lost: Option<(Vec<f32>, AppContext)>) -> PartOutcome {
    PartOutcome { missed: before.missed + missed, lost: before.lost.or(lost), open_end: false }
}

/// Numbers every recording, for `PipelineMsg::LimitReached`.
static SESSION_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn next_gen() -> u64 {
    SESSION_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

/// Escape pressed while the words are still being written. Set by the hotkey
/// forwarder (app.rs), because `process` can be waiting for minutes on a slow
/// machine and does not read the message queue meanwhile.
pub static CANCEL_PROCESSING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Past the length limit, how long to wait for a piece to end before cutting
/// anyway. Well inside the room the buffer keeps (`LIMIT_GRACE_SECONDS`).
const LIMIT_WAIT_SECS: f32 = 30.0;

/// Up to this length a failed piece still sends the whole recording again in
/// one pass, which hears it best. Longer than this, one pass takes many minutes
/// and can fail the same way, so the other pieces are kept instead.
const WHOLE_PASS_MAX_MS: u64 = 5 * 60 * 1000;

/// Who a call to `process` writes for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PartRole {
    /// A dictation, or the last part of a long one: it owns the badge.
    Whole,
    /// An earlier part of a long dictation, written while the user is still
    /// talking. It leaves the badge, the phase and the Escape key alone, since
    /// those belong to the recording going on.
    Earlier,
}

/// Waits for `work` unless Escape is pressed first, then gives `None`.
async fn unless_escaped<F: std::future::Future>(work: F) -> Option<F::Output> {
    tokio::pin!(work);
    loop {
        tokio::select! {
            out = &mut work => return Some(out),
            _ = tokio::time::sleep(Duration::from_millis(100)) => {
                if CANCEL_PROCESSING.load(std::sync::atomic::Ordering::Relaxed) {
                    return None;
                }
            }
        }
    }
}

/// Where to cut a dictation at its length limit: at the end of the last piece
/// sent to the engine, so the part handed over is made of those pieces alone
/// and no word is heard twice; without pieces, at the quietest moment of the
/// last three seconds, which lands between words.
fn rollover_point(cut: usize, len: usize, segmenting: bool, window: impl FnOnce(usize, usize) -> Vec<f32>) -> usize {
    if segmenting && cut > 0 {
        return cut.min(len);
    }
    let span = 16 * 3000;
    if len <= span {
        return len;
    }
    let w = window(len - span, len);
    len - span + crate::audio::quietest_point(&w, 16 * 200)
}

/// Transcription of finished phrases while the user is still speaking. A pause
/// of SEGMENT_PAUSE_MS closes a segment once it holds at least SEGMENT_MIN_MS of
/// audio, and the segment goes to the engine right away. On key release only the
/// last phrase is left, so the wait no longer grows with the length of the
/// dictation. If any segment fails, the whole recording is transcribed in one
/// pass as before: this is an accelerator, never a different result path.
const SEGMENT_PAUSE_MS: usize = 700;
const SEGMENT_MIN_MS: usize = 2500;
/// Without any pause this long, cut anyway at the quietest spot near the end,
/// so the wait after the stop key never grows with a long breathless stretch.
const SEGMENT_MAX_MS: usize = 12_000;
/// The shortest stretch of speech the engine is ever given on its own. Measured
/// on 27 September 2026 with Lu's own voice: the same last words came out as
/// Italian-sounding nonsense from 1.0 and 1.5 seconds of audio and right from
/// 2.5 seconds. A middle piece shorter than this waits for more speech; a last
/// piece shorter than this is heard again together with the piece before it.
const MIN_PIECE_MS: usize = 2500;
/// While the engine still works on the last piece, the next one waits and grows
/// up to this length instead of joining a queue. The engine pads every request
/// to a 30-second window, so a 5-second piece costs it as much as a long one.
/// On 11 October 2026 the card ran about ten times slower than usual and up to
/// eight pieces queued at once: the text came 64 and 73 seconds after the key
/// was released. Held back, the same speech goes in a few long requests.
const BUSY_MAX_MS: usize = 24_000;

/// True when a stretch of `stretch_samples` should wait for the engine to finish
/// the piece it is working on. Past BUSY_MAX_MS it goes anyway.
fn hold_for_engine(busy: bool, stretch_samples: usize) -> bool {
    busy && stretch_samples < BUSY_MAX_MS * 16
}

/// Where the last request starts: a last piece too short to be heard on its
/// own goes back to the start of the piece before it, so the engine hears it
/// with real speech around it.
fn last_request_start(cut: usize, prev_cut: usize, tail_speech_samples: usize, had_pieces: bool) -> usize {
    if had_pieces && tail_speech_samples > 0 && tail_speech_samples < MIN_PIECE_MS * 16 && prev_cut < cut {
        prev_cut
    } else {
        cut
    }
}

/// The least speech a last piece needs, after earlier pieces of the same
/// dictation were heard, to be sent although it stays under `min_speech_ms`.
/// Below it a click or a breath is all there is.
const QUIET_TAIL_MIN_MS: u64 = 100;

/// The speech in a last piece too quiet or too short for the usual gate, or
/// None when even this lower bar finds nothing.
/// The last half second is left out: the key that stops a hands-free
/// recording clicks into the microphone there.
fn quiet_tail_speech(tail: &[f32]) -> Option<Vec<f32>> {
    let before_key = &tail[..tail.len().saturating_sub(QUIET_TAIL_KEY_MS * 16)];
    crate::audio::analyze_speech(before_key, QUIET_TAIL_MIN_MS).map(|a| a.trimmed).filter(|t| !t.is_empty())
}
const QUIET_TAIL_KEY_MS: usize = 500;

/// What a quiet last stretch gave, kept only when it is no known phantom
/// line and the engine did not call it silence.
fn keep_quiet_tail(text: &str, no_speech_prob: Option<f32>) -> bool {
    !text.trim().is_empty() && !is_hallucination(text) && no_speech_prob.unwrap_or(0.0) <= 0.6
}

/// How long a recording may stay without a trace of sound before the bar says
/// the microphone sends nothing, and the loudest peak that still counts as
/// "nothing". A muted headset measured 0.00002 on 21 September 2026. The same
/// headset unmuted in a quiet room also stays under 0.0005 until its owner
/// speaks (measured 23 September 2026), so time is what tells them apart: six
/// seconds without a sound is longer than anyone waits to start talking.
const SILENT_MIC_AFTER_SECS: f32 = 6.0;
const SILENT_MIC_PEAK: f32 = 0.0005;

/// How long the "heard a different language" badge, with its retry button,
/// stays before the overlay goes idle. Longer than any other failure, because
/// the recording is kept and one click brings the words back.
const LANGUAGE_MISMATCH_IDLE_MS: u64 = 30_000;

/// The wait between the paste and the Enter of "press enter". An Electron or
/// Chromium box reads the clipboard 2 to 3 ms after Ctrl+V (measured 5
/// September 2026) and then still has to draw the words; an Enter before that
/// can send the message without them.
const VOICE_ENTER_DELAY_MS: u64 = 150;
/// The wait after the Enter of one message before the next is pasted: the
/// chat box has to send and empty itself first.
const NEXT_MESSAGE_DELAY_MS: u64 = 350;

/// When the silence warning would appear, a recording whose every sample so far
/// stayed under this peak moves to another real microphone instead, when there
/// is one (0.9.25). Stricter than `SILENT_MIC_PEAK`, because moving costs more
/// than a note: in a quarter of the developer's 1,899 kept recordings a working
/// headset stayed under 0.0005 for the 0.2 s before speech, in 83 under 0.0001
/// (10 December 2026). Dead ones measured 0.00002 (muted, 21 September) and
/// 0.00003 (a wireless headset asleep, 10 December).
const DEAD_MIC_PEAK: f32 = 0.0001;
/// Below this many decibels between voice and noise, the note about noisy
/// sound appears after the dictation (0.9.25). Speech recognition starts to
/// slip there. The developer's 1,733 kept recordings of 4 s or more measured
/// 28 dB at the very worst and 58 dB in the middle (10 December 2026), so on
/// an ordinary headset the note never appears.
const POOR_AUDIO_SNR_DB: f32 = 12.0;
/// At most one note about noisy sound in this many seconds: the room stays
/// noisy for a while and the user heard it the first time.
const POOR_AUDIO_NOTE_EVERY_SECS: u64 = 600;
static POOR_AUDIO_NOTED_AT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A new microphone waits on Home for a yes or no (0.9.25): the first message
/// after it was plugged in says so on the pill, once for each microphone. The
/// window itself is never pulled in front, where it would take the keyboard
/// from what the user is typing.
fn new_mic_note_due(offered: Option<&str>) -> bool {
    static NOTED: Mutex<Option<String>> = Mutex::new(None);
    let Some(name) = offered else { return false };
    let mut noted = NOTED.lock();
    if noted.as_deref() == Some(name) {
        return false;
    }
    *noted = Some(name.to_string());
    true
}

/// Whether the note about noisy sound may be shown now, and if so, marks it shown.
fn poor_audio_note_due(now_secs: u64) -> bool {
    let last = POOR_AUDIO_NOTED_AT.load(std::sync::atomic::Ordering::SeqCst);
    if last != 0 && now_secs.saturating_sub(last) < POOR_AUDIO_NOTE_EVERY_SECS {
        return false;
    }
    POOR_AUDIO_NOTED_AT.store(now_secs, std::sync::atomic::Ordering::SeqCst);
    true
}
/// How long the note about the switch stays on the badge, in meter ticks of
/// 33 ms, before the badge shows the recording again.
const MIC_SWITCH_NOTE_TICKS: u32 = 75;
/// The recording moved away from the chosen microphone. The next dictation
/// tries the chosen one again, so a headset that woke up is used again.
static MIC_SWITCHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// True once the recording has run long enough and its loudest moment is
/// still digital silence: a muted or switched-off microphone.
fn mic_sounds_dead(loudest: f32, secs: f32) -> bool {
    secs >= SILENT_MIC_AFTER_SECS && loudest < SILENT_MIC_PEAK
}

type SegmentJob = tokio::task::JoinHandle<(Result<crate::asr::TranscriptionResult, crate::asr::AsrError>, Option<(f32, f32)>)>;

/// When everything was heard while the user spoke (only silence after the last
/// pause), or the last piece failed and the earlier ones are kept, no last
/// piece is heard and its empty result named no engine and no model in the
/// History entry (230 of 1612 entries, 5 September to 8 October 2026). The
/// engine and model that heard the pieces before it go in the entry.
fn name_engine_from_pieces(result: &mut crate::asr::TranscriptionResult, pieces: Option<(String, String)>, kept_pieces: bool) {
    if !result.engine.is_empty() || !kept_pieces {
        return;
    }
    if let Some((engine, model)) = pieces {
        result.engine = engine;
        result.model = model;
    }
}

/// The same gap for the language and the time: with no last piece heard, its
/// empty result left the History entry with no language and 0 ms inference
/// (44 of 290 entries, 15 to 29 October 2026, the same 44 rows). A last piece
/// that was heard but gave no words is no better: the engine labels silence
/// English. Whenever the last piece gave no words, the language of the last
/// piece that did and the time of all pieces go in instead.
fn fill_from_pieces(result: &mut crate::asr::TranscriptionResult, language: Option<String>, pieces_ms: u64, kept_pieces: bool) {
    if !kept_pieces || !result.text.trim().is_empty() {
        return;
    }
    if language.is_some() {
        result.detected_language = language;
    }
    result.inference_ms += pieces_ms;
}

/// Joins phrases transcribed separately. A phrase that starts with a comma or
/// a semicolon after one that ended in a period ("κάνει." + ", σε pixel") loses
/// that leading mark; the engine only wrote it because it saw the phrase alone.
fn join_phrases(parts: &[String]) -> String {
    let mut out = String::new();
    for p in parts {
        let mut p = p.trim();
        if !out.is_empty() && out.ends_with(['.', ';', '?', '!']) {
            p = p.trim_start_matches([',', ';', ':']).trim_start();
        }
        if p.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(p);
    }
    out
}

/// The pieces heard while the user was still speaking, each with the mark its
/// voice asked for. A piece followed by one that carries on its sentence ("και
/// μετά", "το οποίο", a lower-case start) paused mid-sentence: the voice rises
/// there without asking anything, and 7 of the 9 false question marks of
/// 1 October 2026 sat at such a pause.
fn mark_head_parts(parts: &[String], pitch: &[Option<(f32, f32)>], tail: &str, enabled: bool) -> Vec<String> {
    parts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let next = parts.get(i + 1).map(String::as_str).unwrap_or(tail);
            let voice = pitch.get(i).copied().flatten();
            if voice.is_some() && crate::cleanup::questions::continues_sentence(next) {
                return text.trim().to_string();
            }
            apply_intonation(text, voice, enabled)
        })
        .collect()
}

/// Adds the question mark a rising voice asked for, when the words alone gave
/// the sentence a period. Marks the engine already wrote are kept.
fn apply_intonation(text: &str, pitch: Option<(f32, f32)>, enabled: bool) -> String {
    let t = text.trim();
    let Some((peak, end)) = pitch else { return t.to_string() };
    if !enabled || t.is_empty() || t.ends_with(';') || t.ends_with('?') || !crate::audio::sounds_like_question(peak, end) {
        return t.to_string();
    }
    // A piece that stops on "στο" or "τα οποία" was cut mid-phrase.
    if crate::cleanup::questions::ends_on_joiner(t) {
        tracing::info!("intonation: no mark, the piece stops mid-phrase (peak {peak:+.1} st, end {end:+.1} st)");
        return t.to_string();
    }
    // A list item ("Λος Άντζελες, Νέα Υόρκη") rises like a question. A phrase
    // whose last comma-separated part is one or two words is treated as a list.
    let last_chunk = t.rsplit(',').next().unwrap_or(t);
    if t.contains(',') && last_chunk.split_whitespace().count() <= 2 {
        return t.to_string();
    }
    // A reported question ("Δεν ξέρω ακόμα πού θα πάμε.") keeps its full stop
    // even when the voice rises at the end (G10 in docs/QUESTION-RULES.md).
    if crate::cleanup::questions::reported_question(t) {
        tracing::info!("intonation: no mark, the sentence reports a question (peak {peak:+.1} st, end {end:+.1} st)");
        return t.to_string();
    }
    // "Πού παρκάρει το φορτηγό, δεν το ξέρω." reports a question, and "Ξέρεις τι,"
    // in front of a statement asks nothing (G21 in docs/QUESTION-RULES.md).
    if crate::cleanup::questions::statement_by_its_commas(t) {
        tracing::info!("intonation: no mark, a statement by its commas (peak {peak:+.1} st, end {end:+.1} st)");
        return t.to_string();
    }
    // A sentence that corrects itself ("Δεν είναι η Τρίτη, είναι η Τετάρτη.")
    // rises on the corrected word for emphasis (G20 in docs/QUESTION-RULES.md).
    if crate::cleanup::questions::corrective_contrast(t) {
        tracing::info!("intonation: no mark, the sentence corrects itself (peak {peak:+.1} st, end {end:+.1} st)");
        return t.to_string();
    }
    // "Γιατί ... νομίζω ότι ..." gives a reason (G19 in docs/QUESTION-RULES.md).
    if crate::cleanup::questions::because_sentence(t) {
        tracing::info!("intonation: no mark, γιατί means because (peak {peak:+.1} st, end {end:+.1} st)");
        return t.to_string();
    }
    let body = t.trim_end_matches(|c: char| matches!(c, '.' | '!' | '…'));
    if !pitch_mark_fits(body) {
        tracing::info!("intonation: no mark, a long piece without a question word (peak {peak:+.1} st, end {end:+.1} st)");
        return t.to_string();
    }
    let mark = if crate::cleanup::deterministic::looks_greek(body) { ';' } else { '?' };
    tracing::info!("intonation: question mark added (peak {peak:+.1} st, end {end:+.1} st)");
    format!("{body}{mark}")
}

/// Where a rising voice may still mean a question: one short sentence (a
/// yes/no question is mostly that), or a last sentence with a question word.
/// Measured on a week of dictations (8 to 14 October 2026), the voice alone
/// gave 51 wrong marks for 24 right ones; this keeps 15 of the right ones and
/// drops 41 of the wrong.
fn pitch_mark_fits(body: &str) -> bool {
    // With their accents: "που" (that) and "ποτέ" (never) are in most
    // statements, "πού" and "πότε" ask.
    const QUESTION_WORDS: &[&str] = &[
        "τι", "τί", "πώς", "πού", "πότε", "ποιος", "ποια", "ποιο", "ποιοι", "ποιες", "ποιον", "ποιου", "ποιων", "ποιανού", "ποιανής", "μήπως",
        "έχεις", "έχετε", "μπορείς",
    ];
    fn plain(w: &str) -> String {
        w.to_lowercase().chars().filter(|c| c.is_alphabetic()).collect()
    }
    let sentences: Vec<&str> = body.split(|c: char| matches!(c, '.' | '!' | '?' | ';')).map(str::trim).filter(|x| !x.is_empty()).collect();
    let Some(last) = sentences.last() else { return false };
    let words: Vec<String> = last.split_whitespace().map(plain).filter(|w| !w.is_empty()).collect();
    (sentences.len() == 1 && words.len() <= 8)
        || words.iter().any(|w| QUESTION_WORDS.contains(&w.as_str()))
        || crate::cleanup::questions::why_can_ask(&words)
}

#[derive(Default)]
struct Segmenter {
    /// Sample index where the next segment starts.
    cut: usize,
    /// Where the last dispatched segment started, for a short last piece to be
    /// heard again together with it.
    prev_cut: usize,
    /// Where the last refused attempt ended. Refusing keeps the cut where it
    /// is, on purpose, so no audio is lost. Without this marker the same
    /// stretch would be copied and analysed again every quarter second, over
    /// and over, growing longer each time through a long silence.
    last_try: usize,
    jobs: Vec<SegmentJob>,
    /// Text of the last finished segment, given to the next request as context.
    last_text: String,
}

impl Segmenter {
    /// A piece is still with the engine.
    fn engine_busy(&self) -> bool {
        self.jobs.iter().any(|j| !j.is_finished())
    }
}

/// The text already in the field, in front of the caret, given to the engine
/// as what came before the first words (0.9.25): a reply continues in the
/// wording, names and language of what is written there. It takes the place of
/// the previous piece's text, which the first piece of a dictation does not
/// have, so the dictionary names in front lose no room. Only with Context
/// Awareness on, and only for the engine on this machine: the text never
/// leaves it.
fn field_context(ctx: &AppContext, settings: &Settings) -> String {
    if settings.asr.provider != "whisper_local" {
        return String::new();
    }
    field_tail(ctx.nearby_text.as_deref().unwrap_or_default())
}

/// The last words of the field, at most `FIELD_CONTEXT_CHARS`, starting at a
/// word. Shorter than the 200 characters of earlier speech: a field can hold
/// code, links or numbers, which cost the engine a token a character or more,
/// and the engine drops the front of a prompt, where the dictionary names are.
const FIELD_CONTEXT_CHARS: usize = 120;

fn field_tail(text: &str) -> String {
    let chars: Vec<char> = text.trim_end().chars().collect();
    if chars.len() <= FIELD_CONTEXT_CHARS {
        return chars.iter().collect::<String>().trim().to_string();
    }
    let tail = &chars[chars.len() - FIELD_CONTEXT_CHARS..];
    let start = tail.iter().position(|c| c.is_whitespace()).map(|i| i + 1).unwrap_or(0);
    tail[start..].iter().collect::<String>().trim().to_string()
}

fn join_prompt(hints: Option<String>, previous: &str) -> Option<String> {
    // Whisper reads the prompt as preceding context; keep the tail of the
    // previous phrase so wording and casing stay consistent across segments.
    let prev: String = previous.chars().rev().take(200).collect::<Vec<_>>().into_iter().rev().collect();
    match (hints, prev.trim()) {
        (Some(h), p) if !p.is_empty() => Some(format!("{h} {p}")),
        (Some(h), _) => Some(h),
        (None, p) if !p.is_empty() => Some(p.to_string()),
        _ => None,
    }
}

/// The least loud speech (`audio::loud_ms`) in a piece for a phantom line to
/// be doubted. A piece of near silence gives one too, and there it is right to
/// drop it.
const PHANTOM_LOUD_MS: usize = 1000;

/// One request to the engine, and a second one when the answer is only a
/// phantom line (`HALLUCINATIONS`) although somebody clearly spoke. On 18
/// December 2026 a whole sentence of seven seconds came back as a subtitle
/// credit and was dropped as silence. The second request goes without the
/// engine's own voice filter; the same audio then gave its words.
async fn hear_piece<F, Fut>(language: &LanguageModeSetting, req: TranscriptionRequest, label: &str, ask: F) -> Result<crate::asr::TranscriptionResult, crate::asr::AsrError>
where
    F: Fn(TranscriptionRequest) -> Fut,
    Fut: std::future::Future<Output = Result<crate::asr::TranscriptionResult, crate::asr::AsrError>>,
{
    let first = transcribe_in_chosen_languages(language, req.clone(), label, &ask).await?;
    if !is_hallucination(&first.text) {
        return Ok(first);
    }
    let loud_ms = crate::audio::loud_ms(&req.wav);
    if loud_ms < PHANTOM_LOUD_MS {
        return Ok(first);
    }
    tracing::warn!("{label}: a phantom line for {loud_ms} ms of loud speech; hearing it once more");
    match transcribe_in_chosen_languages(language, TranscriptionRequest { vad: false, ..req }, label, &ask).await {
        Ok(mut again) if keep_quiet_tail(&again.text, again.no_speech_prob) => {
            again.inference_ms += first.inference_ms;
            Ok(again)
        }
        _ => Ok(first),
    }
}

/// Sends one finished segment to the engine in the background. Silence-only
/// segments are dropped without a request.
///
/// Returns whether the audio was queued. The caller must only move the cut
/// forward when it was: audio that is dropped here is transcribed by nobody,
/// because the final pass only sends what lies after the cut. A near-silent
/// segment holding one short word ("yes", "ok") would disappear from the
/// finished text without a trace.
#[must_use]
fn dispatch_segment(shared: &Arc<Shared>, seg: &Arc<Mutex<Segmenter>>, samples: Vec<f32>, language: &LanguageModeSetting, hints: Option<String>, beam: u32, vad: bool, min_speech_ms: u64) -> bool {
    let Some(a) = crate::audio::analyze_speech(&samples, min_speech_ms) else { return false };
    // Too little speech to be heard on its own: keep the cut where it is and
    // let the stretch grow (see MIN_PIECE_MS).
    if a.trimmed.len() < MIN_PIECE_MS * 16 {
        return false;
    }
    let wav = crate::audio::encode_wav(&a.trimmed);
    let pitch = crate::audio::tail_pitch_features(&a.trimmed);
    let (n, prompt) = {
        let g = seg.lock();
        (g.jobs.len(), join_prompt(hints, &g.last_text))
    };
    let req = TranscriptionRequest { wav, language: language.whisper_code(), prompt, beam_size: beam, vad };
    let engine = shared.engine.clone();
    let seg2 = seg.clone();
    let audio_ms = a.trimmed.len() / 16;
    let language = language.clone();
    let engine_on_cpu = engine.info().backend == "cpu";
    let handle = tokio::spawn(async move {
        let label = format!("segment {n}");
        let mut r = hear_piece(&language, req.clone(), &label, |q| engine.transcribe(q)).await;
        // One more try for this piece alone. A stumble of the engine used to
        // send the whole recording again; a wrong language would only repeat.
        if let Err(e) = &r {
            if !matches!(e, crate::asr::AsrError::LanguageMismatch) {
                tracing::warn!("segment {n} failed ({e}); trying it once more");
                r = hear_piece(&language, req, &label, |q| engine.transcribe(q)).await;
            }
        }
        match &r {
            Ok(t) => {
                tracing::debug!("segment {n}: {audio_ms} ms audio, {} ms inference", t.inference_ms);
                // Slower than the speech itself: the card is busy with something
                // else. Kept in the journal so a slow morning can be found later.
                // On the processor the light model runs at about the speed of
                // the voice, so "behind" there starts at twice the audio.
                let behind_ms = if engine_on_cpu { audio_ms as u64 * 2 } else { audio_ms as u64 };
                if t.inference_ms > behind_ms {
                    tracing::warn!("engine behind: segment {n} took {} ms for {audio_ms} ms of audio", t.inference_ms);
                    crate::journal::warn("engine.slow", serde_json::json!({ "piece": n, "audio_ms": audio_ms, "took_ms": t.inference_ms }));
                }
                if let Some((peak, end)) = pitch {
                    tracing::info!("prosody: segment {n} tail peak {peak:+.1} st, end {end:+.1} st | {}", crate::logging::redact(t.text.trim()));
                }
                seg2.lock().last_text = t.text.trim().to_string();
            }
            Err(e) => tracing::warn!("segment {n} failed: {e}"),
        }
        (r, pitch)
    });
    seg.lock().jobs.push(handle);
    true
}

/// Whisper hallucinations on silence, seen in the wild. If the whole transcript
/// is one of these, treat it as no speech.
const HALLUCINATIONS: &[&str] = &["υπότιτλοι authorwave", "υποτιτλοι authorwave", "subtitles by the amara.org community"];

pub fn spawn(app: tauri::AppHandle, shared: Arc<Shared>, mut rx: mpsc::UnboundedReceiver<PipelineMsg>) {
    tauri::async_runtime::spawn(async move {
        let mut session: Option<Session> = None;
        let mut level_task: Option<tokio::task::JoinHandle<()>> = None;
        let mut idle_timer: Option<tokio::task::JoinHandle<()>> = None;
        let last_recovery: Arc<Mutex<Option<(Vec<f32>, AppContext)>>> = Arc::new(Mutex::new(None));
        // An earlier part of a dictation that was then cancelled is still
        // written. Whatever comes next waits for it, so two pastes never
        // cross.
        let mut pending_part: Option<tokio::task::JoinHandle<PartOutcome>> = None;
        // A dictation handed to Claude's or Codex's own microphone button.
        let mut routed: Option<Routed> = None;

        while let Some(msg) = rx.recv().await {
            // The words of a dictation belong to the window behind the quick
            // history, so the list steps aside before anyone asks who has focus.
            if matches!(msg, PipelineMsg::Hotkey(HotkeyEvent::Pressed(ChordId::PushToTalk | ChordId::HandsFree | ChordId::PasteLast)) | PipelineMsg::Toggle) && crate::quick::is_open(&app) {
                crate::quick::dismiss(&app).await;
            }
            let local_busy = session.is_some();
            let Some(msg) = route_to_app_mic(&app, &shared, msg, &mut routed, local_busy, &mut idle_timer).await else { continue };
            match msg {
                PipelineMsg::Shutdown => break,
                PipelineMsg::SettingsChanged => {
                    let s = shared.settings.read().clone();
                    shared.audio.configure(s.audio.preroll_ms, s.audio.max_recording_seconds);
                    if s.audio.keep_stream_warm && session.is_none() {
                        let audio = shared.audio.clone();
                        let choice = s.audio.clone();
                        let _ = tokio::task::spawn_blocking(move || audio.open(crate::audio::preferred_device(&choice))).await;
                    } else if !s.audio.keep_stream_warm && session.is_none() {
                        shared.audio.close();
                    }
                    shared.snapshot.lock().mic_open = shared.audio.is_open();
                }
                PipelineMsg::Hotkey(ev) => match ev {
                    HotkeyEvent::Pressed(ChordId::PushToTalk) => {
                        if let Some(s) = session.as_ref() {
                            if s.mode == Mode::HandsFree {
                                // pressing the chord again ends hands-free
                                finalize(&app, &shared, session.take().unwrap(), &mut level_task, &last_recovery, &mut idle_timer).await;
                            }
                            continue;
                        }
                        if let Some(mut s) = begin(&app, &shared, Mode::Ptt, &mut level_task, &mut idle_timer).await {
                            s.prev_part = pending_part.take();
                            session = Some(s);
                        }
                    }
                    HotkeyEvent::Released(ChordId::PushToTalk) => {
                        let Some(s) = session.as_ref() else { continue };
                        if s.mode != Mode::Ptt {
                            continue;
                        }
                        let settings = shared.settings.read().clone();
                        if settings.hotkeys.tap_toggles_hands_free && s.started.elapsed() < Duration::from_millis(settings.hotkeys.tap_ms) {
                            if let Some(s) = session.as_mut() {
                                s.mode = Mode::HandsFree;
                            }
                            shared.snapshot.lock().hands_free = true;
                            overlay::emit_state(&app, OverlayPayload { state: OverlayState::HandsFree, message: None, preview: None, can_retry: false, seconds: 0.0, movable: false });
                            continue;
                        }
                        finalize(&app, &shared, session.take().unwrap(), &mut level_task, &last_recovery, &mut idle_timer).await;
                    }
                    HotkeyEvent::Pressed(ChordId::HandsFree) => {
                        match session.as_mut() {
                            None => {
                                if let Some(mut s) = begin(&app, &shared, Mode::HandsFree, &mut level_task, &mut idle_timer).await {
                                    s.prev_part = pending_part.take();
                                    session = Some(s);
                                }
                            }
                            Some(s) if s.mode == Mode::Ptt && s.started.elapsed() < Duration::from_millis(1500) => {
                                // Ctrl+Win already recording, Space added: switch to hands-free
                                s.mode = Mode::HandsFree;
                                shared.snapshot.lock().hands_free = true;
                                overlay::emit_state(&app, OverlayPayload { state: OverlayState::HandsFree, message: None, preview: None, can_retry: false, seconds: 0.0, movable: false });
                            }
                            Some(_) => {
                                finalize(&app, &shared, session.take().unwrap(), &mut level_task, &last_recovery, &mut idle_timer).await;
                            }
                        }
                    }
                    HotkeyEvent::Released(ChordId::HandsFree) => {}
                    HotkeyEvent::Pressed(ChordId::PasteLast) => {
                        paste_last(&app, &shared, &mut idle_timer, None, Into::Front).await;
                    }
                    HotkeyEvent::Released(ChordId::PasteLast) => {}
                    HotkeyEvent::Pressed(ChordId::QuickHistory) => {
                        // Never over a recording: taking the focus would lose
                        // the window its words are meant for.
                        if session.is_none() && routed.is_none() {
                            crate::quick::toggle(&app).await;
                        }
                    }
                    HotkeyEvent::Released(ChordId::QuickHistory) => {}
                    HotkeyEvent::Cancelled(_) => {
                        // The person is typing with the modifier held, so this
                        // was never a dictation. Drop it without a word: an
                        // announcement here would flash on the screen for every
                        // accented letter somebody writes.
                        if let Some(s) = session.take() {
                            if s.mode == Mode::Ptt {
                                tracing::debug!("a key was typed while the shortcut was held; the recording is dropped");
                                pending_part = cancel_quietly(&app, &shared, s, &mut level_task, &mut idle_timer).await.or(pending_part.take());
                            } else {
                                session = Some(s);
                            }
                        }
                    }
                    HotkeyEvent::Escape => {
                        if let Some(s) = session.take() {
                            pending_part = cancel(&app, &shared, s, &mut level_task, &mut idle_timer).await.or(pending_part.take());
                        }
                    }
                },
                PipelineMsg::Toggle => match session.take() {
                    Some(s) => finalize(&app, &shared, s, &mut level_task, &last_recovery, &mut idle_timer).await,
                    None => {
                        if let Some(mut s) = begin(&app, &shared, Mode::HandsFree, &mut level_task, &mut idle_timer).await {
                            s.prev_part = pending_part.take();
                            session = Some(s);
                        }
                    }
                },
                PipelineMsg::Cancel => {
                    if let Some(s) = session.take() {
                        pending_part = cancel(&app, &shared, s, &mut level_task, &mut idle_timer).await.or(pending_part.take());
                    }
                }
                PipelineMsg::PasteLast => paste_last(&app, &shared, &mut idle_timer, None, Into::Front).await,
                PipelineMsg::PasteHistory(id) => paste_last(&app, &shared, &mut idle_timer, Some(id), Into::Front).await,
                PipelineMsg::QuickPaste(id) => {
                    let into = crate::quick::take_target(&app).map_or(Into::Nowhere, Into::Window);
                    paste_last(&app, &shared, &mut idle_timer, Some(id), into).await;
                }
                PipelineMsg::Retry => {
                    let rec = last_recovery.lock().clone();
                    if let Some((samples, ctx)) = rec {
                        // A retried long part can take minutes; Escape has to
                        // reach it as it does a dictation (`finish_idle` lets go).
                        CAPTURE_ESCAPE.store(true, std::sync::atomic::Ordering::Relaxed);
                        process(&app, &shared, samples, ctx, &last_recovery, &mut idle_timer, true, None, PartRole::Whole, pending_part.take()).await;
                    }
                }
                PipelineMsg::LimitReached(gen) => {
                    if !matches!(session.as_ref(), Some(s) if s.gen == gen) {
                        continue;
                    }
                    let s = session.take().unwrap();
                    if s.mode == Mode::HandsFree && rollover_worthwhile(&shared, &s) {
                        session = rollover(&app, &shared, s, &mut level_task, &last_recovery).await;
                    } else {
                        tracing::info!("the recording reached its length limit; writing it");
                        finalize(&app, &shared, s, &mut level_task, &last_recovery, &mut idle_timer).await;
                    }
                }
            }
        }
    });
}

/// A dictation that the app in front hears through its own microphone button.
struct Routed {
    hwnd: isize,
    kind: crate::app_mic::AppKind,
    mode: crate::app_mic::RouteMode,
    started: Instant,
    level: tokio::task::JoinHandle<()>,
}

/// Hands the shortcut to Claude's or Codex's microphone button when the user
/// turned that on and one of them is in front. Returns the message when it is
/// not taken, so the local dictation handles it as before.
async fn route_to_app_mic(
    app: &tauri::AppHandle,
    shared: &Arc<Shared>,
    msg: PipelineMsg,
    routed: &mut Option<Routed>,
    local_busy: bool,
    idle_timer: &mut Option<tokio::task::JoinHandle<()>>,
) -> Option<PipelineMsg> {
    use crate::app_mic::{self, Act, Key, RouteMode};
    let key = match &msg {
        PipelineMsg::Hotkey(HotkeyEvent::Pressed(ChordId::PushToTalk)) => Key::HoldDown,
        PipelineMsg::Hotkey(HotkeyEvent::Released(ChordId::PushToTalk)) => {
            let s = shared.settings.read();
            let tap = routed.as_ref().is_some_and(|r| s.hotkeys.tap_toggles_hands_free && r.started.elapsed() < Duration::from_millis(s.hotkeys.tap_ms));
            Key::HoldUp { tap }
        }
        PipelineMsg::Hotkey(HotkeyEvent::Pressed(ChordId::HandsFree)) | PipelineMsg::Toggle => Key::ToggleDown,
        PipelineMsg::Hotkey(HotkeyEvent::Cancelled(_)) => Key::Typed,
        PipelineMsg::Hotkey(HotkeyEvent::Escape) | PipelineMsg::Cancel => Key::Escape,
        PipelineMsg::Shutdown => {
            if let Some(r) = routed.take() {
                end_route(app, shared, r, true, idle_timer).await;
            }
            return Some(msg);
        }
        _ => return Some(msg),
    };
    // The person may have stopped it by hand in the app: then this press
    // starts afresh instead of pressing the button back on.
    if matches!(key, Key::HoldDown | Key::ToggleDown) {
        if let Some(r) = routed.as_ref() {
            let (hwnd, kind) = (r.hwnd, r.kind);
            let listening = tokio::task::spawn_blocking(move || app_mic::is_listening(hwnd, kind)).await.ok().flatten();
            if listening == Some(false) {
                tracing::info!("app mic: {} was stopped in the app", kind.label());
                let r = routed.take().unwrap();
                end_route(app, shared, r, false, idle_timer).await;
            }
        }
    }
    match app_mic::decide(key, routed.as_ref().map(|r| r.mode), local_busy) {
        Act::Pass => Some(msg),
        Act::Ignore => None,
        Act::KeepListening => {
            if let Some(r) = routed.as_mut() {
                r.mode = RouteMode::Toggle;
            }
            overlay::emit_state(app, OverlayPayload { state: OverlayState::HandsFree, message: None, preview: None, can_retry: false, seconds: 0.0, movable: false });
            None
        }
        Act::Stop { cancel } => {
            let r = routed.take()?;
            end_route(app, shared, r, cancel, idle_timer).await;
            None
        }
        Act::Start(mode) => {
            let settings = shared.settings.read().clone();
            if !settings.asr.app_mic {
                return Some(msg);
            }
            let target = tokio::task::spawn_blocking(insertion::capture_target).await.unwrap_or_default();
            let Some(kind) = app_mic::kind_for_process(&target.process_name) else { return Some(msg) };
            let hwnd = target.hwnd;
            let t0 = Instant::now();
            match tokio::task::spawn_blocking(move || app_mic::start(hwnd, kind, 700)).await {
                Ok(Ok(())) => {
                    tracing::info!("app mic: {} listens ({} ms)", kind.label(), t0.elapsed().as_millis());
                    crate::journal::info("app_mic.start", serde_json::json!({ "app": kind.label(), "ms": t0.elapsed().as_millis() as u64 }));
                    if let Some(t) = idle_timer.take() {
                        t.abort();
                    }
                    CAPTURE_ESCAPE.store(true, std::sync::atomic::Ordering::Relaxed);
                    overlay::show(app, &settings.overlay, hwnd);
                    let hands_free = mode == RouteMode::Toggle;
                    overlay::emit_state(app, OverlayPayload { state: if hands_free { OverlayState::HandsFree } else { OverlayState::Recording }, message: None, preview: None, can_retry: false, seconds: 0.0, movable: false });
                    // The bar moves with the voice: the level comes from FU
                    // Flow's own open microphone, nothing is recorded.
                    let (app2, shared2) = (app.clone(), shared.clone());
                    let level = tokio::spawn(async move {
                        let started = Instant::now();
                        let mut tick = tokio::time::interval(Duration::from_millis(33));
                        loop {
                            tick.tick().await;
                            overlay::emit_level(&app2, shared2.audio.level(), started.elapsed().as_secs_f32(), 3600.0, hands_free);
                        }
                    });
                    *routed = Some(Routed { hwnd, kind, mode, started: Instant::now(), level });
                    None
                }
                other => {
                    let why = match other {
                        Ok(Err(e)) => e,
                        Err(e) => e.to_string(),
                        Ok(Ok(())) => unreachable!(),
                    };
                    tracing::info!("app mic: {} button not used ({why}); dictating here", kind.label());
                    crate::journal::info("app_mic.fallback", serde_json::json!({ "app": kind.label(), "why": why }));
                    Some(msg)
                }
            }
        }
    }
}

/// Presses the app's button again and puts the bar away.
async fn end_route(app: &tauri::AppHandle, shared: &Arc<Shared>, r: Routed, cancel: bool, idle_timer: &mut Option<tokio::task::JoinHandle<()>>) {
    r.level.abort();
    let (hwnd, kind) = (r.hwnd, r.kind);
    let result = tokio::task::spawn_blocking(move || crate::app_mic::stop(hwnd, kind, cancel)).await.unwrap_or_else(|e| Err(e.to_string()));
    match &result {
        Ok(()) => tracing::info!("app mic: {} stopped after {:.1} s{}", kind.label(), r.started.elapsed().as_secs_f32(), if cancel { " (cancelled)" } else { "" }),
        Err(e) => tracing::info!("app mic: {} not stopped by us ({e})", kind.label()),
    }
    crate::journal::info("app_mic.stop", serde_json::json!({ "app": kind.label(), "seconds": r.started.elapsed().as_secs_f32(), "cancel": cancel, "ok": result.is_ok() }));
    CAPTURE_ESCAPE.store(false, std::sync::atomic::Ordering::Relaxed);
    overlay::emit_state(app, OverlayPayload { state: if cancel { OverlayState::Cancelled } else { OverlayState::Success }, message: None, preview: None, can_retry: false, seconds: 0.0, movable: false });
    schedule_idle(app, shared, idle_timer, 700);
}

/// Runs the text rules once on a stock sentence while the user starts to speak.
///
/// On a PC short of memory Windows moves an idle app to the disk. On 22 and 23
/// December 2026 the words were ready and then waited 4 seconds on average (up
/// to 41) after half an hour without a dictation. Whatever has to come back
/// from the disk now does so during the first words. The log line says how long
/// it took: a few ms on a PC with memory to spare.
fn wake_text_rules(shared: &Arc<Shared>) {
    let shared = shared.clone();
    tokio::task::spawn_blocking(move || {
        // About 1 MB for the engine means its memory went to the page file.
        let mb = |pid: Option<u32>| pid.and_then(crate::resident::ram_now_mb).map_or("?".into(), |m| m.to_string());
        tracing::info!("memory at the press: app {} MB, speech engine {} MB", mb(Some(std::process::id())), mb(shared.engine.local_pid()));
        let t = Instant::now();
        let opts = CleanupOptions {
            intensity: shared.settings.read().cleanup.intensity.clone(),
            remove_fillers: true,
            resolve_self_corrections: true,
            auto_punctuate: true,
            auto_capitalize: true,
            trailing_punctuation: true,
            capitalize_first: true,
            language: "el".into(),
            dictionary_language: Some("multi".into()),
        };
        let dict = shared.dict.read();
        let snips = shared.snippets.read();
        let _ = run_deterministic("ε, τι ώρα θα έρθεις αύριο, όχι, μεθαύριο, and what do you think about the new version", &opts, &dict, &snips);
        tracing::info!("text rules awake in {} ms", t.elapsed().as_millis());
    });
}

fn set_phase(shared: &Shared, phase: Phase, hands_free: bool) {
    let mut s = shared.snapshot.lock();
    s.phase = phase;
    s.hands_free = hands_free;
    s.mic_open = shared.audio.is_open();
}

async fn begin(app: &tauri::AppHandle, shared: &Arc<Shared>, mode: Mode, level_task: &mut Option<tokio::task::JoinHandle<()>>, idle_timer: &mut Option<tokio::task::JoinHandle<()>>) -> Option<Session> {
    let t0 = Instant::now();
    CANCEL_PROCESSING.store(false, std::sync::atomic::Ordering::Relaxed);
    if let Some(t) = idle_timer.take() {
        t.abort();
    }
    let settings = shared.settings.read().clone();

    // 1. Who has focus? Refuse sensitive targets.
    let target = tokio::task::spawn_blocking(insertion::capture_target).await.unwrap_or_default();
    let mut ctx = crate::context::build_context(target);
    if let Ok(styles) = shared.db.list_app_styles() {
        crate::context::apply_style_overrides(&mut ctx, &styles);
    }
    tracing::debug!("begin: target captured in {} ms ({}, hwnd {})", t0.elapsed().as_millis(), ctx.target.process_name, ctx.target.hwnd);
    overlay::show(app, &settings.overlay, ctx.target.hwnd);
    tracing::debug!("begin: overlay shown at {} ms", t0.elapsed().as_millis());
    overlay::emit_state(app, OverlayPayload { state: OverlayState::Starting, message: None, preview: None, can_retry: false, seconds: 0.0, movable: false });

    if ctx.category == AppCategory::Sensitive {
        overlay::emit_state(app, OverlayPayload { state: OverlayState::Sensitive, message: Some(ctx.friendly_name.clone()), preview: None, can_retry: false, seconds: 0.0, movable: false });
        schedule_idle(app, shared, idle_timer, 1800);
        return None;
    }

    // Windows keeps the microphone from desktop apps: only silence would come
    // in. Say so and open the page with the switch (once a run), instead of
    // a recording that ends in "nothing heard" (0.9.25).
    if let Some(which) = tokio::task::spawn_blocking(crate::mic_privacy::blocked).await.ok().flatten().filter(|w| crate::mic_privacy::surely_blocked(Some(w))) {
        tracing::warn!("Windows privacy keeps the microphone away ({which}); not recording");
        crate::journal::warn("record.mic_privacy", serde_json::json!({ "switch": which }));
        overlay::emit_state(app, OverlayPayload { state: OverlayState::MicUnavailable, message: Some("msg_mic_privacy".into()), preview: None, can_retry: false, seconds: 0.0, movable: false });
        crate::mic_privacy::open_settings_once();
        schedule_idle(app, shared, idle_timer, 6000);
        return None;
    }

    // 2. Microphone. After a dead-microphone switch the chosen one is opened
    // again: it may have come back since.
    let back_to_chosen = MIC_SWITCHED.swap(false, std::sync::atomic::Ordering::SeqCst);
    if back_to_chosen {
        tracing::info!("opening the chosen microphone again after last time's switch");
    }
    if back_to_chosen || !shared.audio.is_open() || !shared.audio.is_alive() {
        let audio = shared.audio.clone();
        let choice = settings.audio.clone();
        match tokio::task::spawn_blocking(move || audio.open(crate::audio::preferred_device(&choice))).await {
            Ok(Ok(_)) => {}
            Ok(Err(e)) => {
                tracing::error!("microphone: {e}");
                overlay::emit_state(app, OverlayPayload { state: OverlayState::MicUnavailable, message: Some(e), preview: None, can_retry: false, seconds: 0.0, movable: false });
                schedule_idle(app, shared, idle_timer, 2500);
                return None;
            }
            Err(_) => {
                // The thread that opens the microphone died. Nothing here can
                // recover it, but leaving the badge spinning for the rest of
                // the session helps nobody.
                tracing::error!("the microphone thread died while opening the device");
                overlay::emit_state(app, OverlayPayload { state: OverlayState::MicUnavailable, message: Some("msg_mic_thread_died".into()), preview: None, can_retry: false, seconds: 0.0, movable: false });
                schedule_idle(app, shared, idle_timer, 2500);
                return None;
            }
        }
    }
    shared.audio.start_recording();
    wake_text_rules(shared);
    let engine = shared.engine.clone();
    tokio::spawn(async move { engine.wake_if_asleep().await });
    crate::sounds::play_start(settings.general.play_sounds);
    crate::media::begin(settings.audio.duck_media);
    CAPTURE_ESCAPE.store(true, std::sync::atomic::Ordering::Relaxed);

    // 3. Engine warm? Recording proceeds anyway; the wait happens at release.
    let state = if mode == Mode::HandsFree { OverlayState::HandsFree } else { OverlayState::Recording };
    overlay::emit_state(app, OverlayPayload { state, message: None, preview: None, can_retry: false, seconds: 0.0, movable: false });
    set_phase(shared, Phase::Recording, mode == Mode::HandsFree);
    tracing::info!("recording started in {} ms (target {}, {})", t0.elapsed().as_millis(), ctx.friendly_name, ctx.target.process_name);
    crate::journal::info(
        "record.start",
        serde_json::json!({ "app": ctx.target.process_name, "friendly": ctx.friendly_name, "ms": t0.elapsed().as_millis() as u64 }),
    );

    // 4. Password field check (UIA) after we already reacted. Chromium and
    // Electron apps can take seconds to answer UI Automation, so the wait is
    // capped: a slow answer must never freeze the pipeline while the user talks.
    #[cfg(windows)]
    {
        let read_ctx = settings.privacy.context_awareness && ctx.category != AppCategory::Sensitive;
        let info = match tokio::time::timeout(Duration::from_millis(400), tokio::task::spawn_blocking(move || crate::context::uia::inspect_focus(read_ctx))).await {
            Ok(Ok(info)) => info,
            Ok(Err(_)) => Default::default(),
            Err(_) => {
                tracing::warn!("UI Automation did not answer within 400 ms for {}; skipping the password-field check", ctx.target.process_name);
                Default::default()
            }
        };
        if info.is_password {
            shared.audio.discard();
            crate::media::end();
            CAPTURE_ESCAPE.store(false, std::sync::atomic::Ordering::Relaxed);
            overlay::emit_state(app, OverlayPayload { state: OverlayState::Sensitive, message: Some("password field".into()), preview: None, can_retry: false, seconds: 0.0, movable: false });
            set_phase(shared, Phase::Idle, false);
            schedule_idle(app, shared, idle_timer, 1800);
            return None;
        }
        if read_ctx {
            ctx.nearby_text = info.value_preview;
        }
    }

    // 5. Level meter, length limit, and pieces sent on pauses.
    let gen = next_gen();
    let segments: Arc<Mutex<Segmenter>> = Arc::new(Mutex::new(Segmenter { last_text: field_context(&ctx, &settings), ..Segmenter::default() }));
    *level_task = Some(start_level_task(app, shared, &settings, segments.clone(), gen, 0.0));

    Some(Session { mode, started: t0, ctx, cancel: false, segments, gen, part_offset: 0.0, prev_part: None })
}

/// The meter under the badge, the length limit and the pieces sent to the
/// engine at each pause, for one part of a recording. `offset_secs` is what
/// earlier parts of the same dictation already held, so the clock on the
/// badge keeps counting across a rollover.
fn start_level_task(app: &tauri::AppHandle, shared: &Arc<Shared>, settings: &Settings, seg: Arc<Mutex<Segmenter>>, gen: u64, offset_secs: f32) -> tokio::task::JoinHandle<()> {
    let app2 = app.clone();
    let shared2 = shared.clone();
    let max_secs = settings.audio.max_recording_seconds as f32;
    let segment_enabled = settings.asr.segment_while_speaking;
    let lang_code = settings.language.whisper_code();
    let hints = if settings.asr.hints_from_dictionary {
        let terms = shared.dict.read().hint_terms(settings.asr.max_hint_terms);
        build_hint_prompt(&terms, &lang_code, settings.language.primary())
    } else {
        None
    };
    let (beam, vad, min_speech_ms) = (settings.asr.beam_size, settings.asr.vad, settings.audio.min_speech_ms);
    let language = settings.language.clone();
    let switch_dead = settings.audio.switch_dead_mic;
    tokio::spawn(async move {
        // What is heard also goes to disk every two seconds, so a crash in
        // the middle of a long dictation leaves the sound behind (`spool`).
        let mut spool = crate::spool::Spool::create(gen, (offset_secs * 1000.0) as u64);
        let mut tick = tokio::time::interval(Duration::from_millis(33));
        let mut n: u32 = 0;
        let mut loudest: f32 = 0.0;
        let mut warned_silent = false;
        let mut switch_tried = false;
        // Where the silence is counted from: the start, or the switch.
        let mut silence_from: f32 = 0.0;
        let mut switch_note_until: Option<u32> = None;
        // The cut of the last piece when the limit was reached (see below).
        let mut limit_cut: Option<usize> = None;
        loop {
            tick.tick().await;
            n = n.wrapping_add(1);
            let secs = shared2.audio.recorded_seconds();
            let level = shared2.audio.level();
            loudest = loudest.max(level);
            let hands_free = shared2.snapshot.lock().hands_free;
            overlay::emit_level(&app2, level, offset_secs + secs, max_secs - secs, hands_free);
            if n % crate::spool::FLUSH_EVERY_TICKS == 0 {
                let len = shared2.audio.recorded_len();
                if len > spool.written {
                    let fresh = shared2.audio.recorded_range(spool.written, len);
                    spool.append(&fresh);
                }
            }
            // Say it while the user can still do something about it. The
            // recording goes on, so nothing is lost if they unmute and talk.
            // Only in the first part: a later one starts at a pause, and a
            // quiet headset during a long thinking pause is not a dead one.
            // A microphone that sends nothing at all: move this recording to
            // another real one, when there is one. Only in the first part, as
            // with the warning below.
            // The meter's peak is one callback per tick, so the whole recording
            // is read before deciding.
            let all_quiet = || {
                let r = shared2.audio.recorded_range(0, usize::MAX);
                r.iter().fold(0f32, |m, s| m.max(s.abs())) < DEAD_MIC_PEAK
            };
            if switch_dead && !switch_tried && offset_secs == 0.0 && mic_sounds_dead(loudest, secs) && {
                switch_tried = true;
                all_quiet()
            } {
                let audio = shared2.audio.clone();
                let moved = tokio::task::spawn_blocking(move || {
                    let current = audio.open_device().unwrap_or_default();
                    let target = crate::audio::pick_fallback(&crate::audio::list_devices(), &current)?;
                    // Marked before the open: a key released meanwhile stops
                    // this task, but not the open, and the next dictation must
                    // still go back to the chosen microphone.
                    MIC_SWITCHED.store(true, std::sync::atomic::Ordering::SeqCst);
                    match audio.open(Some(target.clone())) {
                        Ok(_) => Some((current, target)),
                        Err(e) => {
                            // The old stream is closed before a new one opens,
                            // so a failed move leaves no microphone at all.
                            tracing::warn!("could not open '{target}' ({e}); back to '{current}'");
                            let back = audio.open((!current.is_empty()).then_some(current));
                            MIC_SWITCHED.store(back.is_err(), std::sync::atomic::Ordering::SeqCst);
                            None
                        }
                    }
                })
                .await
                .ok()
                .flatten();
                match moved {
                    Some((from, to)) => {
                        loudest = 0.0;
                        silence_from = shared2.audio.recorded_seconds();
                        tracing::warn!("the microphone '{from}' sends silence; this recording moved to '{to}'");
                        crate::journal::warn("record.mic_switched", serde_json::json!({ "from": from, "to": to, "seconds": secs }));
                        overlay::emit_state(&app2, OverlayPayload { state: OverlayState::MicUnavailable, message: Some("msg_mic_switched".into()), preview: None, can_retry: false, seconds: secs, movable: false });
                        switch_note_until = Some(n.wrapping_add(MIC_SWITCH_NOTE_TICKS));
                    }
                    None => tracing::info!("the microphone sends silence and it stays: no other real one, or it would not open"),
                }
            }
            if switch_note_until.is_some_and(|until| n >= until) {
                switch_note_until = None;
                let state = if hands_free { OverlayState::HandsFree } else { OverlayState::Recording };
                overlay::emit_state(&app2, OverlayPayload { state, message: None, preview: None, can_retry: false, seconds: offset_secs + secs, movable: false });
            }
            if !warned_silent && offset_secs == 0.0 && mic_sounds_dead(loudest, secs - silence_from) {
                warned_silent = true;
                tracing::warn!("the microphone sends silence: loudest peak {loudest:.5} after {secs:.1} s");
                // Silence and a privacy switch off: the switch is the likely
                // reason, so the note names it and opens its page.
                let privacy = tokio::task::spawn_blocking(crate::mic_privacy::blocked).await.ok().flatten();
                crate::journal::warn("record.silent_mic", serde_json::json!({ "peak": loudest, "seconds": secs, "privacy": privacy }));
                let note = if privacy.is_some() {
                    crate::mic_privacy::open_settings_once();
                    "msg_mic_privacy"
                } else {
                    "msg_mic_silent"
                };
                overlay::emit_state(&app2, OverlayPayload { state: OverlayState::MicUnavailable, message: Some(note.into()), preview: None, can_retry: false, seconds: secs, movable: false });
            }
            // At the limit, wait for the next piece to end and cut there, so
            // the part handed over is exactly the pieces already with the
            // engine. Without pieces, or after half a minute with no pause,
            // the cut is made at once.
            if secs >= max_secs {
                let cut_now = seg.lock().cut;
                let first = *limit_cut.get_or_insert(cut_now);
                if !segment_enabled || cut_now != first || secs >= max_secs + LIMIT_WAIT_SECS {
                    let _ = shared2.tx.send(PipelineMsg::LimitReached(gen));
                    break;
                }
            }
            // Every ~250 ms: has the user paused after saying enough for a segment?
            if segment_enabled && n % 8 == 0 {
                let len = shared2.audio.recorded_len();
                let (cut, last_try, busy) = { let g = seg.lock(); (g.cut, g.last_try, g.engine_busy()) };
                // The engine has not finished the last piece: let this one grow.
                // The cut stays where it is, so no audio is skipped.
                let hold = hold_for_engine(busy, len.saturating_sub(cut));
                let pause = SEGMENT_PAUSE_MS * 16;
                // A refused stretch is worth another look only once it has
                // grown by a whole segment's worth of new audio.
                let retry_ready = len >= last_try + SEGMENT_MIN_MS * 16;
                if !hold && retry_ready && len >= cut + SEGMENT_MIN_MS * 16 + pause {
                    let tail = shared2.audio.recorded_range(len - pause, len);
                    if crate::audio::is_silent(&tail) {
                        // cut in the middle of the pause: the segment keeps some
                        // trailing silence, the next one some leading silence
                        let end = len - pause / 2;
                        let samples = shared2.audio.recorded_range(cut, end);
                        let queued = dispatch_segment(&shared2, &seg, samples, &language, hints.clone(), beam, vad, min_speech_ms);
                        let mut g = seg.lock();
                        if queued {
                            g.prev_cut = g.cut;
                            g.cut = end;
                        }
                        g.last_try = len;
                    } else if len >= cut + SEGMENT_MAX_MS * 16 {
                        // no pause for a long time: cut at the quietest 200 ms of
                        // the last three seconds, which lands between words
                        let window = shared2.audio.recorded_range(len - 16 * 3000, len);
                        let at = crate::audio::quietest_point(&window, 16 * 200);
                        let end = len - 16 * 3000 + at;
                        let samples = shared2.audio.recorded_range(cut, end);
                        let queued = dispatch_segment(&shared2, &seg, samples, &language, hints.clone(), beam, vad, min_speech_ms);
                        let mut g = seg.lock();
                        if queued {
                            g.prev_cut = g.cut;
                            g.cut = end;
                        }
                        g.last_try = len;
                    }
                }
            }
        }
    })
}

/// A part with no piece heard in it ends the dictation at the limit: twenty
/// minutes without a word is somebody who walked away from a hands-free
/// recording.
fn rollover_worthwhile(shared: &Shared, s: &Session) -> bool {
    !shared.settings.read().asr.segment_while_speaking || !s.segments.lock().jobs.is_empty()
}

/// Writes what a long dictation has said so far and carries on recording, so
/// a speech of any length meets no wall (Lu, 4 November 2026: write it and
/// keep going). The microphone never stops. The part is written in the
/// background, behind any part before it, while the user keeps talking.
async fn rollover(
    app: &tauri::AppHandle,
    shared: &Arc<Shared>,
    s: Session,
    level_task: &mut Option<tokio::task::JoinHandle<()>>,
    last_recovery: &Arc<Mutex<Option<(Vec<f32>, AppContext)>>>,
) -> Option<Session> {
    // The meter stops first, so no piece is sent while the cut is chosen.
    stop_level_task(level_task).await;
    let settings = shared.settings.read().clone();
    let len = shared.audio.recorded_len();
    let (cut, pieces) = {
        let g = s.segments.lock();
        (g.cut, g.jobs.len())
    };
    let at = rollover_point(cut, len, settings.asr.segment_while_speaking, |from, to| shared.audio.recorded_range(from, to));
    let head = shared.audio.split_recording(at);
    let head_secs = head.len() as f32 / 16000.0;
    tracing::info!("dictation part of {head_secs:.0} s handed over ({pieces} pieces); recording goes on");
    crate::journal::info("record.rollover", serde_json::json!({ "part_secs": head_secs, "pieces": pieces }));
    let old_gen = s.gen;
    let Session { mode, started, ctx, segments, part_offset, prev_part, .. } = s;
    // The next part's first piece hears what was said just before the cut, as
    // every piece inside one recording does. Without it the new part started
    // with no context at all, unlike every other piece.
    let last_text = segments.lock().last_text.clone();
    let earlier = {
        let (app, shared, recovery, ctx) = (app.clone(), shared.clone(), last_recovery.clone(), ctx.clone());
        tokio::spawn(async move {
            let mut no_timer = None;
            let out = process(&app, &shared, head, ctx, &recovery, &mut no_timer, false, Some(segments), PartRole::Earlier, prev_part).await;
            // The part is written (or kept for Retry): its sound on disk has done its job.
            crate::spool::remove(old_gen);
            out
        })
    };
    let gen = next_gen();
    let fresh: Arc<Mutex<Segmenter>> = Arc::new(Mutex::new(Segmenter { last_text, ..Segmenter::default() }));
    let offset = part_offset + head_secs;
    *level_task = Some(start_level_task(app, shared, &settings, fresh.clone(), gen, offset));
    // Clears the warning shown before the limit; the recording never paused.
    overlay::emit_state(app, OverlayPayload { state: OverlayState::HandsFree, message: None, preview: None, can_retry: false, seconds: offset, movable: false });
    Some(Session { mode, started, ctx, cancel: false, segments: fresh, gen, part_offset: offset, prev_part: Some(earlier) })
}

async fn cancel(app: &tauri::AppHandle, shared: &Arc<Shared>, s: Session, level_task: &mut Option<tokio::task::JoinHandle<()>>, idle_timer: &mut Option<tokio::task::JoinHandle<()>>) -> Option<tokio::task::JoinHandle<PartOutcome>> {
    // A cancelled recording used to leave a start and then nothing in the
    // journal, the same trace as one that was lost.
    crate::journal::info("record.cancelled", serde_json::json!({ "pieces": s.segments.lock().jobs.len() }));
    let earlier = drop_recording(shared, s, level_task).await;
    crate::hotkey::reset_pressed_state();
    crate::sounds::play_stop(shared.settings.read().general.play_sounds);
    overlay::emit_state(app, OverlayPayload { state: OverlayState::Cancelled, message: None, preview: None, can_retry: false, seconds: 0.0, movable: false });
    finish_cancel(app, shared, idle_timer);
    earlier
}

/// Cancel without saying so, for a recording that was never meant to start.
///
/// The held keys are deliberately left alone. Somebody typing AltGr and a
/// letter still has the modifier down, and forgetting that would let the very
/// next repeat of the same held key look like a fresh press and start another
/// recording, once per letter.
async fn cancel_quietly(app: &tauri::AppHandle, shared: &Arc<Shared>, s: Session, level_task: &mut Option<tokio::task::JoinHandle<()>>, idle_timer: &mut Option<tokio::task::JoinHandle<()>>) -> Option<tokio::task::JoinHandle<PartOutcome>> {
    let earlier = drop_recording(shared, s, level_task).await;
    overlay::emit_state(app, OverlayPayload { state: OverlayState::Idle, message: None, preview: None, can_retry: false, seconds: 0.0, movable: false });
    finish_cancel(app, shared, idle_timer);
    earlier
}

/// Stops the level meter and waits until it has really stopped.
///
/// `abort` only takes effect at the task's next `.await`. On the multi-thread
/// runtime the meter can be in the middle of `dispatch_segment` on another
/// thread at that moment: it pushes a job, then moves the cut under a second
/// lock. Reading the segmenter in between saw that audio both in a queued piece
/// and in the tail, so the words at the boundary came out twice; a job pushed
/// after the cancel drained the queue kept the graphics card busy for nothing.
/// The wait is at most one tick of the meter (33 ms).
async fn stop_level_task(level_task: &mut Option<tokio::task::JoinHandle<()>>) {
    if let Some(t) = level_task.take() {
        t.abort();
        let _ = t.await;
    }
}

/// Throws away the recording going on. An earlier part of the same dictation
/// was already handed over at its limit and is still written; its handle comes
/// back so whatever runs next can wait for it.
async fn drop_recording(shared: &Arc<Shared>, s: Session, level_task: &mut Option<tokio::task::JoinHandle<()>>) -> Option<tokio::task::JoinHandle<PartOutcome>> {
    stop_level_task(level_task).await;
    for j in s.segments.lock().jobs.drain(..) {
        j.abort();
    }
    shared.audio.discard();
    crate::media::end();
    crate::spool::remove(s.gen);
    CAPTURE_ESCAPE.store(false, std::sync::atomic::Ordering::Relaxed);
    s.prev_part
}

fn finish_cancel(app: &tauri::AppHandle, shared: &Arc<Shared>, idle_timer: &mut Option<tokio::task::JoinHandle<()>>) {
    set_phase(shared, Phase::Idle, false);
    if !shared.settings.read().audio.keep_stream_warm {
        shared.audio.close();
    }
    schedule_idle(app, shared, idle_timer, 900);
}

async fn finalize(
    app: &tauri::AppHandle,
    shared: &Arc<Shared>,
    s: Session,
    level_task: &mut Option<tokio::task::JoinHandle<()>>,
    last_recovery: &Arc<Mutex<Option<(Vec<f32>, AppContext)>>>,
    idle_timer: &mut Option<tokio::task::JoinHandle<()>>,
) {
    stop_level_task(level_task).await;
    let rec = shared.audio.stop_recording();
    crate::media::end();
    if !shared.settings.read().audio.keep_stream_warm {
        shared.audio.close();
    }
    crate::hotkey::reset_pressed_state();
    crate::sounds::play_stop(shared.settings.read().general.play_sounds);
    let gen = s.gen;
    if s.cancel {
        crate::spool::remove(gen);
        return;
    }
    if rec.overflowed {
        tracing::warn!("recording ran past its length limit and the room after it; transcribing what fits");
    }
    // `mut` only matters to the debug-only fake microphone below.
    #[allow(unused_mut)]
    let mut samples = rec.samples;
    // Test harness (debug builds only): replace the microphone with a WAV file
    // named in %LOCALAPPDATA%\Lalia\fake_mic.txt so the whole hotkey -> ASR ->
    // cleanup -> insertion path can be exercised without a human speaking.
    #[cfg(debug_assertions)]
    if let Ok(p) = std::fs::read_to_string(crate::paths::local_dir().join("fake_mic.txt")) {
        let p = p.trim();
        if !p.is_empty() {
            match crate::audio::decode_wav_file(std::path::Path::new(p)) {
                Ok(fake) => {
                    tracing::warn!("FAKE MIC: using {} ({} samples) instead of the microphone", p, fake.len());
                    samples = fake;
                }
                Err(e) => tracing::warn!("fake mic file unreadable: {e}"),
            }
        }
    }
    let segments = s.segments.clone();
    process(app, shared, samples, s.ctx, last_recovery, idle_timer, false, Some(segments), PartRole::Whole, s.prev_part).await;
    // Written, or failed and kept in memory and in `last.wav` for Retry.
    crate::spool::remove(gen);
}

fn schedule_idle(app: &tauri::AppHandle, shared: &Arc<Shared>, idle_timer: &mut Option<tokio::task::JoinHandle<()>>, ms: u64) {
    if let Some(t) = idle_timer.take() {
        t.abort();
    }
    let app = app.clone();
    let hide = shared.settings.read().overlay.hide_when_idle;
    *idle_timer = Some(tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(ms)).await;
        overlay::emit_state(&app, OverlayPayload { state: OverlayState::Idle, message: None, preview: None, can_retry: false, seconds: 0.0, movable: false });
        if hide {
            overlay::hide(&app);
        }
    }));
}

fn is_hallucination(text: &str) -> bool {
    let t = text.to_lowercase();
    let t = t.trim_matches(|c: char| c.is_whitespace() || matches!(c, '.' | '?' | ';' | '!' | ','));
    HALLUCINATIONS.contains(&t)
}

async fn process(
    app: &tauri::AppHandle,
    shared: &Arc<Shared>,
    samples: Vec<f32>,
    ctx: AppContext,
    last_recovery: &Arc<Mutex<Option<(Vec<f32>, AppContext)>>>,
    idle_timer: &mut Option<tokio::task::JoinHandle<()>>,
    is_retry: bool,
    segments: Option<Arc<Mutex<Segmenter>>>,
    role: PartRole,
    prev: Option<tokio::task::JoinHandle<PartOutcome>>,
) -> PartOutcome {
    let released_at = Instant::now();
    let settings = shared.settings.read().clone();
    let earlier = role == PartRole::Earlier;
    if !earlier {
        CANCEL_PROCESSING.store(false, std::sync::atomic::Ordering::Relaxed);
        set_phase(shared, Phase::Processing, false);
    }
    // The badge and the idle timer belong to the recording that is going on
    // while an earlier part is written, so that part leaves them alone.
    let emit = |p: OverlayPayload| {
        if !earlier {
            overlay::emit_state(app, p);
        }
    };
    let mut done = |ms: u64| {
        if !earlier {
            finish_idle(shared, app, &mut *idle_timer, ms);
        }
    };
    emit(OverlayPayload { state: OverlayState::Processing, message: None, preview: None, can_retry: false, seconds: samples.len() as f32 / 16000.0, movable: false });

    // The part before this one goes in first, whatever then happens to this
    // one: the text keeps the order it was spoken in, and nothing pastes after
    // the badge has gone quiet.
    let mut carried = PartOutcome::default();
    if let Some(mut p) = prev {
        let r = if earlier { Some((&mut p).await) } else { unless_escaped(&mut p).await };
        match r {
            Some(Ok(o)) => carried = o,
            Some(Err(e)) => tracing::warn!("an earlier part of the dictation ended abnormally: {e}"),
            None => {
                p.abort();
                tracing::info!("Escape while an earlier part was being written; stopped");
                *last_recovery.lock() = Some((samples.clone(), ctx.clone()));
                emit(OverlayPayload { state: OverlayState::Cancelled, message: None, preview: None, can_retry: true, seconds: 0.0, movable: false });
                done(2500);
                return PartOutcome::default();
            }
        }
    }
    // A part with nothing to write must still report a part before it that
    // was lost; otherwise twenty minutes of words vanish behind "no speech".
    macro_rules! nothing_here {
        ($ms:expr) => {{
            if !earlier && carried.lost.is_some() {
                *last_recovery.lock() = carried.lost.take();
                emit(OverlayPayload { state: OverlayState::Failed, message: Some("msg_part_lost".into()), preview: None, can_retry: true, seconds: 0.0, movable: false });
                done(LANGUAGE_MISMATCH_IDLE_MS);
            } else {
                emit(OverlayPayload { state: OverlayState::NoSpeech, message: None, preview: None, can_retry: false, seconds: 0.0, movable: false });
                done($ms);
            }
            return carry(carried, 0, None);
        }};
    }

    // 1. Empty / accidental press?
    //
    // A microphone that goes away mid sentence produces exactly the same thing
    // as a key pressed by accident: silence. A wireless headset that runs out
    // of battery, a plug pulled, a device grabbed by another program. Telling
    // somebody who has just spoken for a minute that they said nothing is the
    // wrong answer, so the state of the microphone is asked first.
    let analysis = crate::audio::analyze_speech(&samples, settings.audio.min_speech_ms);
    let quiet = !matches!(analysis.as_ref(), Some(a) if !a.trimmed.is_empty());
    // Noise that covers the voice: said once the words are in, so the user
    // knows why some came out wrong. Not on a retry, which reads the same sound.
    let snr = if earlier || is_retry { None } else { crate::audio::speech_to_noise_db(&samples) };
    // Whether the note is shown is settled once the words are in, so a failed
    // dictation does not use up its ten minutes.
    let poor_audio = !quiet && settings.audio.warn_poor_audio && snr.is_some_and(|d| d < POOR_AUDIO_SNR_DB);
    if let Some(d) = snr.filter(|d| *d < POOR_AUDIO_SNR_DB) {
        tracing::info!("noisy sound: the voice stands {d:.1} dB above the noise");
        crate::journal::info("record.poor_audio", serde_json::json!({ "snr_db": d }));
    }
    if quiet && shared.audio.status() == crate::audio::StreamStatus::Error {
        tracing::warn!("the microphone stopped working during the recording, so there is no sound to read");
        crate::journal::record("warn", "record.mic_lost", serde_json::json!({ "samples": samples.len() }));
        emit(OverlayPayload {
            state: OverlayState::Failed,
            message: Some("msg_mic_lost".to_string()),
            preview: None,
            can_retry: false,
            seconds: 0.0,
            movable: false,
        });
        done(2600);
        return carry(carried, 0, None);
    }
    let (audio_ms, speech) = match analysis {
        Some(a) if !a.trimmed.is_empty() => (a.total_ms, a.trimmed),
        Some(a) => {
            tracing::info!("no speech: {} ms audio, {} ms speech, peak {:.3}", a.total_ms, a.speech_ms, a.peak);
            crate::journal::info("record.no_speech", serde_json::json!({ "audio_ms": a.total_ms, "speech_ms": a.speech_ms, "peak": a.peak }));
            nothing_here!(1200)
        }
        None => nothing_here!(1200),
    };

    // Escape while the words are being written stops it at once. The
    // recording stays in memory, so Retry still brings it back.
    macro_rules! escaped {
        () => {{
            tracing::info!("Escape while writing; stopped, the recording is kept for Retry");
            crate::journal::info("record.cancelled_while_writing", serde_json::json!({ "audio_ms": audio_ms }));
            emit(OverlayPayload { state: OverlayState::Cancelled, message: None, preview: None, can_retry: true, seconds: 0.0, movable: false });
            done(2500);
            return carry(carried, 0, None);
        }};
    }

    // 2. Keep a recovery copy until the text is safely inserted.
    //
    // The copy that matters is the one in memory on the line above, and it is
    // there before anything can fail. Encoding and writing the file are done off
    // this task: at the ten minute recording cap the file is about 19 MB, and
    // that write used to sit on the path between releasing the key and seeing
    // the text.
    // An earlier part of the same dictation that was not written goes in
    // front, in the order it was spoken: when this last part fails too (an
    // engine that is down fails every part), Retry must bring back both, not
    // this one alone. A success below puts the lost part back on its own.
    *last_recovery.lock() = Some(match (&carried.lost, earlier) {
        (Some((lost, lost_ctx)), false) => {
            let mut both = Vec::with_capacity(lost.len() + speech.len());
            both.extend_from_slice(lost);
            both.extend_from_slice(&speech);
            (both, lost_ctx.clone())
        }
        _ => (speech.clone(), ctx.clone()),
    });
    let recovery_file = crate::paths::recovery_dir().join("last.wav");
    let wav = std::sync::Arc::new(crate::audio::encode_wav(&speech));
    // The same bytes become the kept recording in step 7, so they are encoded
    // once and shared instead of copied.
    let kept_wav = (settings.privacy.keep_audio && settings.privacy.keep_history).then(|| wav.clone());
    {
        let path = recovery_file.clone();
        let bytes = wav.clone();
        tokio::task::spawn_blocking(move || {
            if let Err(e) = std::fs::write(&path, bytes.as_slice()) {
                tracing::warn!("recovery audio not written: {e}");
            }
        });
    }

    // 3. Engine ready?
    if !shared.engine.is_ready() {
        let info = shared.engine.info();
        let (state, msg) = match info.status {
            crate::asr::EngineStatus::Starting => (
                OverlayState::ModelUnavailable,
                Some(if info.message.as_deref() == Some("engine_light_switch") { "engine_light_switch" } else { "engine_starting" }.to_string()),
            ),
            crate::asr::EngineStatus::Missing => (OverlayState::ModelUnavailable, info.message.clone()),
            // The engine's own words here are technical English ("warm-up
            // failed: engine request failed: error sending request..."), and
            // that is all the 14 October 2026 reporter saw, for three seconds.
            // Keys the screens translate say what is going on instead.
            _ => (OverlayState::Failed, Some(engine_failed_hint(info.message.as_deref()).to_string())),
        };
        // wait a little for a starting engine (up to 8 s)
        if info.status == crate::asr::EngineStatus::Starting {
            for _ in 0..40 {
                tokio::time::sleep(Duration::from_millis(200)).await;
                if shared.engine.is_ready() {
                    break;
                }
            }
        }
        if !shared.engine.is_ready() {
            // Without this a report shows the recording start and then nothing:
            // the four dictations of 14 October 2026 left no trace of why.
            let now = shared.engine.info();
            crate::journal::warn("record.engine_not_ready", serde_json::json!({ "status": format!("{:?}", now.status), "message": now.message, "model": now.model_id, "audio_ms": audio_ms }));
            emit(OverlayPayload { state, message: msg, preview: None, can_retry: true, seconds: 0.0, movable: false });
            shared.snapshot.lock().last_error = Some("engine not ready".into());
            done(3000);
            return carry(carried, 0, Some((speech.clone(), ctx.clone())));
        }
    }

    // 4. Transcribe with dictionary hints.
    let lang_code = settings.language.whisper_code();
    let prompt = if settings.asr.hints_from_dictionary {
        let terms = shared.dict.read().hint_terms(settings.asr.max_hint_terms);
        build_hint_prompt(&terms, &lang_code, settings.language.primary())
    } else {
        None
    };
    // Segments finished while the user was speaking: collect them in order and
    // transcribe only what came after the last cut. Any failure falls back to
    // one pass over the whole recording.
    let mut head_parts: Vec<String> = Vec::new();
    // The voice at the end of each piece. Its question mark is decided only
    // once the piece after it is known (`mark_head_parts`).
    let mut head_pitch: Vec<Option<(f32, f32)>> = Vec::new();
    let mut tail_wav: Option<Vec<u8>> = None;
    let mut tail_prompt: Option<String> = None;
    let mut tail_silent = false;
    // The last stretch went to the engine although it stayed under the gate.
    let mut tail_quiet = false;
    // The engine and model that heard the pieces, for the History entry when
    // no last piece is heard after them (see below).
    let mut head_engine: Option<(String, String)> = None;
    // The language of the last piece that gave words and the time of all
    // pieces, for the same History entry (`fill_from_pieces`).
    let mut head_language: Option<String> = None;
    let mut parts_ms = 0u64;
    // Pieces that failed twice in a long recording and are left out.
    let mut missed = 0usize;
    // Whether the badge was told how many pieces are left.
    let mut shown_left = false;
    if let Some(seg) = segments.as_ref() {
        let (jobs, cut, prev_cut, last_text) = {
            let mut g = seg.lock();
            (std::mem::take(&mut g.jobs), g.cut, g.prev_cut, g.last_text.clone())
        };
        if !jobs.is_empty() {
            let mut all_ok = true;
            // whether the last finished piece left text in head_parts, so a
            // short last piece heard again with it replaces exactly that text
            let mut last_piece_kept = false;
            let total_jobs = jobs.len();
            let mut jobs = jobs.into_iter();
            let mut i = 0usize;
            while let Some(mut j) = jobs.next() {
                i += 1;
                if !earlier && !j.is_finished() {
                    // On a slow machine this wait is long: say how much is
                    // left, counting this piece, the ones after it and the end.
                    overlay::emit_pieces_left(app, total_jobs - i + 2);
                    shown_left = true;
                }
                let joined = if earlier { Some((&mut j).await) } else { unless_escaped(&mut j).await };
                let Some(joined) = joined else {
                    j.abort();
                    for rest in jobs.by_ref() {
                        rest.abort();
                    }
                    escaped!()
                };
                match joined {
                    Ok((Ok(t), pitch)) => {
                        parts_ms += t.inference_ms;
                        if !t.engine.is_empty() {
                            head_engine = Some((t.engine.clone(), t.model.clone()));
                        }
                        let text = t.text.trim().to_string();
                        last_piece_kept = !text.is_empty() && !is_hallucination(&text);
                        if last_piece_kept {
                            head_parts.push(text);
                            head_pitch.push(pitch);
                            if t.detected_language.is_some() {
                                head_language = t.detected_language.clone();
                            }
                        }
                    }
                    _ if audio_ms > WHOLE_PASS_MAX_MS => {
                        missed += 1;
                        last_piece_kept = false;
                        tracing::warn!("piece {i} of {total_jobs} failed twice; keeping the others");
                    }
                    _ => {
                        all_ok = false;
                        // The whole recording is heard again below. Dropping a
                        // handle only detaches its task, and the pieces after
                        // this one kept asking the engine for the same audio
                        // while the one pass waited behind them (24 October
                        // 2026). A request already sent still finishes on the
                        // engine's side; the ones not sent yet never go.
                        for rest in jobs.by_ref() {
                            rest.abort();
                        }
                        break;
                    }
                }
            }
            if all_ok {
                let tail = &samples[cut.min(samples.len())..];
                let tail_speech = match crate::audio::analyze_speech(tail, settings.audio.min_speech_ms) {
                    Some(a) if !a.trimmed.is_empty() => a.trimmed,
                    _ => Vec::new(),
                };
                // A last sentence said under the breath after a long pause
                // stayed under the gate and was never heard (9 December 2026,
                // 180 ms over it in a 127 s tail). It goes to the engine on
                // its own: merged with the piece before it, the long silence
                // between them could cost that piece its text too.
                let (tail_speech, quiet_tail) = match tail_speech.is_empty().then(|| quiet_tail_speech(tail)).flatten() {
                    Some(quiet) => {
                        tracing::info!("segments: a quiet last stretch of {} ms goes to the engine on its own", quiet.len() / 16);
                        (quiet, true)
                    }
                    None => (tail_speech, false),
                };
                tail_quiet = quiet_tail;
                let start = last_request_start(cut, prev_cut, tail_speech.len(), !quiet_tail);
                if start != cut {
                    // A last piece this short comes out as nonsense on its own
                    // (MIN_PIECE_MS). Hear it again with the piece before it,
                    // whose text it replaces.
                    let merged = &samples[start.min(samples.len())..];
                    match crate::audio::analyze_speech(merged, settings.audio.min_speech_ms) {
                        Some(a) if !a.trimmed.is_empty() => {
                            if last_piece_kept {
                                head_parts.pop();
                                head_pitch.pop();
                            }
                            tail_wav = Some(crate::audio::encode_wav(&a.trimmed));
                            tail_prompt = join_prompt(prompt.clone(), &head_parts.join(" "));
                            tracing::info!(
                                "segments: {} finished while speaking ({parts_ms} ms inference), tail {} ms, heard again with the piece before it ({} ms)",
                                head_parts.len(), tail.len() / 16, a.trimmed.len() / 16
                            );
                        }
                        _ => {
                            tail_wav = Some(crate::audio::encode_wav(&tail_speech));
                            tail_prompt = join_prompt(prompt.clone(), &last_text);
                        }
                    }
                } else {
                    if tail_speech.is_empty() {
                        tail_silent = true;
                    } else {
                        tail_wav = Some(crate::audio::encode_wav(&tail_speech));
                    }
                    tail_prompt = join_prompt(prompt.clone(), &last_text);
                    tracing::info!("segments: {} finished while speaking ({parts_ms} ms inference), tail {} ms", head_parts.len(), tail.len() / 16);
                }
            } else {
                head_parts.clear();
                head_pitch.clear();
                tracing::warn!("a segment failed; transcribing the whole recording in one pass");
            }
        }
    }
    let use_segments = !head_parts.is_empty() || tail_silent;
    let req = if use_segments {
        if tail_silent {
            None
        } else {
            Some(TranscriptionRequest { wav: tail_wav.take().unwrap_or_default(), language: lang_code.clone(), prompt: tail_prompt, beam_size: settings.asr.beam_size, vad: settings.asr.vad })
        }
    } else {
        let prompt = join_prompt(prompt, &field_context(&ctx, &settings));
        Some(TranscriptionRequest { wav: std::sync::Arc::unwrap_or_clone(wav), language: lang_code.clone(), prompt, beam_size: settings.asr.beam_size, vad: settings.asr.vad })
    };
    // Slightly wider than the engine client's own limit, so the client's error
    // arrives first and names what happened. When this one won the race instead,
    // a healthy engine was killed and restarted on every long dictation, the
    // words were lost, and every retry did the same thing again.
    //
    // The budget is four seconds per second of audio: enough for a machine with
    // no usable graphics card, where the same model runs thirty times slower
    // than on the card this was first measured against.
    let transcribe_limit = Duration::from_secs((40 + (audio_ms / 1000) * 4).max(150));
    // The mixed mode may hear the last piece twice (see
    // `transcribe_in_chosen_languages`), so it gets the budget twice; each
    // request still has the engine client's own limit.
    let passes = if settings.language.mode == LanguageMode::Multi { 2 } else { 1 };
    let result = match req {
        Some(req) => {
            let engine = shared.engine.clone();
            let work = tokio::time::timeout(transcribe_limit * passes, hear_piece(&settings.language, req, "last piece", |q| engine.transcribe(q)));
            if earlier {
                work.await
            } else {
                if shown_left {
                    overlay::emit_pieces_left(app, 1);
                }
                match unless_escaped(work).await {
                    Some(r) => r,
                    None => escaped!(),
                }
            }
        }
        // everything was transcribed while speaking; nothing left after the last pause
        None => Ok(Ok(crate::asr::TranscriptionResult { text: String::new(), detected_language: None, language_probability: None, no_speech_prob: None, engine: String::new(), model: String::new(), inference_ms: 0 })),
    };
    let result = match result {
        Ok(Ok(r)) => r,
        // Only the last piece failed. Everything said before the final pause was
        // already turned into words while the user was still speaking, and
        // throwing that away loses a whole dictation over a single stumble at
        // the end. Keep what exists and carry on with it.
        Ok(Err(e)) => {
            tracing::error!("transcription failed: {e}");
            // A rejected tail needs a retry of the preserved recording. Pasting
            // just the successful prefix would silently omit the last words.
            if matches!(e, crate::asr::AsrError::LanguageMismatch) {
                emit(OverlayPayload { state: OverlayState::Failed, message: Some("msg_language_mismatch".into()), preview: None, can_retry: true, seconds: 0.0, movable: false });
                shared.snapshot.lock().last_error = Some(e.to_string());
                // The start of this dictation is in the journal, so its end must
                // be too: without it a mismatch looked like a recording that was
                // lost without a trace.
                crate::journal::warn("record.language_mismatch", serde_json::json!({ "audio_ms": audio_ms, "pieces_heard": head_parts.len() }));
                // A long wait, so the retry button stays within reach, but not
                // forever: with "hide when idle" the badge used to stay on the
                // screen until the next dictation.
                done(LANGUAGE_MISMATCH_IDLE_MS);
                return carry(carried, 0, Some((speech.clone(), ctx.clone())));
            }
            if head_parts.is_empty() {
                let state = match e {
                    crate::asr::AsrError::Offline(_) => OverlayState::Offline,
                    _ => OverlayState::Failed,
                };
                emit(OverlayPayload { state, message: Some(e.to_string()), preview: None, can_retry: true, seconds: 0.0, movable: false });
                shared.snapshot.lock().last_error = Some(e.to_string());
                done(3500);
                return carry(carried, 0, Some((speech.clone(), ctx.clone())));
            }
            tracing::warn!("keeping the {} piece(s) already transcribed while speaking", head_parts.len());
            crate::asr::TranscriptionResult { text: String::new(), detected_language: None, language_probability: None, no_speech_prob: None, engine: String::new(), model: String::new(), inference_ms: 0 }
        }
        Err(_) => {
            tracing::error!("transcription timed out; restarting the engine");
            let engine = shared.engine.clone();
            let app2 = app.clone();
            let s2 = settings.clone();
            tokio::spawn(async move { engine.apply(&app2, &s2).await });
            if head_parts.is_empty() {
                emit(OverlayPayload { state: OverlayState::Failed, message: Some("transcription took longer than the limit; restarting the speech engine".into()), preview: None, can_retry: true, seconds: 0.0, movable: false });
                done(3500);
                return carry(carried, 0, Some((speech.clone(), ctx.clone())));
            }
            tracing::warn!("the tail timed out; keeping the {} piece(s) already transcribed", head_parts.len());
            crate::asr::TranscriptionResult { text: String::new(), detected_language: None, language_probability: None, no_speech_prob: None, engine: String::new(), model: String::new(), inference_ms: 0 }
        }
    };
    let mut result = result;
    let kept_pieces = !head_parts.is_empty();
    name_engine_from_pieces(&mut result, head_engine.take(), kept_pieces);
    // The shared language guard validates each accepted piece and its retry.
    let tail_pitch = crate::audio::tail_pitch_features(&speech);
    if let Some((peak, end)) = tail_pitch {
        tracing::info!("prosody: final tail peak {peak:+.1} st, end {end:+.1} st | {}", crate::logging::redact(result.text.trim()));
    }
    let raw = {
        // each piece gets the mark its voice asked for, the head ones only when
        // the piece after them starts a new sentence
        let heard = if tail_quiet && !keep_quiet_tail(&result.text, result.no_speech_prob) {
            tracing::info!("segments: the quiet last stretch gave nothing worth keeping");
            ""
        } else if is_hallucination(&result.text) {
            // after real pieces it used to be written at the end of the text
            ""
        } else {
            result.text.trim()
        };
        let tail_text = apply_intonation(heard, tail_pitch, settings.cleanup.intonation_questions);
        let mut parts: Vec<String> = mark_head_parts(&head_parts, &head_pitch, &tail_text, settings.cleanup.intonation_questions);
        if !tail_text.is_empty() {
            parts.push(tail_text);
        }
        join_phrases(&parts)
    };
    tracing::info!("raw transcript ({} ms inference): {}", result.inference_ms, crate::logging::redact(&raw));
    if raw.is_empty() || is_hallucination(&raw) || (result.no_speech_prob.unwrap_or(0.0) > 0.85 && raw.split_whitespace().count() <= 2) {
        if missed > 0 {
            // Every piece failed twice. Nothing was heard, which is not the
            // same as nothing said: the recording stays for Retry.
            crate::journal::warn("record.pieces_missed", serde_json::json!({ "missed": missed, "audio_ms": audio_ms, "all": true }));
            emit(OverlayPayload { state: OverlayState::Failed, message: Some("msg_pieces_missed".into()), preview: None, can_retry: true, seconds: 0.0, movable: false });
            done(LANGUAGE_MISMATCH_IDLE_MS);
            return carry(carried, missed, Some((speech.clone(), ctx.clone())));
        }
        nothing_here!(1200)
    }

    // 5. Cleanup.
    let words_ready = Instant::now();
    emit(OverlayPayload { state: OverlayState::Cleaning, message: None, preview: None, can_retry: false, seconds: 0.0, movable: false });
    let effective_lang = settings.language.effective(result.detected_language.as_deref(), &raw);
    let opts = CleanupOptions {
        intensity: settings.cleanup.intensity.clone(),
        remove_fillers: settings.cleanup.remove_fillers,
        resolve_self_corrections: settings.cleanup.resolve_self_corrections,
        auto_punctuate: settings.cleanup.auto_punctuate,
        auto_capitalize: settings.cleanup.auto_capitalize,
        // An earlier part is cut where the user paused, often mid-sentence: it
        // keeps the ending the engine heard instead of a closing full stop
        // ("πάμε μετά στο σπίτι," used to become "πάμε μετά στο σπίτι.").
        trailing_punctuation: ctx.trailing_punctuation && !earlier,
        capitalize_first: ctx.capitalize_first,
        language: effective_lang.clone(),
        dictionary_language: Some(settings.language.dictionary_code(&effective_lang)),
    };
    let overlay_ms = words_ready.elapsed().as_millis();
    let (outcome, lock_ms, rules_ms) = {
        let t = Instant::now();
        let dict = shared.dict.read();
        let snips = shared.snippets.read();
        let lock_ms = t.elapsed().as_millis();
        let t = Instant::now();
        (run_deterministic(&raw, &opts, &dict, &snips), lock_ms, t.elapsed().as_millis())
    };
    if outcome.cleaned.trim().is_empty() {
        nothing_here!(1200)
    }
    let mut final_text = outcome.cleaned.clone();
    if carried.open_end {
        final_text = crate::cleanup::deterministic::lower_continuing_start(&final_text);
    }
    // "Press enter" at the very end of the whole dictation: the phrase comes
    // off and Enter is pressed once the words are in (0.9.25). Never in an
    // earlier part, which ends where the user only paused.
    let mut send_enter = false;
    if settings.insertion.voice_enter && !earlier {
        let (rest, found) = crate::cleanup::voice_enter::strip_enter_command(&final_text);
        if found {
            final_text = rest;
            send_enter = true;
        }
    }
    // In a terminal or code a new line runs a command or breaks a line of code:
    // neither the message split nor the list writes one there.
    let lines_safe = ctx.category != AppCategory::Code && ctx.category != AppCategory::Terminal;
    // Never send a message with a hole in it: a lost part or a piece the engine
    // failed on keeps the Enter back, so the user can fill it in first.
    let whole = carried.lost.is_none() && carried.missed == 0 && missed == 0;
    // "Νέο μήνυμα": one message per part, Enter between them. Not with a hole
    // in the dictation, for the same reason as the Enter itself.
    let mut messages: Vec<String> = Vec::new();
    if settings.insertion.voice_new_message && lines_safe && !earlier && whole {
        let (parts, closes) = crate::cleanup::voice_enter::split_messages(&final_text);
        if parts.len() != 1 || closes || parts[0] != final_text {
            tracing::info!("voice new message: {} message(s){}", parts.len(), if closes { ", and Enter after the last" } else { "" });
            send_enter |= closes;
            final_text = parts.join("\n");
            if parts.len() > 1 {
                messages = parts;
            }
        }
    }
    // "Πρώτον..., δεύτερον..." as a numbered list, inside each message. Not
    // when the words are typed key by key: each new line would be a real
    // Enter, and a chat box would send every line on its own.
    if settings.cleanup.spoken_lists && lines_safe && settings.insertion.method != InsertionMethod::Type {
        let listed = |t: &str| crate::cleanup::lists::spoken_list(t);
        if messages.is_empty() {
            if let Some(list) = listed(&final_text) {
                tracing::info!("spoken list made");
                final_text = list;
            }
        } else if messages.iter().any(|m| listed(m).is_some()) {
            tracing::info!("spoken list made inside a message");
            messages = messages.iter().map(|m| listed(m).unwrap_or_else(|| m.clone())).collect();
            final_text = messages.join("\n");
        }
    }
    if send_enter && final_text.trim().is_empty() && !whole {
        tracing::info!("voice enter alone held back: part of the dictation was lost");
        if carried.lost.is_none() {
            crate::journal::warn("record.pieces_missed", serde_json::json!({ "missed": missed + carried.missed, "audio_ms": audio_ms, "enter_held": true }));
            emit(OverlayPayload { state: OverlayState::Failed, message: Some("msg_pieces_missed".into()), preview: None, can_retry: true, seconds: 0.0, movable: false });
            done(LANGUAGE_MISMATCH_IDLE_MS);
            return carry(carried, missed, Some((speech.clone(), ctx.clone())));
        }
        nothing_here!(1200)
    }
    if send_enter && final_text.trim().is_empty() {
        // Only the phrase was said: nothing to paste, the key alone.
        let target = ctx.target.clone();
        let alive = insertion::window_alive(target.hwnd);
        let pressed = alive
            && tokio::task::spawn_blocking(move || {
                (insertion::foreground_hwnd() == target.hwnd || insertion::restore_focus(&target)) && insertion::press_enter()
            })
            .await
            .unwrap_or(false);
        tracing::info!("voice enter alone: {}", if pressed { "pressed" } else { "not pressed, the window is gone or has no focus" });
        crate::journal::info("insert.enter", serde_json::json!({ "alone": true, "pressed": pressed }));
        let state = if pressed { OverlayState::Success } else { OverlayState::Failed };
        emit(OverlayPayload { state, message: None, preview: Some("Enter".into()), can_retry: false, seconds: 0.0, movable: false });
        done(1400);
        return carry(carried, 0, None);
    }
    let open_end = earlier && !crate::cleanup::deterministic::ends_sentence(&final_text);
    // An earlier part always ends on a space, whatever the target or the
    // setting, or its last word and the next part's first one run together.
    // Not before an Enter: the message would leave with a space at its end.
    let spaced = earlier || (!send_enter && settings.insertion.trailing_space && ctx.category != AppCategory::Code && ctx.category != AppCategory::Terminal);
    if spaced && !final_text.ends_with('\n') && !final_text.ends_with(' ') {
        final_text.push(' ');
        if let Some(last) = messages.last_mut() {
            last.push(' ');
        }
    }

    // 6. Insert.
    let target_alive = insertion::window_alive(ctx.target.hwnd);
    let mut insertion_method = "paste".to_string();
    // When the words cannot reach the window the user was in, they are not
    // allowed to vanish into the clipboard unseen: this holds the line that
    // explains where they went, and the notepad below shows them.
    let mut not_landed: Option<&'static str> = None;
    // Messages that were not sent when one of several did not go in: the
    // notepad shows only these, so nothing already sent appears twice.
    let mut unsent: Option<String> = None;
    let (status, state, message) = if !target_alive {
        let r = tokio::task::spawn_blocking({
            let t = final_text.clone();
            move || insertion::copy_only(&t)
        })
        .await
        .unwrap_or(insertion::InsertReport { outcome: InsertOutcome::Failed, method: "copy".into(), message: None, elapsed_ms: 0 });
        insertion_method = r.method.clone();
        not_landed = Some("window_closed");
        // The copy is the only thing standing between the user and a lost
        // dictation here, so its result decides what they are told and whether
        // the recovery recording may be thrown away below.
        if r.outcome == InsertOutcome::Failed {
            ("failed".to_string(), OverlayState::Failed, Some("msg_window_closed_no_clipboard".to_string()))
        } else {
            ("copied".to_string(), OverlayState::TargetChanged, Some("msg_window_closed".to_string()))
        }
    } else {
        let method = if ctx.target.elevated { InsertionMethod::CopyOnly } else { settings.insertion.method.clone() };
        let opts = InsertOptions { restore_clipboard: settings.insertion.restore_clipboard, settle_ms: settings.insertion.paste_settle_ms, shift_paste: ctx.shift_paste };
        let target = ctx.target.clone();
        let text = final_text.clone();
        let messages = messages.clone();
        let asked_ms = words_ready.elapsed().as_millis();
        let report = tokio::task::spawn_blocking(move || {
            let worker_ms = words_ready.elapsed().as_millis() - asked_ms;
            // focus back to the target if it drifted
            let focused = insertion::foreground_hwnd() == target.hwnd || insertion::restore_focus(&target);
            // Where the time goes between the finished words and the paste. The
            // slow dictations of December 2026 had nothing in the log here.
            tracing::info!(
                "words to paste: {} ms (overlay {overlay_ms}, locks {lock_ms}, text rules {rules_ms}, worker {worker_ms})",
                words_ready.elapsed().as_millis()
            );
            if !focused {
                return (insertion::copy_only(&text), true, None);
            }
            let put = |t: &str| match method {
                InsertionMethod::CopyOnly => insertion::copy_only(t),
                InsertionMethod::Type => insertion::type_text(t),
                InsertionMethod::Paste => insertion::paste(t, &opts),
                InsertionMethod::Auto => insertion::paste(t, &opts),
            };
            if messages.len() > 1 && !matches!(method, InsertionMethod::CopyOnly) {
                // One message after the other, Enter between them. A message
                // that did not go in stops the rest from being sent: they go
                // to the clipboard together, so nothing is lost.
                for (i, m) in messages.iter().enumerate() {
                    let r = put(m);
                    if i + 1 == messages.len() {
                        return (r, false, None);
                    }
                    let went_in = matches!(r.outcome, InsertOutcome::Pasted | InsertOutcome::PastedNoRestore | InsertOutcome::Typed | InsertOutcome::PasteUnconfirmed);
                    let moved = insertion::foreground_hwnd() != target.hwnd;
                    if !went_in || moved {
                        tracing::warn!("voice new message: message {} of {} did not go in; the rest goes to the clipboard", i + 1, messages.len());
                        // A message that went in before the window changed
                        // stays where it is; only the ones after it are left.
                        let rest = if went_in { messages[i + 1..].join("\n") } else { messages[i..].join("\n") };
                        return (insertion::copy_only(&rest), moved, Some(rest));
                    }
                    std::thread::sleep(Duration::from_millis(VOICE_ENTER_DELAY_MS));
                    insertion::press_enter();
                    // The chat box sends and empties itself before the next.
                    std::thread::sleep(Duration::from_millis(NEXT_MESSAGE_DELAY_MS));
                }
            }
            (put(&text), false, None)
        })
        .await
        .unwrap_or((insertion::InsertReport { outcome: InsertOutcome::Failed, method: "paste".into(), message: Some("insertion task crashed".into()), elapsed_ms: 0 }, false, None));
        let (r, focus_lost, rest) = report;
        unsent = rest;
        tracing::info!("insertion: {:?} via {} in {} ms{}{}", r.outcome, r.method, r.elapsed_ms, if focus_lost { " (focus lost)" } else { "" }, r.message.as_deref().map(|m| format!(": {m}")).unwrap_or_default());
        let ok = matches!(r.outcome, crate::insertion::InsertOutcome::Pasted | crate::insertion::InsertOutcome::PastedNoRestore | crate::insertion::InsertOutcome::Typed | crate::insertion::InsertOutcome::PasteUnconfirmed);
        crate::journal::record(
            if ok { "info" } else { "warn" },
            "insert.done",
            serde_json::json!({
                "outcome": format!("{:?}", r.outcome),
                "method": r.method,
                "ms": r.elapsed_ms,
                "focus_lost": focus_lost,
                "message": r.message,
            }),
        );
        insertion_method = r.method.clone();
        // Enter only after words that went in, or that most likely did (a
        // Chromium paste gives no receipt; 91% of the developer's pastes into
        // Claude, 20 November to 10 December 2026). Never after a copy to the
        // clipboard: the key would land somewhere the words are not.
        if send_enter && ok && !focus_lost && whole {
            let pressed = tokio::task::spawn_blocking(|| {
                std::thread::sleep(Duration::from_millis(VOICE_ENTER_DELAY_MS));
                insertion::press_enter()
            })
            .await
            .unwrap_or(false);
            tracing::info!("voice enter after the paste: {}", if pressed { "pressed" } else { "not pressed" });
            crate::journal::info("insert.enter", serde_json::json!({ "alone": false, "pressed": pressed }));
        } else if send_enter && !whole {
            tracing::info!("voice enter held back: part of the dictation was lost");
        } else if send_enter {
            tracing::info!("voice enter skipped: the words did not go in ({:?})", r.outcome);
        }
        match r.outcome {
            InsertOutcome::Pasted | InsertOutcome::PastedNoRestore | InsertOutcome::Typed => ("success".to_string(), OverlayState::Success, r.message),
            InsertOutcome::CopiedOnly if ctx.target.elevated => {
                not_landed = Some("elevated");
                ("copied".to_string(), OverlayState::TargetChanged, Some("msg_elevated".to_string()))
            }
            InsertOutcome::CopiedOnly if focus_lost => {
                not_landed = Some("focus_lost");
                ("copied".to_string(), OverlayState::TargetChanged, Some("msg_focus_lost".to_string()))
            }
            InsertOutcome::CopiedOnly => ("copied".to_string(), OverlayState::Success, Some("msg_copied".to_string())),
            // Shown and counted like a paste; History says "pasted (likely)".
            InsertOutcome::PasteUnconfirmed => (STATUS_LIKELY.to_string(), OverlayState::Success, None),
            InsertOutcome::PasteNotConsumed => {
                not_landed = Some("not_taken");
                // Keep what the insertion layer said. It knows whether the
                // clipboard actually took the words, and replacing its answer
                // with a fixed sentence told the user they were on the clipboard
                // even when the copy had failed.
                let msg = r.message.clone().unwrap_or_else(|| "msg_not_taken".to_string());
                let (status, state) = not_taken_status(&msg);
                (status.to_string(), state, Some(msg))
            }
            InsertOutcome::Failed => {
                not_landed = Some("insert_failed");
                ("failed".to_string(), OverlayState::Failed, r.message)
            }
        }
    };

    // The words exist and the user cannot see them anywhere. Show them, unless
    // the user has said that a window appearing mid-work costs them more than
    // the loss does; the clipboard still holds the text either way.
    if let Some(reason) = not_landed {
        if settings.insertion.notepad_when_lost {
            crate::scratch::show(app, unsent.as_deref().unwrap_or(&final_text), reason, Some(ctx.friendly_name.clone()), "insert");
        } else {
            tracing::info!("notepad suppressed by settings; the text is on the clipboard");
        }
    }

    let latency_ms = released_at.elapsed().as_millis() as u64;
    let preview: String = final_text.trim().chars().take(60).collect();
    if missed > 0 {
        crate::journal::warn("record.pieces_missed", serde_json::json!({ "missed": missed, "audio_ms": audio_ms }));
    }
    // The last part reports what went wrong in the parts before it. A lost
    // part takes the Retry button: it brings back that part alone, so nothing
    // already written is pasted twice.
    let lost_before = if earlier { None } else { carried.lost.take() };
    let total_missed = missed + carried.missed;
    let message = if lost_before.is_some() {
        Some("msg_part_lost".to_string())
    } else if total_missed > 0 && message.is_none() {
        Some("msg_pieces_missed".to_string())
    } else if poor_audio && message.is_none() && state == OverlayState::Success && poor_audio_note_due(chrono::Utc::now().timestamp().max(0) as u64) {
        Some("msg_poor_audio".to_string())
    } else if message.is_none() && state == OverlayState::Success && new_mic_note_due(shared.snapshot.lock().new_mic.as_deref()) {
        Some("msg_new_mic".to_string())
    } else {
        message
    };
    let poor_note = matches!(message.as_deref(), Some("msg_poor_audio") | Some("msg_new_mic"));
    let can_retry = state == OverlayState::Failed || lost_before.is_some();
    // The note about noisy sound needs time to be read.
    let idle_ms = if lost_before.is_some() { LANGUAGE_MISMATCH_IDLE_MS } else if state == OverlayState::Success && !poor_note { 1400 } else { 4000 };
    emit(OverlayPayload { state: state.clone(), message, preview: Some(preview), can_retry, seconds: 0.0, movable: false });
    shared.snapshot.lock().last_transcript = Some(final_text.trim().to_string());
    // The recording is one file that the next dictation overwrites, so keeping
    // it costs nothing and is the last copy of what was actually said.
    //
    // It used to be deleted the moment a paste was called a success. Since
    // 10 September 2026 the words go onto the clipboard as real data rather
    // than a promise, which is what made the paste reliable, and the price is
    // that nothing can prove the target read them any more. A paste that fails
    // in silence, with the cursor outside a text box, now looks exactly like
    // one that worked. So the recording stays until the next dictation
    // replaces it.
    let _ = &status;
    let _ = &last_recovery;
    let _ = &recovery_file;

    // After the cleanup on purpose: its language comes from the letters of the
    // whole text, and the head's language must not change it.
    fill_from_pieces(&mut result, head_language.take(), parts_ms, kept_pieces);

    // 7. History and stats.
    let word_count = crate::cleanup::deterministic::word_count(&final_text);
    // Off this task, like the recovery copy: the write used to run inline after
    // the paste, so the next hotkey press waited for the disk. The path goes
    // into the entry before the write ends; if the write fails the entry points
    // at a missing file, as it does once a kept recording passes its 30 days.
    let audio_path = kept_wav.map(|bytes| {
        let p = crate::paths::local_dir().join("audio").join(format!("{}.wav", crate::db::new_id()));
        let shown = p.display().to_string();
        tokio::task::spawn_blocking(move || {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Err(e) = std::fs::write(&p, bytes.as_slice()) {
                tracing::warn!("kept recording not written: {e}");
            }
        });
        shown
    });
    // The counters behind Statistics and Milestones hold numbers only, no words,
    // so they keep counting when history is switched off. They used to sit inside
    // this switch, and turning history off froze every count and every level.
    let entry = settings.privacy.keep_history.then(|| HistoryEntry {
            id: crate::db::new_id(),
            created_at: crate::db::ts_now(),
            raw_text: raw.clone(),
            cleaned_text: outcome.cleaned.clone(),
            final_text: final_text.trim().to_string(),
            language: settings.language.whisper_code(),
            detected_language: result.detected_language.clone(),
            app_name: Some(ctx.friendly_name.clone()),
            app_process: Some(ctx.target.process_name.clone()),
            app_category: Some(ctx.category.as_str().to_string()),
            cleanup_mode: format!("{:?}", settings.cleanup.intensity).to_lowercase(),
            rules_applied: outcome.applied.clone(),
            audio_ms,
            latency_ms,
            inference_ms: result.inference_ms,
            word_count,
            engine: Some(result.engine.clone()),
            model: Some(result.model.clone()),
            insertion_method: Some(insertion_method),
            status: status.clone(),
            audio_path,
            context_used: ctx.nearby_text.is_some(),
            retried: is_retry,
            undone: false,
            edited_text: None,
            audio_kept: false,
        });
    {
        // Off the pipeline task. The database is opened with journal_mode=DELETE
        // and synchronous=FULL, which is the slowest safe setting and was chosen
        // deliberately after a write-ahead log swallowed a day of history on
        // 6 September 2026, so it stays. What changes is where the waiting
        // happens: these writes each create a journal file, fsync and delete it,
        // and they used to run inline on the task that also reads the hotkey
        // channel, so the app ignored the next key press until the disk was
        // finished.
        let db = shared.db.clone();
        let counted = status_is_counted(&status);
        let rule_ids = outcome.rule_ids.clone();
        let snippet_ids = outcome.snippet_ids.clone();
        let rules_used = outcome.rule_ids.len() as u64;
        let retry = is_retry;
        // No wait here on purpose. Waiting for the thread would park this task,
        // and this task is the one that reads the hotkey channel, so the next
        // key press would still queue behind the disk. The window is told to
        // refresh from inside the thread, after the rows are actually written.
        let app_for_db = app.clone();
        let _ = tokio::task::spawn_blocking(move || {
            if let Some(Err(e)) = entry.as_ref().map(|entry| db.insert_history(entry)) {
                // History is the last place the words exist once the clipboard
                // moves on, so a failure here has to reach the user rather than
                // sit in a log nobody opens.
                tracing::error!("history insert failed: {e}");
                crate::journal::warn("history.insert_failed", serde_json::json!({ "error": e.to_string() }));
                overlay::emit_state(&app_for_db, OverlayPayload {
                    state: OverlayState::Failed,
                    message: Some("msg_history_not_saved".into()),
                    preview: None,
                    can_retry: false,
                    seconds: 0.0,
                    movable: false,
                });
            }
            if counted {
                let _ = db.bump_daily(word_count, audio_ms, rules_used);
                let _ = db.bump_rule_usage(&rule_ids);
                let _ = db.bump_snippet_usage(&snippet_ids);
            }
            if retry {
                let _ = db.bump_daily_counter("retries");
            }
            let _ = app_for_db.emit_to("main", "lalia://history-changed", ());
        });
    }
    tracing::info!("dictation {status}: {word_count} words, {audio_ms} ms audio, {latency_ms} ms release-to-insert ({} ms inference)", result.inference_ms);
    if let Some(lost) = lost_before {
        *last_recovery.lock() = Some(lost);
    }
    done(idle_ms);
    PartOutcome { open_end, ..carry(carried, missed, None) }
}

/// The line under "failed" in the dictation window when the engine is not
/// running: an i18n key. The light-model messages keep their own key; every
/// other failure says the engine did not start and where to look.
fn engine_failed_hint(message: Option<&str>) -> &'static str {
    match message {
        Some("engine_light_switch") => "engine_light_switch",
        Some("engine_light_failed") => "engine_light_failed",
        _ => "msg_engine_failed",
    }
}

fn finish_idle(shared: &Arc<Shared>, app: &tauri::AppHandle, idle_timer: &mut Option<tokio::task::JoinHandle<()>>, ms: u64) {
    CAPTURE_ESCAPE.store(false, std::sync::atomic::Ordering::Relaxed);
    set_phase(shared, Phase::Idle, false);
    schedule_idle(app, shared, idle_timer, ms);
}

/// Where a text from the history is written.
enum Into {
    /// The window in front now.
    Front,
    /// The one the quick history came up over; it has to come back first.
    Window(insertion::Target),
    /// It is not known any more, so the text is only copied.
    Nowhere,
}

async fn paste_last(app: &tauri::AppHandle, shared: &Arc<Shared>, idle_timer: &mut Option<tokio::task::JoinHandle<()>>, history_id: Option<String>, into: Into) {
    // Whatever the user corrected by hand is the version they want back. The
    // row on the screen already shows the correction, so pasting the original
    // silently undoes their edit.
    fn best_text(h: crate::db::HistoryEntry) -> String {
        match h.edited_text {
            Some(t) if !t.trim().is_empty() => t,
            _ => h.final_text,
        }
    }
    let text = match history_id {
        Some(id) => shared.db.get_history(&id).ok().flatten().map(best_text),
        None => {
            let mem = shared.snapshot.lock().last_transcript.clone();
            mem.or_else(|| shared.db.last_successful_history().ok().flatten().map(best_text))
        }
    };
    let Some(text) = text else {
        overlay::emit_state(app, OverlayPayload { state: OverlayState::Failed, message: Some("msg_no_previous".into()), preview: None, can_retry: false, seconds: 0.0, movable: false });
        // Without this the badge sat on "Failed" until the next dictation, or
        // stayed on screen for ever when it is set to hide when idle.
        schedule_idle(app, shared, idle_timer, 2500);
        return;
    };
    let settings = shared.settings.read().clone();
    // The quick history says where the words go; that window has to come back
    // to the front first. Anything else goes to the window in front now.
    let (target, in_front) = tokio::task::spawn_blocking(move || match into {
        Into::Window(t) => {
            let ok = insertion::window_alive(t.hwnd) && insertion::restore_focus(&t);
            (t, ok)
        }
        Into::Front => (insertion::capture_target(), true),
        Into::Nowhere => (insertion::Target::default(), false),
    })
    .await
    .unwrap_or_default();
    // The Paste button lives inside this program, so pressing it makes this
    // program the window in front. Pasting there puts the words into our own
    // History screen, which is never what the button meant, and the badge then
    // reported that the paste was refused. Hand them over instead.
    // The same when the window the quick history came up over is gone.
    if !in_front || target.process_id == std::process::id() {
        overlay::show(app, &settings.overlay, target.hwnd);
        let t = text.clone();
        let r = tokio::task::spawn_blocking(move || insertion::copy_only(&t)).await.ok();
        let ok = matches!(r.as_ref().map(|r| &r.outcome), Some(InsertOutcome::CopiedOnly));
        overlay::emit_state(app, OverlayPayload {
            state: if ok { OverlayState::TargetChanged } else { OverlayState::Failed },
            message: Some(if ok { "msg_copied_click_target" } else { "msg_not_taken_no_clipboard" }.to_string()),
            preview: Some(text.chars().take(60).collect()),
            can_retry: false,
            seconds: 0.0,
            movable: false,
        });
        schedule_idle(app, shared, idle_timer, 3000);
        return;
    }
    overlay::show(app, &settings.overlay, target.hwnd);
    let opts = InsertOptions { restore_clipboard: settings.insertion.restore_clipboard, settle_ms: settings.insertion.paste_settle_ms, shift_paste: false };
    let t = format!("{text} ");
    let r = tokio::task::spawn_blocking(move || insertion::paste(&t, &opts)).await.ok();
    let state = match r.as_ref().map(|r| &r.outcome) {
        Some(InsertOutcome::Pasted) | Some(InsertOutcome::PastedNoRestore) => OverlayState::Success,
        _ => OverlayState::TargetChanged,
    };
    overlay::emit_state(app, OverlayPayload { state, message: r.and_then(|r| r.message), preview: Some(text.chars().take(60).collect()), can_retry: false, seconds: 0.0, movable: false });
    // Through the shared timer, so starting a dictation within the next second
    // and a half cancels it. As a loose task it kept its appointment and hid the
    // badge a moment after the new recording had shown it, leaving the user
    // dictating with nothing on screen for the rest of the session.
    schedule_idle(app, shared, idle_timer, 1400);
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_paste_lost_with_its_clipboard_copy_is_saved_as_failed() {
        assert_eq!(super::not_taken_status("msg_not_taken"), ("copied", super::OverlayState::TargetChanged));
        assert_eq!(super::not_taken_status("msg_cannot_hold"), ("copied", super::OverlayState::TargetChanged));
        assert_eq!(super::not_taken_status("msg_not_taken_no_clipboard"), ("failed", super::OverlayState::Failed));
        assert_eq!(super::not_taken_status("msg_cannot_hold_no_clipboard"), ("failed", super::OverlayState::Failed));
    }

    use super::*;

    /// What goes wrong in an early part of a long dictation reaches the last
    /// one: missing pieces add up, and the first lost part is the one kept.
    #[test]
    fn part_news_adds_up_across_parts() {
        let ctx = crate::context::build_context(Default::default());
        let first = carry(PartOutcome::default(), 2, Some((vec![1.0], ctx.clone())));
        let second = carry(first, 1, Some((vec![2.0], ctx)));
        assert_eq!(second.missed, 3);
        assert_eq!(second.lost.map(|(s, _)| s), Some(vec![1.0]));
        assert!(carry(PartOutcome::default(), 0, None).lost.is_none());
    }

    /// At the length limit a long dictation is cut where the last piece sent
    /// to the engine ended, so the part handed over is exactly those pieces.
    /// With no pieces it is cut at the quiet moment of the last three seconds,
    /// and never past the end of what was recorded.
    #[test]
    fn rollover_cuts_at_the_last_piece_or_a_quiet_moment() {
        let never = |_: usize, _: usize| -> Vec<f32> { panic!("the window is not needed when a piece ended") };
        assert_eq!(rollover_point(32_000, 50_000, true, never), 32_000);
        assert_eq!(rollover_point(60_000, 50_000, true, |_, _| Vec::new()), 50_000);
        // No pieces: loud audio with one hushed stretch in the last 3 s.
        let len = 16_000 * 10;
        let span = 16 * 3000;
        let mut samples = vec![0.5f32; len];
        let hush = len - span + 16_000;
        for s in samples.iter_mut().skip(hush).take(16 * 300) {
            *s = 0.0;
        }
        let at = rollover_point(0, len, false, |from, to| samples[from..to].to_vec());
        assert!(at >= hush && at <= hush + 16 * 300, "expected the cut inside the hush, got {at}");
        // Shorter than the window: everything goes.
        assert_eq!(rollover_point(0, 1000, false, |_, _| Vec::new()), 1000);
    }

    #[test]
    fn a_rising_voice_marks_only_short_or_asking_pieces() {
        // a short yes/no question
        assert!(pitch_mark_fits("Το έστειλες"));
        assert!(pitch_mark_fits("Is it ready"));
        // a question word in the last sentence
        assert!(pitch_mark_fits("Το είδα χθες στο γραφείο. Πότε θα το στείλεις στον πελάτη τελικά"));
        // a long statement that only ends high
        assert!(!pitch_mark_fits("Το πρωί πήγαμε στη λαϊκή με τη γιαγιά. Πήραμε ντομάτες και λίγα φρέσκα φασολάκια"));
        assert!(!pitch_mark_fits("Η βροχή σταμάτησε νωρίς και ο δρόμος στέγνωσε μέχρι το μεσημέρι"));
        // "που" and "ποτέ" are not questions; "πού" and "πότε" are
        assert!(!pitch_mark_fits("Ο φίλος μου που μένει στη Λάρισα δεν έρχεται ποτέ το καλοκαίρι εδώ"));
        assert!(pitch_mark_fits("Ο φίλος σου ο Νίκος μένει ακόμα στη Λάρισα ή πού μένει τώρα"));
    }
    use crate::asr::{AsrError, TranscriptionResult};
    use crate::settings::{LanguageMode, LanguageModeSetting};
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn a_dictation_heard_in_pieces_names_its_engine_without_a_last_piece() {
        let pieces = || Some(("whisper_local".to_string(), "large-v3-q5_0".to_string()));
        // silence after the last pause: no last piece was heard
        let mut r = TranscriptionResult::default();
        name_engine_from_pieces(&mut r, pieces(), true);
        assert_eq!((r.engine.as_str(), r.model.as_str()), ("whisper_local", "large-v3-q5_0"));
        // a last piece that was heard keeps its own names
        let mut r = TranscriptionResult { engine: "openai".into(), model: "whisper-1".into(), ..Default::default() };
        name_engine_from_pieces(&mut r, pieces(), true);
        assert_eq!((r.engine.as_str(), r.model.as_str()), ("openai", "whisper-1"));
        // nothing kept from the pieces: nothing to name
        let mut r = TranscriptionResult::default();
        name_engine_from_pieces(&mut r, pieces(), false);
        assert!(r.engine.is_empty() && r.model.is_empty());
    }

    #[test]
    fn a_dictation_heard_in_pieces_keeps_their_language_and_time_without_a_last_piece() {
        // silence after the last pause, or the last piece failed
        let mut r = TranscriptionResult::default();
        fill_from_pieces(&mut r, Some("el".into()), 1_840, true);
        assert_eq!((r.detected_language.as_deref(), r.inference_ms), (Some("el"), 1_840));
        // a last piece that gave words keeps its own
        let mut r = TranscriptionResult { text: "and then we left".into(), detected_language: Some("en".into()), inference_ms: 300, ..Default::default() };
        fill_from_pieces(&mut r, Some("el".into()), 1_840, true);
        assert_eq!((r.detected_language.as_deref(), r.inference_ms), (Some("en"), 300));
        // a last piece heard as silence, which the engine labels English
        let mut r = TranscriptionResult { detected_language: Some("en".into()), inference_ms: 120, ..Default::default() };
        fill_from_pieces(&mut r, Some("el".into()), 1_840, true);
        assert_eq!((r.detected_language.as_deref(), r.inference_ms), (Some("el"), 1_960));
        // nothing kept from the pieces: nothing to carry
        let mut r = TranscriptionResult::default();
        fill_from_pieces(&mut r, Some("el".into()), 1_840, false);
        assert_eq!((r.detected_language.as_deref(), r.inference_ms), (None, 0));
    }

    /// On 21 September 2026 a muted headset sent a peak of 0.00002 for 54
    /// seconds and the user only learned at the end that nothing was heard.
    #[test]
    fn a_microphone_that_sends_nothing_is_called_out_early() {
        assert!(!mic_sounds_dead(0.00002, 1.0), "too early to judge");
        assert!(!mic_sounds_dead(0.0003, 3.0), "a noise-gated headset before its owner speaks");
        assert!(mic_sounds_dead(0.00002, 6.1), "digital silence after the grace period");
        assert!(!mic_sounds_dead(0.003, 10.0), "room noise from a live microphone");
        assert!(!mic_sounds_dead(0.056, 3.0), "a quiet speaker");
    }

    /// A stand-in engine that behaves like the real one did on 17 September
    /// 2026 for the Greek word "Χαρά" said on its own.
    fn fake(calls: &AtomicUsize, req: TranscriptionRequest) -> Result<TranscriptionResult, AsrError> {
        calls.fetch_add(1, Ordering::SeqCst);
        let (text, lang) = match req.language.as_str() {
            "auto" if req.prompt.as_deref() == Some("english") => ("Thanks.", "english"),
            "auto" => ("Хара.", "russian"),
            "el" => ("Χαρά.", "greek"),
            other => panic!("unexpected language {other}"),
        };
        Ok(TranscriptionResult { text: text.into(), detected_language: Some(crate::languages::code_from_name(lang)), language_probability: None, no_speech_prob: None, engine: String::new(), model: String::new(), inference_ms: 0 })
    }

    #[tokio::test]
    async fn language_guard_rejects_a_failed_retry() {
        let multi = LanguageModeSetting { mode: LanguageMode::Multi, primary: "el".into() };
        let req = TranscriptionRequest { language: "auto".into(), ..Default::default() };
        let result = transcribe_in_chosen_languages(&multi, req, "test", |q| std::future::ready(
            if q.language == "auto" {
                Ok(TranscriptionResult { text: "Хара".into(), detected_language: Some("ru".into()), ..Default::default() })
            } else {
                Err(AsrError::Request("retry failed".into()))
            }
        )).await;
        assert!(result.is_err(), "a failed retry must keep the recording available for recovery");
    }

    #[tokio::test]
    async fn language_guard_checks_the_retry_text_and_verdict() {
        let multi = LanguageModeSetting { mode: LanguageMode::Multi, primary: "el".into() };
        for (text, verdict) in [("Καλημέρα Привет", "el"), ("Endaxi", "es")] {
            let req = TranscriptionRequest { language: "auto".into(), ..Default::default() };
            let result = transcribe_in_chosen_languages(&multi, req, "test", |q| std::future::ready(Ok(
                if q.language == "auto" {
                    TranscriptionResult { text: "Хара".into(), detected_language: Some("ru".into()), ..Default::default() }
                } else {
                    TranscriptionResult { text: text.into(), detected_language: Some(verdict.into()), ..Default::default() }
                }
            ))).await;
            assert!(result.is_err(), "the forced pass must also respect the chosen languages");
        }
    }

    #[tokio::test]
    async fn a_piece_in_a_third_language_is_heard_again_in_the_users_own() {
        let multi = LanguageModeSetting { mode: LanguageMode::Multi, primary: "el".into() };
        let calls = AtomicUsize::new(0);
        let req = TranscriptionRequest { wav: vec![1, 2, 3], language: "auto".into(), prompt: None, beam_size: 5, vad: true };
        let r = transcribe_in_chosen_languages(&multi, req, "segment 0", |q| std::future::ready(fake(&calls, q))).await.unwrap();
        assert_eq!(r.text, "Χαρά.");
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        // English is one of the two chosen languages: one pass, nothing forced
        let calls = AtomicUsize::new(0);
        let req = TranscriptionRequest { wav: vec![1], language: "auto".into(), prompt: Some("english".into()), beam_size: 5, vad: true };
        let r = transcribe_in_chosen_languages(&multi, req, "tail", |q| std::future::ready(fake(&calls, q))).await.unwrap();
        assert_eq!(r.text, "Thanks.");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    /// Manual check: every WAV in FYF_SHORT_CLIPS through the real engine on
    /// port 47555, the way a segment goes in the mixed mode with Greek chosen.
    /// Run: cargo test live_short_pieces -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_short_pieces() {
        use crate::asr::whisper_server::{WhisperServer, WhisperServerConfig};
        use crate::asr::TranscriptionProvider;
        let dir = std::env::var("FYF_SHORT_CLIPS").expect("FYF_SHORT_CLIPS");
        let s = WhisperServer::new(WhisperServerConfig {
            exe: "x".into(), model_path: "x".into(), model_id: "manual".into(), vad_model: None,
            backend: "vulkan".into(), use_gpu: true, threads: 8, port: 47555,
        });
        let multi = LanguageModeSetting { mode: LanguageMode::Multi, primary: "el".into() };
        let manifest: serde_json::Value = serde_json::from_slice(
            &std::fs::read(std::path::Path::new(&dir).join("manifest.json")).expect("clip manifest.json with id, text, language"),
        ).unwrap();
        let mut paths: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "wav")).collect();
        paths.sort();
        assert!(!paths.is_empty(), "at least one speech clip is required");
        for p in paths {
            let wav = std::fs::read(&p).unwrap();
            let req = TranscriptionRequest { wav, language: "auto".into(), prompt: None, beam_size: 5, vad: true };
            let locked = transcribe_in_chosen_languages(&multi, req, "clip", |q| s.transcribe(q)).await.unwrap();
            let id = p.file_stem().unwrap().to_str().unwrap();
            let expected = manifest.as_array().unwrap().iter().find(|item| item["id"].as_str() == Some(id)).expect("clip has an expected transcript");
            let letters = |s: &str| s.chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase).collect::<String>();
            println!("{id}: [{:?}] {}", locked.detected_language, locked.text);
            assert!(!multi.needs_lock(locked.detected_language.as_deref(), &locked.text), "{id}: chosen languages");
            assert_eq!(locked.detected_language.as_deref(), expected["language"].as_str(), "{id}: language");
            assert_eq!(letters(&locked.text), letters(expected["text"].as_str().unwrap()), "{id}: spoken words");
        }
    }

    #[test]
    fn intonation_skips_list_items_and_marked_sentences() {
        let q = Some((11.0, 2.0));
        assert_eq!(apply_intonation("Ας μείνουμε σε αυτά για αρχή και βλέπουμε.", q, true), "Ας μείνουμε σε αυτά για αρχή και βλέπουμε;");
        assert_eq!(apply_intonation("Από Λος Άντζελες, Νέα Υόρκη.", q, true), "Από Λος Άντζελες, Νέα Υόρκη.");
        assert_eq!(apply_intonation("Τι κάνεις;", q, true), "Τι κάνεις;");
        assert_eq!(apply_intonation("Are you sure.", q, true), "Are you sure?");
        assert_eq!(apply_intonation("Πάμε.", Some((2.0, -3.0)), true), "Πάμε.");
        assert_eq!(apply_intonation("Πάμε.", q, false), "Πάμε.");
    }

    #[test]
    fn intonation_waits_for_the_piece_after_it() {
        let q = Some((9.0, 1.0));
        let parts = vec!["Θα το δούμε αύριο το πρωί.".to_string(), "Θες να έρθεις κι εσύ.".to_string()];
        // the next piece carries on the sentence: no mark at the pause
        let got = mark_head_parts(&parts[..1], &[q], "και μετά αποφασίζουμε.", true);
        assert_eq!(got, vec!["Θα το δούμε αύριο το πρωί."]);
        let got = mark_head_parts(&parts[..1], &[q], "Το οποίο ανοίγει τη λίστα.", true);
        assert_eq!(got, vec!["Θα το δούμε αύριο το πρωί."]);
        // a new sentence after it: the voice decides as before
        let got = mark_head_parts(&parts, &[q, None], "Πες μου.", true);
        assert_eq!(got, vec!["Θα το δούμε αύριο το πρωί;", "Θες να έρθεις κι εσύ."]);
        // a piece that stops on a joining word never gets one
        assert_eq!(apply_intonation("Τους δίνουμε συστήματα τα οποία.", q, true), "Τους δίνουμε συστήματα τα οποία.");
    }

    #[test]
    fn intonation_leaves_reported_questions_with_a_full_stop() {
        let q = Some((13.0, 6.0));
        // G10: a negated or first-person verb of knowing, then a question word
        assert_eq!(apply_intonation("Δεν ξέρω ακόμα πού θα πάμε το Σάββατο.", q, true), "Δεν ξέρω ακόμα πού θα πάμε το Σάββατο.");
        assert_eq!(apply_intonation("Έστειλα το αρχείο. Αναρωτιέμαι αν το άνοιξε.", q, true), "Έστειλα το αρχείο. Αναρωτιέμαι αν το άνοιξε.");
        assert_eq!(apply_intonation("Λοιπόν δεν θυμάμαι πότε κλείνει το μαγαζί.", q, true), "Λοιπόν δεν θυμάμαι πότε κλείνει το μαγαζί.");
        // a real question after the comma, or no question word at all: the voice decides
        assert_eq!(apply_intonation("Δεν ξέρω, θες να πάμε για καφέ.", q, true), "Δεν ξέρω, θες να πάμε για καφέ;");
        assert_eq!(apply_intonation("Δεν ξέρω.", q, true), "Δεν ξέρω;");
        assert_eq!(apply_intonation("Δεν ξέρεις πού είναι το κλειδί.", q, true), "Δεν ξέρεις πού είναι το κλειδί;");
    }

    /// 15 November 2026: G21 holds for the voice too.
    #[test]
    fn intonation_leaves_a_statement_by_its_commas_with_a_full_stop() {
        let q = Some((13.0, 6.0));
        assert_eq!(apply_intonation("Πού παρκάρει το φορτηγό, δεν το ξέρω.", q, true), "Πού παρκάρει το φορτηγό, δεν το ξέρω.");
        assert_eq!(apply_intonation("Ξέρεις τι, μια μικρή αλλαγή στον τίτλο.", q, true), "Ξέρεις τι, μια μικρή αλλαγή στον τίτλο.");
        // a question after "Ξέρεις τι," or one that speaks to the listener still gets the mark
        assert_eq!(apply_intonation("Ξέρεις τι, πού το άφησες τελικά.", q, true), "Ξέρεις τι, πού το άφησες τελικά;");
        assert_eq!(apply_intonation("Ποιο διαλέγεις τελικά, δεν το ξέρω.", q, true), "Ποιο διαλέγεις τελικά, δεν το ξέρω;");
    }

    /// 29 October 2026: G19 holds for the voice too.
    #[test]
    fn intonation_leaves_a_because_sentence_with_a_full_stop() {
        let q = Some((13.0, 6.0));
        assert_eq!(apply_intonation("Γιατί έχει μείνει πίσω και νομίζω ότι θα αργήσει.", q, true), "Γιατί έχει μείνει πίσω και νομίζω ότι θα αργήσει.");
        assert_eq!(apply_intonation("Έκλεισα νωρίς. Γιατί σε είδα κουρασμένο.", q, true), "Έκλεισα νωρίς. Γιατί σε είδα κουρασμένο.");
        // a real why question still gets the mark
        assert_eq!(apply_intonation("Γιατί έφυγες νωρίς.", q, true), "Γιατί έφυγες νωρίς;");
    }

    #[test]
    fn intonation_leaves_a_sentence_that_corrects_itself_with_a_full_stop() {
        let q = Some((13.0, 1.0));
        // G20: "δεν X ..., X ..." is a correction, the rise is emphasis
        assert_eq!(apply_intonation("Δεν είναι η Τρίτη που είπαμε, είναι η Τετάρτη το πρωί.", q, true), "Δεν είναι η Τρίτη που είπαμε, είναι η Τετάρτη το πρωί.");
        assert_eq!(apply_intonation("Λοιπόν, δεν θέλω το μπλε πουκάμισο, θέλω το άσπρο με τις ρίγες.", q, true), "Λοιπόν, δεν θέλω το μπλε πουκάμισο, θέλω το άσπρο με τις ρίγες.");
        // without the repeated word the voice still decides
        assert_eq!(apply_intonation("Είναι η Τετάρτη το πρωί.", q, true), "Είναι η Τετάρτη το πρωί;");
        assert_eq!(apply_intonation("Δεν σου αρέσει εδώ, θέλεις να πάμε αλλού.", q, true), "Δεν σου αρέσει εδώ, θέλεις να πάμε αλλού;");
        // From 14 October 2026 a long piece needs a question word as well:
        // the voice alone was wrong two times in three (`pitch_mark_fits`).
        assert_eq!(apply_intonation("Δεν σου αρέσει το φαγητό εδώ, θέλεις να πάμε κάπου αλλού.", q, true), "Δεν σου αρέσει το φαγητό εδώ, θέλεις να πάμε κάπου αλλού.");
    }

    /// 24 December 2026: a γιατί in the middle of a long statement gives a
    /// reason, and a rising voice at its end asks nothing.
    #[test]
    fn a_rising_voice_after_a_reason_adds_no_mark() {
        let q = Some((12.0, 3.0));
        for s in [
            "Θέλω να βάψουμε τον τοίχο πριν από τις γιορτές γιατί έρχονται οι συγγενείς από το χωριό.",
            "Αυτή είναι μεγάλη δουλειά και τη ζητάω τώρα γιατί έχει να κάνει με όλο το σπίτι.",
        ] {
            assert_eq!(apply_intonation(s, q, true), s, "{s}");
        }
        assert_eq!(apply_intonation("Στο δεύτερο δωμάτιο που είδαμε χθες, γιατί έβαλες μπλε κουρτίνες.", q, true), "Στο δεύτερο δωμάτιο που είδαμε χθες, γιατί έβαλες μπλε κουρτίνες;");
        assert_eq!(apply_intonation("Πήραν καινούργιο φορτηγό πριν από έναν μήνα και γιατί νοικιάζουν δεύτερο.", q, true), "Πήραν καινούργιο φορτηγό πριν από έναν μήνα και γιατί νοικιάζουν δεύτερο;");
        assert_eq!(apply_intonation("Εσύ γιατί δεν ήρθες μαζί μας στην εκδρομή το Σάββατο.", q, true), "Εσύ γιατί δεν ήρθες μαζί μας στην εκδρομή το Σάββατο;");
        assert_eq!(apply_intonation("Δεν πουλάει πια καθόλου το μαγαζί στη γωνία, αλλά όλοι ρωτάνε γιατί.", q, true), "Δεν πουλάει πια καθόλου το μαγαζί στη γωνία, αλλά όλοι ρωτάνε γιατί;");
    }

    #[test]
    fn joining_phrases_drops_a_stray_leading_comma() {
        let parts = vec!["Δεν τη βλέπω να την έχεις κάνει.".to_string(), ", σε pixel.".to_string(), "Ωραία.".to_string()];
        assert_eq!(join_phrases(&parts), "Δεν τη βλέπω να την έχεις κάνει. σε pixel. Ωραία.");
        let parts = vec!["Καλημέρα".to_string(), ", πώς είσαι;".to_string()];
        assert_eq!(join_phrases(&parts), "Καλημέρα , πώς είσαι;");
    }

    /// 27 September 2026, 08:38: "…τα δικά σου" was the last 1.1 seconds of a
    /// dictation and came out as "Πάτε κάσο". A last piece that short is heard
    /// again from the start of the piece before it.
    #[test]
    fn a_short_last_piece_goes_back_to_the_piece_before_it() {
        let (prev, cut) = (16 * 4_000, 16 * 10_000);
        assert_eq!(last_request_start(cut, prev, 16 * 1_100, true), prev);
        assert_eq!(last_request_start(cut, prev, 16 * 2_400, true), prev);
        // long enough on its own
        assert_eq!(last_request_start(cut, prev, 16 * 3_000, true), cut);
        // nothing said after the last pause
        assert_eq!(last_request_start(cut, prev, 0, true), cut);
        // no piece before it to lean on
        assert_eq!(last_request_start(cut, prev, 16 * 1_100, false), cut);
        assert_eq!(last_request_start(cut, cut, 16 * 1_100, true), cut);
    }

    /// 11 October 2026, 08:45: the card ran ten times slower and eight pieces
    /// queued. A piece waits while the engine works on the one before it, and
    /// goes anyway once it reaches BUSY_MAX_MS.
    #[test]
    fn a_piece_waits_while_the_engine_is_busy() {
        assert!(hold_for_engine(true, 16 * 5_000));
        assert!(hold_for_engine(true, 16 * 23_900));
        assert!(!hold_for_engine(true, 16 * BUSY_MAX_MS));
        assert!(!hold_for_engine(false, 16 * 5_000));
    }

    #[tokio::test]
    async fn the_engine_is_busy_only_while_a_piece_runs() {
        let mut s = Segmenter::default();
        assert!(!s.engine_busy());
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        s.jobs.push(tokio::spawn(async move {
            let _ = rx.await;
            (Err(crate::asr::AsrError::NotReady("test".into())), None)
        }));
        assert!(s.engine_busy());
        tx.send(()).unwrap();
        while !s.jobs[0].is_finished() {
            tokio::task::yield_now().await;
        }
        assert!(!s.engine_busy());
    }

    #[test]
    fn join_prompt_combines_hints_and_previous_text() {
        let long_field = format!("{} τελευταίες λέξεις εδώ", "αρχή του πεδίου ".repeat(20));
        let t = field_tail(&long_field);
        assert!(t.chars().count() <= FIELD_CONTEXT_CHARS);
        assert!(t.ends_with("τελευταίες λέξεις εδώ") && t.starts_with("αρχή") || t.starts_with("του") || t.starts_with("πεδίου"), "{t}");
        assert_eq!(field_tail("  Γεια σου  
"), "Γεια σου");
                assert_eq!(join_prompt(None, ""), None);
        assert_eq!(join_prompt(Some("Luram".into()), ""), Some("Luram".into()));
        assert_eq!(join_prompt(None, "Καλημέρα."), Some("Καλημέρα.".into()));
        assert_eq!(join_prompt(Some("Luram".into()), "Καλημέρα."), Some("Luram Καλημέρα.".into()));
        // only the tail of a long previous segment is kept
        let long: String = "α".repeat(300);
        assert_eq!(join_prompt(None, &long).unwrap().chars().count(), 200);
    }

    /// 9 December 2026: a sentence said under the breath after 75 s of
    /// silence had 180 ms over the gate and was never heard.
    #[test]
    fn a_quiet_last_sentence_is_sent_but_silence_and_the_key_click_are_not() {
        let tone = |ms: usize, amp: f32| (0..ms * 16).map(|i| (i as f32 * 0.2).sin() * amp).collect::<Vec<f32>>();
        // RMS of a sine is amp / sqrt(2): 0.007 gives about 0.005, over 0.003
        let mut murmur = vec![0.0f32; 16 * 75_000];
        murmur.extend(tone(180, 0.007));
        murmur.extend(vec![0.0f32; 16 * 2_000]);
        assert!(crate::audio::analyze_speech(&murmur, 200).unwrap().trimmed.is_empty(), "the usual gate drops it");
        assert!(quiet_tail_speech(&murmur).is_some_and(|t| t.len() < 16 * 1_000));
        assert!(quiet_tail_speech(&vec![0.0f32; 16 * 60_000]).is_none());
        // a click right before the end, where the stop key is pressed
        let mut click = vec![0.0f32; 16 * 30_000];
        click.extend(tone(150, 0.05));
        click.extend(vec![0.0f32; 16 * 200]);
        assert!(quiet_tail_speech(&click).is_none());
        // what the engine makes of it
        assert!(keep_quiet_tail("Σκέφτομαι τι θα πω.", Some(0.2)));
        assert!(!keep_quiet_tail("Υπότιτλοι AUTHORWAVE", None));
        assert!(!keep_quiet_tail("Ευχαριστώ.", Some(0.9)));
        assert!(!keep_quiet_tail("  ", None));
    }

    /// A subtitle credit for a piece somebody clearly spoke in is doubted once,
    /// without the voice filter. For near silence it stays what it was.
    #[tokio::test]
    async fn a_phantom_line_for_loud_speech_is_heard_once_more() {
        let greek = LanguageModeSetting { mode: LanguageMode::Multi, primary: "el".into() };
        let loud: Vec<f32> = (0..16_000 * 3).map(|i| (i as f32 * 0.08).sin() * 0.2).collect();
        let quiet: Vec<f32> = loud.iter().map(|s| s * 0.02).collect();
        for (samples, second, calls_expected, expected) in [
            (&loud, "Θα φέρει τα εργαλεία ο Νίκος.", 2, "Θα φέρει τα εργαλεία ο Νίκος."),
            (&loud, "Υποτιτλοι AUTHORWAVE?", 2, "Υπότιτλοι AUTHORWAVE"),
            (&quiet, "Θα φέρει τα εργαλεία ο Νίκος.", 1, "Υπότιτλοι AUTHORWAVE"),
        ] {
            let calls = AtomicUsize::new(0);
            let req = TranscriptionRequest { wav: crate::audio::encode_wav(samples), language: "auto".into(), prompt: None, beam_size: 3, vad: true };
            let r = hear_piece(&greek, req, "segment 0", |q| {
                calls.fetch_add(1, Ordering::SeqCst);
                let text = if q.vad { "Υπότιτλοι AUTHORWAVE" } else { second };
                std::future::ready(Ok(TranscriptionResult { text: text.into(), detected_language: Some("el".into()), inference_ms: 5, ..Default::default() }))
            })
            .await
            .unwrap();
            assert_eq!(r.text, expected);
            assert_eq!(calls.load(Ordering::SeqCst), calls_expected);
        }
    }

    #[test]
    fn hallucination_list_is_exact_match_only() {
        assert!(is_hallucination("Υπότιτλοι AUTHORWAVE"));
        assert!(is_hallucination("Υποτιτλοι AUTHORWAVE?"));
        for text in ["you", "ευχαριστώ.", "ευχαριστώ πολύ.", "okay", "μπορείτε να με βοηθήσετε;"] {
            assert!(!is_hallucination(text));
        }
        assert!(!is_hallucination("you should call me"));
        assert!(!is_hallucination("ευχαριστώ για το email"));
    }
}
