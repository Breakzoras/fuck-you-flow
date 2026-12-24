import { useEffect, useState } from "react";
import { api, ImportFrom, ImportPlan } from "./api";
import { useApp } from "./hooks";
import { Button, Card } from "./ui";

/** Bringing in the dictionary of another dictation app (dict_import.rs).
 *  Nothing is written before the user has seen what would come in, and what
 *  would stay out and why. */
export default function DictionaryImport({ onDone, onClose }: { onDone: () => void; onClose: () => void }) {
  const { t, toast } = useApp();
  const [apps, setApps] = useState<string[]>([]);
  const [from, setFrom] = useState<ImportFrom | null>(null);
  const [plan, setPlan] = useState<ImportPlan | null>(null);
  const [problem, setProblem] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => { api.importApps().then(setApps).catch(() => setApps([])); }, []);

  const say = (e: unknown) => {
    const key = String(e);
    return key.startsWith("import_") ? t(key as never) : key;
  };

  const look = async (source: ImportFrom) => {
    setBusy(true);
    setProblem("");
    setPlan(null);
    try {
      setPlan(await api.importPreview(source));
      setFrom(source);
    } catch (e) { setProblem(say(e)); } finally { setBusy(false); }
  };

  const pick = async () => {
    try {
      const file = await api.importPick();
      if (file) await look({ file });
    } catch (e) { setProblem(say(e)); }
  };

  const add = async () => {
    if (!from || !plan) return;
    setBusy(true);
    try {
      toast(t("import_done", { n: await api.importApply(from, plan.add.map((r) => [r.wrong, r.correct])) }));
      onDone();
      onClose();
    } catch (e) { setProblem(say(e)); } finally { setBusy(false); }
  };

  const left: [number, string][] = plan ? [
    [plan.same, "import_same"], [plan.plain, "import_plain"], [plan.snippets, "import_snippets"], [plan.off, "import_off"], [plan.unreadable, "import_unreadable"],
  ] : [];

  return (
    <Card title={t("import_title")} actions={<Button onClick={onClose}>{t("cancel")}</Button>}>
      <p>{t("import_hint")}</p>
      <div className="row">
        {apps.includes("wispr") && <Button kind={plan ? "default" : "primary"} disabled={busy} onClick={() => look("wispr")}>{t("import_from_wispr")}</Button>}
        <Button kind={plan || apps.length > 0 ? "default" : "primary"} disabled={busy} onClick={pick}>{t("import_pick")}</Button>
      </div>
      <div aria-live="polite">
        {problem && <p style={{ color: "var(--err)" }}>{problem}</p>}
        {plan && (
          <>
            <p style={{ fontSize: 20, marginTop: 18 }}><strong>{plan.add.length ? t("import_will_add", { n: plan.add.length }) : t("import_nothing_new")}</strong></p>
            {plan.add.length > 0 && (
              <ul className="import-list" tabIndex={0} aria-label={t("import_will_add", { n: plan.add.length })}>
                {plan.add.map((r) => (
                  <li key={r.id}>{r.wrong === r.correct ? <><strong>{r.correct}</strong> <span className="hint">{t("import_name_only")}</span></> : <>{r.wrong} → <strong>{r.correct}</strong></>}</li>
                ))}
              </ul>
            )}
            {plan.add.length > 0 && <div className="row"><Button kind="primary" disabled={busy} onClick={add}>{t("import_add", { n: plan.add.length })}</Button></div>}
            {plan.conflicts.length > 0 && (
              <details>
                <summary>{t("import_conflicts", { n: plan.conflicts.length })}</summary>
                <ul className="import-list" tabIndex={0}>
                  {plan.conflicts.map((c, i) => <li key={i}>{c.wrong}: {t("import_conflict_row", { ours: c.ours, theirs: c.theirs })}{c.off && ` (${t("import_conflict_off")})`}</li>)}
                </ul>
              </details>
            )}
            {plan.real_words.length > 0 && (
              <details>
                <summary>{t("import_real_words", { n: plan.real_words.length })}</summary>
                <ul className="import-list" tabIndex={0}>{plan.real_words.map((w) => <li key={w}>{w.replace("->", "→")}</li>)}</ul>
              </details>
            )}
            {left.filter(([n]) => n > 0).map(([n, key]) => <p key={key} className="import-left">{t(key as never, { n })}</p>)}
          </>
        )}
      </div>
    </Card>
  );
}
