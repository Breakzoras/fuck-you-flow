//! Application wiring: state, tray icon, hotkeys, autostart, startup sequence.

use std::sync::Arc;

use parking_lot::{Mutex, RwLock};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::audio::AudioCapture;
use crate::cleanup::dictionary::DictionaryEngine;
use crate::cleanup::snippets::SnippetEngine;
use crate::db::Db;
use crate::engine::EngineManager;
use crate::hotkey::{Chord, ChordId};
use crate::pipeline::{Phase, PipelineMsg, PipelineSnapshot, Shared};
use crate::settings::Settings;

pub struct AppState {
    pub shared: Arc<Shared>,
}

pub fn apply_hotkeys(settings: &Settings) {
    let mut list = Vec::new();
    if let Ok(c) = Chord::parse(&settings.hotkeys.push_to_talk) {
        list.push((ChordId::PushToTalk, c));
    }
    if let Ok(c) = Chord::parse(&settings.hotkeys.hands_free) {
        list.push((ChordId::HandsFree, c));
    }
    if let Ok(c) = Chord::parse(&settings.hotkeys.paste_last) {
        list.push((ChordId::PasteLast, c));
    }
    if let Ok(c) = Chord::parse(&settings.hotkeys.quick_history) {
        list.push((ChordId::QuickHistory, c));
    }
    crate::hotkey::set_bindings(list);
}

pub fn reload_engines(state: &AppState) {
    reload_dictionary(&state.shared);
    let snippets = state.shared.db.list_snippets().unwrap_or_default();
    *state.shared.snippets.write() = SnippetEngine::new(snippets);
}

/// Rebuilds the Dictionary the dictations run through, after its rows changed.
pub fn reload_dictionary(shared: &Shared) {
    let rules = shared.db.list_rules().unwrap_or_default();
    let exceptions = shared.db.list_rule_exceptions().unwrap_or_default();
    let mut dict = DictionaryEngine::new(rules, exceptions);
    // The names said most in the last month go first in the recognition
    // prompt. Counted before the lock, so a dictation starting now never waits.
    dict.count_said(&shared.db.recent_final_texts(30, 3000).unwrap_or_default());
    *shared.dict.write() = dict;
}

/// Windows starts whatever path the entry names, so only the installed copy may
/// ever write it. A run from the build folder used to claim the entry, and then
/// every boot started that build while the installed copy sat unused and could
/// never update itself (measured 10 September 2026). Switching autostart off is
/// always allowed, from any copy.
/// Returns whether the Windows entry now matches what was asked. A caller that
/// gets `false` must not leave the switch showing on: it did nothing, and a
/// switch that lies is worse than one that refuses.
pub fn set_autostart(app: &tauri::AppHandle, enabled: bool) -> bool {
    if enabled && !is_installed_copy() {
        tracing::info!(
            "startup entry left alone: this copy is not the installed one ({})",
            std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()
        );
        return false;
    }
    let manager = app.autolaunch();
    let r = if enabled { manager.enable() } else { manager.disable() };
    if let Err(e) = r {
        tracing::warn!("autostart change failed: {e}");
        return false;
    }
    true
}

/// Whether `exe` is the copy the installer put down. The installer leaves its
/// uninstaller next to the program and nothing else does, so that file is the
/// marker. A run from the build folder or a loose copy has no such neighbour.
pub fn installed_marker(exe: &std::path::Path) -> bool {
    // Linux: the .deb puts the program under /usr, and an AppImage announces
    // itself through $APPIMAGE (the autostart entry then points at that file).
    #[cfg(target_os = "linux")]
    if exe.starts_with("/usr/") || std::env::var_os("APPIMAGE").is_some() {
        return true;
    }
    exe.parent().map(|dir| dir.join("uninstall.exe").is_file()).unwrap_or(false)
}

fn is_installed_copy() -> bool {
    std::env::current_exe().map(|p| installed_marker(&p)).unwrap_or(false)
}

#[cfg(test)]
mod startup_tests {
    use super::installed_marker;

    #[test]
    fn only_a_folder_with_the_uninstaller_counts_as_installed() {
        let dir = std::env::temp_dir().join(format!("fuckyouflow-marker-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("fuckyouflow.exe");
        assert!(!installed_marker(&exe), "a bare folder is a developer run");
        std::fs::write(dir.join("uninstall.exe"), b"").unwrap();
        assert!(installed_marker(&exe), "the uninstaller next to it marks the installed copy");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

pub fn build(app: &tauri::App) -> anyhow::Result<()> {
    crate::paths::ensure_all()?;
    // The installer ships the engine and the models next to the executable; the
    // app must know that folder before anything looks for either of them.
    let resource_dir = match app.path().resource_dir() {
        Ok(res) => {
            let bundled = res.join("bundled");
            if bundled.exists() {
                tracing::info!("bundled engine and models found at {}", bundled.display());
                crate::paths::set_bundled_dir(bundled);
            }
            Some(res)
        }
        Err(err) => {
            // Without this we cannot tell an installed copy from a developer
            // run, and the update flow has to assume the worst.
            tracing::warn!("cannot find where the program lives: {err}");
            None
        }
    };
    // Get the models out of the install folder before anything looks for them.
    // On the same disk this is a rename and costs nothing; see the function for
    // why it has to happen at all.
    // Linux packages install into a read-only place (/usr/lib, or the AppImage's
    // own mount) and replace themselves whole, so the models stay where they are.
    #[cfg(target_os = "linux")]
    let _ = &resource_dir;
    #[cfg(not(target_os = "linux"))]
    if !crate::models::migrate_bundled_models(resource_dir.as_deref()) {
        tracing::warn!("a model is still inside the install folder; this copy updates from the site");
    }
    // A fresh install has no settings file yet. That is the only moment the
    // machine's own language may choose the defaults; after it, the user's
    // choice stands and is never overwritten.
    let fresh_install = !crate::paths::settings_file().exists();
    let mut settings = Settings::load(&crate::paths::settings_file());
    crate::journal::set_verbose(settings.general.debug_mode);
    // Point the Windows startup entry at this copy. It used to be written only
    // when the user saved the settings, so after an install it still named the
    // old path and Windows started a program that was no longer there
    // (8 September 2026). `set_autostart` decides whether this copy is allowed
    // to claim the entry.
    if settings.general.autostart {
        set_autostart(&app.handle().clone(), true);
    }
    if fresh_install {
        let locale = crate::hw::user_locale();
        let greek = locale.starts_with("el");
        settings.general.ui_language = if greek { "el" } else { "en" }.into();
        // Anyone whose language is other than English mixes English words into their
        // own sentences all day, so the mixed mode (own language plus English)
        // earns its cost for them. An English speaker gets English alone, which
        // is both faster and more accurate. A locale the engine cannot dictate
        // in falls back to guessing among everything.
        let own = locale.split(['-', '_']).next().unwrap_or("").to_string();
        settings.language.mode = if locale.starts_with("en") {
            crate::settings::LanguageMode::English
        } else if crate::languages::is_choice(&own) {
            settings.language.primary = own;
            crate::settings::LanguageMode::Multi
        } else {
            crate::settings::LanguageMode::Auto
        };
        tracing::info!("fresh install: locale {locale} -> interface {}, dictation {:?}", settings.general.ui_language, settings.language.mode);
        crate::journal::info("app.first_run", serde_json::json!({ "locale": locale, "ui": settings.general.ui_language, "dictation": format!("{:?}", settings.language.mode) }));
        let _ = settings.save(&crate::paths::settings_file());
    }
    let hw = crate::hw::detect();
    tracing::info!("machine: {}", hw.summary());
    crate::journal::info(
        "app.start",
        serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "machine": hw.summary(),
            "debug_mode": settings.general.debug_mode,
        }),
    );
    let mut changed = false;
    // The model the hardware calls for. On a fresh install it is taken as it
    // is; on a machine that already runs something heavier it is only offered.
    let machine_model = hw.model_for_machine();
    // A fresh install that should run the light model, which the installer
    // does not carry: it is downloaded after startup and taken once verified.
    let mut fetch_light = false;
    // First start on this machine: threads and model from the hardware.
    if !settings.general.machine_profiled {
        settings.asr.threads = hw.engine_threads();
        settings.general.threads_spare_core = true;
        let tier = match machine_model {
            "large-v3-q5_0" => "strong",
            "large-v3-turbo-q5_0" => "middle",
            _ => "weak",
        };
        // Only ever lighter than the default, never heavier.
        if tier != "strong" && settings.asr.model_id == "large-v3-q5_0" {
            settings.asr.model_id = "large-v3-turbo-q5_0".into();
        }
        fetch_light = tier == "weak";
        settings.general.machine_profiled = true;
        changed = true;
        tracing::info!("machine profiled ({tier}): {} threads, model {}, wants {machine_model}", settings.asr.threads, settings.asr.model_id);
        // The one record that tells us, from a stranger's machine, what the app
        // decided on its own and whether that decision was right.
        crate::journal::info(
            "machine.profiled",
            serde_json::json!({
                "gpu": hw.best_gpu().map(|g| g.name.clone()),
                "vendor": hw.best_gpu().map(|g| g.vendor.clone()),
                "vram_mb": hw.best_gpu().map(|g| g.vram_mb),
                "logical_cores": hw.logical_cores,
                "ram_mb": hw.ram_mb,
                "vulkan": hw.vulkan_runtime,
                "cuda": hw.cuda_driver,
                "chose_threads": settings.asr.threads,
                "chose_model": settings.asr.model_id,
                "tier": tier,
                "wants_model": machine_model,
                "card_used": hw.useful_gpu().is_some(),
            }),
        );
    }
    // Machines profiled by 0.9.14 or earlier: a thread count the app chose
    // that took every core moves to the one that leaves a core free. Once only,
    // and never a number the user typed in.
    if !settings.general.threads_spare_core {
        let old = crate::hw::engine_threads_before_spare_core(hw.logical_cores);
        let new = hw.engine_threads();
        if settings.asr.threads == old && old != new {
            tracing::info!("threads {old} -> {new}: one core stays free for the microphone");
            crate::journal::info("threads.spare_core", serde_json::json!({ "from": old, "to": new, "logical_cores": hw.logical_cores }));
            settings.asr.threads = new;
        }
        settings.general.threads_spare_core = true;
        changed = true;
    }
    // The configured model is not on disk (fresh install): take a shipped one.
    if let Some(id) = crate::models::preferred_installed_model(&settings.asr.model_id) {
        tracing::info!("model {} is not present; switching to the bundled {}", settings.asr.model_id, id);
        settings.asr.model_id = id;
        changed = true;
    }
    #[cfg(target_os = "linux")]
    crate::models::adopt_bundled_models_linux(&settings.asr.model_id);
    // A graphics card that is sitting right there should be doing the work.
    // Any modern card can, through Vulkan, AMD and Intel included; the engine
    // runs roughly six times faster on one than on the processor. The first
    // AMD tester, on 7 September 2026, found the card switched off with the
    // engine reported as missing and had to turn it on by hand before the app
    // did anything useful. So: correct it at startup, once, and say so in the
    // journal. A user who deliberately turned the card off is never overruled
    // (`gpu_choice_by_user`).
    {
        let vulkan_build = crate::asr::whisper_server::find_runtime_exe_for("vulkan").is_some();
        if crate::hw::should_switch_to_gpu(
            settings.asr.use_gpu,
            &settings.asr.backend,
            settings.general.gpu_choice_by_user,
            // a card too small to beat the processor is left alone
            hw.useful_gpu().is_some(),
            hw.vulkan_runtime,
            vulkan_build,
        ) {
            let card = hw.useful_gpu().map(|g| g.name.clone()).unwrap_or_default();
            settings.asr.use_gpu = true;
            settings.asr.backend = "auto".into();
            changed = true;
            tracing::info!("graphics card found ({card}) while the engine was set to the processor; switching it on");
            crate::journal::info(
                "gpu.auto_enabled",
                serde_json::json!({ "card": card, "vendor": hw.best_gpu().map(|g| g.vendor.clone()), "vulkan": hw.vulkan_runtime, "cuda": hw.cuda_driver }),
            );
        }
    }
    // A card remembered as failed is tried again once the machine shows a
    // different one (a new card, or the settings file carried to another PC).
    if !settings.general.gpu_failed_card.is_empty() && hw.best_gpu().map(|g| g.name.as_str()) != Some(settings.general.gpu_failed_card.as_str()) {
        tracing::info!("the card that failed ({}) is not the best one any more; trying cards again", settings.general.gpu_failed_card);
        settings.general.gpu_failed_card.clear();
        changed = true;
    }
    // Sharing the Dictionary's corrections is on unless the user switched it
    // off. When their file could not be read their choice is unknown, and
    // then nothing is sent this run.
    // When a rollback to 0.9.13 dropped the choice, it is held off and saved
    // that way, until the user sets it again.
    if crate::settings::privacy_choices_unknown() {
        settings.privacy.hold_sharing_unknown();
    } else if settings.privacy.share_choice_lost(crate::db::Db::schema_version_at(&crate::paths::db_file())) {
        tracing::info!("sharing: the choice was lost from settings (an older version saved them); held off");
        settings.privacy.hold_sharing_unknown();
        changed = true;
    } else if settings.privacy.settle_sharing() {
        changed = true;
    }
    // Never on top of a file that could not be read: that would replace the
    // user's real choices with the defaults this run started from.
    if changed && !crate::settings::read_failed() {
        let _ = settings.save(&crate::paths::settings_file());
    }
    let settings = settings;
    crate::logging::set_redaction(settings.privacy.redact_logs);
    let db = Arc::new(Db::open(&crate::paths::db_file())?);
    // Installations from before 0.9.15 did not keep `engine_ever_ready`: one
    // dictation in History is proof enough that the engine worked here.
    let mut settings = settings;
    if !settings.general.engine_ever_ready && db.has_history().unwrap_or(false) {
        settings.general.engine_ever_ready = true;
        if !crate::settings::read_failed() {
            let _ = settings.save(&crate::paths::settings_file());
        }
    }
    let settings = settings;
    // 0.9.12: every rule takes the language its letters show, and edits that
    // taught nothing under the old rules are read once more. Both are safe to
    // repeat; the second one runs once, behind a marker file.
    match db.assign_rule_languages() {
        Ok(n) if n > 0 => tracing::info!("dictionary: {n} rules now carry the language their letters show"),
        Ok(_) => {}
        Err(e) => tracing::warn!("dictionary: languages not assigned: {e}"),
    }
    let relearn_marker = crate::paths::local_dir().join("learning-v2.done");
    if !relearn_marker.exists() {
        match crate::learning::relearn_past_edits(&db) {
            Ok(n) => {
                tracing::info!("learning: past edits read again, {n} new suggestions");
                crate::journal::info("learning.relearned", serde_json::json!({ "suggestions": n }));
                let _ = std::fs::write(&relearn_marker, b"");
            }
            Err(e) => tracing::warn!("learning: past edits not read again: {e}"),
        }
    }
    // 0.9.13: rules the old learning made against words the user keeps (one
    // History edit made "το -> αυτό" on 26 September 2026) are switched off,
    // once, behind their own marker.
    let kept_marker = crate::paths::local_dir().join("learning-v3.done");
    if !kept_marker.exists() {
        match crate::learning::switch_off_rules_against_kept_words(&db) {
            Ok(n) => {
                tracing::info!("learning: {n} learned rules switched off, they rewrote words the user keeps");
                crate::journal::info("learning.rules_switched_off", serde_json::json!({ "rules": n }));
                let _ = std::fs::write(&kept_marker, b"");
            }
            Err(e) => tracing::warn!("learning: learned rules not checked: {e}"),
        }
    }
    // A history an older build wrote under the old folder name, after the move.
    for orphan in crate::paths::take_orphan_histories() {
        match db.merge_from(&orphan) {
            Ok(n) => {
                tracing::info!("merged {n} dictations from a second history at {}", orphan.display());
                crate::journal::info("profile.merged", serde_json::json!({ "rows": n }));
            }
            Err(err) => {
                tracing::warn!("could not merge the history at {}: {err}", orphan.display());
                crate::journal::warn("profile.merge_failed", serde_json::json!({ "error": err.to_string() }));
            }
        }
    }

    // retention
    if let Some(days) = settings.privacy.retention_days {
        if let Ok(paths) = db.delete_history_older_than(days) {
            for p in paths {
                crate::paths::remove_kept_audio(&p);
            }
        }
    }
    let pruned = crate::paths::prune_kept_audio(crate::paths::KEPT_AUDIO_DAYS);
    if pruned > 0 {
        tracing::info!("deleted {pruned} kept recordings older than {} days", crate::paths::KEPT_AUDIO_DAYS);
        crate::journal::info("audio.pruned", serde_json::json!({ "files": pruned }));
    }
    // Leftovers nobody can miss (old program files, old pre-upgrade copies).
    crate::storage::auto_tidy();

    let audio = AudioCapture::new(settings.audio.preroll_ms, settings.audio.max_recording_seconds);
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<PipelineMsg>();
    let shared = Arc::new(Shared {
        settings: Arc::new(RwLock::new(settings.clone())),
        db: db.clone(),
        audio: audio.clone(),
        engine: Arc::new(EngineManager::new()),
        dict: Arc::new(RwLock::new(DictionaryEngine::empty())),
        snippets: Arc::new(RwLock::new(SnippetEngine::empty())),
        snapshot: Arc::new(Mutex::new(PipelineSnapshot { phase: Phase::Idle, hands_free: false, last_error: None, last_transcript: None, mic_open: false, new_mic: None })),
        tx: tx.clone(),
    });
    let state = Arc::new(AppState { shared: shared.clone() });
    reload_engines(&state);
    app.manage(state.clone());

    // hotkeys: forward to the pipeline
    let (hk_tx, mut hk_rx) = tokio::sync::mpsc::unbounded_channel::<crate::hotkey::HotkeyEvent>();
    apply_hotkeys(&settings);
    crate::hotkey::install(hk_tx);
    let tx2 = tx.clone();
    let shared_hk = shared.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(ev) = hk_rx.recv().await {
            tracing::debug!("hotkey event {ev:?}");
            // The pipeline may be busy writing for minutes on a slow machine
            // and reads this queue only afterwards, so Escape is also told to
            // it directly.
            if matches!(ev, crate::hotkey::HotkeyEvent::Escape) && shared_hk.snapshot.lock().phase == crate::pipeline::Phase::Processing {
                crate::pipeline::CANCEL_PROCESSING.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            let _ = tx2.send(PipelineMsg::Hotkey(ev));
        }
    });

    // Dictionary corrections, for a user who agreed to share them. It does
    // nothing at all until they have.
    crate::sharing::spawn(shared.clone());
    crate::packs::spawn(app.handle().clone(), shared.clone());

    // The light model: fetched on its own for a fresh install that needs it,
    // offered on the first screen to one that already runs a heavier model.
    if fetch_light && settings.asr.model_id != crate::models::SMALL_MODEL {
        let (handle, shared2, from) = (app.handle().clone(), shared.clone(), settings.asr.model_id.clone());
        tauri::async_runtime::spawn(async move {
            match crate::models::fetch_light_model(&handle, &shared2, &from).await {
                Ok(switched) => {
                    tracing::info!("light model ready; switched from {from}: {switched}");
                    crate::journal::info("model.light_auto", serde_json::json!({ "from": from, "switched": switched }));
                }
                Err(err) => {
                    // The first screen offers it again from here on.
                    tracing::warn!("light model not downloaded: {err}");
                    crate::journal::warn("model.light_auto_failed", serde_json::json!({ "from": from, "error": err.to_string() }));
                }
            }
        });
    } else if crate::models::light_model_offer_due(machine_model, &settings.asr.model_id, &settings.asr.provider, settings.general.light_model_declined, false) {
        crate::journal::info("model.light_offered", serde_json::json!({ "model": settings.asr.model_id, "card": hw.best_gpu().map(|g| g.name.clone()) }));
    }

    // clipboard owner thread, warm early
    crate::insertion::ensure_started();

    // A dictation cut short by a crash or a forced close left its sound on
    // disk. It moves aside before the first new dictation can start; the home
    // page offers to turn it into text.
    let interrupted = crate::spool::rescue_leftovers();
    if interrupted > 0 {
        tracing::warn!("{interrupted} interrupted recording(s) kept for the home page");
    }

    // pipeline
    crate::pipeline::spawn(app.handle().clone(), shared.clone(), rx);
    let _ = tx.send(PipelineMsg::SettingsChanged);

    // engine start + watchdog
    {
        let handle = app.handle().clone();
        let shared2 = shared.clone();
        tauri::async_runtime::spawn(async move {
            let s = shared2.settings.read().clone();
            crate::local_api::apply(shared2.engine.clone(), s.privacy.local_api, s.privacy.local_api_port);
            shared2.engine.apply(&handle, &s).await;
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(5));
            // The light model is fetched after a failure at most once a run.
            let mut light_tried = false;
            // The microphones at the last look; none before the first.
            let mut mics_before: Option<Vec<crate::audio::DeviceInfo>> = None;
            loop {
                tick.tick().await;
                let s = shared2.settings.read().clone();
                shared2.engine.ensure_alive(&handle, &s).await;
                let status = shared2.engine.info().status;
                if status == crate::asr::EngineStatus::Ready && !s.general.engine_ever_ready {
                    remember_engine_worked(&handle, &shared2);
                }
                if !light_tried
                    && crate::engine::light_model_due_after_failure(s.general.engine_ever_ready, shared2.engine.gpu_failed_this_run(), status, &s.asr.model_id, &s.asr.provider)
                {
                    light_tried = true;
                    take_light_model_after_failure(&handle, &shared2, &s.asr.model_id);
                }
                // microphone watchdog: re-open if the warm stream stopped delivering
                let idle = shared2.snapshot.lock().phase == Phase::Idle;
                if s.audio.keep_stream_warm && idle && (!shared2.audio.is_open() || !shared2.audio.is_alive()) {
                    tracing::warn!("microphone stream went silent, re-opening");
                    let audio = shared2.audio.clone();
                    let choice = s.audio.clone();
                    let _ = tokio::task::spawn_blocking(move || audio.open(crate::audio::preferred_device(&choice))).await;
                }
                // Microphones plugged in or out (0.9.25).
                let Ok(now) = tokio::task::spawn_blocking(crate::audio::list_devices).await else { continue };
                watch_microphones(&handle, &shared2, &s, &mut mics_before, now).await;
            }
        });
    }

    build_tray(app)?;

    // First run: show the dashboard so the user can finish setup.
    if !settings.general.first_run_done {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.show();
        }
    }
    Ok(())
}

/// Looks at the microphones every few seconds (0.9.25). A real microphone
/// plugged in that the user never chose or turned down opens Home, which asks
/// whether to use it. When the chosen microphone, or an earlier choice higher
/// up than the one open, comes back, the warm stream moves to it while nothing
/// is being recorded.
async fn watch_microphones(
    app: &tauri::AppHandle,
    shared: &Arc<Shared>,
    s: &crate::settings::Settings,
    before: &mut Option<Vec<crate::audio::DeviceInfo>>,
    now: Vec<crate::audio::DeviceInfo>,
) {
    // An empty list is a listing that failed more often than a PC with no
    // microphone: taken as real, every microphone would look new next time.
    if now.is_empty() {
        return;
    }
    let chosen = s.audio.device_name.as_deref();
    let idle = shared.snapshot.lock().phase == Phase::Idle;
    let known: Vec<String> = s.audio.device_order.iter().chain(&s.audio.device_declined).cloned().collect();
    // An offer that was answered, or whose microphone went away, ends.
    {
        let mut snap = shared.snapshot.lock();
        if let Some(n) = snap.new_mic.clone() {
            if chosen == Some(n.as_str()) || known.contains(&n) || !now.iter().any(|d| d.name == n) {
                snap.new_mic = None;
                drop(snap);
                notify_main(app, "lalia://overlay");
            }
        }
    }
    if let Some(prev) = before.as_ref() {
        let fresh = crate::audio::newly_plugged(prev, &now, &known, chosen);
        if let Some(name) = fresh.into_iter().next() {
            tracing::info!("microphone plugged in: '{name}'; asking whether to use it");
            crate::journal::info("audio.new_mic", serde_json::json!({ "name": name }));
            shared.snapshot.lock().new_mic = Some(name);
            notify_main(app, "lalia://overlay");
        }
        // The preferred microphone is back: move the warm stream to it.
        let changed = prev.len() != now.len() || prev.iter().any(|p| !now.iter().any(|d| d.name == p.name));
        if changed && idle && s.audio.keep_stream_warm && shared.audio.is_open() {
            let want = crate::audio::choose_device(chosen, &s.audio.device_order, &now);
            let present = want.as_deref().is_some_and(|w| now.iter().any(|d| d.name == w));
            if present && want != shared.audio.open_device() {
                tracing::info!("microphone '{}' is back; the warm stream moves to it", want.as_deref().unwrap_or_default());
                let audio = shared.audio.clone();
                let _ = tokio::task::spawn_blocking(move || audio.open(want)).await;
            }
        }
    }
    *before = Some(now);
}

/// The engine was ready: from now on nothing changes the model on its own.
fn remember_engine_worked(app: &tauri::AppHandle, shared: &Arc<Shared>) {
    let mut current = shared.settings.write();
    if current.general.engine_ever_ready {
        return;
    }
    current.general.engine_ever_ready = true;
    if !crate::settings::read_failed() {
        let _ = current.save(&crate::paths::settings_file());
    }
    drop(current);
    crate::journal::info("engine.first_ready", serde_json::json!({}));
    let _ = app.emit_to("main", "lalia://settings-changed", ());
}

/// The card failed and the heavier model did not start on the processor
/// either, on a machine where the engine never worked: fetch the light model
/// and take it, and keep the card off for "auto" from now on. The user sees
/// what is happening on the first screen and in the dictation window.
fn take_light_model_after_failure(app: &tauri::AppHandle, shared: &Arc<Shared>, from: &str) {
    let card = crate::hw::detect().best_gpu().map(|g| g.name.clone()).unwrap_or_default();
    {
        let mut current = shared.settings.write();
        current.general.gpu_failed_card = card.clone();
        if !crate::settings::read_failed() {
            let _ = current.save(&crate::paths::settings_file());
        }
    }
    tracing::warn!("the engine never worked here (card {card} failed, {from} too slow on the processor); fetching the light model");
    crate::journal::warn("model.light_after_failure", serde_json::json!({ "from": from, "card": card }));
    let _ = app.emit(
        "lalia://engine",
        crate::asr::EngineInfo {
            status: crate::asr::EngineStatus::Starting,
            provider: "whisper_local".into(),
            model_id: crate::models::SMALL_MODEL.into(),
            gpu: false,
            message: Some("engine_light_switch".into()),
            warm_ms: None,
            backend: "cpu".into(),
        },
    );
    let (handle, shared2, from) = (app.clone(), shared.clone(), from.to_string());
    tauri::async_runtime::spawn(async move {
        match crate::models::fetch_light_model(&handle, &shared2, &from).await {
            Ok(switched) => {
                tracing::info!("light model after failure: switched from {from}: {switched}");
                crate::journal::info("model.light_auto", serde_json::json!({ "from": from, "switched": switched, "after_failure": true }));
            }
            Err(err) => {
                tracing::warn!("light model after failure not downloaded: {err}");
                crate::journal::warn("model.light_auto_failed", serde_json::json!({ "from": from, "error": err.to_string(), "after_failure": true }));
                let _ = handle.emit(
                    "lalia://engine",
                    crate::asr::EngineInfo {
                        status: crate::asr::EngineStatus::Failed,
                        provider: "whisper_local".into(),
                        model_id: from.clone(),
                        gpu: false,
                        message: Some("engine_light_failed".into()),
                        warm_ms: None,
                        backend: "cpu".into(),
                    },
                );
            }
        }
    });
}

/// Holds the one tray icon for the lifetime of the process. Tauri drops a tray
/// icon when its last handle goes away, so the handle is parked here.
static TRAY: Mutex<Option<tauri::tray::TrayIcon>> = Mutex::new(None);

/// Takes the icon out of the notification area. Called on every exit path, so a
/// closing the app never leaves an icon painted on the taskbar.
/// Longest a quit waits for a dictation that is being turned into text.
const QUIT_WAIT_MS: u64 = 60_000;

/// Lets a dictation that is already being transcribed reach History and the
/// cursor before the engine goes down. On 10 October 2026 a quit four seconds
/// after the user stopped talking stopped the engine mid-request: no text, no
/// history row, no recording. A recording still in progress is not waited
/// for, since in hands-free mode it could last for minutes.
pub async fn let_dictation_finish(shared: &Shared) {
    let busy = || shared.snapshot.lock().phase == Phase::Processing;
    if !busy() {
        return;
    }
    let waited_ms = wait_while(busy, QUIT_WAIT_MS).await;
    tracing::info!("quit waited {waited_ms} ms for a dictation to finish");
    crate::journal::info("quit.waited", serde_json::json!({ "ms": waited_ms, "finished": !busy() }));
}

/// Waits while `busy` holds, at most `max_ms`; returns how long it waited.
async fn wait_while(busy: impl Fn() -> bool, max_ms: u64) -> u64 {
    let started = std::time::Instant::now();
    while busy() && (started.elapsed().as_millis() as u64) < max_ms {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    started.elapsed().as_millis() as u64
}

#[cfg(test)]
mod quit_wait_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[tokio::test]
    async fn quit_waits_for_the_dictation_and_no_longer() {
        let busy = Arc::new(AtomicBool::new(true));
        let b = busy.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            b.store(false, Ordering::SeqCst);
        });
        let waited = wait_while(|| busy.load(Ordering::SeqCst), 5_000).await;
        assert!((250..2_000).contains(&waited), "waited {waited} ms");

        // An engine that never answers does not hold the quit forever.
        let waited = wait_while(|| true, 400).await;
        assert!((400..2_000).contains(&waited), "waited {waited} ms");
    }
}

pub fn drop_tray(app: &tauri::AppHandle) {
    let _ = app.remove_tray_by_id("main");
    let icon = TRAY.lock().take();
    drop(icon);
}

/// The single tray icon. It is built here and nowhere else: declaring
/// `app.trayIcon` in tauri.conf.json as well makes Tauri create a second,
/// menu-less icon, and the user sees two of our icons in the notification area.
fn build_tray(app: &tauri::App) -> anyhow::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Fuck You Flow", true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", "Start / stop dictation", true, None::<&str>)?;
    let paste = MenuItem::with_id(app, "paste_last", "Paste last transcript", true, None::<&str>)?;
    let check = MenuItem::with_id(app, "check_update", "Check for updates", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &toggle, &paste, &check, &sep, &quit])?;
    let icon = match app.default_window_icon().cloned() {
        Some(i) => i,
        None => {
            tracing::error!("no default window icon; the tray icon cannot be created");
            anyhow::bail!("no icon");
        }
    };
    let tray = TrayIconBuilder::with_id("main")
        .icon(icon)
        .tooltip("Fuck You Flow")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let state = app.state::<Arc<AppState>>();
            match event.id().as_ref() {
                "open" => {
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.unminimize();
                        let _ = w.set_focus();
                    }
                }
                "check_update" => {
                    // The dashboard asks the server and says what it found; it
                    // comes forward on its own when there is a new version.
                    if let Some(w) = app.get_webview_window("main") {
                        let _ = w.show();
                        let _ = w.unminimize();
                        let _ = w.set_focus();
                        let _ = w.emit("lalia://check-update", ());
                    }
                }
                "toggle" => {
                    let _ = state.shared.tx.send(PipelineMsg::Toggle);
                }
                "paste_last" => {
                    let _ = state.shared.tx.send(PipelineMsg::PasteLast);
                }
                "quit" => {
                    // Remove the icon before anything can fail, so quitting never
                    // leaves a ghost behind.
                    drop_tray(app);
                    let shared = state.shared.clone();
                    let app2 = app.clone();
                    tauri::async_runtime::spawn(async move {
                        let_dictation_finish(&shared).await;
                        let _ = shared.tx.send(PipelineMsg::Shutdown);
                        shared.engine.stop().await;
                        app2.exit(0);
                    });
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                let app = tray.app_handle();
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.show();
                    let _ = w.unminimize();
                    let _ = w.set_focus();
                }
            }
        })
        .build(app)?;
    tracing::info!("tray icon created (id {:?})", tray.id());
    if TRAY.lock().replace(tray).is_some() {
        tracing::warn!("tray icon was built twice; the older one is dropped");
    }
    Ok(())
}

pub fn notify_main(app: &tauri::AppHandle, event: &str) {
    let _ = app.emit_to("main", event, ());
}
