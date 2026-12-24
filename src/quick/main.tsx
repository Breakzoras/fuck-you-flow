// The quick history window (quick.rs). It comes up over whatever the user is
// working in with the recent dictations; a word narrows them down, Enter
// writes the chosen one into the window they came from.

import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import "../scratch/scratch.css";
import "./quick.css";
import { matching, moved, QuickRow, when } from "./filter";

const UI = {
  en: {
    search: "Find something you said",
    list: "Recent dictations",
    empty: "No dictations yet.",
    off: "History is switched off, so there is nothing to show here. It is under Settings, Privacy.",
    none: "Nothing you said matches that.",
    choose: "choose", paste: "paste", close: "close",
  },
  el: {
    search: "Βρες κάτι που είπες",
    list: "Πρόσφατες υπαγορεύσεις",
    empty: "Δεν υπάρχουν υπαγορεύσεις ακόμα.",
    off: "Το ιστορικό είναι κλειστό, οπότε εδώ δεν φαίνεται κάτι. Ανοίγει από τις Ρυθμίσεις, Απόρρητο.",
    none: "Καμία υπαγόρευση δεν ταιριάζει.",
    choose: "διάλεξε", paste: "γράψ' το", close: "κλείσε",
  },
};

function paintTheme(theme: string) {
  const dark = theme === "dark" || (theme === "system" && window.matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.setAttribute("data-theme", dark ? "dark" : "light");
}

function Quick() {
  const [rows, setRows] = useState<QuickRow[] | null>(null);
  const [typed, setTyped] = useState("");
  const [at, setAt] = useState(0);
  const [lang, setLang] = useState<"en" | "el">("en");
  const [kept, setKept] = useState(true);
  const box = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  // Enter and Escape act when the key comes back up, and only after it went
  // down in here. On the way down the window would vanish under a key still
  // held, and its repeats would land in the program behind: an Enter there
  // sends a half-written message.
  const down = useRef<string | null>(null);

  const refresh = useCallback(() => {
    down.current = null;
    window.clearTimeout(clicked.current);
    setTyped("");
    setAt(0);
    list.current?.scrollTo({ top: 0 });
    box.current?.focus();
    invoke<{ general: { ui_language: string; theme: string }; privacy: { keep_history: boolean } }>("get_settings").then((s) => {
      setLang(s.general.ui_language === "el" ? "el" : "en");
      setKept(s.privacy.keep_history);
      paintTheme(s.general.theme ?? "system");
    }).catch(() => paintTheme("system"));
    invoke<QuickRow[]>("quick_rows").then(setRows).catch(() => setRows([]));
  }, []);

  useEffect(() => {
    refresh();
    const un = listen("lalia://quick", refresh);
    return () => { un.then((f) => f()); };
  }, [refresh]);

  useEffect(() => { document.documentElement.lang = lang; }, [lang]);

  const shown = useMemo(() => matching(rows ?? [], typed), [rows, typed]);
  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" });
  }, [at, shown]);

  const paste = (row?: QuickRow) => { if (row) invoke("quick_paste", { id: row.id }).catch(() => {}); };
  // A second click of a double click would land on the program behind once the
  // list is gone, so a click waits for it before it writes.
  const clicked = useRef(0);
  const click = (row: QuickRow, i: number) => {
    setAt(i);
    window.clearTimeout(clicked.current);
    clicked.current = window.setTimeout(() => paste(row), 300);
  };
  const close = () => { invoke("quick_close").catch(() => {}); };

  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "Enter" || e.key === "Escape") {
      e.preventDefault();
      if (!e.repeat) down.current = e.key;
      return;
    }
    // Tab has nowhere else to go in here.
    if (e.key === "Tab") { e.preventDefault(); return; }
    const next = moved(at, shown.length, e.key);
    if (next !== null) {
      e.preventDefault();
      setAt(next);
    }
  };
  const onKeyUp = (e: React.KeyboardEvent) => {
    if (e.key !== down.current) return;
    down.current = null;
    if (e.key === "Enter") paste(shown[at]);
    if (e.key === "Escape") close();
  };

  const t = UI[lang];
  const nothing = rows === null ? "" : rows.length === 0 ? (kept ? t.empty : t.off) : shown.length === 0 ? t.none : null;

  return (
    <div className="quick" onKeyDown={onKeyDown} onKeyUp={onKeyUp}>
      <input
        ref={box} type="text" autoFocus spellCheck={false} placeholder={t.search} aria-label={t.search} value={typed}
        role="combobox" aria-expanded={shown.length > 0} aria-controls="quick-list" aria-activedescendant={shown[at] ? `q-${shown[at].id}` : undefined}
        onChange={(e) => { setTyped(e.target.value); setAt(0); }}
      />
      {nothing !== null ? <div className="none" role="status">{nothing}</div> : (
        <ul id="quick-list" ref={list} role="listbox" aria-label={t.list}>
          {shown.map((r, i) => (
            // The mouse press is kept from taking the focus out of the search box.
            <li key={r.id} id={`q-${r.id}`} role="option" aria-selected={i === at} onMouseDown={(e) => e.preventDefault()} onClick={() => click(r, i)}>
              <div className="text">{r.text}</div>
              <div className="meta">{when(r.created_at)}{r.app ? ` · ${r.app}` : ""}</div>
            </li>
          ))}
        </ul>
      )}
      <div className="keys"><b>↑ ↓</b> {t.choose} &nbsp; <b>Enter</b> {t.paste} &nbsp; <b>Esc</b> {t.close}</div>
    </div>
  );
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <Quick />
  </React.StrictMode>
);
