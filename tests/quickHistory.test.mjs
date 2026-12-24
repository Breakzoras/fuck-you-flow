import { test } from "node:test";
import assert from "node:assert/strict";
import { fold, matching, moved, when } from "../src/quick/filter.ts";

// Invented sentences only.
const rows = [
  { id: "1", text: "Καλημέρα, στείλε το τιμολόγιο στον Ζορμπλάξ.", app: "Outlook", created_at: "2026-01-02 08:00:00" },
  { id: "2", text: "The Quibbly report is ready.", app: "Slack", created_at: "2026-01-02 07:00:00" },
  { id: "3", text: "ΑΓΟΡΑΣΕ ΓΑΛΑ ΚΑΙ ΨΩΜΙ", app: null, created_at: "2026-01-01 07:00:00" },
];
const ids = (typed) => matching(rows, typed).map((r) => r.id);

test("the search ignores capitals, accents and the final sigma", () => {
  assert.equal(fold("Άνθρωπος"), "ανθρωποσ");
  assert.deepEqual(ids("καλημερα"), ["1"]);
  assert.deepEqual(ids("γάλα"), ["3"]);
  assert.deepEqual(ids("QUIBBLY"), ["2"]);
});

test("every word typed must be there, in any order, also in the app's name", () => {
  assert.deepEqual(ids("ζορμπλαξ τιμολόγιο"), ["1"]);
  assert.deepEqual(ids("slack report"), ["2"]);
  assert.deepEqual(ids("slack γάλα"), []);
  assert.deepEqual(ids("   "), ["1", "2", "3"]);
});

test("the arrows stop at both ends and other keys do not move the selection", () => {
  assert.equal(moved(0, 3, "ArrowUp"), 0);
  assert.equal(moved(2, 3, "ArrowDown"), 2);
  assert.equal(moved(0, 3, "PageDown"), 2);
  assert.equal(moved(0, 0, "ArrowDown"), 0);
  assert.equal(moved(1, 3, "a"), null);
});

test("today shows the hour, another day shows its date too", () => {
  const at = new Date(2026, 0, 2, 9, 5);
  assert.equal(when(at.toISOString(), new Date(2026, 0, 2, 20, 0)), "09:05");
  assert.equal(when(at.toISOString(), new Date(2026, 0, 3, 1, 0)), "02/01 09:05");
  assert.equal(when("nonsense"), "");
});
