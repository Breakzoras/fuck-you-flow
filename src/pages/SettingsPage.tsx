import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, AppStyle, DeviceInfo, DownloadProgress, emptyStyle, EngineInfo, fmtBytes, languageName, LANGUAGE_CHOICES, ModelStatus, RuntimeStatus, Settings, SharedRule, LanguageMode, UpdateInfo, LocalApiStatus } from "../api";
import { useApp } from "../hooks";
import { Badge, Button, Card, Field, Select, Toggle } from "../ui";
import ModelGuide from "../ModelGuide";
import BrandMarks from "../BrandMarks";
import { BACKEND_EXPLAIN, MODEL_EXPLAIN, Pick } from "../modelChoice";
import { deleteRecordings, formatBytes, STORAGE_CHANGED, useStorageReport, WORTH_CLEANING_BYTES } from "../storage";
import { useCleanAction } from "../StorageClean";

const IS_LINUX = /linux/i.test(navigator.userAgent) && !/android/i.test(navigator.userAgent);

type Tab = "general" | "mic" | "language" | "models" | "shortcuts" | "cleanup" | "insertion" | "overlay" | "privacy" | "styles" | "cloud";

export default function SettingsPage({ engine }: { engine: EngineInfo | null }) {
  const { settings, setSettings, t, toast } = useApp();
  const [tab, setTab] = useState<Tab>("general");
  const [draft, setDraft] = useState<Settings>(settings);
  // Take the new copy only when nothing is half typed here. The notepad's "do
  // not show again" box writes the settings from the program side, and that
  // used to wipe whatever the user had changed on this page and not saved.
  const settingsRef = useRef<Settings>(settings);
  useEffect(() => {
    setDraft((d) => (JSON.stringify(d) === JSON.stringify(settingsRef.current) ? settings : d));
    settingsRef.current = settings;
  }, [settings]);

  const patch = (p: (s: Settings) => Settings) => setDraft((d) => p(structuredClone(d)));
  const save = async () => {
    try {
      const saved = await setSettings(draft);
      // Adopt exactly what was stored. Without this the button stayed lit
      // whenever the engine corrected a field, and pressing it again wrote the
      // correction back the wrong way round.
      setDraft(structuredClone(saved));
      toast(t("saved"));
    } catch (e) {
      // The engine names the offending shortcut in a form this side can read
      // and translate, instead of an English line naming a field the user
      // cannot see.
      const m = String(e).match(/bad_shortcut\|([^|]+)\|(.*)$/);
      if (m) {
        toast(t("bad_shortcut", { name: t(m[1] as never) || m[1], err: m[2] }), "err");
      }
    }
  };
  const dirty = JSON.stringify(draft) !== JSON.stringify(settings);
  // The guide's "Use it" is a decision, so it is stored at once; waiting for
  // the Save button would leave the engine on the old model.
  const applyModel = async (modelId: string, backend: string) => {
    const next = structuredClone(draft);
    next.asr.model_id = modelId;
    next.asr.backend = backend;
    const saved = await setSettings(next);
    setDraft(structuredClone(saved));
  };

  const tabs: [Tab, string][] = [
    ["general", t("s_general")], ["mic", t("s_mic")], ["language", t("s_language")], ["models", t("s_models")], ["shortcuts", t("s_shortcuts")],
    ["cleanup", t("s_cleanup")], ["insertion", t("s_insertion")], ["overlay", t("s_overlay")], ["privacy", t("s_privacy")], ["styles", t("s_styles")], ["cloud", t("s_cloud")],
  ];

  return (
    <>
      <div className="row" style={{ justifyContent: "space-between" }}>
        <h1>{t("nav_settings")}</h1>
        <Button kind="primary" onClick={save} disabled={!dirty}>{t("save")}</Button>
      </div>
      <div className="tabs">{tabs.map(([id, label]) => <button key={id} className={tab === id ? "active" : ""} onClick={() => setTab(id)}>{label}</button>)}</div>

      {tab === "general" && (
        <Card>
          <Field label={t("theme")}>
            <Select value={draft.general.theme} onChange={(v) => patch((s) => { s.general.theme = v; return s; })} options={[{ value: "system", label: t("theme_system") }, { value: "dark", label: t("theme_dark") }, { value: "light", label: t("theme_light") }]} />
          </Field>
          <Field label={t("skin")} hint={t("skin_hint")}>
            <Select value={draft.general.skin === "classic" ? "classic" : "carbon"} onChange={(v) => patch((s) => { s.general.skin = v; return s; })} options={[{ value: "carbon", label: t("skin_carbon") }, { value: "classic", label: t("skin_classic") }]} />
          </Field>
          <Toggle label={t("autostart")} checked={draft.general.autostart} onChange={(v) => patch((s) => { s.general.autostart = v; return s; })} />
          <Toggle label={t("play_sounds")} checked={draft.general.play_sounds} onChange={(v) => patch((s) => { s.general.play_sounds = v; return s; })} />
        </Card>
      )}

      {tab === "general" && <UpdatesCard />}

      {tab === "mic" && <MicTab draft={draft} patch={patch} />}

      {tab === "language" && (
        <Card title={t("lang_section")}>
          <Field label={t("ui_language")} hint={t("lang_ui_hint")}>
            <Select value={draft.general.ui_language} onChange={(v) => patch((s) => { s.general.ui_language = v; return s; })} options={[{ value: "en", label: "English" }, { value: "el", label: "Ελληνικά" }]} />
          </Field>
          <Field label={t("lang_primary")} hint={t("lang_primary_hint")}>
            <Select value={draft.language.primary ?? "el"} onChange={(v) => patch((s) => { s.language.primary = v; return s; })} options={LANGUAGE_CHOICES.map((l) => ({ value: l.code, label: l.name }))} />
          </Field>
          <Field label={t("lang_mode")} hint={t("lang_mode_hint")}>
            <Select value={draft.language.mode} onChange={(v) => patch((s) => { s.language.mode = v; return s; })} options={dictationOptions(draft.language.primary ?? "el", t)} />
          </Field>
        </Card>
      )}

      {tab === "models" && <ModelsTab draft={draft} patch={patch} engine={engine} onApply={applyModel} />}

      {tab === "shortcuts" && <ShortcutsTab draft={draft} patch={patch} />}

      {tab === "cleanup" && (
        <Card>
          <Field label={t("intensity")}>
            <Select value={draft.cleanup.intensity} onChange={(v) => patch((s) => { s.cleanup.intensity = v; return s; })} options={[
              { value: "off", label: t("int_off") }, { value: "light", label: t("int_light") }, { value: "normal", label: t("int_normal") }, { value: "strong", label: t("int_strong") },
            ]} />
          </Field>
          <Toggle label={t("remove_fillers")} checked={draft.cleanup.remove_fillers} onChange={(v) => patch((s) => { s.cleanup.remove_fillers = v; return s; })} />
          <Toggle label={t("self_corr")} checked={draft.cleanup.resolve_self_corrections} onChange={(v) => patch((s) => { s.cleanup.resolve_self_corrections = v; return s; })} />
          <Toggle label={t("intonation_q")} hint={t("intonation_q_hint")} checked={draft.cleanup.intonation_questions ?? true} onChange={(v) => patch((s) => { s.cleanup.intonation_questions = v; return s; })} />
          <Toggle label={t("spoken_lists")} hint={t("spoken_lists_hint")} checked={draft.cleanup.spoken_lists ?? true} onChange={(v) => patch((s) => { s.cleanup.spoken_lists = v; return s; })} />
          <Toggle label={t("auto_punct")} checked={draft.cleanup.auto_punctuate} onChange={(v) => patch((s) => { s.cleanup.auto_punctuate = v; return s; })} />
          <Toggle label={t("auto_cap")} checked={draft.cleanup.auto_capitalize} onChange={(v) => patch((s) => { s.cleanup.auto_capitalize = v; return s; })} />
          <Toggle label={t("hints")} checked={draft.asr.hints_from_dictionary} onChange={(v) => patch((s) => { s.asr.hints_from_dictionary = v; return s; })} />
        </Card>
      )}

      {tab === "insertion" && (
        <Card>
          <Field label={t("ins_method")}>
            <Select value={draft.insertion.method} onChange={(v) => patch((s) => { s.insertion.method = v; return s; })} options={[
              { value: "auto", label: t("ins_auto") }, { value: "paste", label: t("ins_paste") }, { value: "type", label: t("ins_type") }, { value: "copy_only", label: t("ins_copy") },
            ]} />
          </Field>
          <Toggle label={t("restore_clip")} checked={draft.insertion.restore_clipboard} onChange={(v) => patch((s) => { s.insertion.restore_clipboard = v; return s; })} />
          <Toggle label={t("trailing_space")} checked={draft.insertion.trailing_space} onChange={(v) => patch((s) => { s.insertion.trailing_space = v; return s; })} />
          <Toggle label={t("notepad_when_lost")} hint={t("notepad_when_lost_hint")} checked={draft.insertion.notepad_when_lost} onChange={(v) => patch((s) => { s.insertion.notepad_when_lost = v; return s; })} />
          <Toggle label={t("voice_enter")} hint={t("voice_enter_hint")} checked={draft.insertion.voice_enter ?? true} onChange={(v) => patch((s) => { s.insertion.voice_enter = v; return s; })} />
          <Toggle label={t("voice_new_message")} hint={t("voice_new_message_hint")} checked={draft.insertion.voice_new_message ?? true} onChange={(v) => patch((s) => { s.insertion.voice_new_message = v; return s; })} />
          <Field label={t("settle")}>
            <input type="number" min={40} max={2000} value={draft.insertion.paste_settle_ms} onChange={(e) => patch((s) => { s.insertion.paste_settle_ms = Number(e.target.value); return s; })} style={{ maxWidth: 160 }} />
          </Field>
        </Card>
      )}

      {tab === "overlay" && (
        <Card>
          <Field label={t("position")} hint={t("pos_drag_hint")}>
            <Select value={draft.overlay.position} onChange={(v) => patch((s) => { s.overlay.position = v; return s; })} options={[
              { value: "bottom_center", label: t("pos_bc") }, { value: "top_center", label: t("pos_tc") }, { value: "bottom_right", label: t("pos_br") }, { value: "bottom_left", label: t("pos_bl") },
              { value: "docked", label: t("pos_docked") },
            ]} />
          </Field>
          <div className="row">
            <button type="button" onClick={() => api.overlayPreview()}>{t("pos_move_now")}</button>
          </div>
          <Field label={t("overlay_style")}>
            <Select value={draft.overlay.style ?? "full"} onChange={(v) => patch((s) => { s.overlay.style = v; return s; })} options={[{ value: "full", label: t("ov_full") }, { value: "minimal", label: t("ov_minimal") }]} />
          </Field>
          <Toggle label={t("hide_idle")} checked={draft.overlay.hide_when_idle} onChange={(v) => patch((s) => { s.overlay.hide_when_idle = v; return s; })} />
        </Card>
      )}

      {tab === "privacy" && <PrivacyTab draft={draft} patch={patch} />}

      {tab === "styles" && <StylesTab />}

      {tab === "cloud" && <CloudTab draft={draft} patch={patch} />}
    </>
  );
}

function MicTab({ draft, patch }: { draft: Settings; patch: (p: (s: Settings) => Settings) => void }) {
  const { t, toast } = useApp();
  const [devices, setDevices] = useState<DeviceInfo[]>([]);
  const [level, setLevel] = useState(0);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    api.microphones().then(setDevices).catch(() => {});
    const iv = setInterval(() => api.micLevel().then((m) => { setLevel(m.level); setOpen(m.open && m.alive); }).catch(() => {}), 100);
    return () => clearInterval(iv);
  }, []);
  return (
    <Card>
      <Field label={t("device")}>
        <Select value={draft.audio.device_name ?? ""} onChange={(v) => patch((s) => { s.audio.device_name = v || null; return s; })} options={[
          { value: "", label: t("system_default") }, ...devices.map((d) => ({ value: d.name, label: d.name + (d.is_default ? " ★" : "") })),
        ]} />
      </Field>
      <div className="row" style={{ margin: "12px 0" }}>
        <Button onClick={() => api.micTestOpen().then(() => toast(t("saved"))).catch((e) => toast(String(e), "err"))}>{t("mic_test")}</Button>
        <Badge tone={open ? "ok" : "warn"}>{open ? t("installed") : "-"}</Badge>
      </div>
      <div className="meter" aria-label={t("level")}><div style={{ transform: `scaleX(${Math.min(1, Math.sqrt(level)).toFixed(3)})` }} /></div>
      <Toggle label={t("keep_warm")} hint={t("keep_warm_note")} checked={draft.audio.keep_stream_warm} onChange={(v) => patch((s) => { s.audio.keep_stream_warm = v; return s; })} />
      <Toggle label={t("duck_media")} hint={t("duck_media_hint")} checked={draft.audio.duck_media ?? true} onChange={(v) => patch((s) => { s.audio.duck_media = v; return s; })} />
      <Toggle label={t("switch_dead_mic")} hint={t("switch_dead_mic_hint")} checked={draft.audio.switch_dead_mic ?? true} onChange={(v) => patch((s) => { s.audio.switch_dead_mic = v; return s; })} />
      <Toggle label={t("warn_poor_audio")} hint={t("warn_poor_audio_hint")} checked={draft.audio.warn_poor_audio ?? true} onChange={(v) => patch((s) => { s.audio.warn_poor_audio = v; return s; })} />
      <div className="grid2">
        <Field label={t("preroll")}><input type="number" min={0} max={1000} value={draft.audio.preroll_ms} onChange={(e) => patch((s) => { s.audio.preroll_ms = Number(e.target.value); return s; })} /></Field>
        <Field label={t("min_speech")}><input type="number" min={0} max={2000} value={draft.audio.min_speech_ms} onChange={(e) => patch((s) => { s.audio.min_speech_ms = Number(e.target.value); return s; })} /></Field>
      </div>
    </Card>
  );
}

/// The dictation modes, named after the language the person picked as their
/// own, most useful first. Someone whose language is English has no use for a
/// mixed mode; everyone else mixes English words into their own sentences all
/// day, so the mixed mode leads for them.
function dictationOptions(primary: string, t: (k: "lang_multi" | "lang_primary_only" | "lang_english" | "lang_auto") => string): { value: LanguageMode; label: string }[] {
  const name = languageName(primary);
  const multi = { value: "multi" as const, label: t("lang_multi").replace("{lang}", name) };
  const own = { value: "primary" as const, label: t("lang_primary_only").replace("{lang}", name) };
  const english = { value: "english" as const, label: t("lang_english") };
  const auto = { value: "auto" as const, label: t("lang_auto") };
  return primary === "en" ? [english, auto] : [multi, own, english, auto];
}

/// The manual check. The app also asks the server on its own, fifteen seconds
/// after it starts, and shows a bar at the top when something is waiting.
function UpdatesCard() {
  const { t, toast } = useApp();
  const [state, setState] = useState<"idle" | "checking" | "installing">("idle");
  const [answer, setAnswer] = useState<UpdateInfo | null>(null);
  // Shown the moment the page opens, straight from the running program, so the
  // line is never a label with nothing after it.
  const [version, setVersion] = useState("");
  useEffect(() => { api.appVersion().then(setVersion).catch(() => {}); }, []);
  const check = async () => {
    setState("checking");
    try {
      const u = await api.checkForUpdate();
      setAnswer(u);
    } catch (err) {
      toast(`${t("update_failed")}: ${err}`, "err");
    } finally {
      setState("idle");
    }
  };
  const install = () => {
    setState("installing");
    api
      .installUpdate()
      .then(() => setState("idle"))
      .catch((err) => { toast(String(err), "err"); setState("idle"); });
  };
  return (
    <Card title={t("update_section")}>
      <div className="row" style={{ justifyContent: "space-between" }}>
        <span>{t("update_version_now")}: <strong>{answer?.current || version}</strong></span>
        {!IS_LINUX && <Button onClick={check} disabled={state !== "idle"}>{state === "checking" ? t("update_checking") : t("update_check")}</Button>}
      </div>
      {IS_LINUX && <p className="hint">{t("update_linux")}</p>}
      {answer && !answer.available && <p className="hint">{t("update_none")}</p>}
      {answer && answer.available && (
        <div className="row">
          <span>{t("update_ready").replace("{v}", answer.version).replace("{c}", answer.current)}</span>
          {answer.small_download ? (
            <Button kind="primary" onClick={install} disabled={state !== "idle"}>
              {state === "installing" ? t("update_installing") : t("update_now")}
            </Button>
          ) : (
            <Button kind="primary" onClick={() => openUrl("https://fuckyouflow.app")}>{t("update_site")}</Button>
          )}
        </div>
      )}
      {answer?.available && !answer.small_download && <p className="hint">{t("update_big")}</p>}
      {answer?.available && answer.notes && <p className="hint">{answer.notes}</p>}
    </Card>
  );
}

function ModelsTab({ draft, patch, engine, onApply }: { draft: Settings; patch: (p: (s: Settings) => Settings) => void; engine: EngineInfo | null; onApply: (modelId: string, backend: string) => Promise<void> }) {
  const [pick, setPick] = useState<Pick | null>(null);
  const { t, tk, toast } = useApp();
  const [models, setModels] = useState<ModelStatus[]>([]);
  const [runtime, setRuntime] = useState<RuntimeStatus | null>(null);
  const [progress, setProgress] = useState<Record<string, DownloadProgress>>({});
  const refresh = () => { api.models().then(setModels).catch(() => {}); api.runtimeStatus().then(setRuntime).catch(() => {}); };
  useEffect(() => {
    refresh();
    const un = listen<DownloadProgress>("lalia://download", (e) => {
      setProgress((p) => ({ ...p, [e.payload.id]: e.payload }));
      if (e.payload.phase === "done" || e.payload.phase === "error") setTimeout(refresh, 300);
    });
    return () => { un.then((f) => f()); };
  }, []);
  const pr = (id: string) => {
    const p = progress[id];
    if (!p || p.phase === "done") return null;
    const v = p.total > 0 ? Math.round((p.received / p.total) * 100) : 0;
    return <div><span className="hint">{p.phase === "verifying" ? t("verifying") : p.phase === "error" ? `${t("error")}: ${p.message}` : `${t("downloading")} ${v}%`}</span><div className="progress"><div style={{ transform: `scaleX(${(v / 100).toFixed(3)})` }} /></div></div>;
  };

  const machine = (runtime as unknown as { machine?: { gpus?: { name: string; vram_mb: number }[]; logical_cores?: number; vulkan_runtime?: boolean; cuda_driver?: boolean } } | null)?.machine;
  const gpus = machine?.gpus ?? [];
  const onGpu = engine?.gpu ?? false;

  return (
    <>
      {!IS_LINUX && <Card title={<span style={{ display: "inline-flex", alignItems: "center", gap: 10 }}><BrandMarks size={24} />{t("app_mic_title")}</span>}>
        <Toggle label={t("app_mic_toggle")} checked={draft.asr.app_mic ?? false} onChange={(v) => patch((s) => { s.asr.app_mic = v; return s; })} />
        <p className="hint" style={{ marginTop: 6 }}>{t("app_mic_hint")}</p>
      </Card>}

      <Card title={t("guide_title")}>
        <ModelGuide models={models} profile={machine} currentModelId={draft.asr.model_id} currentBackend={draft.asr.backend} onApply={async (m, b) => { await onApply(m, b); refresh(); }} onPick={setPick} />
      </Card>

      <Card
        title={t("setup_runtime")}
        actions={<Button onClick={() => api.engineRestart().then(() => toast(t("saved")))}>{t("restart_engine")}</Button>}
      >
        <p className="hint" style={{ marginTop: 0 }}>{t("engine_what")}</p>

        <p>
          <strong>{t("engine_running_on")} {onGpu ? t("engine_on_gpu") : t("engine_on_cpu")}</strong>
          {engine ? <> · {engine.model_id} · {engine.status}{engine.warm_ms ? ` · ${engine.warm_ms} ms` : ""}</> : null}
          {engine?.message ? <> · {engine.message}</> : null}
        </p>
        <p className="hint">
          {t("machine")}: {gpus.length ? gpus.map((g) => `${g.name} (${g.vram_mb} MB)`).join(", ") : t("no_gpu")}
          {" · "}{machine?.logical_cores} {t("cores")}
          {" · Vulkan "}{machine?.vulkan_runtime ? "✓" : "✗"}
          {" · CUDA "}{machine?.cuda_driver ? "✓" : "✗"}
        </p>

        <h3 style={{ margin: "18px 0 6px", fontSize: 15, opacity: 0.75 }}>{t("engine_gpu_heavy")}</h3>
        <Field label={t("backend")}>
          <Select value={draft.asr.backend ?? "auto"} onChange={(v) => patch((s) => { s.asr.backend = v; return s; })} options={[
            { value: "auto", label: t("backend_auto") }, { value: "vulkan", label: t("backend_vulkan") }, { value: "cuda", label: t("backend_cuda") }, { value: "cpu", label: t("backend_cpu") },
          ]} />
        </Field>
        <div className="hint" style={{ margin: "6px 0 12px" }}>
          <strong>{t("bx_title")}</strong>
          {(["auto", "vulkan", "cuda", "cpu"] as const).map((b) => (
            <div key={b} style={{ marginTop: 4 }}>
              {t(BACKEND_EXPLAIN[b] as never)}
              {pick && (pick.backend === "cpu" ? b === "cpu" : b === "auto") && <> <Badge tone="ok">★ {t("bx_best")}</Badge></>}
            </div>
          ))}
        </div>
        <Toggle label={t("use_gpu")} checked={draft.asr.use_gpu} onChange={(v) => patch((s) => { s.asr.use_gpu = v; return s; })} />

        <h3 style={{ margin: "18px 0 6px", fontSize: 15, opacity: 0.75 }}>{t("engine_cpu_heavy")}</h3>
        <div className="grid2">
          <Field label={t("threads")} hint={t("threads_hint")}><input type="number" min={1} max={32} value={draft.asr.threads} onChange={(e) => patch((s) => { s.asr.threads = Number(e.target.value); return s; })} /></Field>
          <Field label={t("beam")} hint={t("beam_hint")}><input type="number" min={1} max={8} value={draft.asr.beam_size} onChange={(e) => patch((s) => { s.asr.beam_size = Number(e.target.value); return s; })} /></Field>
        </div>
        <Toggle label={t("vad")} checked={draft.asr.vad} onChange={(v) => patch((s) => { s.asr.vad = v; return s; })} hint={runtime?.vad_model ? t("installed") : undefined} />
        {!runtime?.vad_model && <Button onClick={() => api.downloadModel("silero-vad").catch((e) => toast(String(e), "err"))}>{t("download")} Silero VAD</Button>}
        {pr("silero-vad")}

        <p className="hint" style={{ marginTop: 18 }}>
          {t("runtime_version")}: {runtime?.spec.version} · {t("size")}: {fmtBytes(runtime?.spec.size_bytes ?? 0)}
          {" · "}{runtime?.installed ? <Badge tone="ok">{t("installed")}</Badge> : <Button kind="primary" onClick={() => api.installRuntime().catch((e) => toast(String(e), "err"))}>{t("install")}</Button>}
        </p>
        {pr("whisper-runtime")}
      </Card>

      <Card title={t("s_models")}>
        <p className="hint" style={{ marginTop: 0 }}>{t("models_what")}</p>
        <table>
          <thead><tr><th></th><th>{t("size")}</th><th>{t("vram")}</th><th></th><th></th></tr></thead>
          <tbody>
            {models.map((m) => (
              <tr key={m.id}>
                <td>
                  <strong>{m.display_name}</strong>{pick?.modelId === m.id && <> <Badge tone="ok">★ {t("guide_result")}</Badge></>}
                  {MODEL_EXPLAIN[m.id] ? (
                    <div className="hint" style={{ marginTop: 4 }}>
                      <div><b>{t("mx_label_who")}:</b> {tk(MODEL_EXPLAIN[m.id].who)}</div>
                      <div><b>{t("mx_label_gain")}:</b> {tk(MODEL_EXPLAIN[m.id].gain)}</div>
                      <div><b>{t("mx_label_cost")}:</b> {tk(MODEL_EXPLAIN[m.id].cost)}</div>
                    </div>
                  ) : <><br /><span className="hint">{tk(m.languages_key)} · {tk(m.notes_key)}</span></>}
                  {pr(m.id)}
                </td>
                <td>{fmtBytes(m.size_bytes)}</td>
                <td>~{m.vram_mb} MB</td>
                <td>{m.installed ? <Badge tone={m.verified ? "ok" : "warn"}>{t("installed")}{m.verified ? " ✓" : ""}</Badge> : <Badge>-</Badge>}</td>
                <td>
                  <div className="row" style={{ gap: 4 }}>
                    {!m.installed && <Button kind="primary" onClick={() => api.downloadModel(m.id).catch((e) => toast(String(e), "err"))}>{t("download")}</Button>}
                    {m.installed && draft.asr.model_id !== m.id && <Button onClick={() => patch((s) => { s.asr.model_id = m.id; return s; })}>{t("use_this")}</Button>}
                    {draft.asr.model_id === m.id && <Badge tone="ok">{t("in_use")}</Badge>}
                    {m.installed && <Button onClick={() => api.verifyModel(m.id).then((ok) => { toast(ok ? "✓" : "✗", ok ? "ok" : "err"); refresh(); })}>{t("verify")}</Button>}
                    {m.installed && draft.asr.model_id !== m.id && <Button kind="danger" onClick={() => api.removeModel(m.id).then(() => { refresh(); window.dispatchEvent(new Event(STORAGE_CHANGED)); })}>{t("remove")}</Button>}
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </Card>
    </>
  );
}

function ShortcutsTab({ draft, patch }: { draft: Settings; patch: (p: (s: Settings) => Settings) => void }) {
  const { t, toast } = useApp();
  const [recording, setRecording] = useState<string | null>(null);
  const rec = async (key: "push_to_talk" | "hands_free" | "paste_last" | "quick_history") => {
    setRecording(key);
    try {
      const chord = await api.recordShortcut();
      patch((s) => { s.hotkeys[key] = chord; return s; });
    } catch (e) { toast(String(e), "err"); } finally { setRecording(null); }
  };
  // Called inline as a plain function. It used to be a component declared in
  // here (`<Row />`), which is a new type on every render, so each keystroke
  // made React unmount the field and typing a shortcut by hand stopped after
  // one character.
  const row = (k: "push_to_talk" | "hands_free" | "paste_last" | "quick_history", label: string) => (
    <Field label={label}>
      <div className="row">
        <input type="text" value={draft.hotkeys[k]} onChange={(e) => patch((s) => { s.hotkeys[k] = e.target.value; return s; })} style={{ maxWidth: 260 }} />
        <Button onClick={() => rec(k)} disabled={recording !== null}>{recording === k ? t("listening_keys") : t("record_shortcut")}</Button>
      </div>
    </Field>
  );
  return (
    <Card>
      {row("push_to_talk", t("ptt"))}
      {row("hands_free", t("hf"))}
      {row("paste_last", t("pl"))}
      {row("quick_history", t("quick_history"))}
      <Toggle label={t("tap_toggle")} checked={draft.hotkeys.tap_toggles_hands_free} onChange={(v) => patch((s) => { s.hotkeys.tap_toggles_hands_free = v; return s; })} />
      <p className="hint">Ctrl, Shift, Alt, Win, RCtrl, RShift, RAlt, F1-F24, CapsLock, ScrollLock, Pause, A-Z, 0-9, Mouse4, Mouse5. Escape = {t("cancel")}.</p>
    </Card>
  );
}

function PrivacyTab({ draft, patch }: { draft: Settings; patch: (p: (s: Settings) => Settings) => void }) {
  const { t, toast } = useApp();
  const exportAll = async () => {
    const json = await api.exportAll();
    const blob = new Blob([json], { type: "application/json" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `lalia-export-${new Date().toISOString().slice(0, 10)}.json`;
    a.click();
  };
  return (
    <>
    <Card>
      <Toggle label={t("keep_history")} checked={draft.privacy.keep_history} onChange={(v) => patch((s) => { s.privacy.keep_history = v; return s; })} />
      <Field label={t("retention")}>
        <input type="number" min={1} value={draft.privacy.retention_days ?? ""} onChange={(e) => patch((s) => { s.privacy.retention_days = e.target.value ? Number(e.target.value) : null; return s; })} style={{ maxWidth: 160 }} />
      </Field>
      <Toggle label={t("keep_audio")} checked={draft.privacy.keep_audio} onChange={(v) => patch((s) => { s.privacy.keep_audio = v; return s; })} />
      <Toggle label={t("context")} hint={t("context_hint")} checked={draft.privacy.context_awareness} onChange={(v) => patch((s) => { s.privacy.context_awareness = v; return s; })} />
      <Toggle label={t("learning")} checked={draft.privacy.learning_enabled} onChange={(v) => patch((s) => { s.privacy.learning_enabled = v; return s; })} />
      <Toggle label={t("redact")} checked={draft.privacy.redact_logs} onChange={(v) => patch((s) => { s.privacy.redact_logs = v; return s; })} />
      <LocalDoor draft={draft} patch={patch} />
      <ShareDictionary />
      <div className="row" style={{ marginTop: 14 }}>
        <Button onClick={exportAll}>{t("export_all")}</Button>
        <Button onClick={() => api.openDataFolder()}>{t("open_folder")}</Button>
        <Button kind="danger" onClick={async () => { if (confirm(t("confirm_delete_all"))) { await api.deleteAll(); toast(t("saved")); } }}>{t("delete_everything")}</Button>
      </div>
    </Card>
    <DiskCard pendingModel={draft.asr.model_id} />
    </>
  );
}

// Sharing the Dictionary's corrections with the maker. It is switched here at
// once, by its own commands, and never through the Save button: the answer is
// about what leaves the computer, so it must not wait behind an unsaved page.
function ShareDictionary() {
  const { settings, t, toast } = useApp();
  const [list, setList] = useState<SharedRule[] | null>(null);
  const [busy, setBusy] = useState(false);
  // "offline", "refused" and "too_many" all mean the same to the person: it did not go through.
  const fail = () => toast(t("share_offline"), "err");
  const toggleList = () => {
    if (list !== null) { setList(null); return; }
    api.shareDictionaryPreview().then(setList).catch(fail);
  };
  const forget = () => {
    setBusy(true);
    api.shareDictionaryForget().then(() => toast(t("share_forgotten"))).catch(fail).finally(() => setBusy(false));
  };
  return (
    <>
      <Toggle label={t("share_toggle")} hint={`${t("share_default")} ${t("share_what")} ${t("share_never")} ${t("share_where")}`} checked={!!settings.privacy.share_dictionary}
        onChange={(v) => api.shareDictionarySet(v).then(() => toast(t(v ? "share_on" : "share_off"))).catch(fail)} />
      <div className="row">
        <Button onClick={toggleList}>{t(list === null ? "share_show" : "share_hide")}</Button>
        {settings.privacy.share_install_id && <Button kind="danger" disabled={busy} onClick={forget}>{t("share_forget")}</Button>}
      </div>
      {list !== null && (
        <>
          <p className="hint">{t("share_count", { n: list.length })}</p>
          <pre className="report-preview" tabIndex={0}>{list.map((r) => `${r.wrong} -> ${r.correct}`).join("\n")}</pre>
        </>
      )}
    </>
  );
}

// The fixed door for the user's own programs (bots on this computer). The line
// under it says what is true right now, which changes only after Save.
function LocalDoor({ draft, patch }: { draft: Settings; patch: (p: (s: Settings) => Settings) => void }) {
  const { t } = useApp();
  const [status, setStatus] = useState<LocalApiStatus | null>(null);
  useEffect(() => {
    let alive = true;
    const read = () => api.localApiStatus().then((s) => { if (alive) setStatus(s); }).catch(() => {});
    read();
    const id = window.setInterval(read, 3000);
    return () => { alive = false; window.clearInterval(id); };
  }, []);
  const on = draft.privacy.local_api;
  return (
    <>
      <Toggle label={t("local_api")} hint={t("local_api_hint")} checked={on} onChange={(v) => patch((s) => { s.privacy.local_api = v; return s; })} />
      {on && (
        <Field label={t("local_api_port")}>
          <input type="number" min={1024} max={65535} value={draft.privacy.local_api_port} onChange={(e) => patch((s) => { s.privacy.local_api_port = Number(e.target.value) || 47600; return s; })} style={{ maxWidth: 160 }} />
        </Field>
      )}
      {status?.listening && <p className="hint">{t("local_api_open")} <code>http://127.0.0.1:{status.port}/inference</code></p>}
      {status?.enabled && status.error && <p className="hint">{t("local_api_failed")} {status.error}</p>}
    </>
  );
}

function StylesTab() {
  const { t, toast } = useApp();
  const [items, setItems] = useState<AppStyle[]>([]);
  const [form, setForm] = useState<AppStyle>(emptyStyle());
  const load = () => api.appStyles().then(setItems).catch(() => {});
  useEffect(() => { load(); }, []);
  const cats = ["chat", "email", "document", "code", "ai_chat", "browser", "terminal", "unknown"];
  return (
    <>
      <Card title={form.id ? t("save") : t("add_style")}>
        <div className="grid2">
          <Field label={t("style_name")}><input type="text" value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} /></Field>
          <Field label={t("style_process")}><input type="text" value={form.process_match} onChange={(e) => setForm({ ...form, process_match: e.target.value })} placeholder="telegram" /></Field>
          <Field label={t("style_category")}>
            <Select value={form.category} onChange={(v) => setForm({ ...form, category: v })} options={cats.map((c) => ({ value: c, label: c }))} />
          </Field>
        </div>
        <Toggle label={t("style_trailing")} checked={form.trailing_punctuation} onChange={(v) => setForm({ ...form, trailing_punctuation: v })} />
        <Toggle label={t("style_cap")} checked={form.capitalize_first} onChange={(v) => setForm({ ...form, capitalize_first: v })} />
        <div className="row">
          <Button kind="primary" onClick={() => api.saveAppStyle(form).then(() => { setForm(emptyStyle()); toast(t("saved")); load(); }).catch((e) => toast(String(e), "err"))} disabled={!form.name && !form.process_match}>{t("save")}</Button>
          {form.id && <Button onClick={() => setForm(emptyStyle())}>{t("cancel")}</Button>}
        </div>
      </Card>
      <Card>
        {items.length === 0 && <div className="empty">-</div>}
        {items.length > 0 && (
          <table>
            <tbody>
              {items.map((s) => (
                <tr key={s.id}><td><strong>{s.name}</strong></td><td>{s.process_match}</td><td>{s.category}</td><td>{s.trailing_punctuation ? "." : "-"} {s.capitalize_first ? "Aa" : "aa"}</td>
                  <td><div className="row" style={{ gap: 4 }}><Button onClick={() => setForm(s)}>✎</Button><Button kind="danger" onClick={() => api.deleteAppStyle(s.id).then(load)}>✕</Button></div></td></tr>
              ))}
            </tbody>
          </table>
        )}
      </Card>
    </>
  );
}

function CloudTab({ draft, patch }: { draft: Settings; patch: (p: (s: Settings) => Settings) => void }) {
  const { t, toast } = useApp();
  const [key, setKey] = useState("");
  const [has, setHas] = useState(false);
  useEffect(() => { api.hasCloudKey().then(setHas).catch(() => {}); }, []);
  return (
    <Card>
      <Field label={t("provider")}>
        <Select value={draft.asr.provider} onChange={(v) => patch((s) => { s.asr.provider = v; return s; })} options={[{ value: "whisper_local", label: t("prov_local") }, { value: "openai_compatible", label: t("prov_cloud") }]} />
      </Field>
      <Field label={t("base_url")}><input type="text" value={draft.asr.openai_base_url} onChange={(e) => patch((s) => { s.asr.openai_base_url = e.target.value; return s; })} /></Field>
      <Field label={t("cloud_model")}><input type="text" value={draft.asr.openai_model} onChange={(e) => patch((s) => { s.asr.openai_model = e.target.value; return s; })} /></Field>
      <Field label={t("api_key")}>
        <div className="row">
          <input type="password" value={key} onChange={(e) => setKey(e.target.value)} style={{ maxWidth: 420 }} />
          <Button onClick={() => api.setCloudKey(key).then(() => { toast(t("key_saved")); setKey(""); api.hasCloudKey().then(setHas); }).catch((e) => toast(String(e), "err"))}>{t("save")}</Button>
          <Badge tone={has ? "ok" : "warn"}>{has ? t("key_present") : t("key_absent")}</Badge>
        </div>
      </Field>
    </Card>
  );
}

/** Disk space (0.9.23): what the app keeps, what it can let go, and the
 *  recordings, which only go when asked for here. */
function DiskCard({ pendingModel }: { pendingModel: string }) {
  const { settings, t, lang, toast } = useApp();
  // A model picked but not applied yet still counts as unused on disk;
  // cleaning waits until the choice is saved.
  const unsaved = pendingModel !== settings.asr.model_id;
  const { report } = useStorageReport(false);
  const { run, busy } = useCleanAction();
  const [recBusy, setRecBusy] = useState(false);
  if (!report) return null;
  const worth = report.cleanable_bytes >= WORTH_CLEANING_BYTES;
  const removeRecordings = async () => {
    if (!confirm(t("disk_confirm_recordings", { size: formatBytes(report.recordings_bytes, lang) }))) return;
    setRecBusy(true);
    try {
      const res = await deleteRecordings();
      toast(t("disk_done", { size: formatBytes(res.freed_bytes, lang) }));
    } catch (err) {
      toast(String(err), "err");
    } finally {
      setRecBusy(false);
    }
  };
  return (
    <Card title={t("disk_section")}>
      <p className="hint">{t("disk_section_hint")}</p>
      <p>{t("disk_total", { size: formatBytes(report.total_bytes, lang) })}</p>
      {worth ? (
        <>
          <p><strong>{t("disk_cleanable")}: {formatBytes(report.cleanable_bytes, lang)}</strong></p>
          <ul className="storage-list">
            {report.items.map((i) => (
              <li key={i.kind + i.name}>{i.kind === "model" ? t("disk_kind_model", { name: i.name }) : i.name} ({formatBytes(i.bytes, lang)})</li>
            ))}
          </ul>
          <Button kind="primary" disabled={busy || unsaved} onClick={() => { void run(report); }}>{busy ? t("disk_cleaning") : t("disk_clean")}</Button>
        </>
      ) : (
        <p>{t("disk_nothing")}</p>
      )}
      {report.models_busy && <p className="hint">{t("disk_busy")}</p>}
      {report.reserve_model && <p className="hint">{t("disk_reserve", { name: report.reserve_model })}</p>}
      {report.recordings_files > 0 && (
        <>
          <p style={{ marginTop: 14 }}>{t("disk_recordings", { size: formatBytes(report.recordings_bytes, lang), n: report.recordings_files })}</p>
          <Button kind="danger" disabled={recBusy} onClick={() => { void removeRecordings(); }}>{t("disk_delete_recordings")}</Button>
        </>
      )}
    </Card>
  );
}
