// Finding a past dictation while typing in the quick history window.

export interface QuickRow { id: string; text: string; app: string | null; created_at: string }

/** Letters as the search compares them: no capitals, no accents, one sigma.
 *  Somebody in a hurry types "καλημερα" and means "Καλημέρα". */
export function fold(text: string): string {
  return text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replace(/ς/g, "σ");
}

/** The rows that hold every word typed, in any order, in the text or in the
 *  name of the app it went into. `rows` keep their order, the newest first. */
export function matching(rows: QuickRow[], typed: string): QuickRow[] {
  const words = fold(typed).split(/\s+/).filter(Boolean);
  if (words.length === 0) return rows;
  return rows.filter((r) => {
    const hay = fold(`${r.text} ${r.app ?? ""}`);
    return words.every((w) => hay.includes(w));
  });
}

/** Where the selection goes after a key, or null for a key that does not move it. */
export function moved(at: number, count: number, key: string): number | null {
  const last = Math.max(0, count - 1);
  switch (key) {
    case "ArrowDown": return Math.min(last, at + 1);
    case "ArrowUp": return Math.max(0, at - 1);
    case "PageDown": return Math.min(last, at + 5);
    case "PageUp": return Math.max(0, at - 5);
    default: return null;
  }
}

/** "14:05" for today, "23/12 14:05" for another day. The database keeps UTC. */
export function when(createdAt: string, now: Date = new Date()): string {
  const iso = /[zZ]|[+-]\d\d:?\d\d$/.test(createdAt) ? createdAt : `${createdAt.replace(" ", "T")}Z`;
  const d = new Date(iso);
  if (isNaN(d.getTime())) return "";
  const two = (n: number) => String(n).padStart(2, "0");
  const time = `${two(d.getHours())}:${two(d.getMinutes())}`;
  return d.toDateString() === now.toDateString() ? time : `${two(d.getDate())}/${two(d.getMonth() + 1)} ${time}`;
}
