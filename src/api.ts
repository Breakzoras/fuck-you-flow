import { invoke } from "@tauri-apps/api/core";

// "primary" is the user's own language (settings.language.primary); older
// settings files say "greek" and the backend reads that as the same thing.
export type LanguageMode = "primary" | "english" | "auto" | "multi";
export type CleanupIntensity = "off" | "light" | "normal" | "strong";
export type InsertionMethod = "auto" | "paste" | "type" | "copy_only";
export type OverlayPosition = "bottom_center" | "top_center" | "bottom_right" | "bottom_left" | "custom" | "docked";

// The languages a person can pick as their own, in the language itself. Must
// match `languages::CHOICES` in the backend, which rejects anything else.
export const LANGUAGE_CHOICES: { code: string; name: string }[] = [
  { code: "el", name: "Ελληνικά" }, { code: "en", name: "English" }, { code: "de", name: "Deutsch" }, { code: "fr", name: "Français" },
  { code: "es", name: "Español" }, { code: "it", name: "Italiano" }, { code: "pt", name: "Português" }, { code: "nl", name: "Nederlands" },
  { code: "sv", name: "Svenska" }, { code: "da", name: "Dansk" }, { code: "no", name: "Norsk" }, { code: "fi", name: "Suomi" },
  { code: "pl", name: "Polski" }, { code: "cs", name: "Čeština" }, { code: "sk", name: "Slovenčina" }, { code: "hu", name: "Magyar" },
  { code: "ro", name: "Română" }, { code: "bg", name: "Български" }, { code: "sr", name: "Српски" }, { code: "hr", name: "Hrvatski" },
  { code: "uk", name: "Українська" }, { code: "ru", name: "Русский" }, { code: "tr", name: "Türkçe" }, { code: "ar", name: "العربية" },
  { code: "he", name: "עברית" }, { code: "hi", name: "हिन्दी" }, { code: "id", name: "Bahasa Indonesia" }, { code: "ms", name: "Bahasa Melayu" },
  { code: "vi", name: "Tiếng Việt" }, { code: "th", name: "ไทย" }, { code: "ja", name: "日本語" }, { code: "ko", name: "한국어" }, { code: "zh", name: "中文" },
];

export function languageName(code: string): string {
  return LANGUAGE_CHOICES.find((l) => l.code === code)?.name ?? code;
}

export interface Settings {
  general: { ui_language: string; theme: string; skin?: string; autostart: boolean; first_run_done: boolean; language_confirmed?: boolean; play_sounds: boolean; machine_profiled?: boolean; debug_mode?: boolean; rated_on_github?: boolean; liked_app?: boolean; whats_new_seen?: string };
  hotkeys: { push_to_talk: string; hands_free: string; paste_last: string; quick_history: string; tap_toggles_hands_free: boolean; tap_ms: number };
  audio: { device_name: string | null; device_order?: string[]; device_declined?: string[]; keep_stream_warm: boolean; preroll_ms: number; min_speech_ms: number; max_recording_seconds: number; duck_media?: boolean; switch_dead_mic?: boolean; warn_poor_audio?: boolean };
  language: { mode: LanguageMode; primary: string };
  asr: {
    provider: string; model_id: string; use_gpu: boolean; vad: boolean; threads: number; beam_size: number;
    hints_from_dictionary: boolean; max_hint_terms: number; openai_base_url: string; openai_model: string;
    segment_while_speaking?: boolean; backend?: string; app_mic?: boolean;
  };
  cleanup: {
    intensity: CleanupIntensity; remove_fillers: boolean; resolve_self_corrections: boolean; auto_punctuate: boolean;
    auto_capitalize: boolean; llm_enabled: boolean; llm_model_path: string | null; cloud_cleanup_enabled: boolean;
    intonation_questions?: boolean; spoken_lists?: boolean;
  };
  insertion: { method: InsertionMethod; restore_clipboard: boolean; paste_settle_ms: number; trailing_space: boolean; notepad_when_lost: boolean; voice_enter?: boolean; voice_new_message?: boolean };
  overlay: { position: OverlayPosition; custom_x: number; custom_y: number; monitor_name: string | null; hide_when_idle: boolean; scale: number; style: "full" | "minimal"; dock_edge: string; dock_along: number };
  privacy: {
    keep_history: boolean; retention_days: number | null; keep_audio: boolean; context_awareness: boolean;
    learning_enabled: boolean; learn_from_edits: boolean; redact_logs: boolean;
    local_api: boolean; local_api_port: number;
    share_dictionary?: boolean; share_dictionary_asked?: boolean; share_install_id?: string;
  };
  /** The ready-made dictionary for the user's language, downloaded per language. */
  packs?: { enabled: boolean; asked: boolean; language: string; version: number; notice?: PackNotice | null };
}

/** Which ready-made dictionary this user would get; empty language when none. */
export interface PackStatus { language: string; rules: number; version: number; online: boolean }
export interface PackApplied { added: number; updated: number; withdrawn: number }
/** A newer pack the daily check took in on its own, until the user has seen it. */
export interface PackNotice { version: number; added: number; updated: number; withdrawn: number }
/** The light model the first screen offers on a machine without a graphics card worth using. */
export interface LightOffer { model_id: string; display_name: string; size_bytes: number }

/** One Dictionary correction as it leaves the computer when sharing is on. */
export interface SharedRule { wrong: string; correct: string; language: string | null; match_mode: string }

/** The fixed door on 127.0.0.1 for the user's own programs. */
export interface LocalApiStatus { enabled: boolean; listening: boolean; port: number; error: string | null }

export interface HistoryEntry {
  id: string; created_at: string; raw_text: string; cleaned_text: string; final_text: string; language: string;
  detected_language: string | null; app_name: string | null; app_process: string | null; app_category: string | null;
  cleanup_mode: string; rules_applied: string[]; audio_ms: number; latency_ms: number; inference_ms: number;
  word_count: number; engine: string | null; model: string | null; insertion_method: string | null; status: string;
  audio_path: string | null; context_used: boolean; retried: boolean; undone: boolean; edited_text: string | null;
  /** The recording is still on disk, so it can be played and shown. */
  audio_kept: boolean;
}

export interface DictionaryRule {
  id: string; wrong: string; correct: string; match_mode: string; case_sensitive: boolean; language: string | null;
  app_scope: string | null; enabled: boolean; use_as_hint: boolean; source: string; created_at: string; updated_at: string;
  apply_count: number; last_applied_at: string | null;
}

/** Where another app's dictionary is read from: its own list on this computer, or a file. */
export type ImportFrom = "wispr" | { file: string };
/** What an import would add, and what it would leave out and why (dict_import.rs). */
export interface ImportPlan {
  add: DictionaryRule[]; same: number; conflicts: { wrong: string; theirs: string; ours: string; off: boolean }[];
  real_words: string[]; plain: number; snippets: number; off: number; unreadable: number;
}

export interface Snippet {
  id: string; trigger: string; expansion: string; enabled: boolean; created_at: string; updated_at: string;
  apply_count: number; last_applied_at: string | null;
}

export interface Suggestion {
  id: string; kind: string; wrong: string; correct: string; evidence_count: number; reason: string; status: string;
  created_at: string; updated_at: string;
}

export interface AppStyle {
  id: string; name: string; process_match: string; category: string; trailing_punctuation: boolean;
  capitalize_first: boolean; tone: string; enabled: boolean;
}

export interface DailyStat { day: string; dictations: number; words: number; audio_ms: number; corrections: number; retries: number; edits: number }

/// Milestones: computed on this PC from the daily counters and the history.
export interface LevelInfo {
  level: number; title: number; xp: number; xp_words: number; xp_days: number; xp_streak: number;
  need_this: number; need_next: number; active_days: number; current_streak: number; longest_streak: number;
  lifetime_words: number; lifetime_talk_min: number; first_day: string | null;
}
export interface MilestoneBadge { id: string; value: number; target: number; done: boolean }
export interface DayPoint { day: string; words: number; dictations: number }
export interface Reflect {
  period: string; start_day: string; end_day: string; days_span: number; since_first_use: boolean; active_days: number;
  enough_data: boolean; dictations: number; words: number; avg_words: number; speaking_min: number; wpm: number;
  time_saved_min: number; keystrokes: number; accents: number;
  fastest: { wpm: number; words: number; seconds: number; day: string; app: string | null } | null;
  p50_ms: number; p95_ms: number; inference_min: number; all_local: boolean;
  power_hour: number | null; power_hour_share: number; night_share: number; morning_share: number; by_hour: number[];
  best_day: DayPoint | null; top_weekday: number | null; weekend_share: number;
  longest_session: { minutes: number; dictations: number; day: string } | null;
  languages: [string, number][]; switches: number; top_app: { name: string | null; share: number } | null;
  ai_over_people: boolean; persona: string; apps: number;
  fillers: number; stutters: number; repeats: number; questions: number; greek_questions: number; self_corrections: number;
  dictionary_fixes: number; dictionary_top: [string, string, number] | null; untouched_share: number;
  prev_words: number | null; window_words: number; daily: DayPoint[];
}
export interface MilestonesView { level: LevelInfo; badges: MilestoneBadge[]; reflect: Reflect }

export interface StatsSummary {
  total_words: number; total_minutes: number; avg_wpm: number; dictations: number; corrections_applied: number;
  retries: number; edits: number; current_streak: number; longest_streak: number; time_saved_minutes: number;
  time_saved_formula: string; p50_latency_ms: number; p95_latency_ms: number; by_category: [string, number][];
  daily: DailyStat[];
}

export interface EngineInfo { status: "missing" | "starting" | "ready" | "failed" | "stopped"; provider: string; model_id: string; gpu: boolean; message: string | null; warm_ms: number | null; backend?: string }

export interface ModelStatus {
  id: string; file_name: string; display_name: string; url: string; sha256: string; size_bytes: number; vram_mb: number;
  ram_mb: number; greek_errors_pct: number | null; median_ms: number | null;
  languages_key: string; notes_key: string; recommended: boolean; installed: boolean; verified: boolean; path: string | null;
}

export interface GpuMemory { total_mb: number; used_mb: number; free_mb: number }

/// What the sidebar gauge draws. Every number is measured at the moment of the
/// call: a card with room in the morning can be full by the afternoon.
export interface GpuGaugeInfo {
  card: GpuMemory | null;
  model_id: string;
  model_name: string;
  needs_mb: number;
  greek_errors_pct: number | null;
  median_ms: number | null;
  on_card_mb: number | null;
  pushed_out_mb: number | null;
  state: "ok" | "tight" | "spilled";
  fits_instead: string | null;
  fits_instead_name: string | null;
}

/// Disk space the app no longer needs (storage.rs). Recordings and the reserve
/// model are reported but never counted as cleanable.
export interface StorageItem { key: string; kind: "model" | "old_program" | "upgrade_copy"; name: string; bytes: number }
export interface StorageReport {
  cleanable_bytes: number;
  items: StorageItem[];
  reserve_model: string | null;
  recordings_bytes: number;
  recordings_files: number;
  total_bytes: number;
  models_busy: boolean;
}
export interface CleanResult { freed_bytes: number; removed: number; failed: number }

export interface DeviceInfo { name: string; is_default: boolean }
export interface PipelineSnapshot { phase: "idle" | "recording" | "processing"; hands_free: boolean; last_error: string | null; last_transcript: string | null; mic_open: boolean; new_mic?: string | null }
export interface RuntimeStatus { installed: boolean; cuda_driver: boolean; vad_model: boolean; spec: { url: string; sha256: string; size_bytes: number; version: string } }
export interface DownloadProgress { id: string; received: number; total: number; phase: string; message: string | null }

/// What the update server says. `small_download` is false when the models are
/// still inside the install folder, which turns a 68 MB update into 1.6 GB.
export interface UpdateInfo {
  available: boolean; version: string; current: string;
  notes: string | null; date: string | null; small_download: boolean;
}

/// One modifier key event as the keyboard hook saw it (src-tauri/src/hotkey.rs).
export interface SeenKey { at_ms: number; key: string; down: boolean; injected: boolean }

/** A dictation cut short by a crash; its sound waits on disk (see spool.rs). */
export type Interrupted = { path: string; seconds: number; at: string };

export const api = {
  getSettings: () => invoke<Settings>("get_settings"),
  overlayPreview: () => invoke<void>("overlay_preview"),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  snapshot: () => invoke<PipelineSnapshot>("get_pipeline_snapshot"),
  toggle: () => invoke<void>("pipeline_toggle"),
  cancel: () => invoke<void>("pipeline_cancel"),
  retry: () => invoke<void>("pipeline_retry"),
  pasteLast: () => invoke<void>("paste_last"),
  pasteHistory: (id: string) => invoke<void>("paste_history", { id }),
  // A recording the user already has, turned into text. The picker is native
  // and lives in Rust, so no extra package is needed here.
  pickAudioFile: () => invoke<string | null>("pick_audio_file"),
  transcribeAudioFile: (path: string) => invoke<{ text: string; missed: number }>("transcribe_audio_file", { path }),
  interruptedRecordings: () => invoke<Interrupted[]>("interrupted_recordings"),
  discardInterrupted: (path: string) => invoke<void>("discard_interrupted", { path }),
  cancelAudioFile: () => invoke<void>("cancel_audio_file"),
  microphones: () => invoke<DeviceInfo[]>("list_microphones"),
  micLevel: () => invoke<{ level: number; open: boolean; alive: boolean; device: string | null }>("mic_level"),
  micTestOpen: () => invoke<number>("mic_test_open"),
  engineInfo: () => invoke<EngineInfo>("engine_info"),
  engineRestart: () => invoke<void>("engine_restart"),
  models: () => invoke<ModelStatus[]>("list_models"),
  runtimeStatus: () => invoke<RuntimeStatus>("runtime_status"),
  gpuGauge: () => invoke<GpuGaugeInfo>("gpu_gauge"),
  downloadModel: (id: string) => invoke<void>("download_model", { id }),
  installRuntime: () => invoke<void>("install_runtime"),
  removeModel: (id: string) => invoke<void>("remove_model", { id }),
  storageReport: () => invoke<StorageReport>("storage_report"),
  /** Deletes only the items named by `keys` (the ones the confirm box showed). */
  storageClean: (keys: string[]) => invoke<CleanResult>("storage_clean", { keys }),
  storageDeleteRecordings: () => invoke<CleanResult>("storage_delete_recordings"),
  verifyModel: (id: string) => invoke<boolean>("verify_model", { id }),
  setCloudKey: (key: string) => invoke<void>("set_cloud_api_key", { key }),
  hasCloudKey: () => invoke<boolean>("has_cloud_api_key"),
  history: (search?: string, limit = 200, offset = 0) => invoke<HistoryEntry[]>("list_history", { search, limit, offset }),
  /** The recording of one dictation as raw bytes, to play on the History page. */
  historyAudio: (id: string) => invoke<ArrayBuffer>("history_audio", { id }),
  revealHistoryAudio: (id: string) => invoke<void>("reveal_history_audio", { id }),
  deleteHistory: (id: string) => invoke<void>("delete_history", { id }),
  deleteAllHistory: () => invoke<void>("delete_all_history"),
  recleanHistory: (id: string) => invoke<HistoryEntry>("reclean_history", { id }),
  recordEdit: (id: string, edited: string) => invoke<Suggestion[]>("record_edit", { id, edited }),
  rules: () => invoke<DictionaryRule[]>("list_rules"),
  saveRule: (rule: DictionaryRule) => invoke<DictionaryRule>("save_rule", { rule }),
  deleteRule: (id: string) => invoke<void>("delete_rule", { id }),
  addRuleException: (ruleId: string, context: string) => invoke<void>("add_rule_exception", { ruleId, context }),
  testRules: (text: string) => invoke<{ text: string; applied: string[]; rule_ids: string[] }>("test_rules", { text }),
  importApps: () => invoke<string[]>("dictionary_import_apps"),
  importPick: () => invoke<string | null>("dictionary_import_pick"),
  importPreview: (from: ImportFrom) => invoke<ImportPlan>("dictionary_import_preview", { from }),
  importApply: (from: ImportFrom, shown: [string, string][]) => invoke<number>("dictionary_import_apply", { from, shown }),
  snippets: () => invoke<Snippet[]>("list_snippets"),
  saveSnippet: (snippet: Snippet) => invoke<Snippet>("save_snippet", { snippet }),
  deleteSnippet: (id: string) => invoke<void>("delete_snippet", { id }),
  suggestions: () => invoke<Suggestion[]>("list_suggestions"),
  resolveSuggestion: (id: string, action: "accept" | "dismiss" | "ignore") => invoke<void>("resolve_suggestion", { id, action }),
  acceptSuggestionAs: (id: string, wrong: string, correct: string) => invoke<void>("accept_suggestion_as", { id, wrong, correct }),
  deleteLearningData: () => invoke<void>("delete_learning_data"),
  appStyles: () => invoke<AppStyle[]>("list_app_styles"),
  saveAppStyle: (style: AppStyle) => invoke<AppStyle>("save_app_style", { style }),
  deleteAppStyle: (id: string) => invoke<void>("delete_app_style", { id }),
  stats: () => invoke<StatsSummary>("get_stats"),
  level: () => invoke<LevelInfo>("get_level"),
  milestones: (period: "7" | "30" | "all") => invoke<MilestonesView>("get_milestones", { period }),
  exportAll: () => invoke<string>("export_all_data"),
  deleteAll: () => invoke<void>("delete_all_data"),
  openDataFolder: () => invoke<void>("open_data_folder"),
  openLogsFolder: () => invoke<void>("open_logs_folder"),
  diagnostics: () => invoke<Record<string, unknown>>("diagnostics"),
  recentProblems: () => invoke<string[]>("recent_problems"),
  debugModeGet: () => invoke<boolean>("debug_mode_get"),
  debugModeSet: (on: boolean) => invoke<void>("debug_mode_set", { on }),
  debugEvents: (limit?: number) => invoke<string[]>("debug_events", { limit }),
  debugBundle: () => invoke<string>("debug_bundle"),
  reportPreview: () => invoke<string>("report_preview"),
  sendReport: (kind: "problem" | "idea", message: string, email: string, includeLog: boolean) =>
    invoke<string>("send_report", { kind, message, email, includeLog }),
  // Sharing Dictionary corrections: one question, then a switch in Settings.
  shareDictionaryPreview: () => invoke<SharedRule[]>("share_dictionary_preview"),
  shareDictionarySet: (on: boolean) => invoke<Settings>("share_dictionary_set", { on }),
  markRatedOnGithub: () => invoke<Settings>("mark_rated_on_github"),
  sendLike: () => invoke<{ count: number | null; test?: boolean }>("send_like"),
  whatsNewSeen: (version: string) => invoke<Settings>("whats_new_seen", { version }),
  shareDictionaryForget: () => invoke<Settings>("share_dictionary_forget"),
  packStatus: () => invoke<PackStatus>("pack_status"),
  packInstall: () => invoke<PackApplied>("pack_install"),
  packDecline: () => invoke<Settings>("pack_decline"),
  packNoticeSeen: () => invoke<Settings>("pack_notice_seen"),
  lightModelOffer: () => invoke<LightOffer | null>("light_model_offer"),
  lightModelAccept: () => invoke<Settings>("light_model_accept"),
  lightModelDecline: () => invoke<Settings>("light_model_decline"),
  packRemove: () => invoke<number>("pack_remove"),
  recentKeys: () => invoke<SeenKey[]>("recent_keys"),
  foregroundApp: () => invoke<Record<string, unknown>>("current_foreground_app"),
  recordShortcut: () => invoke<string>("record_shortcut"),
  // Updates: the check only asks, the install is a separate yes.
  appVersion: () => invoke<string>("app_version"),
  linuxInputStatus: () => invoke<{ linux: boolean; keyboard: boolean; virtual_keyboard: boolean }>("linux_input_status"),
  localApiStatus: () => invoke<LocalApiStatus>("local_api_status"),
  checkForUpdate: () => invoke<UpdateInfo>("check_for_update"),
  installUpdate: () => invoke<void>("install_update"),
  quit: () => invoke<void>("quit_app"),
};

export function emptyRule(): DictionaryRule {
  return { id: "", wrong: "", correct: "", match_mode: "whole_word", case_sensitive: false, language: null, app_scope: null, enabled: true, use_as_hint: true, source: "user", created_at: "", updated_at: "", apply_count: 0, last_applied_at: null };
}

export function emptySnippet(): Snippet {
  return { id: "", trigger: "", expansion: "", enabled: true, created_at: "", updated_at: "", apply_count: 0, last_applied_at: null };
}

export function emptyStyle(): AppStyle {
  return { id: "", name: "", process_match: "", category: "chat", trailing_punctuation: false, capitalize_first: true, tone: "neutral", enabled: true };
}

export function fmtBytes(n: number): string {
  if (n > 1e9) return (n / 1e9).toFixed(2) + " GB";
  if (n > 1e6) return (n / 1e6).toFixed(0) + " MB";
  return (n / 1e3).toFixed(0) + " KB";
}

export function fmtDate(iso: string, lang: string): string {
  try {
    return new Date(iso).toLocaleString(lang === "el" ? "el-GR" : "en-GB", { dateStyle: "medium", timeStyle: "short" });
  } catch {
    return iso;
  }
}

export function dayKey(iso: string, lang: string): string {
  try {
    return new Date(iso).toLocaleDateString(lang === "el" ? "el-GR" : "en-GB", { weekday: "long", day: "numeric", month: "long", year: "numeric" });
  } catch {
    return iso.slice(0, 10);
  }
}
