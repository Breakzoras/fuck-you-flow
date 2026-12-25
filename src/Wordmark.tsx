import mark from "./wordmark.json";

// FU FLOW, the lettering of the film. Drawn by design/make_wordmark.py, and the
// site reads the same file. `label` is the full name, for a screen reader.
export function Wordmark({ label }: { label: string }) {
  return (
    <svg className="wordmark" viewBox={mark.box} role="img" aria-label={label}>
      <path fill="currentColor" d={mark.fu} />
      <path className="flow" d={mark.flow} />
    </svg>
  );
}
