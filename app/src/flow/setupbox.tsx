// The concept chart's Setup box: beside go, what `setup` starts the model
// with, read from the code (crates/logos-project/src/flow/setup.rs): each variable it gives a
// value, grouped by who owns it, and where the value comes from (a widget, data, a value or a
// formula), with how many of each agent type it makes. It is drawn, never saved.

import { useState } from "preact/hooks";

export type StartSource = "data" | "widget" | "formula" | "value";
export interface Start { owner: string; variable: string; source: StartSource; value: string; widget?: string | null; via?: string | null; note?: string | null }
export interface SetupView { starts: Start[]; counts?: { owner: string; count: string }[] }

/** Rows of the box: a heading for each owner, then its variables. */
export type SetupRow =
  | { kind: "owner"; owner: string; label: string }
  | { kind: "start"; start: Start; tag: string; shown: string; title: string };

export const SETUP_W = 340, SETUP_ROW = 18, SETUP_HEAD = 30;

/** What a value is, in a word: its widget, "data", "=" for a formula or a value. */
function tag(s: Start): string {
  if (s.source === "widget") return s.widget ?? "widget";
  if (s.source === "data") return "data";
  return "=";
}

/** The rows of the box, the globals first, then the patches, then each agent type with how many
 * setup makes. `nameOf` gives an agent block's name. */
export function setupRows(v: SetupView, nameOf: (owner: string) => string): SetupRow[] {
  const owners = [...new Set(v.starts.map((s) => s.owner).concat((v.counts ?? []).map((c) => c.owner)))];
  const rank = (o: string) => (o === "agent:OBSERVER" ? 0 : o === "agent:PATCHES" ? 1 : 2);
  owners.sort((a, b) => rank(a) - rank(b));
  const rows: SetupRow[] = [];
  for (const o of owners) {
    const count = v.counts?.find((c) => c.owner === o)?.count;
    const name = o === "agent:OBSERVER" ? "globals" : nameOf(o);
    rows.push({ kind: "owner", owner: o, label: count ? `${name}: ${count} of them` : name });
    for (const s of v.starts.filter((x) => x.owner === o)) {
      const shown = s.source === "data" ? `from ${s.via ? `${s.via}` : "a file"}` : s.value;
      const where = s.source === "data" ? `data read by ${s.via ?? "setup"}` : s.source === "widget" ? `the ${s.widget ?? "widget"} ${s.value}` : s.source === "formula" ? "a formula" : "a value";
      const title = `${s.variable} starts at ${s.source === "data" ? "" : `${s.value}, `}${where}${s.via && s.source !== "data" ? ` (in ${s.via})` : ""}${s.note ? `\n${s.note}` : ""}`;
      rows.push({ kind: "start", start: s, tag: tag(s), shown, title });
    }
  }
  return rows;
}

const clip = (s: string, n: number) => (s.length > n ? `${s.slice(0, n - 1)}…` : s);

/** The box, at `x`, `y` in the diagram; its header folds it away. */
export function SetupBox({ view, x, y, nameOf }: { view: SetupView; x: number; y: number; nameOf: (o: string) => string }) {
  const [open, setOpen] = useState(true);
  const rows = setupRows(view, nameOf);
  const height = SETUP_HEAD + (open ? rows.length * SETUP_ROW + 8 : 0);
  return (
    <g class="fc-setupbox" transform={`translate(${x} ${y})`}>
      <rect class="fc-setupbox-bg" width={SETUP_W} height={height} rx="6" />
      <g class="fc-setupbox-head" role="button" tabIndex={0} aria-expanded={open}
        onPointerDown={(e) => e.stopPropagation()} onClick={() => setOpen(!open)}
        onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); setOpen(!open); } }}>
        <rect width={SETUP_W} height={SETUP_HEAD} rx="6" fill="transparent" />
        <text class="fc-setupbox-title" x="12" y="20">{open ? "▾" : "▸"} Setup: what the model starts with</text>
        <title>{open ? "Fold the box away" : "Show what setup starts the model with"}</title>
      </g>
      {open && rows.map((r, i) => {
        const ty = SETUP_HEAD + i * SETUP_ROW + 13;
        if (r.kind === "owner") return <text class="fc-setupbox-owner" x="12" y={ty}>{r.label}</text>;
        return (
          <g class={`fc-setupbox-row fc-src-${r.start.source}`}>
            <title>{r.title}</title>
            <text class="fc-setupbox-var" x="20" y={ty}>{clip(r.start.variable, 22)}</text>
            <text class="fc-setupbox-tag" x="176" y={ty}>{r.tag}</text>
            <text class="fc-setupbox-val" x="226" y={ty}>{clip(r.shown, 18)}</text>
          </g>
        );
      })}
    </g>
  );
}
