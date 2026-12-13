import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, dayKey, emptyRule, fmtDate, HistoryEntry, Suggestion } from "../api";
import { editBoxHeight } from "../editBoxHeight";
import { recordingErrorKey, recordingType } from "../recording";
import { useApp } from "../hooks";
import { Button, Card } from "../ui";

/**
 * The box a transcript is edited in. It opens showing the whole text, grows
 * while more is typed, and never shrinks under the hand: a box that was
 * dragged taller, or text that was deleted, leaves it as it is.
 */
function EditBox({ value, onChange }: { value: string; onChange: (text: string) => void }) {
  const box = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    // scrollHeight leaves out the border; the box is sized border and all.
    const border = el.offsetHeight - el.clientHeight;
    const wanted = editBoxHeight(el.scrollHeight + border, window.innerHeight);
    if (wanted > el.offsetHeight) el.style.height = `${wanted}px`;
  }, [value]);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    el.focus({ preventScroll: true });
    // Bring the box and its buttons into the window when they open below it.
    el.parentElement?.scrollIntoView({ block: "nearest" });
  }, []);
  return <textarea ref={box} value={value} onChange={(e) => onChange(e.target.value)} />;
}

export default function History() {
  const { t, lang, toast, settings } = useApp();
  const [items, setItems] = useState<HistoryEntry[]>([]);
  const [q, setQ] = useState("");
  const [showRaw, setShowRaw] = useState<Record<string, boolean>>({});
  const [editing, setEditing] = useState<{ id: string; text: string } | null>(null);
  const [correction, setCorrection] = useState<{ id: string; wrong: string; correct: string } | null>(null);
  // Dictionary suggestions produced by the edit the user just saved.
  const [pending, setPending] = useState<Suggestion[]>([]);

  // The search as it is now: a reload that was started earlier (after a
  // recording turned out to be gone, say) still lists what the box says.
  const query = useRef(q);
  query.current = q;
  const load = () => api.history(query.current || undefined).then(setItems).catch((e) => toast(String(e), "err"));

  // One player for the whole page: starting a recording stops the one before,
  // and leaving the page stops it. `ticket` drops a recording that arrives
  // after the user already pressed Stop or picked another one.
  const player = useRef<{ audio: HTMLAudioElement; url: string } | null>(null);
  const ticket = useRef(0);
  const [playing, setPlaying] = useState<string | null>(null);

  const stopAudio = () => {
    ticket.current += 1;
    const p = player.current;
    player.current = null;
    if (p) {
      p.audio.pause();
      // Lets go of the sound at once instead of whenever the page tidies up.
      p.audio.removeAttribute("src");
      p.audio.load();
      URL.revokeObjectURL(p.url);
    }
    setPlaying(null);
  };
  useEffect(() => stopAudio, []);

  const recordingGone = () => { toast(t("recording_gone"), "err"); load(); };

  const playAudio = async (h: HistoryEntry) => {
    if (playing === h.id) { stopAudio(); return; }
    stopAudio();
    const mine = ticket.current;
    setPlaying(h.id);
    try {
      const bytes = await api.historyAudio(h.id);
      if (mine !== ticket.current) return;
      const url = URL.createObjectURL(new Blob([bytes], { type: recordingType(h.audio_path) }));
      const audio = new Audio(url);
      player.current = { audio, url };
      audio.addEventListener("ended", () => { if (player.current?.audio === audio) stopAudio(); });
      // A sound the player cannot read fails here or in play() below.
      // Whichever comes first stops the player, and the other one then finds
      // the player gone (or the ticket moved on) and says nothing.
      audio.addEventListener("error", () => {
        if (player.current?.audio !== audio) return;
        stopAudio();
        toast(t("recording_failed"), "err");
      });
      await audio.play();
    } catch (err) {
      if (mine !== ticket.current) return;
      stopAudio();
      const key = recordingErrorKey(err);
      if (key === "recording_gone") recordingGone();
      else toast(t(key), "err");
    }
  };

  const showAudio = (h: HistoryEntry) => api.revealHistoryAudio(h.id).catch((err) => {
    if (recordingErrorKey(err) === "recording_gone") recordingGone();
    else toast(t("recording_show_failed", { e: String(err) }), "err");
  });

  useEffect(() => { load(); }, [q]);
  // A search can take the playing row off the list, and its Stop button with
  // it: the sound stops too.
  useEffect(() => {
    if (playing && !items.some((h) => h.id === playing)) stopAudio();
  }, [items]);
  useEffect(() => {
    const un = listen("lalia://history-changed", () => load());
    return () => { un.then((f) => f()); };
  }, [q]);

  const groups: Record<string, HistoryEntry[]> = {};
  for (const h of items) {
    const k = dayKey(h.created_at, lang);
    (groups[k] ||= []).push(h);
  }

  const copy = (text: string) => navigator.clipboard.writeText(text).then(() => toast(t("copy")));

  const saveEdit = async () => {
    if (!editing) return;
    try {
      const sugg = await api.recordEdit(editing.id, editing.text);
      // A clear word correction goes straight into the Dictionary; the user
      // sees what was learned and can delete the entry there if it is wrong.
      for (const sg of sugg) {
        try { await api.resolveSuggestion(sg.id, "accept"); } catch { /* keep going */ }
      }
      setPending([]);
      toast(sugg.length ? sugg.map((sg) => t("learned_rule", { w: sg.wrong, c: sg.correct })).join("  ·  ") : t("saved"));
      setEditing(null);
      load();
    } catch (e) { toast(String(e), "err"); }
  };

  const saveCorrection = async () => {
    if (!correction) return;
    try {
      await api.saveRule({ ...emptyRule(), wrong: correction.wrong.trim(), correct: correction.correct.trim() });
      toast(t("saved"));
      setCorrection(null);
    } catch (e) { toast(String(e), "err"); }
  };

  const onSelectWrong = (h: HistoryEntry) => {
    const sel = window.getSelection()?.toString().trim() ?? "";
    setCorrection({ id: h.id, wrong: sel, correct: "" });
  };

  return (
    <>
      <h1>{t("nav_history")}</h1>
      <div className="row" style={{ marginBottom: 14 }}>
        <input type="search" placeholder={t("search")} value={q} onChange={(e) => setQ(e.target.value)} style={{ maxWidth: 420 }} />
        <Button kind="danger" onClick={async () => { if (confirm(t("confirm_delete_history"))) { stopAudio(); await api.deleteAllHistory(); load(); } }}>{t("delete_all")}</Button>
      </div>
      {pending.length > 0 && (
        <Card title={t("add_to_dictionary")}>
          {pending.map((s) => (
            <div className="row" key={s.id} style={{ alignItems: "center", gap: 12, marginBottom: 6 }}>
              <span><b>{s.wrong}</b> → <b>{s.correct}</b></span>
              <Button kind="primary" onClick={async () => { await api.resolveSuggestion(s.id, "accept"); setPending((p) => p.filter((x) => x.id !== s.id)); toast(t("saved")); }}>{t("accept")}</Button>
              <Button onClick={async () => { await api.resolveSuggestion(s.id, "dismiss"); setPending((p) => p.filter((x) => x.id !== s.id)); }}>{t("dismiss")}</Button>
            </div>
          ))}
        </Card>
      )}
      {!settings.privacy.keep_history && <p className="hint">{t("keep_history")}: off</p>}
      {items.length === 0 && <div className="empty">{t("no_history")}</div>}
      {Object.entries(groups).map(([day, list]) => (
        <div key={day}>
          <div className="history-day">{day}</div>
          {list.map((h) => (
            <div className="history-item" key={h.id}>
              {editing?.id === h.id ? (
                <div>
                  <EditBox value={editing.text} onChange={(text) => setEditing({ id: h.id, text })} />
                  <div className="row" style={{ marginTop: 8 }}>
                    <Button kind="primary" onClick={saveEdit} disabled={!editing.text.trim()}>{t("save_edit")}</Button>
                    <Button onClick={() => setEditing(null)}>{t("cancel")}</Button>
                  </div>
                </div>
              ) : (
                <div className="history-text" onMouseUp={() => {}}>{h.edited_text || h.final_text}</div>
              )}
              <div className="history-meta">
                <span>{fmtDate(h.created_at, lang)}</span>
                {h.app_name && <span>{t("app_of")} {h.app_name}</span>}
                <span>{h.word_count} {t("words")}</span>
                <span>{(h.audio_ms / 1000).toFixed(1)}s</span>
                <span>{t("latency")} {h.latency_ms} ms</span>
                {h.detected_language && <span>{h.detected_language}</span>}
                <span className={`status-line status-${h.status}`}>{h.status === "likely" ? t("status_likely") : h.status}{h.retried ? " · retry" : ""}{h.context_used ? " · ctx" : ""}</span>
              </div>
              {showRaw[h.id] && (
                <div className="history-raw">
                  <div><strong>{t("raw")}:</strong> {h.raw_text}</div>
                  <div style={{ marginTop: 4 }}><strong>{t("cleaned")}:</strong> {h.cleaned_text}</div>
                  {h.rules_applied.length > 0 && <div style={{ marginTop: 4 }}>{h.rules_applied.join(" · ")}</div>}
                </div>
              )}
              {correction?.id === h.id && (
                <div className="inline-form" style={{ marginTop: 10 }}>
                  <input type="text" placeholder={t("wrong")} value={correction.wrong} onChange={(e) => setCorrection({ ...correction, wrong: e.target.value })} />
                  <input type="text" placeholder={t("correct")} value={correction.correct} onChange={(e) => setCorrection({ ...correction, correct: e.target.value })} />
                  <div className="row">
                    <Button kind="primary" onClick={saveCorrection} disabled={!correction.wrong || !correction.correct}>{t("save")}</Button>
                    <Button onClick={() => setCorrection(null)}>{t("cancel")}</Button>
                  </div>
                </div>
              )}
              <div className="history-actions">
                <Button onClick={() => copy(h.edited_text || h.final_text)}>{t("copy")}</Button>
                <Button onClick={() => api.pasteHistory(h.id)}>{t("paste")}</Button>
                {h.audio_kept && (
                  <>
                    <Button kind={playing === h.id ? "primary" : "default"} onClick={() => playAudio(h)} title={playing === h.id ? t("history_stop_hint") : t("history_play_hint")}>{playing === h.id ? t("history_stop") : t("history_play")}</Button>
                    <Button onClick={() => showAudio(h)} title={t("history_show_file_hint")}>{t("history_show_file")}</Button>
                  </>
                )}
                <Button onClick={() => setShowRaw((s) => ({ ...s, [h.id]: !s[h.id] }))}>{t("raw")}</Button>
                <Button onClick={async () => { await api.recleanHistory(h.id); load(); }}>{t("reclean")}</Button>
                <Button onClick={() => onSelectWrong(h)}>{t("add_correction")}</Button>
                <Button onClick={() => setEditing({ id: h.id, text: h.edited_text ?? h.final_text })} title={t("edit_and_learn")}>{t("edit_and_learn")}</Button>
                <Button kind="danger" onClick={async () => { if (playing === h.id) stopAudio(); await api.deleteHistory(h.id); load(); }}>{t("delete")}</Button>
              </div>
            </div>
          ))}
        </div>
      ))}
      <Card><p className="hint">{t("add_correction")}: {lang === "el" ? "μάρκαρε με το ποντίκι τη λάθος λέξη στο κείμενο και πάτα το κουμπί." : "select the wrong word with the mouse, then press the button."}</p></Card>
    </>
  );
}
