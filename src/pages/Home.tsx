import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { engineExitReason } from "../engineReason";
import { api, DownloadProgress, EngineInfo, fmtBytes, HistoryEntry, Interrupted, LANGUAGE_CHOICES, languageName, LevelInfo, LightOffer, ModelStatus, PipelineSnapshot, RuntimeStatus, StatsSummary } from "../api";
import { useApp } from "../hooks";
import type { Strings } from "../i18n";
import { Badge, Button, Card, Select } from "../ui";
import ModelGuide, { MachineProfile } from "../ModelGuide";
import PackOffer from "../PackOffer";
import { localDayKey, todayFacts } from "../todayStats";

// Home in the Mono style: a state word, a few lines of facts, the last
// transcripts as a log. Setup only appears while something is missing.
export default function Home({ engine, snap, goSettings, goMilestones }: { engine: EngineInfo | null; snap: PipelineSnapshot | null; goSettings: () => void; goMilestones?: () => void }) {
  const { settings, setSettings, t, tk, toast } = useApp();
  // The level, one quiet line under the heading. It never pops up on its own.
  const [level, setLevel] = useState<LevelInfo | null>(null);
  const [runtime, setRuntime] = useState<RuntimeStatus | null>(null);
  const [models, setModels] = useState<ModelStatus[]>([]);
  const [progress, setProgress] = useState<Record<string, DownloadProgress>>({});
  // The light model, offered once on a machine without a graphics card worth
  // using that runs a heavier one. Asked again whenever the settings move.
  const [lightOffer, setLightOffer] = useState<LightOffer | null>(null);
  const [lightBusy, setLightBusy] = useState(false);
  useEffect(() => { api.lightModelOffer().then(setLightOffer).catch(() => setLightOffer(null)); }, [settings]);
  const [busy, setBusy] = useState<string | null>(null);
  const [recent, setRecent] = useState<HistoryEntry[]>([]);
  const [stats, setStats] = useState<StatsSummary | null>(null);
  // A recording the user already has, turned into text. One at a time: the
  // engine holds a single model, so a second job would only wait behind this.
  const [fileWork, setFileWork] = useState<string | null>(null);
  // Dictations cut short by a crash or a forced close: their sound was kept
  // on disk while they were recorded, and waits here to become text.
  const [interrupted, setInterrupted] = useState<Interrupted[]>([]);
  const refreshInterrupted = () => { api.interruptedRecordings().then(setInterrupted).catch(() => setInterrupted([])); };
  // The language is asked, once, on the first screen. What the installer read
  // from Windows is only the suggestion: a Greek speaker whose Windows is set
  // to English formats used to start with dictation in English alone.
  // "other" is for a language outside the list: the engine then guesses among
  // everything it knows, which is what the installer chose for such a machine.
  const spoken = settings.language.mode === "auto" ? "other" : settings.language.mode === "english" ? "en" : settings.language.primary ?? "el";
  const [langPick, setLangPick] = useState<string>(spoken);
  // Confirmed in the settings, so that leaving this page and coming back does
  // not ask again; a new pick in the list asks for its own confirmation.
  const langOk = !!settings.general.language_confirmed && langPick === spoken;
  const confirmLanguage = async () => {
    const language = langPick === "other"
      ? { primary: settings.language.primary ?? "el", mode: "auto" as const }
      : { primary: langPick, mode: langPick === "en" ? "english" as const : "multi" as const };
    try {
      await setSettings({ ...settings, language, general: { ...settings.general, language_confirmed: true } });
    } catch (err) {
      toast(String(err), "err");
    }
  };

  const transcribeFile = async (picked?: string) => {
    try {
      const path = picked ?? await api.pickAudioFile();
      if (!path) return;
      setFileWork(t("file_reading"));
      const { text, missed } = await api.transcribeAudioFile(path);
      setFileWork(null);
      toast(`${t("file_done")} · ${text.split(/\s+/).filter(Boolean).length}w`);
      if (missed > 0) toast(t("file_missed", { n: missed }), "err");
      // The text is in History and on the clipboard: the saved sound of an
      // interrupted dictation has done its job.
      if (picked) await api.discardInterrupted(picked).catch(() => {});
      refreshLog();
      refreshInterrupted();
    } catch (err) {
      setFileWork(null);
      // The backend names the two expected endings with keys; anything else
      // is shown as it came.
      const msg = String(err);
      if (msg === "file_err_cancelled") toast(t("file_err_cancelled"));
      else toast(`${t("file_failed")}: ${msg.startsWith("file_err_") ? tk(msg) : msg}`, "err");
    }
  };

  const refresh = () => {
    api.runtimeStatus().then(setRuntime).catch(() => {});
    api.models().then(setModels).catch(() => {});
  };
  const refreshLog = () => {
    api.history(undefined).then((h) => setRecent(h.slice(0, 6))).catch(() => {});
    api.stats().then(setStats).catch(() => {});
    api.level().then(setLevel).catch(() => {});
  };
  useEffect(() => {
    refresh();
    refreshLog();
    refreshInterrupted();
    const un = listen<DownloadProgress>("lalia://download", (e) => {
      setProgress((p) => ({ ...p, [e.payload.id]: e.payload }));
      if (e.payload.phase === "done" || e.payload.phase === "error") setTimeout(refresh, 300);
    });
    const un2 = listen("lalia://history-changed", () => refreshLog());
    // How far a sound file has got. A long recording is cut into pieces, so
    // the line below the buttons counts them rather than sitting still.
    const un3 = listen<{ done: number; total: number; phase: string }>("lalia://file-progress", (e) => {
      const { done, total, phase } = e.payload;
      if (phase === "reading") setFileWork(total === 100 && done > 0 ? t("file_reading_pct", { p: done }) : t("file_reading"));
      else if (phase === "cleaning") setFileWork(t("file_cleaning"));
      else setFileWork(total > 1 ? `${t("file_transcribing")} ${done + 1}/${total}` : t("file_transcribing"));
    });
    return () => { un.then((f) => f()); un2.then((f) => f()); un3.then((f) => f()); };
  }, []);

  const current = models.find((m) => m.id === settings.asr.model_id);
  const setupDone = !!runtime?.installed && !!current?.installed && !!runtime?.vad_model;
  const showSetup = !settings.general.first_run_done || !setupDone;

  const run = async (id: string, fn: () => Promise<unknown>) => {
    setBusy(id);
    try {
      await fn();
      toast(t("saved"));
    } catch (e) {
      toast(String(e), "err");
    } finally {
      setBusy(null);
      refresh();
    }
  };

  const pct = (id: string) => {
    const p = progress[id];
    if (!p || p.phase === "done") return null;
    const v = p.total > 0 ? Math.round((p.received / p.total) * 100) : 0;
    return { v, phase: p.phase, msg: p.message };
  };

  const ProgressBar = ({ id }: { id: string }) => {
    const p = pct(id);
    if (!p) return null;
    return (
      <div>
        <span className="hint">{p.phase === "verifying" ? t("verifying") : p.phase === "error" ? `${t("error")}: ${p.msg}` : `${t("downloading")} ${p.v}%`}</span>
        <div className="progress"><div style={{ transform: `scaleX(${(p.v / 100).toFixed(3)})` }} /></div>
      </div>
    );
  };

  const hk = settings.hotkeys;
  const state =
    snap?.phase === "recording" ? t("status_recording")
    : snap?.phase === "processing" ? t("status_processing")
    : engine?.status === "ready" ? t("status_ready")
    : engine?.status === "starting" ? t("engine_starting")
    : t("engine_missing");
  const engineLine = engine?.status === "ready"
    ? <><b>{engine.model_id}</b> {engine.gpu ? t("gpu_on") : t("gpu_off")}{engine.warm_ms ? `, ${t("warm_in", { s: (engine.warm_ms / 1000).toFixed(1) })}` : ""}</>
    : <span>{engineExitReason(engine?.message) ? tk(engineExitReason(engine?.message)!) : engine?.message ? tk(engine.message) : state}</span>;
  // The "today" row is today only: its words and minutes saved come from today's line of
  // stats_daily. The all-time total stays on the Statistics page.
  const today = stats?.daily?.length ? todayFacts(stats.daily, localDayKey(new Date())) : null;
  const fmtTime = (iso: string) => { const d = new Date(iso); return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`; };
  const statusClass = (s: string) => (s === "success" || s === "likely" ? "ok" : s === "copied" ? "warn" : "err");

  return (
    <>
      <h1>{state.toLowerCase()}</h1>
      {level && level.xp > 0 && goMilestones && (
        <button type="button" className="home-level" onClick={goMilestones}>
          <b>{t("ms_home_chip", { n: level.level })}</b> · {t(`ms_title_${level.title}` as keyof Strings)}
        </button>
      )}
      {snap?.new_mic && (
        <Card>
          <div className="row" style={{ justifyContent: "space-between", alignItems: "center", gap: 8 }}>
            <span>{t("new_mic_found", { name: snap.new_mic })}</span>
            <div className="row" style={{ gap: 4 }}>
              <Button kind="primary" onClick={() => {
                const name = snap.new_mic as string;
                setSettings({ ...settings, audio: { ...settings.audio, device_name: name } }).then(() => toast(t("new_mic_used", { name }), "ok")).catch(() => {});
              }}>{t("new_mic_yes")}</Button>
              <Button onClick={() => {
                const name = snap.new_mic as string;
                setSettings({ ...settings, audio: { ...settings.audio, device_declined: [...(settings.audio.device_declined ?? []), name] } }).catch(() => {});
              }}>{t("new_mic_no")}</Button>
            </div>
          </div>
        </Card>
      )}
      {lightOffer && (
        <Card>
          <div className="row" style={{ justifyContent: "space-between", alignItems: "center", gap: 8 }}>
            <span>
              {t("light_offer", { size: fmtBytes(lightOffer.size_bytes) })}
              {lightBusy && progress[lightOffer.model_id]?.total ? ` ${Math.round((progress[lightOffer.model_id].received / progress[lightOffer.model_id].total) * 100)}%` : ""}
            </span>
            <div className="row" style={{ gap: 4 }}>
              <Button kind="primary" disabled={lightBusy} onClick={() => {
                setLightBusy(true);
                api.lightModelAccept().then(setSettings).catch(() => toast(t("light_offer_failed"), "err")).finally(() => setLightBusy(false));
              }}>{t("light_offer_yes")}</Button>
              <Button disabled={lightBusy} onClick={() => api.lightModelDecline().then(setSettings).catch(() => {})}>{t("light_offer_no")}</Button>
            </div>
          </div>
        </Card>
      )}
      {interrupted.length > 0 && (
        <Card>
          <div className="row" style={{ justifyContent: "space-between", alignItems: "center", gap: 8 }}>
            <span>{(() => {
              const latest = interrupted[0];
              const m = latest.seconds >= 60 ? `${Math.round(latest.seconds / 60)} min` : `${Math.round(latest.seconds)} s`;
              return interrupted.length === 1
                ? t("interrupted_one", { t: fmtTime(latest.at), m })
                : t("interrupted_many", { n: interrupted.length, t: fmtTime(latest.at), m });
            })()}</span>
            <div className="row" style={{ gap: 4 }}>
              <Button kind="primary" disabled={engine?.status !== "ready" || fileWork !== null} onClick={() => transcribeFile(interrupted[0].path)}>{t("interrupted_to_text")}</Button>
              <Button disabled={fileWork !== null} onClick={() => api.discardInterrupted(interrupted[0].path).then(() => { toast(t("interrupted_discarded")); refreshInterrupted(); }).catch((e) => toast(String(e), "err"))}>{t("interrupted_discard")}</Button>
            </div>
          </div>
        </Card>
      )}
      {settings.packs?.notice && (
        // The daily check took in a newer ready-made dictionary on its own.
        // One line says so until the user has seen it.
        <Card>
          <div className="row" style={{ justifyContent: "space-between", alignItems: "center" }}>
            <span>{settings.packs.notice.added + settings.packs.notice.updated === 1
              ? t("pack_updated_one", { v: settings.packs.notice.version })
              : t("pack_updated", { n: settings.packs.notice.added + settings.packs.notice.updated, v: settings.packs.notice.version })}</span>
            <Button onClick={() => api.packNoticeSeen().then(setSettings).catch(() => {})}>{t("pack_updated_ok")}</Button>
          </div>
        </Card>
      )}
      {!settings.general.first_run_done && (
        <Card title={t("first_lang_title")}>
          <p className="hint">{t("first_lang_hint")}</p>
          <div className="row" style={{ marginTop: 10 }}>
            <Select value={langPick} onChange={setLangPick} options={[...LANGUAGE_CHOICES.map((l) => ({ value: l.code, label: l.name })), { value: "other", label: t("first_lang_other") }]} />
            {langOk
              ? <Badge tone="ok">{langPick === "other" ? t("first_lang_other") : languageName(langPick)}</Badge>
              : <Button kind="primary" onClick={confirmLanguage}>{t("first_lang_confirm")}</Button>}
          </div>
        </Card>
      )}
      {(settings.general.first_run_done || langOk) && (
        // Once the language is known: the ready-made dictionary for it, asked
        // once. Users who update from an older version see it once too.
        <PackOffer mode="offer" />
      )}
      {!settings.general.first_run_done && langOk && (
        // The next thing a new user decides is which model is theirs, before
        // a gigabyte is downloaded for the wrong one.
        <Card title={t("guide_title")}>
          <ModelGuide
            models={models}
            profile={(runtime as unknown as { machine?: MachineProfile } | null)?.machine}
            currentModelId={settings.asr.model_id}
            currentBackend={settings.asr.backend}
            languageAsked
            onApply={async (modelId, backend) => {
              await setSettings({ ...settings, asr: { ...settings.asr, model_id: modelId, backend } });
              refresh();
            }}
          />
        </Card>
      )}
      {showSetup && (
        <Card title={t("setup_title")}>
          <div className="setup-item">
            <div>
              <strong>{t("setup_runtime")}</strong>
              <span className="hint">{runtime?.spec.version} · {fmtBytes(runtime?.spec.size_bytes ?? 0)} · {t("cuda_driver")}: {runtime?.cuda_driver ? t("present") : t("absent")}</span>
              <ProgressBar id="whisper-runtime" />
            </div>
            {runtime?.installed ? <Badge tone="ok">{t("installed")}</Badge> : (
              <Button kind="primary" disabled={busy !== null} onClick={() => run("rt", () => api.installRuntime())}>{t("install")}</Button>
            )}
          </div>
          <div className="setup-item">
            <div>
              <strong>{t("setup_model")}: {current?.display_name ?? settings.asr.model_id}</strong>
              <span className="hint">{current ? `${fmtBytes(current.size_bytes)} · ${t("vram")} ~${current.vram_mb} MB · ${tk(current.notes_key)}` : ""}</span>
              <ProgressBar id={settings.asr.model_id} />
            </div>
            {current?.installed ? <Badge tone="ok">{t("installed")}</Badge> : (
              <Button kind="primary" disabled={busy !== null} onClick={() => run("m", () => api.downloadModel(settings.asr.model_id))}>{t("download")}</Button>
            )}
          </div>
          <div className="setup-item">
            <div>
              <strong>{t("setup_vad")}</strong>
              <span className="hint">Silero VAD · 0.9 MB</span>
              <ProgressBar id="silero-vad" />
            </div>
            {runtime?.vad_model ? <Badge tone="ok">{t("installed")}</Badge> : (
              <Button kind="primary" disabled={busy !== null} onClick={() => run("v", () => api.downloadModel("silero-vad"))}>{t("download")}</Button>
            )}
          </div>
          <div className="setup-item">
            <div>
              <strong>{t("setup_mic")}</strong>
              <span className="hint">{settings.audio.device_name ?? t("system_default")}</span>
            </div>
            <Button onClick={goSettings}>{t("nav_settings")}</Button>
          </div>
          {setupDone && !settings.general.first_run_done && (
            <div className="row" style={{ marginTop: 12 }}>
              <Button kind="primary" disabled={!langOk} title={langOk ? undefined : t("first_lang_first")} onClick={async () => {
                await setSettings({ ...settings, general: { ...settings.general, first_run_done: true } });
                await api.engineRestart();
              }}>{t("finish_setup")}</Button>
              {!langOk && <span className="hint">{t("first_lang_first")}</span>}
            </div>
          )}
          {setupDone && settings.general.first_run_done && engine?.status !== "ready" && (
            <div className="row" style={{ marginTop: 12 }}>
              <Button kind="primary" onClick={() => api.engineRestart()}>{t("restart_engine")}</Button>
            </div>
          )}
        </Card>
      )}

      <div className="facts">
        <div className="fact"><span className="k">{t("f_engine")}</span><span className="v">{engineLine}</span></div>
        <div className="fact"><span className="k">{t("f_mic")}</span><span className="v">{settings.audio.device_name ?? t("system_default")}{snap?.mic_open ? "" : ` · ${t("mic_closed")}`}</span></div>
        <div className="fact"><span className="k">{t("f_key")}</span><span className="v"><span className="kbd">{hk.hands_free}</span> {t("f_key_start")} · <span className="kbd">{hk.hands_free}</span> {t("f_key_stop")} · <span className="kbd">Esc</span> {t("f_key_cancel")}</span></div>
        <div className="fact"><span className="k">{t("f_today")}</span><span className="v">
          {today ? <><b>{today.words}</b> {t("words")} · {t("median_wait")} <b>{stats && stats.p50_latency_ms ? (stats.p50_latency_ms / 1000).toFixed(2) + " s" : "-"}</b> · <b>{Math.round(today.savedMinutes)} min</b> {t("saved_short")}</> : <span className="muted">{t("no_history")}</span>}
        </span></div>
      </div>

      <div className="row" style={{ margin: "14px 0 26px" }}>
        {snap?.phase === "recording" ? (
          <>
            <Button kind="primary" onClick={() => api.toggle()}>{t("stop_dictation")}</Button>
            <Button kind="danger" onClick={() => api.cancel()}>{t("cancel")}</Button>
          </>
        ) : (
          <Button kind="primary" onClick={() => api.toggle()} disabled={engine?.status !== "ready"}>{t("test_dictation")}</Button>
        )}
        <Button onClick={() => api.pasteLast()}>{t("paste_last")}</Button>
        <Button onClick={() => transcribeFile()} disabled={engine?.status !== "ready" || fileWork !== null} title={t("transcribe_file_hint")}>
          {t("transcribe_file")}
        </Button>
      </div>
      {fileWork && (
        <div className="row" style={{ margin: "-16px 0 22px", alignItems: "center", gap: 12 }}>
          <span className="muted">{fileWork}</span>
          <Button kind="danger" onClick={() => api.cancelAudioFile()}>{t("file_cancel")}</Button>
        </div>
      )}

      <h2>{t("last_transcripts")}</h2>
      <div className="log" style={{ marginTop: 8 }}>
        {recent.length === 0 && <div className="muted">{t("no_history")}</div>}
        {recent.map((h) => (
          <div key={h.id}>
            <span className="t">{fmtTime(h.created_at)}</span>{" "}
            <span className={statusClass(h.status)}>{h.status === "success" ? "ok" : h.status === "likely" ? t("status_likely") : h.status}</span>{" "}
            <span className="t">{h.word_count}w {(h.latency_ms / 1000).toFixed(2)}s</span>{"  "}
            <span className="body">{(h.edited_text ?? h.final_text).slice(0, 110)}{(h.edited_text ?? h.final_text).length > 110 ? "…" : ""}</span>
          </div>
        ))}
      </div>
    </>
  );
}
