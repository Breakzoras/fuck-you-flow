//! Typed settings, persisted as JSON. Every field has a default so that an old
//! settings file keeps working when new fields are added.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// What the engine is told to listen for. "Primary" is the user's own language
/// (`LanguageModeSetting::primary`); until 0.9.7 it could only be Greek, and
/// settings files from then still say "greek", which the alias keeps reading.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LanguageMode {
    #[serde(alias = "greek")]
    Primary,
    English,
    Auto,
    Multi,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LanguageModeSetting {
    pub mode: LanguageMode,
    /// ISO code of the user's own language. Multi means this one plus English;
    /// Primary means this one alone. A code outside `languages::CHOICES` is
    /// replaced by Greek, so a hand-edited file cannot send the engine an
    /// unknown language.
    pub primary: String,
}

impl Default for LanguageModeSetting {
    fn default() -> Self {
        Self { mode: LanguageMode::Multi, primary: "el".into() }
    }
}

impl LanguageModeSetting {
    /// The user's own language, always one the engine knows.
    pub fn primary(&self) -> &str {
        if crate::languages::is_choice(&self.primary) { &self.primary } else { "el" }
    }

    /// The one language the user dictates in, for the things that are handed
    /// out per language (the built-in corrections, the label on shared ones).
    /// English alone is English whatever `primary` still says from the
    /// defaults, and a user left on "guess among everything" has told us
    /// nothing, so they get the empty code and only what is for everyone.
    pub fn own_code(&self) -> &str {
        match self.mode {
            LanguageMode::English => "en",
            LanguageMode::Auto => "",
            LanguageMode::Primary | LanguageMode::Multi => self.primary(),
        }
    }

    /// Value passed to whisper-server. Multi means "auto", and a result in a
    /// third language is redone with the primary forced (see `languages::needs_lock`).
    pub fn whisper_code(&self) -> String {
        match self.mode {
            LanguageMode::Primary => self.primary().to_string(),
            LanguageMode::English => "en".into(),
            LanguageMode::Auto | LanguageMode::Multi => "auto".into(),
        }
    }

    /// The language the Dictionary rules run under. With English mixed into
    /// the user's own language every rule may meet its words, so "multi" lets
    /// all of them run; otherwise the transcript's own language decides.
    pub fn dictionary_code(&self, effective: &str) -> String {
        if matches!(self.mode, LanguageMode::Multi) {
            "multi".into()
        } else {
            effective.to_string()
        }
    }

    /// The language the cleanup rules and the History entry should use for a
    /// transcript, given what the engine reported it heard.
    pub fn effective(&self, detected: Option<&str>, text: &str) -> String {
        match self.mode {
            LanguageMode::Primary => self.primary().to_string(),
            LanguageMode::English => "en".into(),
            LanguageMode::Multi => {
                // A language with an alphabet of its own is decided by the
                // letters of the whole text. The engine's verdict describes the
                // last piece only, and a Greek dictation that ends on "okay,
                // thanks" still needs the Greek dictionary rules.
                if let Some(mostly_own) = crate::languages::writes_mostly_in(self.primary(), text) {
                    return if mostly_own { self.primary().to_string() } else { "en".into() };
                }
                let d = detected.map(crate::languages::code_from_name).unwrap_or_default();
                if d == "en" || d == self.primary() {
                    d
                } else if self.primary() != "el" && crate::cleanup::deterministic::looks_greek(text) {
                    // never label Greek letters as anything else
                    "el".into()
                } else if self.primary() == "el" && !crate::cleanup::deterministic::looks_greek(text) {
                    "en".into()
                } else {
                    self.primary().to_string()
                }
            }
            LanguageMode::Auto => detected
                .map(crate::languages::code_from_name)
                .filter(|d| !d.is_empty() && d != "auto")
                .unwrap_or_else(|| if crate::cleanup::deterministic::looks_greek(text) { "el".into() } else { "en".into() }),
        }
    }

    /// Whether a mixed-mode transcript must be redone with the primary forced.
    pub fn needs_lock(&self, detected: Option<&str>, text: &str) -> bool {
        self.mode == LanguageMode::Multi && crate::languages::needs_lock(self.primary(), detected, text)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CleanupIntensity {
    Off,
    Light,
    Normal,
    Strong,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InsertionMethod {
    Auto,
    Paste,
    Type,
    CopyOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OverlayPosition {
    BottomCenter,
    TopCenter,
    BottomRight,
    BottomLeft,
    Custom,
    /// Wherever the user last dragged it: an edge of the screen and how far
    /// along that edge (see `OverlaySettings::dock_edge` and `dock_along`).
    Docked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeySettings {
    /// Hold to record. Release to transcribe and insert.
    pub push_to_talk: String,
    /// Press once to start, press again to stop and insert.
    pub hands_free: String,
    /// Paste the last successful transcript again.
    pub paste_last: String,
    /// Bring up the recent dictations to pick one (0.9.26).
    pub quick_history: String,
    /// A quick tap (shorter than tap_ms) of the push-to-talk chord toggles hands-free.
    pub tap_toggles_hands_free: bool,
    pub tap_ms: u64,
}

impl Default for HotkeySettings {
    fn default() -> Self {
        Self {
            // Right Alt (AltGr), the key right of the space bar. It is a modifier,
            // so holding it is never swallowed and AltGr symbols keep working.
            // Right Alt (AltGr), the key right of the space bar, as a toggle: one
            // press starts listening, the next press stops and inserts the text.
            // It is a modifier, so it is never swallowed and AltGr symbols keep
            // working. Hold-to-talk stays available on Ctrl+Win.
            push_to_talk: "Ctrl+Win".into(),
            hands_free: "RAlt".into(),
            paste_last: "Shift+LAlt+Z".into(),
            quick_history: "Shift+LAlt+H".into(),
            tap_toggles_hands_free: true,
            tap_ms: 280,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    /// Device name as reported by the OS. None = system default.
    pub device_name: Option<String>,
    /// Microphones the user chose before, the latest first (0.9.25). When the
    /// chosen one is not plugged in, the first one here that is gets used
    /// instead of the Windows default.
    pub device_order: Vec<String>,
    /// Microphones the user said no to when asked about a new one: never
    /// asked about again, never used on their own.
    pub device_declined: Vec<String>,
    /// Keep the microphone stream open so the first syllable is never clipped.
    pub keep_stream_warm: bool,
    pub preroll_ms: u64,
    /// Recordings with less speech than this are rejected as empty.
    pub min_speech_ms: u64,
    /// Length of one part of a dictation. In hands-free mode the words so far
    /// are written at this point and the recording carries on by itself; a
    /// held key stops here instead, because twenty minutes of holding is a
    /// stuck key far more often than a speech.
    pub max_recording_seconds: u64,
    /// Turn the music or video that plays down to 15% of its volume while the
    /// user speaks, and fade it back up after (`media`, 0.9.25).
    pub duck_media: bool,
    /// When the chosen microphone sends only silence, move this recording to
    /// another real one (0.9.25). The choice in the settings stays as it was.
    pub switch_dead_mic: bool,
    /// Say so after a dictation whose sound was too noisy to read well
    /// (0.9.25).
    pub warn_poor_audio: bool,
}

/// Twenty minutes, Lu's choice on 4 November 2026.
/// The current "What's new" window (0.9.23: cleaning disk space; "app-mic",
/// dictating through the Claude and Codex microphones, before it). A new id
/// shows the window once to everyone who updates. Kept equal to
/// `WHATS_NEW_ID` in src/whatsNewRule.ts.
pub const WHATS_NEW_ID: &str = "disk-clean";

pub const DEFAULT_PART_SECONDS: u64 = 1200;
/// The default before that. Every saved file carries the number, so a user who
/// never touched it would have kept the old ten minutes for ever.
const OLD_DEFAULT_PART_SECONDS: u64 = 600;

impl AudioSettings {
    /// Moves a saved file still on the old default to the new one. A value the
    /// user chose by hand is left alone.
    fn lift_old_default(&mut self) {
        if self.max_recording_seconds == OLD_DEFAULT_PART_SECONDS {
            self.max_recording_seconds = DEFAULT_PART_SECONDS;
        }
    }
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            device_name: None,
            device_order: Vec::new(),
            device_declined: Vec::new(),
            keep_stream_warm: true,
            preroll_ms: 350,
            min_speech_ms: 200,
            max_recording_seconds: DEFAULT_PART_SECONDS,
            duck_media: true,
            switch_dead_mic: true,
            warn_poor_audio: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AsrSettings {
    /// "whisper_local" or "openai_compatible"
    pub provider: String,
    pub model_id: String,
    pub use_gpu: bool,
    pub vad: bool,
    pub threads: u32,
    pub beam_size: u32,
    pub hints_from_dictionary: bool,
    /// Max number of dictionary terms to send as a recognition hint.
    pub max_hint_terms: usize,
    /// Transcribe finished phrases during pauses while the key is still held,
    /// so only the last phrase remains when the key is released.
    pub segment_while_speaking: bool,
    /// "auto", "vulkan" (any graphics card), "cuda" (NVIDIA) or "cpu".
    pub backend: String,
    pub openai_base_url: String,
    pub openai_model: String,
    /// In the Claude and Codex desktop apps, the dictation shortcut presses the
    /// app's own microphone button instead of recording here. Off by default.
    pub app_mic: bool,
}

impl Default for AsrSettings {
    fn default() -> Self {
        Self {
            provider: "whisper_local".into(),
            model_id: "large-v3-q5_0".into(),
            use_gpu: true,
            vad: true,
            threads: 8,
            // 3 instead of 5: same accuracy on the corpus, about 6% faster.
            beam_size: 3,
            hints_from_dictionary: true,
            max_hint_terms: 40,
            segment_while_speaking: true,
            backend: "auto".into(),
            openai_base_url: "https://api.openai.com/v1".into(),
            openai_model: "whisper-1".into(),
            app_mic: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CleanupSettings {
    pub intensity: CleanupIntensity,
    pub remove_fillers: bool,
    pub resolve_self_corrections: bool,
    pub auto_punctuate: bool,
    pub auto_capitalize: bool,
    pub llm_enabled: bool,
    pub llm_model_path: Option<String>,
    pub cloud_cleanup_enabled: bool,
    /// Add a question mark when the voice rises at the end of a phrase that
    /// has no question word. Tuned on the developer's voice; can misfire.
    pub intonation_questions: bool,
    /// "Πρώτον..., δεύτερον..." becomes a numbered list, one item a line
    /// (`cleanup::lists`, 0.9.25).
    pub spoken_lists: bool,
}

impl Default for CleanupSettings {
    fn default() -> Self {
        Self {
            intensity: CleanupIntensity::Normal,
            remove_fillers: true,
            resolve_self_corrections: true,
            auto_punctuate: true,
            auto_capitalize: true,
            llm_enabled: false,
            llm_model_path: None,
            cloud_cleanup_enabled: false,
            intonation_questions: true,
            spoken_lists: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct InsertionSettings {
    pub method: InsertionMethod,
    pub restore_clipboard: bool,
    /// Milliseconds to wait after the paste keystroke before restoring the clipboard.
    pub paste_settle_ms: u64,
    /// Add a trailing space after inserted text (useful for chat apps).
    pub trailing_space: bool,
    /// Open the notepad window when the words could not reach their target.
    /// On by default, because a first tester lost a whole dictation to the
    /// clipboard without knowing it on 7 September 2026. Off for anyone who
    /// finds a window appearing mid-work more disruptive than the loss, which
    /// Lu did the same evening: the clipboard alone is then the fallback.
    #[serde(default = "yes")]
    pub notepad_when_lost: bool,
    /// "Press enter" said at the end of a dictation is taken off the text and
    /// Enter is pressed after the paste (0.9.25). On by default, because the
    /// phrase is only read at the very end of what was said.
    #[serde(default = "yes")]
    pub voice_enter: bool,
    /// "Νέο μήνυμα" said apart from the sentence splits the dictation into
    /// messages sent one by one, with Enter between them (0.9.25).
    #[serde(default = "yes")]
    pub voice_new_message: bool,
}

fn yes() -> bool {
    true
}

impl Default for InsertionSettings {
    fn default() -> Self {
        Self {
            method: InsertionMethod::Auto,
            restore_clipboard: true,
            // Measured 2026-09-05: Electron and Chromium read the clipboard once,
            // 2 to 3 ms after Ctrl+V. 60 ms of quiet is plenty; 180 was dead time.
            paste_settle_ms: 60,
            trailing_space: true,
            notepad_when_lost: true,
            voice_enter: true,
            voice_new_message: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlaySettings {
    pub position: OverlayPosition,
    pub custom_x: i32,
    pub custom_y: i32,
    pub monitor_name: Option<String>,
    /// Hide the pill completely while idle (it appears on hotkey press).
    pub hide_when_idle: bool,
    pub scale: f32,
    /// "full" (state text and waveform) or "minimal" (one coloured dot).
    pub style: String,
    /// For `OverlayPosition::Docked`: "bottom", "top", "left" or "right".
    pub dock_edge: String,
    /// For `OverlayPosition::Docked`: 0.0 is the start of the edge (left, or
    /// top), 1.0 the end. A fraction, so the same setting lands in the same
    /// place on a screen of a different size.
    pub dock_along: f32,
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            position: OverlayPosition::BottomCenter,
            custom_x: 0,
            custom_y: 0,
            monitor_name: None,
            hide_when_idle: true,
            scale: 1.0,
            style: "full".into(),
            dock_edge: "bottom".into(),
            dock_along: 0.5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacySettings {
    pub keep_history: bool,
    /// None = keep forever.
    pub retention_days: Option<u32>,
    pub keep_audio: bool,
    pub context_awareness: bool,
    pub learning_enabled: bool,
    pub learn_from_edits: bool,
    pub redact_logs: bool,
    /// The fixed door on 127.0.0.1 for the user's own programs (local_api).
    /// Off unless they turn it on.
    pub local_api: bool,
    pub local_api_port: u16,
    /// The corrections in the Dictionary are sent to the maker, so the ones
    /// useful to everyone can go into a later version (`sharing.rs`). On from
    /// the start, with a switch in Settings under Privacy (the maker's
    /// decision, 1 October 2026: the app is free and the corrections are what
    /// it asks back).
    pub share_dictionary: bool,
    /// The user set the switch themselves. Until then the default applies;
    /// after it, their choice is never changed for them. (The name is from
    /// the first design, which put a question.)
    pub share_dictionary_asked: bool,
    /// A random number made up for this install. It keeps one install's
    /// batches together so "delete what I sent" can find them.
    pub share_install_id: String,
}

impl PrivacySettings {
    /// Puts sharing where it belongs at startup: on for everyone who has not
    /// set the switch themselves, with an id to send under. Returns whether
    /// anything changed, so the caller knows to save.
    pub fn settle_sharing(&mut self) -> bool {
        let before = (self.share_dictionary, self.share_install_id.clone());
        if !self.share_dictionary_asked {
            self.share_dictionary = true;
        }
        if self.share_dictionary && self.share_install_id.is_empty() {
            self.share_install_id = crate::sharing::new_install_id();
        }
        before != (self.share_dictionary, self.share_install_id.clone())
    }

    /// The privacy part of the file could not be read, so a switch the user
    /// turned off may be among what was lost. Sharing stays off, and it stays
    /// off after the next save too: written as the user's own choice, so the
    /// default cannot switch it back on at a later start (review, 3 October
    /// 2026: any save, even moving the pill, used to write "never asked").
    pub fn hold_sharing_unknown(&mut self) {
        self.share_dictionary = false;
        self.share_dictionary_asked = true;
    }

    /// The share fields read like a first start although a version that
    /// shares already ran here. 0.9.13 drops the fields it does not know when
    /// it saves, so going back to it and updating again switched sharing on
    /// with a fresh id, over a switch the user had turned off (review,
    /// 3 October 2026). The database remembers: schema v2 came with sharing,
    /// and 0.9.13 leaves a newer schema as it is.
    pub fn share_choice_lost(&self, db_schema: Option<i64>) -> bool {
        !self.share_dictionary_asked && self.share_install_id.is_empty() && db_schema.is_some_and(|v| v >= 2)
    }
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            keep_history: true,
            retention_days: None,
            keep_audio: false,
            context_awareness: false,
            learning_enabled: true,
            learn_from_edits: false,
            redact_logs: true,
            local_api: false,
            local_api_port: crate::local_api::DEFAULT_PORT,
            share_dictionary: true,
            share_dictionary_asked: false,
            share_install_id: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralSettings {
    /// "el" or "en"
    pub ui_language: String,
    /// "system", "dark", "light"
    pub theme: String,
    /// The dark look: "carbon" (depth, the default since 0.9.11) or "classic"
    /// (the flat black of 0.9.10 and before). Light theme ignores it.
    pub skin: String,
    pub autostart: bool,
    pub first_run_done: bool,
    /// The user said which language they speak on the first screen (0.9.14).
    /// Until then the dictation language is only what Windows suggested.
    #[serde(default)]
    pub language_confirmed: bool,
    pub play_sounds: bool,
    /// The machine was inspected once and threads/model/backend were set from it.
    pub machine_profiled: bool,
    /// Hidden developer mode: records every event to the journal and shows the
    /// Debug panel in Diagnostics. Turned on by clicking the Diagnostics title
    /// five times; nothing in the normal interface mentions it.
    #[serde(default)]
    pub debug_mode: bool,
    /// The user chose the graphics-card switch or the acceleration themselves.
    /// Until they do, the app is allowed to correct a machine that ended up on
    /// the processor while a usable card sits in it, which is what happened to
    /// the first AMD tester on 7 September 2026.
    #[serde(default)]
    pub gpu_choice_by_user: bool,
    /// The user pressed the "Rate us on GitHub" card in the menu (0.9.14).
    /// GitHub tells no program who starred a project, so the press is the
    /// only sign there is. Set by its own command only, and from then on the
    /// card stays away.
    #[serde(default)]
    pub rated_on_github: bool,
    /// The user pressed the thumbs up on the "Do you like FU Flow?" card
    /// (0.9.19). Set by `send_like` only, after the server counted it.
    #[serde(default)]
    pub liked_app: bool,
    /// The random number the thumbs up is counted under. Made when the button
    /// is first pressed and kept, so a retry after a dropped connection is
    /// still one vote. Nothing else about the user goes with it.
    #[serde(default)]
    pub like_id: String,
    /// Which "What's new" window the user has dealt with: `WHATS_NEW_ID` once
    /// they pressed its button or ticked "Do not show again", the same id with
    /// `~shown` after the app brought it to the front once by itself. Empty on
    /// an install that updated from a version without it.
    #[serde(default)]
    pub whats_new_seen: String,
    /// The user said "No, thanks" to the line that offers the light model on a
    /// machine without a graphics card worth using. Set by its own command only.
    #[serde(default)]
    pub light_model_declined: bool,
    /// Startup has once moved a thread count the app itself had chosen to the
    /// one that leaves a core free for the microphone (12 October 2026). A count
    /// the user typed in later stays theirs.
    #[serde(default)]
    pub threads_spare_core: bool,
    /// The speech engine has been ready at least once on this machine, or
    /// there is a dictation in History from before this was kept. Until then a
    /// failure means the app never worked here at all, and the app may change
    /// the model on its own (decided 14 October 2026).
    #[serde(default)]
    pub engine_ever_ready: bool,
    /// The graphics card that failed to start the engine on a machine where it
    /// never worked, so "auto" stops trying it on every start. Cleared when the
    /// best card changes. A backend the user picked by name still uses it.
    #[serde(default)]
    pub gpu_failed_card: String,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            ui_language: "en".into(),
            theme: "dark".into(),
            skin: "carbon".into(),
            autostart: false,
            first_run_done: false,
            language_confirmed: false,
            play_sounds: true,
            machine_profiled: false,
            debug_mode: false,
            gpu_choice_by_user: false,
            rated_on_github: false,
            liked_app: false,
            like_id: String::new(),
            // A new install has nothing to catch up on: it starts with the
            // current window already seen. An older settings file lacks the
            // field and reads it as empty, so an update does show it.
            whats_new_seen: WHATS_NEW_ID.into(),
            light_model_declined: false,
            threads_spare_core: false,
            engine_ever_ready: false,
            gpu_failed_card: String::new(),
        }
    }
}

/// The ready-made dictionary for the user's language (`packs.rs`). Changed by
/// its own commands only, like the sharing switch.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default)]
pub struct PackSettings {
    /// The user said yes. Until then nothing is downloaded; after it, a newer
    /// version is taken in quietly about once a day.
    pub enabled: bool,
    /// The question on the first screen was answered, yes or "not now".
    pub asked: bool,
    /// The pack that is in the Dictionary ("el", "all") and its version.
    pub language: String,
    pub version: u64,
    /// A newer version the daily check took in on its own. The first screen
    /// shows one line about it until the user presses OK.
    pub notice: Option<PackNotice>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default)]
pub struct PackNotice {
    pub version: u64,
    pub added: usize,
    pub updated: usize,
    pub withdrawn: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub general: GeneralSettings,
    pub hotkeys: HotkeySettings,
    pub audio: AudioSettings,
    pub language: LanguageModeSetting,
    pub asr: AsrSettings,
    pub cleanup: CleanupSettings,
    pub insertion: InsertionSettings,
    pub overlay: OverlaySettings,
    pub privacy: PrivacySettings,
    pub packs: PackSettings,
}

/// Set when settings.json exists but could not be read at all this run.
static READ_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// True when this run started from defaults because the file would not open.
/// The startup save checks it, so the defaults never land on top of the real
/// file (audit, 11 September 2026).
pub fn read_failed() -> bool {
    READ_FAILED.load(std::sync::atomic::Ordering::SeqCst)
}

/// Set when the privacy part of settings.json could not be read this run, so
/// its switches came back as defaults.
static PRIVACY_UNREAD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// True when the user's privacy choices are unknown this run: the file would
/// not open, or its privacy part was damaged. A switch they turned off may be
/// among them, so nothing that depends on a default being "on" may run.
pub fn privacy_choices_unknown() -> bool {
    read_failed() || PRIVACY_UNREAD.load(std::sync::atomic::Ordering::SeqCst)
}

impl Settings {
    /// The language the ready-made dictionary is picked by: the user's own
    /// once they have said it (or finished setup before the question
    /// existed), and nobody's until then, so a guess from Windows never puts
    /// one language's corrections into another speaker's Dictionary.
    pub fn starter_language(&self) -> &str {
        if self.general.language_confirmed || self.general.first_run_done {
            self.language.own_code()
        } else {
            ""
        }
    }

    /// Settings captured when the speech provider is constructed.
    pub fn engine_changed_from(&self, old: &Self) -> bool {
        self.asr.model_id != old.asr.model_id
            || self.asr.provider != old.asr.provider
            || self.asr.use_gpu != old.asr.use_gpu
            || self.asr.backend != old.asr.backend
            || self.asr.vad != old.asr.vad
            || self.asr.threads != old.asr.threads
            || self.asr.openai_base_url != old.asr.openai_base_url
            || self.asr.openai_model != old.asr.openai_model
    }

    pub fn load(path: &Path) -> Self {
        // Another program holding the file for a moment (antivirus, a backup or
        // sync tool) fails the read with a sharing error. Any error used to
        // mean defaults, and the startup save then wrote those defaults over
        // the user's real choices. Wait the moment out first.
        let mut last_err = None;
        for attempt in 0..5u64 {
            match std::fs::read(path) {
                Ok(bytes) => {
                    // A file saved as ANSI by an editor is not UTF-8. Every
                    // readable choice in it is kept.
                    let text = String::from_utf8(bytes).unwrap_or_else(|e| {
                        tracing::warn!("settings.json is not UTF-8; reading what can be read");
                        String::from_utf8_lossy(e.as_bytes()).into_owned()
                    });
                    return Self::parse(path, &text);
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Settings::default(),
                Err(e) => {
                    last_err = Some(e);
                    std::thread::sleep(std::time::Duration::from_millis(100 * (attempt + 1)));
                }
            }
        }
        tracing::warn!("settings.json could not be opened ({:?}); running on defaults and leaving the file as it is", last_err);
        let _ = std::fs::copy(path, path.with_extension("json.unread.bak"));
        READ_FAILED.store(true, std::sync::atomic::Ordering::SeqCst);
        Settings::default()
    }

    fn parse(path: &Path, text: &str) -> Self {
        // Notepad and PowerShell write UTF-8 with a byte-order mark, which
        // serde_json rejects as "expected value at line 1 column 1".
        let text = text.trim_start_matches('\u{feff}');
        let mut s = match serde_json::from_str::<Settings>(text) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!("settings.json has something the app cannot read ({e}); keeping every part that still makes sense");
                let _ = std::fs::copy(path, path.with_extension("json.bak"));
                Settings::salvage(text)
            }
        };
        s.audio.lift_old_default();
        s
    }

    /// Read the file one section at a time, keeping everything that still works.
    ///
    /// A single word the app does not recognise, a hand edit gone wrong or a
    /// setting removed by a later version used to fail the whole file, and the
    /// user came back to a program that had forgotten their shortcut, their
    /// language, their microphone and everything else they had ever chosen.
    /// Now only the part that is actually broken goes back to its default.
    fn salvage(text: &str) -> Self {
        let unread = || PRIVACY_UNREAD.store(true, std::sync::atomic::Ordering::SeqCst);
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
            tracing::warn!("settings.json is not readable as a file at all; starting from the defaults");
            unread();
            return Settings::default();
        };
        let Some(obj) = value.as_object() else {
            unread();
            return Settings::default();
        };
        let mut out = Settings::default();
        macro_rules! part {
            ($name:literal, $field:ident) => {
                if let Some(v) = obj.get($name) {
                    match serde_json::from_value(v.clone()) {
                        Ok(parsed) => out.$field = parsed,
                        Err(e) => tracing::warn!("the {} settings could not be read ({e}); that part went back to its defaults", $name),
                    }
                }
            };
        }
        part!("general", general);
        part!("hotkeys", hotkeys);
        part!("audio", audio);
        part!("language", language);
        part!("asr", asr);
        part!("cleanup", cleanup);
        part!("insertion", insertion);
        part!("overlay", overlay);
        part!("packs", packs);
        if let Some(v) = obj.get("privacy") {
            match serde_json::from_value(v.clone()) {
                Ok(parsed) => out.privacy = parsed,
                Err(e) => {
                    tracing::warn!("the privacy settings could not be read ({e}); that part went back to its defaults");
                    unread();
                }
            }
        }
        out
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        {
            // On the disk before the rename, so a power cut cannot leave an
            // empty settings.json behind a successful-looking save.
            use std::io::Write;
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(serde_json::to_string_pretty(self)?.as_bytes())?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file saved with the old ten-minute default moves to twenty; a length
    /// set by hand stays as it was, and a new install starts on twenty.
    #[test]
    fn the_old_ten_minute_limit_becomes_twenty() {
        let path = std::path::Path::new("unused.json");
        let old = Settings::parse(path, r#"{"audio":{"max_recording_seconds":600}}"#);
        assert_eq!(old.audio.max_recording_seconds, 1200);
        let chosen = Settings::parse(path, r#"{"audio":{"max_recording_seconds":300}}"#);
        assert_eq!(chosen.audio.max_recording_seconds, 300);
        assert_eq!(Settings::default().audio.max_recording_seconds, 1200);
    }

    /// A settings file from 0.9.10 has no skin, so the update lands on Carbon;
    /// someone who picked Classic keeps it.
    #[test]
    fn an_older_settings_file_gets_the_carbon_skin() {
        let old: GeneralSettings = serde_json::from_str(r#"{"ui_language":"el","theme":"dark"}"#).unwrap();
        assert_eq!(old.skin, "carbon");
        let chosen: GeneralSettings = serde_json::from_str(r#"{"theme":"dark","skin":"classic"}"#).unwrap();
        assert_eq!(chosen.skin, "classic");
    }

    /// A settings file from before 0.9.14 shows the GitHub card; one that
    /// recorded the press keeps it away after the update.
    #[test]
    fn the_github_card_shows_until_it_was_pressed() {
        let old: GeneralSettings = serde_json::from_str(r#"{"ui_language":"el","theme":"dark"}"#).unwrap();
        assert!(!old.rated_on_github);
        let rated: GeneralSettings = serde_json::from_str(r#"{"theme":"dark","rated_on_github":true}"#).unwrap();
        assert!(rated.rated_on_github);
    }

    /// "What's new" shows after an update and never on a new install: a file
    /// from before 0.9.19 reads the field as empty, a fresh start has it seen.
    #[test]
    fn whats_new_shows_after_an_update_only() {
        let old: GeneralSettings = serde_json::from_str(r#"{"ui_language":"el","theme":"dark","first_run_done":true}"#).unwrap();
        assert_eq!(old.whats_new_seen, "");
        assert_eq!(Settings::default().general.whats_new_seen, WHATS_NEW_ID);
    }

    /// A file an editor saved as ANSI is not UTF-8. It used to count as
    /// unreadable and every choice went back to its default.
    #[test]
    fn a_file_that_is_not_utf8_keeps_its_choices() {
        let dir = std::env::temp_dir().join(format!("fyf-settings-ansi-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let mut s = Settings::default();
        s.hotkeys.hands_free = "F13".into();
        s.general.ui_language = "el".into();
        let mut bytes = serde_json::to_vec(&s).unwrap();
        // Replace the "F13" value with "F13\xE9": one Latin-1 byte, invalid UTF-8.
        let pos = bytes.windows(5).position(|w| w == b"\"F13\"").unwrap();
        bytes.insert(pos + 4, 0xE9);
        std::fs::write(&path, &bytes).unwrap();
        let got = Settings::load(&path);
        assert_eq!(got.general.ui_language, "el", "the rest of the file survived");
        assert!(!read_failed());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One word the app does not know must not cost the user everything else
    /// they ever set. Before this, a single bad value reset the shortcut, the
    /// language, the microphone and every other choice at once.
    #[test]
    fn a_broken_section_does_not_take_the_others_with_it() {
        let text = r#"{
            "general": { "ui_language": "en" },
            "hotkeys": { "push_to_talk": "Mouse4" },
            "audio": { "preroll_ms": "not a number" },
            "insertion": { "paste_settle_ms": 120 }
        }"#;
        // The whole file cannot be read, which is the case that used to wipe everything.
        assert!(serde_json::from_str::<Settings>(text).is_err(), "this file must be the broken kind");

        let s = Settings::salvage(text);
        assert_eq!(s.general.ui_language, "en", "the language survives");
        assert_eq!(s.hotkeys.push_to_talk, "Mouse4", "the shortcut survives");
        assert_eq!(s.insertion.paste_settle_ms, 120, "the paste setting survives");
        assert_eq!(
            s.audio.preroll_ms,
            Settings::default().audio.preroll_ms,
            "only the broken part goes back to its default"
        );
    }

    #[test]
    fn a_greek_dictation_ending_in_english_stays_greek() {
        // The engine's verdict describes the last piece only.
        let multi = LanguageModeSetting { mode: LanguageMode::Multi, primary: "el".into() };
        assert_eq!(multi.effective(Some("en"), "Στείλε το στον Γιάννη και πες του ότι είναι έτοιμο. Okay, thanks."), "el");
        assert_eq!(multi.effective(Some("el"), "Send it to John, okay."), "en");
        let ru = LanguageModeSetting { mode: LanguageMode::Multi, primary: "ru".into() };
        assert_eq!(ru.effective(Some("en"), "Отправь это Ивану, он ждёт. Okay."), "ru");
        // a Latin alphabet cannot tell German from English, so the verdict stands
        let de = LanguageModeSetting { mode: LanguageMode::Multi, primary: "de".into() };
        assert_eq!(de.effective(Some("en"), "Okay, thanks."), "en");
        assert_eq!(de.effective(Some("de"), "Schick es an Hans."), "de");
    }

    #[test]
    fn cloud_connection_changes_reconfigure_the_engine() {
        let mut old = Settings::default();
        old.asr.provider = "openai_compatible".into();
        let mut next = old.clone();
        next.asr.openai_base_url = "http://localhost:8080/v1".into();
        assert!(next.engine_changed_from(&old));
        next = old.clone();
        next.asr.openai_model = "new-transcription-model".into();
        assert!(next.engine_changed_from(&old));
        assert!(!old.engine_changed_from(&old));
        next = old.clone();
        next.general.theme = "light".into();
        assert!(!next.engine_changed_from(&old));
    }

    #[test]
    fn the_language_things_are_handed_out_by() {
        let mut l = LanguageModeSetting::default();
        assert_eq!(l.own_code(), "el");
        l.mode = LanguageMode::English;
        assert_eq!(l.own_code(), "en", "English alone, though primary still holds the default");
        l.mode = LanguageMode::Auto;
        assert_eq!(l.own_code(), "", "nobody told us, so nothing that is for one language");
        l.mode = LanguageMode::Primary;
        l.primary = "de".into();
        assert_eq!(l.own_code(), "de");
    }

    #[test]
    fn built_in_corrections_wait_for_the_language_to_be_said() {
        let mut s = Settings::default();
        assert_eq!(s.starter_language(), "", "a fresh install: Windows only suggested");
        s.general.language_confirmed = true;
        assert_eq!(s.starter_language(), "el");
        // an install from before the question existed has finished setup
        let mut old = Settings::default();
        old.general.first_run_done = true;
        old.language.mode = LanguageMode::English;
        assert_eq!(old.starter_language(), "en");
    }

    #[test]
    fn defaults_round_trip() {
        let s = Settings::default();
        let json = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.hotkeys.hands_free, "RAlt", "the toggle key is the right Alt");
        assert_eq!(back.hotkeys.push_to_talk, "Ctrl+Win");
        assert_eq!(back.language.mode, LanguageMode::Multi);
        assert!(back.asr.segment_while_speaking);
        assert_eq!(back.general.ui_language, "en");
    }

    #[test]
    fn partial_file_gets_defaults() {
        let back: Settings = serde_json::from_str(r#"{"general":{"ui_language":"en"}}"#).unwrap();
        assert_eq!(back.general.ui_language, "en");
        assert!(back.audio.keep_stream_warm);
    }

    /// 4 October 2026: going back to 0.9.13 and updating again switched
    /// sharing on with a new id. The database tells a lost choice from a
    /// first start.
    #[test]
    fn a_share_choice_lost_to_an_older_version_is_held_off() {
        // someone who shares, as the app saved it: nothing changes
        let mut sharing = PrivacySettings::default();
        sharing.settle_sharing();
        sharing.share_dictionary_asked = true;
        assert!(!sharing.share_choice_lost(Some(3)));
        let before = (sharing.share_dictionary, sharing.share_install_id.clone());
        assert!(!sharing.settle_sharing(), "a start changes nothing for them");
        assert_eq!(before, (sharing.share_dictionary, sharing.share_install_id.clone()));
        // a 0.9.14 user who never touched the switch keeps their id
        let mut quiet = PrivacySettings::default();
        quiet.settle_sharing();
        assert!(!quiet.share_choice_lost(Some(3)));
        // first start: no database yet, or the one 0.9.13 left (schema v1)
        let fresh = PrivacySettings::default();
        assert!(!fresh.share_choice_lost(None));
        assert!(!fresh.share_choice_lost(Some(1)));
        // 0.9.13 saved over the fields, the database had been opened by 0.9.14
        let mut lost = PrivacySettings::default();
        assert!(lost.share_choice_lost(Some(3)));
        lost.hold_sharing_unknown();
        assert!(!lost.share_dictionary);
        assert!(!lost.share_choice_lost(Some(3)), "held once, then it is the user's choice");
        assert!(!lost.settle_sharing(), "and a later start leaves it off");
        assert!(!lost.share_dictionary);
    }

    /// Settings saved before 0.9.26 know nothing of the quick history. They
    /// get its shortcut, and an empty one the user chose stays empty.
    #[test]
    fn older_settings_get_the_quick_history_shortcut() {
        let old: HotkeySettings = serde_json::from_str(r#"{"push_to_talk":"F9","paste_last":""}"#).unwrap();
        assert_eq!((old.push_to_talk.as_str(), old.paste_last.as_str()), ("F9", ""));
        let chord = |t: &str| crate::hotkey::Chord::parse(t).unwrap().keys;
        let d = HotkeySettings::default();
        assert_eq!(old.quick_history, d.quick_history);
        for other in [&d.push_to_talk, &d.hands_free, &d.paste_last] {
            assert_ne!(chord(&d.quick_history), chord(other));
        }
        let off: HotkeySettings = serde_json::from_str(r#"{"quick_history":""}"#).unwrap();
        assert!(off.quick_history.is_empty());
    }
}
