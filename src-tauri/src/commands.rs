//! Typed commands exposed to the React UI. The UI never touches audio, the
//! clipboard or model binaries directly.

use std::sync::Arc;

use tauri::{Emitter, Manager, State};

use crate::app::AppState;
use crate::db::{AppStyle, DictionaryRule, HistoryEntry, Snippet, StatsSummary, Suggestion};
use crate::pipeline::{PipelineMsg, PipelineSnapshot};
use crate::settings::Settings;

type R<T> = Result<T, String>;

fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

// ----- settings -----

#[tauri::command]
pub fn get_settings(state: State<'_, Arc<AppState>>) -> Settings {
    state.shared.settings.read().clone()
}

#[tauri::command]
pub async fn save_settings(app: tauri::AppHandle, state: State<'_, Arc<AppState>>, mut settings: Settings) -> R<Settings> {
    // Validate the shortcuts first. One bad one used to throw away the whole
    // save, including every change on every other tab, and the message named a
    // field the user could not see. It now says which shortcut and in a form the
    // interface can translate.
    for (name, chord) in [("push_to_talk", &settings.hotkeys.push_to_talk), ("hands_free", &settings.hotkeys.hands_free), ("paste_last", &settings.hotkeys.paste_last), ("quick_history", &settings.hotkeys.quick_history)] {
        if chord.trim().is_empty() {
            // An empty box means the user wants that shortcut switched off,
            // which is a decision, not a mistake.
            continue;
        }
        crate::hotkey::Chord::parse(chord).map_err(|err| format!("bad_shortcut|{name}|{err}"))?;
    }
    // Zero here means "delete everything older than zero days", which is
    // everything. The box on screen refuses it but the box is only HTML, and a
    // saved zero quietly emptied the whole history and its recordings on the
    // next start.
    // Below 1024 needs special rights on Linux and collides with system
    // services everywhere; the door goes back to its own number.
    if settings.privacy.local_api_port < 1024 {
        settings.privacy.local_api_port = crate::local_api::DEFAULT_PORT;
    }
    if settings.privacy.retention_days == Some(0) {
        tracing::warn!("retention of 0 days would erase the whole history; keeping 1");
        settings.privacy.retention_days = Some(1);
    }
    let old = state.shared.settings.read().clone();
    // A newly chosen microphone goes to the top of the list of earlier
    // choices, and the one before it stays right below as the fallback.
    if settings.audio.device_name != old.audio.device_name {
        crate::audio::remember_choice(&mut settings.audio, old.audio.device_name.as_deref());
    }
    // Once the user has touched the card switch or the acceleration, startup
    // stops correcting them: their choice outranks our hardware guess.
    let gpu_moved_by_user = old.asr.use_gpu != settings.asr.use_gpu || old.asr.backend != settings.asr.backend;
    if gpu_moved_by_user {
        settings.general.gpu_choice_by_user = true;
    }
    {
        // Sharing is switched by its own commands only. A settings page that
        // was opened before the switch moved would otherwise save its old copy
        // on top. The three fields are taken under the lock those commands
        // write under, so an answer given while this save was on its way stays.
        let mut current = state.shared.settings.write();
        settings.privacy.share_dictionary = current.privacy.share_dictionary;
        settings.privacy.share_dictionary_asked = current.privacy.share_dictionary_asked;
        settings.privacy.share_install_id = current.privacy.share_install_id.clone();
        // The same for the ready-made dictionary: its commands and its daily
        // check own these fields.
        settings.packs = current.packs.clone();
        // The GitHub card: once pressed, an older copy never brings it back.
        settings.general.rated_on_github |= current.general.rated_on_github;
        // The thumbs up and the "What's new" window: their own commands own them.
        settings.general.liked_app |= current.general.liked_app;
        settings.general.like_id = current.general.like_id.clone();
        settings.general.whats_new_seen = current.general.whats_new_seen.clone();
        // The same for the light-model line and the one-time thread move.
        settings.general.light_model_declined |= current.general.light_model_declined;
        settings.general.threads_spare_core |= current.general.threads_spare_core;
        // And the two the engine writes after a start: whether it ever worked
        // here, and which card failed. Picking a backend by hand clears the card.
        settings.general.engine_ever_ready |= current.general.engine_ever_ready;
        settings.general.gpu_failed_card = if gpu_moved_by_user { String::new() } else { current.general.gpu_failed_card.clone() };
        settings.save(&crate::paths::settings_file()).map_err(e)?;
        *current = settings.clone();
    }
    crate::app::apply_hotkeys(&settings);
    crate::logging::set_redaction(settings.privacy.redact_logs);
    crate::local_api::apply(state.shared.engine.clone(), settings.privacy.local_api, settings.privacy.local_api_port);
    let _ = state.shared.tx.send(PipelineMsg::SettingsChanged);
    // A new language of their own brings the ready-made dictionary for it,
    // for a user who said yes to it.
    if old.starter_language() != settings.starter_language() && settings.packs.enabled {
        let shared = state.shared.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(err) = crate::packs::check(&shared, false).await {
                tracing::info!("packs: not checked after the language change: {err}");
            }
        });
    }
    // `backend` belongs in this list: changing the acceleration on its own used
    // to leave the old engine running, so the setting looked ignored.
    if settings.engine_changed_from(&old) {
        let engine = state.shared.engine.clone();
        let s2 = settings.clone();
        let app2 = app.clone();
        tauri::async_runtime::spawn(async move { engine.apply(&app2, &s2).await });
    }
    if old.general.autostart != settings.general.autostart {
        if !crate::app::set_autostart(&app, settings.general.autostart) {
            // Nothing was written to Windows, so the switch goes back off and
            // the saved file follows it. Leaving it on promised a start that
            // was never going to happen.
            settings.general.autostart = false;
            let _ = settings.save(&crate::paths::settings_file());
            *state.shared.settings.write() = settings.clone();
            tracing::warn!("the startup switch was turned back off: this copy cannot claim it");
        }
    }
    if let Some(w) = app.get_webview_window("overlay") {
        crate::overlay::place(&w, &settings.overlay, 0);
    }
    Ok(settings)
}

#[tauri::command]
pub fn get_pipeline_snapshot(state: State<'_, Arc<AppState>>) -> PipelineSnapshot {
    state.shared.snapshot.lock().clone()
}

#[tauri::command]
pub fn pipeline_toggle(state: State<'_, Arc<AppState>>) {
    let _ = state.shared.tx.send(PipelineMsg::Toggle);
}

#[tauri::command]
pub fn pipeline_cancel(state: State<'_, Arc<AppState>>) {
    let _ = state.shared.tx.send(PipelineMsg::Cancel);
}

#[tauri::command]
pub fn pipeline_retry(state: State<'_, Arc<AppState>>) {
    let _ = state.shared.tx.send(PipelineMsg::Retry);
}

#[tauri::command]
pub fn paste_last(state: State<'_, Arc<AppState>>) {
    let _ = state.shared.tx.send(PipelineMsg::PasteLast);
}

#[tauri::command]
pub fn paste_history(state: State<'_, Arc<AppState>>, id: String) {
    let _ = state.shared.tx.send(PipelineMsg::PasteHistory(id));
}

/// The recent dictations for the quick history window.
#[tauri::command(async)]
pub fn quick_rows(state: State<'_, Arc<AppState>>) -> R<Vec<crate::db::QuickRow>> {
    state.shared.db.recent_texts(500).map_err(e)
}

/// Writes one of them into the window the list came up over.
#[tauri::command]
pub fn quick_paste(state: State<'_, Arc<AppState>>, id: String) {
    let _ = state.shared.tx.send(PipelineMsg::QuickPaste(id));
}

#[tauri::command]
pub async fn quick_close(app: tauri::AppHandle) {
    crate::quick::dismiss(&app).await;
}

// ----- audio -----

#[tauri::command]
pub fn list_microphones() -> Vec<crate::audio::DeviceInfo> {
    crate::audio::list_devices()
}

#[tauri::command]
pub fn mic_level(state: State<'_, Arc<AppState>>) -> serde_json::Value {
    let a = &state.shared.audio;
    serde_json::json!({ "level": a.level(), "open": a.is_open(), "alive": a.is_alive(), "device": a.open_device() })
}

#[tauri::command]
pub async fn mic_test_open(state: State<'_, Arc<AppState>>) -> R<u32> {
    let audio = state.shared.audio.clone();
    let choice = state.shared.settings.read().audio.clone();
    tokio::task::spawn_blocking(move || audio.open(crate::audio::preferred_device(&choice))).await.map_err(e)?
}

// ----- engine and models -----

#[tauri::command]
pub fn engine_info(state: State<'_, Arc<AppState>>) -> crate::asr::EngineInfo {
    state.shared.engine.info()
}

#[tauri::command]
pub async fn engine_restart(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> R<()> {
    let settings = state.shared.settings.read().clone();
    // A restart asked for by hand tries the card again this run.
    state.shared.engine.forget_gpu_failure();
    state.shared.engine.apply(&app, &settings).await;
    Ok(())
}

#[tauri::command]
pub fn list_models() -> Vec<crate::models::ModelStatus> {
    crate::models::list_status()
}

#[tauri::command]
pub fn runtime_status() -> serde_json::Value {
    serde_json::json!({
        "installed": crate::models::runtime_installed(),
        "cuda_driver": crate::models::cuda_driver_present(),
        "machine": crate::hw::detect(),
        "engines": {
            "vulkan": crate::asr::whisper_server::find_runtime_exe_for("vulkan").is_some(),
            "cuda": crate::asr::whisper_server::find_runtime_exe_for("cuda").is_some(),
        },
        "vad_model": crate::models::vad_path().is_some(),
        "spec": crate::models::runtime_spec(),
    })
}

/// Everything the memory gauge draws, in one poll.
#[derive(serde::Serialize)]
pub struct GpuGauge {
    /// `None` on a machine whose card will not report its memory.
    pub card: Option<crate::hw::GpuMemory>,
    pub model_id: String,
    pub model_name: String,
    /// What this model has to fit inside.
    pub needs_mb: u32,
    pub greek_errors_pct: Option<u32>,
    pub median_ms: Option<u32>,
    /// Of the model, how much is still on the card and how much Windows pushed
    /// out to system RAM. `None` until the engine is running locally.
    pub on_card_mb: Option<u64>,
    pub pushed_out_mb: Option<u64>,
    /// "ok", "tight" or "spilled". "spilled" is the state that makes dictation
    /// take thirty seconds instead of one.
    pub state: String,
    /// The most accurate model already installed that would fit in the room
    /// there is, offered only when the current one does not fit.
    pub fits_instead: Option<String>,
    pub fits_instead_name: Option<String>,
}

/// Read on a timer by the gauge in the sidebar, and once after each dictation.
/// Every number here is measured at the moment of the call: a card that had
/// room this morning can be full by the afternoon without anything in this app
/// changing, which is exactly the failure this gauge exists to show.
// Runs off the window thread. A Tauri command declared without `async`
// is executed on the thread that pumps the window, so while this one
// worked the whole dashboard stopped repainting.
#[tauri::command(async)]
pub fn gpu_gauge(state: State<'_, Arc<AppState>>) -> GpuGauge {
    let settings = state.shared.settings.read().clone();
    let id = settings.asr.model_id.clone();
    let spec = crate::models::catalog().into_iter().find(|m| m.id == id);
    let needs_mb = spec.as_ref().map(|s| s.vram_mb).unwrap_or(0);

    let card = crate::hw::gpu_memory();
    let residency = state.shared.engine.local_pid().and_then(crate::hw::process_gpu_memory);
    let (on_card_mb, pushed_out_mb) = match residency {
        Some((on, out)) => (Some(on), Some(out)),
        None => (None, None),
    };

    // What the card could offer this model: what is free now, plus whatever the
    // model is already holding there (it would give that back on a reload).
    let free_mb = card.map(|c| c.free_mb).unwrap_or(0);
    let room_mb = free_mb + on_card_mb.unwrap_or(0);

    let state_word = match (residency, card) {
        // Measured: the model is running and part of it is off the card.
        (Some((on, out)), _) if on + out > 0 => {
            let resident = on as f64 / (on + out) as f64;
            if resident < 0.95 {
                "spilled"
            } else if room_mb < (needs_mb as f64 * 1.15) as u64 {
                "tight"
            } else {
                "ok"
            }
        }
        // Not running yet: judged from the room there is.
        (_, Some(_)) if needs_mb > 0 => {
            if room_mb < needs_mb as u64 {
                "spilled"
            } else if room_mb < (needs_mb as f64 * 1.15) as u64 {
                "tight"
            } else {
                "ok"
            }
        }
        _ => "ok",
    };
    // The card's room says nothing while the processor does the work. On the
    // weak machine of 12 October 2026 the engine moved to the processor and
    // the card's 128 MB would otherwise have kept this warning lit for good.
    let state_word = gauge_state_for_backend(&state.shared.engine.info().backend, state_word);

    // Offered only when the current model does not fit: the most accurate one
    // already on disk that would. A model with no measured accuracy is skipped
    // rather than guessed at.
    let fits = (state_word == "spilled")
        .then(|| {
            let mut options: Vec<_> = crate::models::list_status()
                .into_iter()
                .filter(|m| m.installed && m.spec.id != id && (m.spec.vram_mb as u64) < room_mb)
                .filter(|m| m.spec.greek_errors_pct.is_some())
                .collect();
            options.sort_by_key(|m| m.spec.greek_errors_pct.unwrap_or(u32::MAX));
            options.into_iter().next()
        })
        .flatten();

    GpuGauge {
        card,
        model_name: spec.as_ref().map(|s| s.display_name.clone()).unwrap_or_else(|| id.clone()),
        model_id: id,
        needs_mb,
        greek_errors_pct: spec.as_ref().and_then(|s| s.greek_errors_pct),
        median_ms: spec.as_ref().and_then(|s| s.median_ms),
        on_card_mb,
        pushed_out_mb,
        state: state_word.into(),
        fits_instead_name: fits.as_ref().map(|m| m.spec.display_name.clone()),
        fits_instead: fits.map(|m| m.spec.id),
    }
}

/// The gauge state, given where the running engine is: on the processor the
/// card is never the reason dictation is slow.
pub fn gauge_state_for_backend<'a>(backend: &str, measured: &'a str) -> &'a str {
    if backend == "cpu" {
        "ok"
    } else {
        measured
    }
}

#[tauri::command]
pub async fn download_model(app: tauri::AppHandle, id: String) -> R<()> {
    crate::models::download_model(&app, &id).await.map_err(e)
}

#[tauri::command]
pub async fn install_runtime(app: tauri::AppHandle) -> R<()> {
    crate::models::install_runtime(&app).await.map_err(e)
}

#[tauri::command]
pub fn remove_model(id: String) -> R<()> {
    crate::models::remove_model(&id).map_err(e)
}

// Disk space (storage.rs). Off the window thread: sizing the folders reads
// every file name under them.
#[tauri::command(async)]
pub fn storage_report(state: State<'_, Arc<AppState>>) -> crate::storage::StorageReport {
    let model = state.shared.settings.read().asr.model_id.clone();
    crate::storage::report(&model)
}

#[tauri::command(async)]
pub fn storage_clean(state: State<'_, Arc<AppState>>, keys: Vec<String>) -> crate::storage::CleanResult {
    // Read at the moment of the click: a model picked a second ago is safe,
    // and only the items the confirm box named (`keys`) can go.
    let model = state.shared.settings.read().asr.model_id.clone();
    crate::storage::clean(&model, &keys)
}

#[tauri::command(async)]
pub fn storage_delete_recordings() -> crate::storage::CleanResult {
    crate::storage::delete_recordings()
}

#[tauri::command]
pub async fn verify_model(id: String) -> R<bool> {
    let (spec, path) = crate::models::find_model(&id).ok_or("unknown model")?;
    tokio::task::spawn_blocking(move || crate::models::verify(&path, &spec.sha256)).await.map_err(e)?.map_err(e)
}

#[tauri::command]
pub fn set_cloud_api_key(key: String) -> R<()> {
    if key.trim().is_empty() {
        crate::asr::openai_compat::OpenAiCompat::delete_key()
    } else {
        crate::asr::openai_compat::OpenAiCompat::store_key(key.trim())
    }
}

#[tauri::command]
pub fn has_cloud_api_key() -> bool {
    crate::asr::openai_compat::OpenAiCompat::has_key()
}

// ----- history -----

// Runs off the window thread. A Tauri command declared without `async`
// is executed on the thread that pumps the window, so while this one
// worked the whole dashboard stopped repainting.
#[tauri::command(async)]
pub fn list_history(state: State<'_, Arc<AppState>>, search: Option<String>, limit: Option<u32>, offset: Option<u32>) -> R<Vec<HistoryEntry>> {
    let mut rows = state.shared.db.list_history(search.as_deref(), limit.unwrap_or(200), offset.unwrap_or(0)).map_err(|err| {
        tracing::error!("list_history failed: {err}");
        e(err)
    })?;
    // Checked here, after the database lock is let go, so a page of rows
    // never holds up a dictation that is being saved.
    for h in &mut rows {
        h.audio_kept = h.audio_path.as_deref().is_some_and(|p| std::path::Path::new(p).is_file());
    }
    Ok(rows)
}

/// Largest recording the History page plays itself. A kept dictation is at
/// most 20 minutes, about 38 MB. Older rows can point at a sound file the user
/// transcribed, of any size; playing holds the sound in memory about three
/// times over, so anything larger is opened from its folder instead.
pub const PLAYABLE_MAX_BYTES: u64 = 64 * 1024 * 1024;

/// The recording of one history row, if it can still be played.
///
/// The path is always the one the database holds for that row: the page sends
/// an id and never a path, so it can only ever reach files the app itself
/// listed. The errors are keys the page translates.
pub fn recording_of(audio_path: Option<&str>) -> Result<std::path::PathBuf, &'static str> {
    let path = audio_path.map(std::path::PathBuf::from).ok_or("recording_gone")?;
    if !path.is_file() {
        return Err("recording_gone");
    }
    Ok(path)
}

/// The sound of one dictation, sent to the History page as raw bytes so it can
/// play it in place.
#[tauri::command(async)]
pub fn history_audio(state: State<'_, Arc<AppState>>, id: String) -> R<tauri::ipc::Response> {
    let h = state.shared.db.get_history(&id).map_err(e)?.ok_or("recording_gone")?;
    let path = recording_of(h.audio_path.as_deref())?;
    if std::fs::metadata(&path).map_err(e)?.len() > PLAYABLE_MAX_BYTES {
        return Err("recording_too_big".into());
    }
    let bytes = std::fs::read(&path).map_err(e)?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[cfg(test)]
mod recording_tests {
    use super::recording_of;

    #[test]
    fn only_a_recording_still_on_disk_can_be_played_or_shown() {
        let dir = std::env::temp_dir().join(format!("fyf-recording-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let kept = dir.join("kept.wav");
        std::fs::write(&kept, b"RIFF").unwrap();
        let kept_str = kept.to_string_lossy().into_owned();

        assert_eq!(recording_of(Some(&kept_str)), Ok(kept.clone()));
        // A row that never had a recording, one whose file was cleaned away,
        // and one pointing at a folder all say the recording is gone.
        assert_eq!(recording_of(None), Err("recording_gone"));
        assert_eq!(recording_of(Some(&dir.join("gone.wav").to_string_lossy())), Err("recording_gone"));
        assert_eq!(recording_of(Some(&dir.to_string_lossy())), Err("recording_gone"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Opens the folder that holds one dictation's recording, with the file
/// selected, so it can be copied or sent anywhere. Off the window thread: it
/// waits for the database and for Explorer, and the window must keep painting.
#[tauri::command(async)]
pub fn reveal_history_audio(state: State<'_, Arc<AppState>>, id: String) -> R<()> {
    let h = state.shared.db.get_history(&id).map_err(e)?.ok_or("recording_gone")?;
    let path = recording_of(h.audio_path.as_deref())?;
    tauri_plugin_opener::reveal_item_in_dir(&path).map_err(e)
}

#[tauri::command]
pub fn delete_history(state: State<'_, Arc<AppState>>, id: String) -> R<()> {
    if let Some(p) = state.shared.db.delete_history(&id).map_err(e)? {
        crate::paths::remove_kept_audio(&p);
    }
    Ok(())
}

#[tauri::command]
pub fn delete_all_history(state: State<'_, Arc<AppState>>) -> R<()> {
    for p in state.shared.db.delete_all_history().map_err(e)? {
        crate::paths::remove_kept_audio(&p);
    }
    let _ = std::fs::remove_dir_all(crate::paths::audio_dir());
    let _ = std::fs::remove_dir_all(crate::paths::recovery_dir());
    let _ = std::fs::create_dir_all(crate::paths::recovery_dir());
    Ok(())
}

// Runs off the window thread. A Tauri command declared without `async`
// is executed on the thread that pumps the window, so while this one
// worked the whole dashboard stopped repainting.
#[tauri::command(async)]
pub fn reclean_history(state: State<'_, Arc<AppState>>, id: String) -> R<HistoryEntry> {
    let h = state.shared.db.get_history(&id).map_err(e)?.ok_or("not found")?;
    let settings = state.shared.settings.read().clone();
    // The same language and app style the live dictation used. The stored
    // detected language names the last piece only, and the language column is
    // "auto" in the mixed mode, so a Greek dictation that ended in English
    // lost its Greek rules here; and every row came back with a final period,
    // chat rows included (29 October 2026).
    let language = settings.language.effective(h.detected_language.as_deref(), &h.raw_text);
    let styles = state.shared.db.list_app_styles().unwrap_or_default();
    let (trailing_punctuation, capitalize_first) = crate::context::stored_style(h.app_process.as_deref(), h.app_category.as_deref(), &styles);
    let opts = crate::cleanup::CleanupOptions {
        intensity: settings.cleanup.intensity.clone(),
        remove_fillers: settings.cleanup.remove_fillers,
        resolve_self_corrections: settings.cleanup.resolve_self_corrections,
        auto_punctuate: settings.cleanup.auto_punctuate,
        auto_capitalize: settings.cleanup.auto_capitalize,
        trailing_punctuation,
        capitalize_first,
        dictionary_language: Some(settings.language.dictionary_code(&language)),
        language,
    };
    let out = {
        let d = state.shared.dict.read();
        let s = state.shared.snippets.read();
        crate::cleanup::run_deterministic(&h.raw_text, &opts, &d, &s)
    };
    state.shared.db.update_history_texts(&id, &out.cleaned, &out.cleaned, &out.applied).map_err(e)?;
    state.shared.db.get_history(&id).map_err(e)?.ok_or_else(|| "not found".into())
}

/// The user edited the inserted text. Record the pair for learning (opt-in).
#[tauri::command]
pub fn record_edit(state: State<'_, Arc<AppState>>, id: String, edited: String) -> R<Vec<Suggestion>> {
    let h = state.shared.db.get_history(&id).map_err(e)?.ok_or("not found")?;
    state.shared.db.set_history_edit(&id, &edited).map_err(e)?;
    let _ = state.shared.db.bump_daily_counter("edits");
    let settings = state.shared.settings.read().clone();
    if !settings.privacy.learning_enabled {
        return Ok(vec![]);
    }
    crate::learning::learn_from_edit(&state.shared.db, &id, &h.final_text, &edited).map_err(e)
}

// ----- dictionary -----

#[tauri::command]
pub fn list_rules(state: State<'_, Arc<AppState>>) -> R<Vec<DictionaryRule>> {
    state.shared.db.list_rules().map_err(e)
}

#[tauri::command]
pub fn save_rule(state: State<'_, Arc<AppState>>, mut rule: DictionaryRule) -> R<DictionaryRule> {
    if rule.wrong.trim().is_empty() || rule.correct.trim().is_empty() {
        return Err("both fields are required".into());
    }
    if rule.id.is_empty() {
        rule.id = crate::db::new_id();
        rule.created_at = crate::db::ts_now();
        if rule.source.is_empty() {
            rule.source = "user".into();
        }
    }
    if rule.match_mode.is_empty() {
        rule.match_mode = "whole_word".into();
    }
    rule.updated_at = crate::db::ts_now();
    state.shared.db.upsert_rule(&rule).map_err(e)?;
    crate::app::reload_engines(&state);
    Ok(rule)
}

#[tauri::command]
pub fn delete_rule(state: State<'_, Arc<AppState>>, id: String) -> R<()> {
    state.shared.db.delete_rule(&id).map_err(e)?;
    crate::app::reload_engines(&state);
    Ok(())
}

#[tauri::command]
pub fn add_rule_exception(state: State<'_, Arc<AppState>>, rule_id: String, context: String) -> R<()> {
    state.shared.db.add_rule_exception(&rule_id, &context).map_err(e)?;
    crate::app::reload_engines(&state);
    Ok(())
}

#[tauri::command]
pub fn test_rules(state: State<'_, Arc<AppState>>, text: String) -> crate::cleanup::dictionary::DictResult {
    state.shared.dict.read().apply(&text, "auto")
}

/// The other dictation apps on this computer whose list can be read directly.
#[tauri::command]
pub fn dictionary_import_apps() -> Vec<&'static str> {
    crate::dict_import::wispr_file().map(|_| "wispr").into_iter().collect()
}

/// Asks for the file another app exported. `None` when the user closed the window.
#[tauri::command]
pub async fn dictionary_import_pick(app: tauri::AppHandle) -> R<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().add_filter("CSV, JSON, TXT", &["csv", "json", "txt", "tsv"]).pick_file(move |chosen| {
        let _ = tx.send(chosen);
    });
    Ok(rx.await.map_err(e)?.map(|p| p.to_string()))
}

/// What an import would add and what it would leave out. Writes nothing.
/// Off the window thread, like every command that reads files or the database.
#[tauri::command(async)]
pub fn dictionary_import_preview(state: State<'_, Arc<AppState>>, from: crate::dict_import::Origin) -> R<crate::dict_import::Plan> {
    crate::dict_import::preview(&state.shared.db, &from)
}

/// Adds them. The list is read and compared again, so a rule saved while the
/// preview was on screen still wins, and `shown` holds the pairs that were on
/// it: a row the other app wrote since then has not been seen and stays out.
/// Answers how many went in.
#[tauri::command(async)]
pub fn dictionary_import_apply(state: State<'_, Arc<AppState>>, from: crate::dict_import::Origin, shown: Vec<(String, String)>) -> R<usize> {
    let mut plan = crate::dict_import::preview(&state.shared.db, &from)?;
    let shown: std::collections::HashSet<_> = shown.into_iter().collect();
    plan.add.retain(|r| shown.contains(&(r.wrong.clone(), r.correct.clone())));
    state.shared.db.add_rules(&plan.add).map_err(e)?;
    crate::app::reload_engines(&state);
    tracing::info!("import: {} rules added, {} already here, {} kept as they were", plan.add.len(), plan.same, plan.conflicts.len());
    Ok(plan.add.len())
}

// ----- snippets -----

#[tauri::command]
pub fn list_snippets(state: State<'_, Arc<AppState>>) -> R<Vec<Snippet>> {
    state.shared.db.list_snippets().map_err(e)
}

#[tauri::command]
pub fn save_snippet(state: State<'_, Arc<AppState>>, mut snippet: Snippet) -> R<Snippet> {
    if snippet.trigger.trim().is_empty() || snippet.expansion.is_empty() {
        return Err("both fields are required".into());
    }
    if snippet.id.is_empty() {
        snippet.id = crate::db::new_id();
        snippet.created_at = crate::db::ts_now();
    }
    snippet.updated_at = crate::db::ts_now();
    state.shared.db.upsert_snippet(&snippet).map_err(e)?;
    crate::app::reload_engines(&state);
    Ok(snippet)
}

#[tauri::command]
pub fn delete_snippet(state: State<'_, Arc<AppState>>, id: String) -> R<()> {
    state.shared.db.delete_snippet(&id).map_err(e)?;
    crate::app::reload_engines(&state);
    Ok(())
}

// ----- suggestions / learning -----

#[tauri::command]
pub fn list_suggestions(state: State<'_, Arc<AppState>>) -> R<Vec<Suggestion>> {
    state.shared.db.list_suggestions().map_err(e)
}

#[tauri::command]
pub fn resolve_suggestion(state: State<'_, Arc<AppState>>, id: String, action: String) -> R<()> {
    let status = match action.as_str() {
        "accept" => "accepted",
        "dismiss" => "dismissed",
        "ignore" => "ignored",
        _ => return Err("bad action".into()),
    };
    let s = state.shared.db.set_suggestion_status(&id, status).map_err(e)?;
    if status == "accepted" {
        if let Some(s) = s {
            // A rule for the same heard word is changed in place. A second one
            // gave one name two spellings that took turns ("WebDoc" became
            // Webdock in one dictation and WebDock in the next, 3 October 2026).
            let existing = state.shared.db.list_rules().map_err(e)?.into_iter().find(|r| r.wrong == s.wrong);
            let rule = DictionaryRule {
                id: existing.as_ref().map(|r| r.id.clone()).unwrap_or_else(crate::db::new_id),
                wrong: s.wrong.clone(),
                correct: s.correct.clone(),
                match_mode: "whole_word".into(),
                // Learned from a single edit, so it changes only the exact
                // spelling the user corrected. Case-blind, a rule learned as
                // "App -> up" rewrote every "app" in every dictation after
                // (23 times by 23 September 2026).
                case_sensitive: true,
                language: None,
                app_scope: None,
                enabled: true,
                // Only a name earns a place among the names the engine is
                // told; "με όλα" never needed one (code queue, 2 October 2026).
                use_as_hint: crate::cleanup::dictionary::looks_like_a_name(&s.correct),
                source: existing.as_ref().map(|r| r.source.clone()).unwrap_or_else(|| "suggested".into()),
                created_at: crate::db::ts_now(),
                updated_at: crate::db::ts_now(),
                apply_count: 0,
                last_applied_at: None,
            };
            state.shared.db.upsert_rule(&rule).map_err(e)?;
            crate::app::reload_engines(&state);
        }
    }
    Ok(())
}

/// The two sides of a suggestion as the user corrected them, trimmed. Both are
/// needed, and a rule that replaces a word with itself is no rule.
fn corrected_pair(wrong: &str, correct: &str) -> R<(String, String)> {
    let (w, c) = (wrong.trim(), correct.trim());
    if w.is_empty() || c.is_empty() {
        return Err("both sides are needed".into());
    }
    if w == c {
        return Err("the two sides are the same".into());
    }
    Ok((w.to_string(), c.to_string()))
}

/// Accepts a suggestion after the user corrected it. Until 1 October 2026 a
/// suggestion could only be taken as it stood, dismissed or silenced, so one
/// that was nearly right had to be thrown away and typed again as a rule.
#[tauri::command]
pub fn accept_suggestion_as(state: State<'_, Arc<AppState>>, id: String, wrong: String, correct: String) -> R<()> {
    let (wrong, correct) = corrected_pair(&wrong, &correct)?;
    if !state.shared.db.rewrite_pending_suggestion(&id, &wrong, &correct).map_err(e)? {
        return Err("this suggestion was already answered".into());
    }
    resolve_suggestion(state, id, "accept".into())
}

#[cfg(test)]
mod suggestion_tests {
    use super::corrected_pair;

    #[test]
    fn a_corrected_suggestion_needs_two_different_sides() {
        assert_eq!(corrected_pair("  γουέμπντοκ ", " Webdock  "), Ok(("γουέμπντοκ".to_string(), "Webdock".to_string())));
        assert!(corrected_pair("", "Webdock").is_err());
        assert!(corrected_pair("γουέμπντοκ", "   ").is_err());
        assert!(corrected_pair("Webdock", " Webdock ").is_err());
    }
}

#[tauri::command]
pub fn delete_learning_data(state: State<'_, Arc<AppState>>) -> R<()> {
    state.shared.db.delete_learning_data().map_err(e)
}

// ----- app styles -----

#[tauri::command]
pub fn list_app_styles(state: State<'_, Arc<AppState>>) -> R<Vec<AppStyle>> {
    state.shared.db.list_app_styles().map_err(e)
}

#[tauri::command]
pub fn save_app_style(state: State<'_, Arc<AppState>>, mut style: AppStyle) -> R<AppStyle> {
    if style.id.is_empty() {
        style.id = crate::db::new_id();
    }
    state.shared.db.upsert_app_style(&style).map_err(e)?;
    Ok(style)
}

#[tauri::command]
pub fn delete_app_style(state: State<'_, Arc<AppState>>, id: String) -> R<()> {
    state.shared.db.delete_app_style(&id).map_err(e)
}

// ----- stats, privacy, diagnostics -----

#[tauri::command]
pub fn get_stats(state: State<'_, Arc<AppState>>) -> R<StatsSummary> {
    state.shared.db.stats_summary(40.0).map_err(e)
}

/// The level alone, for the small badge on Home. Reads one row per day.
#[tauri::command(async)]
pub fn get_level(state: State<'_, Arc<AppState>>) -> R<crate::milestones::LevelInfo> {
    let days = state.shared.db.milestone_days().map_err(e)?;
    Ok(crate::milestones::level_info(&days, chrono::Local::now().date_naive()))
}

#[derive(serde::Serialize)]
pub struct MilestonesView {
    pub level: crate::milestones::LevelInfo,
    pub badges: Vec<crate::milestones::Badge>,
    pub reflect: crate::milestones::Reflect,
}

/// The Milestones page: level, badges and the Reflect look-back for one period
/// ("7", "30" or "all"). All of it is computed here, on this PC.
#[tauri::command(async)]
pub fn get_milestones(state: State<'_, Arc<AppState>>, period: String) -> R<MilestonesView> {
    let db = &state.shared.db;
    let days = db.milestone_days().map_err(e)?;
    let history = db.milestone_history().map_err(e)?;
    let extras = db.milestone_extras().map_err(e)?;
    let now = chrono::Local::now().naive_local();
    Ok(MilestonesView {
        level: crate::milestones::level_info(&days, now.date()),
        badges: crate::milestones::badges(&history, &days, &extras, now.date()),
        reflect: crate::milestones::reflect(&history, &days, &extras, crate::milestones::Period::parse(&period), now),
    })
}

// Runs off the window thread. A Tauri command declared without `async`
// is executed on the thread that pumps the window, so while this one
// worked the whole dashboard stopped repainting.
#[tauri::command(async)]
pub fn export_all_data(state: State<'_, Arc<AppState>>) -> R<String> {
    let mut v = state.shared.db.export_all().map_err(e)?;
    let mut settings = state.shared.settings.read().clone();
    // The id is all it takes to add to, or delete, what this install shared.
    // An export is a file people pass around, so it stays out of it.
    settings.privacy.share_install_id.clear();
    v["settings"] = serde_json::to_value(settings).map_err(e)?;
    serde_json::to_string_pretty(&v).map_err(e)
}

// Runs off the window thread. A Tauri command declared without `async`
// is executed on the thread that pumps the window, so while this one
// worked the whole dashboard stopped repainting.
#[tauri::command(async)]
pub fn delete_all_data(state: State<'_, Arc<AppState>>) -> R<()> {
    state.shared.db.wipe_everything().map_err(e)?;
    let _ = std::fs::remove_dir_all(crate::paths::audio_dir());
    let _ = std::fs::remove_dir_all(crate::paths::recovery_dir());
    let _ = std::fs::create_dir_all(crate::paths::recovery_dir());
    // The daily safety copies and the pre-migration copies hold the whole
    // history too. Leaving them made "delete everything" keep 14 days of it.
    let _ = std::fs::remove_dir_all(crate::paths::config_dir().join("backup"));
    if let Ok(entries) = std::fs::read_dir(crate::paths::config_dir()) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().ends_with(".bak") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    for dir in crate::paths::set_aside_folders() {
        let _ = std::fs::remove_dir_all(dir);
    }
    crate::app::reload_engines(&state);
    Ok(())
}

#[tauri::command]
pub fn open_data_folder() -> R<()> {
    let p = crate::paths::config_dir();
    std::process::Command::new("explorer").arg(p).spawn().map(|_| ()).map_err(e)
}

#[tauri::command]
pub fn open_logs_folder() -> R<()> {
    let p = crate::paths::logs_dir();
    std::process::Command::new("explorer").arg(p).spawn().map(|_| ()).map_err(e)
}

#[tauri::command]
pub fn diagnostics(state: State<'_, Arc<AppState>>) -> serde_json::Value {
    let s = state.shared.settings.read().clone();
    serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "config_dir": crate::paths::config_dir(),
        "local_dir": crate::paths::local_dir(),
        "engine": state.shared.engine.info(),
        "runtime_installed": crate::models::runtime_installed(),
        "cuda_driver": crate::models::cuda_driver_present(),
        "mic_open": state.shared.audio.is_open(),
        "mic_device": state.shared.audio.open_device(),
        "hotkeys": s.hotkeys,
        "provider": s.asr.provider,
        "model": s.asr.model_id,
        // The hook is put back once a second because Windows removes it
        // silently; this counter shows the loop is alive.
        "hook_rehooks": crate::hotkey::hook_rehooks(),
    })
}

/// Problem lines from the newest log file, newest first, so the Diagnostics
/// page shows what went wrong without opening the log folder.
// Runs off the window thread. A Tauri command declared without `async`
// is executed on the thread that pumps the window, so while this one
// worked the whole dashboard stopped repainting.
#[tauri::command(async)]
pub fn recent_problems() -> Vec<String> {
    // Only the dated log files. The folder also holds the event journal and,
    // once the app has crashed even once, `panic.log`, whose name sorts after
    // every `fuckyouflow.log.<date>`. Taking the last name in the folder therefore
    // meant that from the first crash onwards this list showed old crash lines
    // and hid every warning and error of the running app. The same happened
    // with logs left by the old "Lalia" builds, whose names sort after the new
    // ones, so `newest_log` orders by date and skips them.
    let Some(path) = crate::logging::newest_log(&crate::paths::logs_dir()) else { return Vec::new() };
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let is_problem = |l: &str| {
        l.contains(" WARN ") || l.contains(" ERROR ") || l.contains("PANIC") || l.contains("dictation failed")
            || l.contains("dictation copied") || l.contains("PasteNotConsumed") || l.contains("transcription failed")
    };
    let mut out: Vec<String> = text.lines().filter(|l| is_problem(l)).map(|l| l.chars().take(300).collect()).collect();
    out.reverse();
    out.truncate(40);
    out
}

#[tauri::command]
pub fn current_foreground_app() -> crate::context::AppContext {
    crate::context::build_context(crate::insertion::capture_target())
}

/// Shortcut recorder: report the keys currently held, as a display string.
#[tauri::command]
pub async fn record_shortcut(app: tauri::AppHandle) -> R<String> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u16>>();
    crate::hotkey::start_recording_keys(tx);
    let _ = app.emit_to("main", "lalia://recording-shortcut", true);
    let mut best: Vec<u16> = Vec::new();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(6);
    loop {
        match tokio::time::timeout_at(deadline, rx.recv()).await {
            Ok(Some(keys)) => {
                if keys.len() >= best.len() {
                    best = keys;
                }
                // stop when a non-modifier key is present or 3 keys reached
                let has_main = best.iter().any(|k| !matches!(*k, 0x10 | 0x11 | 0x12 | 0xA0..=0xA5 | 0x5B | 0x5C));
                if has_main || best.len() >= 3 {
                    break;
                }
                // otherwise keep listening briefly for more keys
                match tokio::time::timeout(std::time::Duration::from_millis(700), rx.recv()).await {
                    Ok(Some(keys)) => {
                        if keys.len() >= best.len() {
                            best = keys;
                        }
                    }
                    _ => break,
                }
            }
            _ => break,
        }
    }
    crate::hotkey::stop_recording_keys();
    let _ = app.emit_to("main", "lalia://recording-shortcut", false);
    if best.is_empty() {
        return Err("no key pressed".into());
    }
    let best = crate::hotkey::drop_altgr_companion(best);
    let mut order: Vec<u16> = best.clone();
    order.sort_by_key(|k| match *k {
        0x11 | 0xA2 | 0xA3 => 0,
        0x10 | 0xA0 | 0xA1 => 1,
        0x12 | 0xA4 | 0xA5 => 2,
        0x5B | 0x5C => 3,
        _ => 4,
    });
    let names: Vec<String> = order
        .into_iter()
        .map(|k| match k {
            0x11 | 0xA2 => "Ctrl".to_string(),
            0xA3 => "RCtrl".to_string(),
            0x10 | 0xA0 => "Shift".to_string(),
            0xA1 => "RShift".to_string(),
            0x12 | 0xA4 => "Alt".to_string(),
            0xA5 => "RAlt".to_string(),
            0x5B | 0x5C => "Win".to_string(),
            other => crate::hotkey::vk_name(other),
        })
        .collect();
    let mut dedup: Vec<String> = Vec::new();
    for n in names {
        if !dedup.contains(&n) {
            dedup.push(n);
        }
    }
    let display = dedup.join("+");
    crate::hotkey::Chord::parse(&display)?;
    Ok(display)
}

#[tauri::command]
pub fn show_main_window(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Whether the fixed door for the user's own programs is open, for the line
/// under its switch in Privacy.
#[tauri::command]
pub fn local_api_status() -> crate::local_api::LocalApiStatus {
    crate::local_api::status()
}

#[tauri::command]
pub fn quit_app(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) {
    crate::app::drop_tray(&app);
    // Off the calling thread: waiting for a dictation to finish must not hold
    // up the window or the paste that ends it.
    let shared = state.shared.clone();
    tauri::async_runtime::spawn(async move {
        crate::app::let_dictation_finish(&shared).await;
        let _ = shared.tx.send(PipelineMsg::Shutdown);
        shared.engine.stop().await;
        app.exit(0);
    });
}

// ---------------------------------------------------------------------------
// Hidden debug mode
//
// Nothing in the normal interface points at it: the Diagnostics title turns it
// on after five clicks. It exists so a problem reported by a stranger can be
// read without guessing, now that the app is public.
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn debug_mode_get(state: State<'_, Arc<AppState>>) -> bool {
    state.shared.settings.read().general.debug_mode
}

#[tauri::command]
pub fn debug_mode_set(app: tauri::AppHandle, on: bool, state: State<'_, Arc<AppState>>) -> R<()> {
    let mut s = state.shared.settings.read().clone();
    s.general.debug_mode = on;
    s.save(&crate::paths::settings_file()).map_err(e)?;
    *state.shared.settings.write() = s;
    crate::journal::set_verbose(on);
    crate::journal::info("debug.mode", serde_json::json!({ "on": on }));
    tracing::info!("debug mode {}", if on { "on" } else { "off" });
    // Without this the Settings screen keeps an older copy in its hands, and the
    // next Save there quietly switches debug mode back off.
    let _ = app.emit_to("main", "lalia://settings-changed", ());
    Ok(())
}

/// The newest journal entries, newest first, as raw JSON lines.
#[tauri::command]
pub fn debug_events(limit: Option<usize>) -> Vec<String> {
    // `test.*` kinds come from the test suite writing into the real journal on
    // a developer machine. They are noise in front of a user.
    crate::journal::tail(limit.unwrap_or(200).min(2000))
        .into_iter()
        .filter(|l| !l.contains("\"kind\":\"test."))
        .collect()
}

/// The last modifier keys Windows delivered to the hook, newest first, for
/// the key check in Diagnostics.
#[tauri::command]
pub fn recent_keys() -> Vec<crate::hotkey::SeenKey> {
    crate::hotkey::recent_keys()
}

/// Everything needed to understand a problem, in one block of text: the
/// machine, the engine, the settings that matter and the recent events. Also
/// written to `logs\debug-bundle.txt` so it can be read without the app.
// Runs off the window thread. A Tauri command declared without `async`
// is executed on the thread that pumps the window, so while this one
// worked the whole dashboard stopped repainting.
#[tauri::command(async)]
pub fn debug_bundle(state: State<'_, Arc<AppState>>) -> R<String> {
    let out = bundle_text(&state);
    let path = crate::paths::logs_dir().join("debug-bundle.txt");
    if let Err(e) = std::fs::write(&path, &out) {
        tracing::warn!("could not write {}: {e}", path.display());
    }
    Ok(out)
}

fn bundle_text(state: &AppState) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(out, "Fuck You Flow {} debug bundle", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(out, "written {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    // The verdict first: which part failed and what its code means, so a
    // report that says only "it does nothing" is read in one screen.
    let engine = state.shared.engine.info();
    let status = format!("{:?}", engine.status);
    let events = crate::journal::tail(300);
    let facts = crate::diagnose::EngineFacts { status: &status, message: engine.message.as_deref() };
    let _ = writeln!(out, "\n== verdict ==");
    for line in crate::diagnose::verdict(&facts, &events) {
        let _ = writeln!(out, "{line}");
    }
    let hw = crate::hw::detect();
    let _ = writeln!(out, "\n== machine ==\n{hw:#?}");
    let _ = writeln!(out, "cpu          {}", crate::diagnose::cpu_flags());
    let _ = writeln!(out, "windows      {}", crate::diagnose::windows_build());
    let _ = writeln!(out, "\n== engine ==");
    let _ = writeln!(out, "status       {status} backend {} model {}", engine.backend, engine.model_id);
    let _ = writeln!(out, "message      {}", engine.message.as_deref().unwrap_or("-"));
    let tail = state.shared.engine.local_stderr_tail();
    let _ = writeln!(out, "last {} engine lines:", tail.len());
    for line in tail {
        let _ = writeln!(out, "  {line}");
    }
    {
        let s = state.shared.settings.read();
        let _ = writeln!(out, "\n== settings ==");
        let _ = writeln!(out, "hotkeys      {:?}", s.hotkeys);
        let _ = writeln!(out, "asr backend  {} model {}", s.asr.backend, s.asr.model_id);
        let _ = writeln!(out, "threads      {}  beam {}", s.asr.threads, s.asr.beam_size);
        let _ = writeln!(out, "segmenting   {}", s.asr.segment_while_speaking);
        let _ = writeln!(out, "paste settle {} ms", s.insertion.paste_settle_ms);
        let _ = writeln!(out, "debug mode   {}", s.general.debug_mode);
    }
    let _ = writeln!(out, "\n== problems recorded this run: {} ==", crate::journal::problem_count());
    let _ = writeln!(out, "\n== last 300 events (newest first) ==");
    for line in events {
        let _ = writeln!(out, "{line}");
    }
    let _ = writeln!(out, "\n== last 60 log lines flagged as problems ==");
    for line in recent_problems().into_iter().take(60) {
        let _ = writeln!(out, "{line}");
    }
    // Crashes leave nothing anywhere else: the buffered log dies with the
    // process and Windows Error Reporting can be switched off. This file is
    // written by the panic hook itself, so it is the only account of a sudden
    // death and belongs at the top of anything sent to us.
    if let Ok(panics) = std::fs::read_to_string(crate::paths::logs_dir().join("panic.log")) {
        let _ = writeln!(out, "\n== crashes recorded (panic.log) ==");
        // A panic while Windows shuts down is no crash (see `SHUTDOWN_MARK`).
        for line in panics.lines().rev().filter(|l| !l.contains(crate::SHUTDOWN_MARK)).take(20) {
            let _ = writeln!(out, "{line}");
        }
    }
    out
}

// ----- problem and idea reports -----

/// Where reports go. FYF_REPORT_URL points a test build at a local receiver.
fn report_url() -> String {
    std::env::var("FYF_REPORT_URL").unwrap_or_else(|_| "https://fuckyouflow.app/api/report".into())
}

/// The debug bundle as it leaves the machine: the account name inside file
/// paths is replaced, so "C:\Users\maria\..." reads "C:\Users\<user>\...".
/// The bundle itself never holds dictated text (events and problem lines only).
fn redact(text: &str) -> String {
    static HOME: once_cell::sync::Lazy<regex::Regex> =
        once_cell::sync::Lazy::new(|| regex::Regex::new(r"(?i)([a-z]:[\\/]+(?:users|documents and settings)[\\/]+|/home/|/Users/)[^\\/\s:*?<>|]+").unwrap());
    let mut out = HOME.replace_all(text, "${1}<user>").to_string();
    if let Some(name) = dirs::home_dir().and_then(|h| h.file_name().map(|n| n.to_string_lossy().to_string())) {
        if name.chars().count() >= 3 {
            out = out.replace(&name, "<user>");
        }
    }
    out
}

/// What "include the diagnostic log" would send, shown before sending.
#[tauri::command(async)]
pub fn report_preview(state: State<'_, Arc<AppState>>) -> R<String> {
    Ok(redact(&bundle_text(&state)))
}

/// Sends a problem or an idea to the maker. Nothing leaves the machine unless
/// the user presses Send; the log goes only when the box is ticked.
#[tauri::command]
pub async fn send_report(state: State<'_, Arc<AppState>>, kind: String, message: String, email: String, include_log: bool) -> R<String> {
    if kind != "problem" && kind != "idea" {
        return Err("bad kind".into());
    }
    if message.trim().is_empty() {
        return Err("empty message".into());
    }
    let log = if include_log {
        let state = state.inner().clone();
        tauri::async_runtime::spawn_blocking(move || redact(&bundle_text(&state))).await.map_err(|e| e.to_string())?
    } else {
        String::new()
    };
    let ui_language = state.shared.settings.read().general.ui_language.clone();
    let body = serde_json::json!({
        "kind": kind,
        "message": message.chars().take(5000).collect::<String>(),
        "email": email.trim(),
        "app_version": env!("CARGO_PKG_VERSION"),
        "os": format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        "ui_language": ui_language,
        "log": log.chars().take(290_000).collect::<String>(),
    });
    let client = reqwest::Client::builder()
        .user_agent(concat!("FuckYouFlow/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(25))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client.post(report_url()).json(&body).send().await.map_err(|e| {
        tracing::warn!("report: could not reach the server: {}", error_chain(&e));
        "offline".to_string()
    })?;
    let status = resp.status();
    let reply: serde_json::Value = resp.json().await.unwrap_or_default();
    if status.is_success() && reply["ok"] == true {
        tracing::info!("report: sent, id {}", reply["id"].as_str().unwrap_or("?"));
        Ok(reply["id"].as_str().unwrap_or_default().to_string())
    } else if status.as_u16() == 429 {
        Err("too_many".into())
    } else {
        tracing::warn!("report: the server said {status}: {reply}");
        Err("refused".into())
    }
}

#[cfg(test)]
mod report_tests {
    use super::redact;

    #[test]
    fn account_names_in_paths_are_hidden() {
        let t = redact(r"could not open C:\Users\maria.k\AppData\Local\x.log and c:/users/Maria/Documents, /home/kostas/.config");
        assert!(!t.contains("maria") && !t.contains("Maria") && !t.contains("kostas"), "{t}");
        assert!(t.contains(r"C:\Users\<user>\AppData") && t.contains("/home/<user>/.config"), "{t}");
    }

    #[derive(Debug)]
    struct Layer(&'static str, Option<Box<Layer>>);
    impl std::fmt::Display for Layer {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.0)
        }
    }
    impl std::error::Error for Layer {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            self.1.as_deref().map(|l| l as _)
        }
    }

    #[test]
    fn a_failed_request_names_its_cause() {
        let e = Layer(
            "error sending request for url (https://example.test/api/vote)",
            Some(Box::new(Layer("client error (Connect)", Some(Box::new(Layer("dns error: no such host is known", None)))))),
        );
        let t = super::error_chain(&e);
        assert!(t.starts_with("error sending request") && t.ends_with("dns error: no such host is known"), "{t}");
    }
}

// ----- the thumbs up -----

/// The whole cause of a failed request. reqwest's own text stops at "error
/// sending request for url (...)"; the reason (no address found, timed out,
/// certificate, connection refused) sits in the errors underneath it.
fn error_chain(e: &dyn std::error::Error) -> String {
    let mut out = e.to_string();
    let mut cur = e.source();
    while let Some(s) = cur {
        let t = s.to_string();
        if !out.contains(&t) {
            out.push_str(": ");
            out.push_str(&t);
        }
        cur = s.source();
    }
    redact(&out)
}

/// Where the thumbs up goes. FYF_VOTE_URL points a build at a local receiver.
fn vote_url() -> Option<String> {
    if let Ok(url) = std::env::var("FYF_VOTE_URL") {
        return Some(url);
    }
    // A test build never counts: the maker's own machines would inflate the
    // number the site shows.
    if option_env!("VITE_FYF_TEST_BUILD").is_some_and(|s| !s.is_empty()) {
        return None;
    }
    Some("https://fuckyouflow.app/api/vote".into())
}

/// The answer to "Do you like FU Flow?". Nothing leaves the machine until the
/// button is pressed, and then only a random number and the app version.
/// Returns the count the site shows, or null while it is under 25.
#[tauri::command]
pub async fn send_like(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> R<serde_json::Value> {
    let id = {
        let mut current = state.shared.settings.write();
        if current.general.like_id.len() != 32 {
            let mut next = current.clone();
            next.general.like_id = crate::sharing::new_install_id();
            next.save(&crate::paths::settings_file()).map_err(e)?;
            *current = next;
        }
        current.general.like_id.clone()
    };
    let Some(url) = vote_url() else {
        tracing::info!("thumbs up: test build, not sent");
        return Ok(serde_json::json!({ "count": null, "test": true }));
    };
    let client = reqwest::Client::builder()
        .user_agent(concat!("FuckYouFlow/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    let body = serde_json::json!({ "vote_id": id, "app_version": env!("CARGO_PKG_VERSION") });
    // One quiet second try: the server keeps one vote per id, so a repeat can
    // never count twice. The first thumbs up ever (6 November 2026) was lost to
    // a single failed connection while the same PC reached the server minutes later.
    let mut tries = 0;
    let resp = loop {
        tries += 1;
        match client.post(&url).json(&body).send().await {
            Ok(r) => break r,
            Err(e) if tries < 2 => {
                tracing::info!("thumbs up: first try failed ({}), trying once more", error_chain(&e));
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
            Err(e) => {
                tracing::warn!("thumbs up: could not reach the server: {}", error_chain(&e));
                return Err("offline".to_string());
            }
        }
    };
    let status = resp.status();
    let reply: serde_json::Value = resp.json().await.unwrap_or_default();
    if !(status.is_success() && reply["ok"] == true) {
        tracing::warn!("thumbs up: the server said {status}: {reply}");
        return Err(if status.as_u16() == 429 { "too_many" } else { "refused" }.into());
    }
    {
        let mut current = state.shared.settings.write();
        let mut next = current.clone();
        next.general.liked_app = true;
        next.save(&crate::paths::settings_file()).map_err(e)?;
        *current = next;
    }
    let _ = app.emit_to("main", "lalia://settings-changed", ());
    tracing::info!("thumbs up: counted ({})", if reply["counted"] == true { "new" } else { "already there" });
    Ok(serde_json::json!({ "count": reply["count"] }))
}

/// The user closed the "What's new" window of this version.
#[tauri::command]
pub fn whats_new_seen(app: tauri::AppHandle, state: State<'_, Arc<AppState>>, version: String) -> R<Settings> {
    let settings = {
        let mut current = state.shared.settings.write();
        let mut next = current.clone();
        next.general.whats_new_seen = version.chars().take(20).collect();
        next.save(&crate::paths::settings_file()).map_err(e)?;
        *current = next.clone();
        next
    };
    let _ = app.emit_to("main", "lalia://settings-changed", ());
    Ok(settings)
}

// ----- sharing Dictionary corrections -----

/// What sharing sends, shown in Settings beside the switch.
#[tauri::command(async)]
pub fn share_dictionary_preview(state: State<'_, Arc<AppState>>) -> R<Vec<crate::sharing::SharedRule>> {
    let rules = state.shared.db.list_rules().map_err(e)?;
    Ok(crate::sharing::shareable(&rules).into_iter().map(|(_, _, rule)| rule).collect())
}

/// The "Rate us on GitHub" card in the menu was pressed: the page has opened
/// in the browser and the card goes away for good.
#[tauri::command]
pub fn mark_rated_on_github(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> R<Settings> {
    let settings = {
        let mut current = state.shared.settings.write();
        let mut next = current.clone();
        next.general.rated_on_github = true;
        next.save(&crate::paths::settings_file()).map_err(e)?;
        *current = next.clone();
        next
    };
    let _ = app.emit_to("main", "lalia://settings-changed", ());
    Ok(settings)
}

/// The switch in Settings. From here on the choice is the user's own and the
/// default no longer applies to them.
#[tauri::command]
pub async fn share_dictionary_set(app: tauri::AppHandle, state: State<'_, Arc<AppState>>, on: bool) -> R<Settings> {
    let settings = {
        // The file first, then memory: a save that fails must leave the
        // switch where the file says it is.
        let mut current = state.shared.settings.write();
        let mut next = current.clone();
        next.privacy.share_dictionary_asked = true;
        next.privacy.share_dictionary = on;
        if on && next.privacy.share_install_id.is_empty() {
            next.privacy.share_install_id = crate::sharing::new_install_id();
        }
        next.save(&crate::paths::settings_file()).map_err(e)?;
        *current = next.clone();
        next
    };
    crate::journal::info("sharing.switched", serde_json::json!({ "on": on }));
    let _ = app.emit_to("main", "lalia://settings-changed", ());
    if on {
        let shared = state.shared.clone();
        tauri::async_runtime::spawn(async move {
            let _ = crate::sharing::sync(&shared).await;
        });
    }
    Ok(settings)
}

/// Deletes on the server everything this install sent, and switches sharing
/// off. Fails with "offline" when the server cannot be reached, and then
/// nothing here changes: the id is still needed to ask again.
#[tauri::command]
pub async fn share_dictionary_forget(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> R<Settings> {
    // Behind any batch that is on its way: one that landed after the delete
    // would put the file straight back on the server.
    let _run = crate::sharing::run_lock().await;
    let id = state.shared.settings.read().privacy.share_install_id.clone();
    crate::sharing::forget(&id).await?;
    let settings = {
        let mut current = state.shared.settings.write();
        let mut next = current.clone();
        next.privacy.share_dictionary = false;
        // Their own choice: the default must not switch it back on at the next start.
        next.privacy.share_dictionary_asked = true;
        next.privacy.share_install_id = String::new();
        next.save(&crate::paths::settings_file()).map_err(e)?;
        *current = next.clone();
        next
    };
    state.shared.db.forget_shared().map_err(e)?;
    crate::journal::info("sharing.forgotten", serde_json::json!({}));
    let _ = app.emit_to("main", "lalia://settings-changed", ());
    Ok(settings)
}

/// Writes the pack switches the way the sharing switch is written: the file
/// first, then memory.
fn set_packs(state: &AppState, change: impl FnOnce(&mut crate::settings::PackSettings)) -> R<Settings> {
    let mut current = state.shared.settings.write();
    let mut next = current.clone();
    change(&mut next.packs);
    next.save(&crate::paths::settings_file()).map_err(e)?;
    *current = next.clone();
    Ok(next)
}

/// Which ready-made dictionary this user would get, and how big it is.
#[tauri::command]
pub async fn pack_status(state: State<'_, Arc<AppState>>) -> R<crate::packs::Status> {
    let own = state.shared.settings.read().starter_language().to_string();
    Ok(crate::packs::status(&own).await)
}

/// Yes to the ready-made dictionary: download it now, and look for a newer
/// one once a day from here on.
#[tauri::command]
pub async fn pack_install(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> R<crate::packs::Applied> {
    set_packs(&state, |p| {
        p.enabled = true;
        p.asked = true;
    })?;
    let _ = app.emit_to("main", "lalia://settings-changed", ());
    let done = crate::packs::check(&state.shared, true).await.map_err(|err| err.to_string())?;
    crate::journal::info("packs.installed", serde_json::json!({ "added": done.added }));
    let _ = app.emit_to("main", "lalia://settings-changed", ());
    Ok(done)
}

/// "Not now" on the first screen. The button on the Dictionary page stays.
#[tauri::command]
pub fn pack_decline(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> R<Settings> {
    let settings = set_packs(&state, |p| p.asked = true)?;
    let _ = app.emit_to("main", "lalia://settings-changed", ());
    Ok(settings)
}

/// The light model, as the first screen offers it.
#[derive(serde::Serialize)]
pub struct LightOffer {
    pub model_id: String,
    pub display_name: String,
    pub size_bytes: u64,
}

/// Whether to show the line that offers the light model: a machine without a
/// graphics card worth using, running a heavier model, that has not said no.
#[tauri::command(async)]
pub fn light_model_offer(state: State<'_, Arc<AppState>>) -> Option<LightOffer> {
    let s = state.shared.settings.read().clone();
    let machine = crate::hw::detect().model_for_machine();
    if !crate::models::light_model_offer_due(machine, &s.asr.model_id, &s.asr.provider, s.general.light_model_declined, crate::models::light_model_fetching()) {
        return None;
    }
    crate::models::find_model(crate::models::SMALL_MODEL).map(|(spec, _)| LightOffer { model_id: spec.id, display_name: spec.display_name, size_bytes: spec.size_bytes })
}

/// "Switch to it": download the light model, check it, then use it.
#[tauri::command]
pub async fn light_model_accept(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> R<Settings> {
    let shared = state.shared.clone();
    let from = shared.settings.read().asr.model_id.clone();
    crate::journal::info("model.light_accepted", serde_json::json!({ "from": from }));
    let switched = crate::models::fetch_light_model(&app, &shared, &from).await.map_err(e)?;
    tracing::info!("light model taken by the user's choice; switched from {from}: {switched}");
    let settings = shared.settings.read().clone();
    Ok(settings)
}

/// "No, thanks": the line goes away for good and the model stays.
#[tauri::command]
pub fn light_model_decline(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> R<Settings> {
    let settings = {
        let mut current = state.shared.settings.write();
        let mut next = current.clone();
        next.general.light_model_declined = true;
        next.save(&crate::paths::settings_file()).map_err(e)?;
        *current = next.clone();
        next
    };
    crate::journal::info("model.light_declined", serde_json::json!({ "model": settings.asr.model_id }));
    let _ = app.emit_to("main", "lalia://settings-changed", ());
    Ok(settings)
}

/// OK on the line that says the ready-made dictionary updated itself.
#[tauri::command]
pub fn pack_notice_seen(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> R<Settings> {
    let settings = set_packs(&state, |p| p.notice = None)?;
    let _ = app.emit_to("main", "lalia://settings-changed", ());
    Ok(settings)
}

/// Takes the ready-made dictionary out again and stops the daily check. Rules
/// the user changed stay, as their own.
#[tauri::command]
pub async fn pack_remove(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> R<usize> {
    // Behind a check that is on its way, so it cannot put the rules back.
    let _run = crate::packs::run_lock().await;
    let removed = crate::packs::remove(&state.shared.db).map_err(e)?;
    set_packs(&state, |p| {
        p.enabled = false;
        p.asked = true;
        p.language = String::new();
        p.version = 0;
        p.notice = None;
    })?;
    crate::app::reload_engines(&state);
    crate::journal::info("packs.removed", serde_json::json!({ "rules": removed }));
    let _ = app.emit_to("main", "lalia://settings-changed", ());
    Ok(removed)
}

// ----- a sound file the user already has -----

/// Turn a recording on disk into text. Decoding, cutting and transcription all
/// happen here rather than in the dictation pipeline, because there is no
/// window to insert into, no key held down and no hurry: a long recording is
/// allowed to take a minute and to report how far it has got.
///
/// The result lands in the notepad window, in the clipboard and in History,
/// so it is reachable three ways and cannot be lost.
/// What "Sound file to text" hands back: the text, and how many pieces
/// failed twice and are missing from it.
#[derive(serde::Serialize)]
pub struct FileText {
    pub text: String,
    pub missed: usize,
}

/// The Stop button while a file is being turned into text.
#[tauri::command]
pub fn cancel_audio_file() {
    crate::audiofile::FILE_CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
}

#[tauri::command]
pub async fn transcribe_audio_file(app: tauri::AppHandle, state: State<'_, Arc<AppState>>, path: String) -> R<FileText> {
    let file = std::path::PathBuf::from(&path);
    let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.clone());
    let started = std::time::Instant::now();
    let progress = |app: &tauri::AppHandle, done: usize, total: usize, phase: &str| {
        let _ = app.emit_to("main", "lalia://file-progress", serde_json::json!({ "done": done, "total": total, "phase": phase, "file": name }));
    };

    crate::audiofile::FILE_CANCEL.store(false, std::sync::atomic::Ordering::Relaxed);
    progress(&app, 0, 1, "reading");
    let f2 = file.clone();
    let (app2, name2) = (app.clone(), name.clone());
    let samples = tokio::task::spawn_blocking(move || {
        crate::audiofile::decode_to_engine_rate(&f2, &mut |pct| {
            let _ = app2.emit_to("main", "lalia://file-progress", serde_json::json!({ "done": pct, "total": 100, "phase": "reading", "file": name2 }));
        })
    })
    .await
    .map_err(e)??;
    let audio_ms = (samples.len() as u64 * 1000) / crate::audio::TARGET_RATE as u64;

    let (settings, engine) = {
        let s = state.shared.settings.read().clone();
        (s, state.shared.engine.clone())
    };
    let lang = settings.language.whisper_code();
    let mut heard: Option<String> = None;
    // Two minutes a piece: long enough that the engine keeps its context, short
    // enough that a failure costs little and progress moves visibly.
    let cuts = crate::audiofile::cut_points(samples.len(), 120, &samples);
    let total = cuts.len();
    let mut raw = String::new();
    let mut engine_name = String::new();
    let mut model_name = String::new();
    let mut inference_ms = 0u64;
    // Pieces that failed twice. The others are kept: one stumble of the engine
    // used to throw away an hour of text.
    let mut missed = 0usize;
    let mut last_err = String::new();
    let mut start = 0usize;
    for (i, end) in cuts.iter().copied().enumerate() {
        if crate::audiofile::cancelled() {
            tracing::info!("file transcription stopped by the user at piece {}/{total}", i + 1);
            return Err(crate::audiofile::ERR_CANCELLED.into());
        }
        progress(&app, i, total, "transcribing");
        let piece = &samples[start..end];
        start = end;
        if crate::audio::is_silent(piece) {
            continue;
        }
        let wav = crate::audio::encode_wav(piece);
        // The tail of what came before is the recognition hint, exactly as it
        // is while dictating: names and endings carry across a cut that way.
        let tail: String = raw.chars().rev().take(200).collect::<Vec<_>>().into_iter().rev().collect();
        let prompt = if tail.trim().is_empty() { None } else { Some(tail.trim().to_string()) };
        let req = crate::asr::TranscriptionRequest { wav, language: lang.clone(), prompt, beam_size: settings.asr.beam_size, vad: settings.asr.vad };
        let label = format!("file piece {}", i + 1);
        let mut result = crate::asr::transcribe_in_chosen_languages(&settings.language, req.clone(), &label, |q| engine.transcribe(q)).await;
        if let Err(err) = &result {
            if !matches!(err, crate::asr::AsrError::LanguageMismatch) && !crate::audiofile::cancelled() {
                tracing::warn!("file piece {}/{total} failed ({err}); trying it once more", i + 1);
                result = crate::asr::transcribe_in_chosen_languages(&settings.language, req, &label, |q| engine.transcribe(q)).await;
            }
        }
        match result {
            Ok(t) => {
                if heard.is_none() {
                    heard = t.detected_language.clone();
                }
                if !t.text.trim().is_empty() {
                    if !raw.is_empty() {
                        raw.push(' ');
                    }
                    raw.push_str(t.text.trim());
                }
                engine_name = t.engine;
                model_name = t.model;
                inference_ms += t.inference_ms;
            }
            Err(err) => {
                tracing::error!("file piece {}/{total} failed twice, left out: {err}", i + 1);
                missed += 1;
                last_err = err.to_string();
            }
        }
    }
    if raw.trim().is_empty() {
        if missed > 0 {
            return Err(format!("{missed} of {total} pieces could not be transcribed: {last_err}"));
        }
        return Err("no speech was found in this recording".into());
    }

    progress(&app, total, total, "cleaning");
    let opts = crate::cleanup::CleanupOptions {
        intensity: settings.cleanup.intensity.clone(),
        remove_fillers: settings.cleanup.remove_fillers,
        resolve_self_corrections: settings.cleanup.resolve_self_corrections,
        auto_punctuate: settings.cleanup.auto_punctuate,
        auto_capitalize: settings.cleanup.auto_capitalize,
        trailing_punctuation: true,
        capitalize_first: true,
        language: settings.language.effective(heard.as_deref(), &raw),
        dictionary_language: Some(settings.language.dictionary_code(&settings.language.effective(heard.as_deref(), &raw))),
    };
    let outcome = {
        let dict = state.shared.dict.read();
        let snips = state.shared.snippets.read();
        crate::cleanup::run_deterministic(&raw, &opts, &dict, &snips)
    };
    let text = outcome.cleaned.trim().to_string();

    // On the clipboard straight away: the user asked for text, and text they
    // can paste is the whole point.
    let t2 = text.clone();
    let _ = tokio::task::spawn_blocking(move || crate::insertion::copy_only(&t2)).await;

    if settings.privacy.keep_history {
        let word_count = crate::cleanup::deterministic::word_count(&text);
        let entry = HistoryEntry {
            id: crate::db::new_id(),
            created_at: crate::db::ts_now(),
            raw_text: raw.clone(),
            cleaned_text: outcome.cleaned.clone(),
            final_text: text.clone(),
            language: lang.clone(),
            detected_language: None,
            app_name: Some("Sound file".into()),
            app_process: Some(name.clone()),
            app_category: Some("file".into()),
            cleanup_mode: format!("{:?}", settings.cleanup.intensity).to_lowercase(),
            rules_applied: outcome.applied.clone(),
            audio_ms,
            latency_ms: started.elapsed().as_millis() as u64,
            inference_ms,
            word_count,
            engine: Some(engine_name),
            model: Some(model_name),
            insertion_method: Some("file".into()),
            status: "success".into(),
            // History owns the text. The selected recording stays with its owner.
            audio_path: None,
            context_used: false,
            retried: false,
            undone: false,
            edited_text: None,
            audio_kept: false,
        };
        if let Err(err) = state.shared.db.insert_history(&entry) {
            tracing::error!("history insert failed for {name}: {err}");
        }
        let _ = app.emit_to("main", "lalia://history-changed", ());
        let _ = state.shared.db.bump_daily(word_count, audio_ms, outcome.rule_ids.len() as u64);
    }

    tracing::info!("file transcribed: {name}, {} s audio, {} pieces ({missed} missing), {} ms inference, {} chars", audio_ms / 1000, total, inference_ms, text.chars().count());
    crate::journal::info(
        "file.transcribed",
        serde_json::json!({ "audio_ms": audio_ms, "pieces": total, "missed": missed, "inference_ms": inference_ms, "chars": text.chars().count(), "took_ms": started.elapsed().as_millis() as u64 }),
    );
    crate::scratch::show(&app, &text, "file", Some(name.clone()), "file");
    Ok(FileText { text, missed })
}

/// Recordings of dictations that were cut short by a crash or a forced close,
/// newest first (see `spool`).
#[tauri::command]
pub fn interrupted_recordings() -> Vec<crate::spool::Interrupted> {
    crate::spool::list()
}

/// Throws one interrupted recording away: the user said no, or its text is
/// already in History.
#[tauri::command]
pub fn discard_interrupted(path: String) -> R<()> {
    crate::spool::discard(&path)
}

/// What the notepad window should hold right now, for a webview that has just
/// come up and missed the event.
#[tauri::command]
pub fn scratch_last() -> Option<crate::scratch::ScratchPayload> {
    crate::scratch::last()
}

/// The file endings the picker offers.
#[tauri::command]
pub fn audio_file_extensions() -> Vec<String> {
    crate::audiofile::SUPPORTED.iter().map(|s| s.to_string()).collect()
}

/// The native "choose a file" box, filtered to sound the app can read. Done in
/// Rust so the interface needs no extra package for it.
#[tauri::command]
pub async fn pick_audio_file(app: tauri::AppHandle) -> R<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .add_filter("Sound", crate::audiofile::SUPPORTED)
        .pick_file(move |chosen| {
            let _ = tx.send(chosen);
        });
    let picked = rx.await.map_err(e)?;
    Ok(picked.map(|p| p.to_string()))
}

/// The "do not show this again" box at the bottom of the notepad window. It is
/// the same switch as the one in Settings, reachable at the moment the window
/// is in the way, which is the only moment a user actually wants it.
#[tauri::command]
pub async fn set_notepad_when_lost(app: tauri::AppHandle, state: State<'_, Arc<AppState>>, enabled: bool) -> R<()> {
    let mut settings = state.shared.settings.read().clone();
    settings.insertion.notepad_when_lost = enabled;
    settings.save(&crate::paths::settings_file()).map_err(e)?;
    *state.shared.settings.write() = settings.clone();
    let _ = state.shared.tx.send(PipelineMsg::SettingsChanged);
    let _ = app.emit_to("main", "lalia://settings-changed", ());
    tracing::info!("notepad when text is lost: {}", if enabled { "on" } else { "off" });
    Ok(())
}

// ----- updates -----

/// The version of the running program. Answered from the binary itself, so the
/// Settings page can show it without asking the server anything.
/// Linux only: whether the two permissions the shortcut and the paste need
/// are in place. A missing virtual keyboard is retried here, so the answer
/// turns green by itself once the user has added the rule.
#[derive(Debug, Clone, serde::Serialize)]
pub struct InputStatus {
    pub linux: bool,
    pub keyboard: bool,
    pub virtual_keyboard: bool,
}

#[tauri::command]
pub fn linux_input_status() -> InputStatus {
    #[cfg(target_os = "linux")]
    {
        if !crate::insertion::linux::virtual_keyboard_ready() {
            crate::insertion::linux::ensure_started();
        }
        InputStatus {
            linux: true,
            keyboard: crate::hotkey::linux::KEYBOARD_OK.load(std::sync::atomic::Ordering::Relaxed),
            virtual_keyboard: crate::insertion::linux::virtual_keyboard_ready(),
        }
    }
    #[cfg(not(target_os = "linux"))]
    InputStatus { linux: false, keyboard: true, virtual_keyboard: true }
}

#[tauri::command]
pub fn app_version(app: tauri::AppHandle) -> String {
    app.package_info().version.to_string()
}

/// What the UI shows when it asks "there is a new version, shall I get it?".
#[derive(Debug, Clone, serde::Serialize)]
pub struct UpdateInfo {
    pub available: bool,
    /// The version waiting on the server, empty when there is none.
    pub version: String,
    pub current: String,
    /// The release notes, as written in the manifest.
    pub notes: Option<String>,
    pub date: Option<String>,
    /// False when the models still sit inside the install folder. The update
    /// that is published carries the program alone, so installing it would
    /// take the models with the old version and leave the app with no engine
    /// to speak of. In that state the user is sent to the site for the full
    /// installer, and `install_update` refuses.
    pub small_download: bool,
}

/// What the last check found, kept so that the install button gets exactly the
/// version the user was shown. Asking the server a second time could hand them
/// a different one, or nothing at all if the server hiccups in between.
static FOUND_UPDATE: std::sync::Mutex<Option<tauri_plugin_updater::Update>> = std::sync::Mutex::new(None);

/// True while a download is on its way. The check runs on its own fifteen
/// seconds after any window opens, so without this it could land in the middle
/// of an install and swap the answer under it.
static INSTALLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

async fn look_for_update(app: &tauri::AppHandle) -> R<Option<tauri_plugin_updater::Update>> {
    use tauri_plugin_updater::UpdaterExt;
    app.updater().map_err(e)?.check().await.map_err(e)
}

/// Asks the update server whether a newer version exists. Downloads nothing.
#[tauri::command]
pub async fn check_for_update(app: tauri::AppHandle) -> R<UpdateInfo> {
    let current = app.package_info().version.to_string();
    let found = look_for_update(&app).await?;
    let info = match &found {
        Some(u) => UpdateInfo {
            available: true,
            version: u.version.clone(),
            current,
            notes: u.body.clone(),
            date: u.date.map(|d| d.to_string()),
            small_download: crate::models::models_are_external(),
        },
        None => UpdateInfo { available: false, version: String::new(), current, notes: None, date: None, small_download: crate::models::models_are_external() },
    };
    if INSTALLING.load(std::sync::atomic::Ordering::Relaxed) {
        tracing::info!("an install is under way; the answer already in hand stays");
    } else {
        *FOUND_UPDATE.lock().map_err(|_| "update lock")? = found;
    }
    tracing::info!("update check: {} (running {})", if info.available { info.version.as_str() } else { "nothing newer" }, info.current);
    crate::journal::info("update.checked", serde_json::json!({ "available": info.available, "version": info.version }));
    Ok(info)
}

/// Downloads and installs the update the user just said yes to. The installer
/// closes the app and starts the new one, so this call normally never returns.
#[tauri::command]
pub async fn install_update(app: tauri::AppHandle) -> R<()> {
    // The published update has no models in it. Installing it over a copy
    // whose models still live in the install folder would delete them, and
    // the app would come back up with nothing to transcribe with.
    if !crate::models::models_are_external() {
        tracing::warn!("update refused: the models are still inside the install folder");
        return Err("this copy has to be updated from the site: fuckyouflow.app".into());
    }
    // One install at a time. The bar on top and the button in Settings can both
    // ask; a plain store let the second request clear the first one's flag
    // while it was still downloading (Greptile, 11 September 2026).
    if INSTALLING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Err("an update is already downloading".into());
    }
    // Whatever the last check found, and nothing else.
    let update = match FOUND_UPDATE.lock() {
        Ok(mut slot) => slot.take(),
        Err(_) => {
            INSTALLING.store(false, std::sync::atomic::Ordering::SeqCst);
            return Err("update lock".into());
        }
    };
    let Some(update) = update else {
        INSTALLING.store(false, std::sync::atomic::Ordering::Relaxed);
        return Err("ask the server first".into());
    };
    let version = update.version.clone();
    tracing::info!("downloading update {version}");
    let got = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
    let app2 = app.clone();
    let got2 = got.clone();
    let got_it = update
        .download(
            move |chunk, total| {
                let sofar = got2.fetch_add(chunk as u64, std::sync::atomic::Ordering::Relaxed) + chunk as u64;
                let _ = app2.emit("lalia://update-progress", serde_json::json!({ "received": sofar, "total": total }));
            },
            || {
                tracing::info!("update downloaded, handing over to the installer");
            },
        )
        .await;
    if let Err(err) = got_it {
        // Put it back, so the button works on a second try without another
        // trip to the server.
        if let Ok(mut slot) = FOUND_UPDATE.lock() {
            *slot = Some(update);
        }
        INSTALLING.store(false, std::sync::atomic::Ordering::Relaxed);
        return Err(e(err));
    }
    crate::journal::info("update.installing", serde_json::json!({ "version": version }));
    let _ = app.emit("lalia://update-progress", serde_json::json!({ "received": 0, "total": 0, "installing": true }));
    // The installer ends this process itself, so the normal way out never
    // runs. Take the tray icon down here, or it stays painted on the taskbar
    // until the user waves the mouse over it. On Linux the install can still
    // fail (the password prompt for a .deb can be cancelled), so the icon
    // comes down there only once it has worked, just before the restart.
    #[cfg(target_os = "windows")]
    crate::app::drop_tray(&app);
    if let Err(err) = update.install(got_it.expect("checked just above")) {
        if let Ok(mut slot) = FOUND_UPDATE.lock() {
            *slot = Some(update);
        }
        INSTALLING.store(false, std::sync::atomic::Ordering::Relaxed);
        return Err(e(err));
    }
    // On Windows the installer has ended this process by now. On Linux the new
    // AppImage or .deb is already in place and nothing else will start it, so
    // the app starts itself again; `restart` finds an AppImage through
    // $APPIMAGE. Measured on 26 September 2026: without this, Update now
    // replaced the file and left the old version running with its tray icon
    // already gone.
    #[cfg(not(target_os = "windows"))]
    {
        let engine = app.state::<Arc<AppState>>().shared.engine.clone();
        engine.stop().await;
        tracing::info!("update {version} installed, starting the new version");
        crate::app::drop_tray(&app);
        app.restart()
    }
    #[cfg(target_os = "windows")]
    {
        Ok(())
    }
}

// ----- the pill: dragging it and docking it -----

/// The pill was dropped with its top-left corner at (x, y) on screen. It is
/// docked to the nearest edge at that spot, the setting is saved, and the
/// window is moved to exactly where the dock says, so what the user sees is
/// what every later dictation gets.
#[tauri::command]
pub fn overlay_dock(app: tauri::AppHandle, state: State<'_, Arc<AppState>>, x: i32, y: i32) -> R<Settings> {
    let Some(w) = app.get_webview_window("overlay") else { return Err("no overlay window".into()) };
    let (edge, along) = crate::overlay::dock_at(&w, x, y);
    let mut s = state.shared.settings.read().clone();
    s.overlay.position = crate::settings::OverlayPosition::Docked;
    s.overlay.dock_edge = edge.to_string();
    s.overlay.dock_along = along;
    s.save(&crate::paths::settings_file()).map_err(e)?;
    *state.shared.settings.write() = s.clone();
    crate::overlay::place(&w, &s.overlay, 0);
    crate::journal::info("overlay.docked", serde_json::json!({ "edge": edge, "along": along }));
    let _ = app.emit_to("main", "lalia://settings-changed", ());
    Ok(s)
}

/// Put the pill on screen for a few seconds, idle and holding the mouse, so
/// the user can drag it without having to dictate at the same time. If a
/// dictation starts meanwhile the pipeline owns the pill and this does not
/// hide it.
#[tauri::command]
pub fn overlay_preview(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) {
    let settings = state.shared.settings.read().clone();
    crate::overlay::emit_state(&app, crate::overlay::OverlayPayload { state: crate::overlay::OverlayState::Idle, message: None, preview: None, can_retry: false, seconds: 0.0, movable: true });
    crate::overlay::show(&app, &settings.overlay, 0);
    let snapshot = state.shared.snapshot.clone();
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(15)).await;
        if snapshot.lock().phase != crate::pipeline::Phase::Idle {
            return;
        }
        crate::overlay::emit_state(&app2, crate::overlay::OverlayPayload { state: crate::overlay::OverlayState::Idle, message: None, preview: None, can_retry: false, seconds: 0.0, movable: false });
        let hide = app2.state::<Arc<AppState>>().shared.settings.read().overlay.hide_when_idle;
        if hide {
            crate::overlay::hide(&app2);
        }
    });
}
