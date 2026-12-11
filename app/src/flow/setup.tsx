// Setting starting values by dragging from setup. On a diagram read from the code, a drag from a procedure such as `setup` to
// patches, globals or an agent type asks for a variable and its starting value and adds
// `ask patches [ set ... ]` (or `set ...` for a global) to that procedure, with the declaration
// when the variable is new, after a preview (`logos_project::flow::generate`, `Addition::Set`).
// A concept chart has no code yet, so it gets a Setup block of its own while the code has no
// `setup`: the same drag adds a state that the agents own, starting at the value, which Build
// code then writes into `setup`. The Setup block is drawn, never saved: the diagram file's
// format is unchanged.

import { useEffect, useRef, useState } from "preact/hooks";
import type { Addition } from "./plan";
import type { Block, Diagram } from "./types";

/** The concept chart's Setup block, drawn while the code has no `setup`. */
export const CHART_SETUP = "setup:chart";

/** Whether a concept state's description says what it starts at, with the phrases Build code
 * reads (`logos_project::flow::build::start_value`: "starts at 1,000 tonnes", "initially 0.3",
 * "20 at the start"). */
export function hasStart(b: Block): boolean {
  return b.kind === "state"
    && /\b(starts? at|starting at|starts with|begins at|initial value|initially|at the start|at first)\b/i.test(b.description ?? "");
}

/** What gives a row its starting value: a
 * slider (the chart marks it, or a slider `initial-<name>` exists) or `setup` (it sets the
 * variable, or the chart's description says what the state starts at). */
export function startOf(d: Diagram, v: Block): { kind: "slider" | "setup"; title: string } | null {
  const name = (v.code ?? v.id).split(":").pop()!;
  const initial = d.blocks.find((b) => b.id === `param:INITIAL-${name}`);
  if (v.slider || initial) return { kind: "slider", title: `Starts from the slider ${initial?.name ?? `initial-${name.toLowerCase()}`}` };
  const code = v.code ?? (v.kind === "variable" ? v.id : null);
  if ((code && d.edges.some((e) => e.kind === "writes" && e.from === "proc:SETUP" && e.to === code)) || hasStart(v)) {
    return { kind: "setup", title: "Set in setup" };
  }
  return null;
}

/** The row a slider `initial-<name>` gives its starting value to, by name. */
export function rowStartedBy(d: Diagram, p: Block): string | null {
  if (p.kind !== "parameter" || !/^initial-/i.test(p.name)) return null;
  const name = p.name.replace(/^initial-/i, "").toUpperCase();
  const row = d.blocks.find((b) => b.container && (b.code ?? b.id).split(":").pop() === name);
  return row ? row.name : null;
}

/** Where a drag from setup was dropped: an agent block, and the variable row under the
 * pointer when there is one. */
export interface SetRequest {
  /** The procedure that sets the value, or [`CHART_SETUP`]. */
  from: string;
  owner: string;
  ownerName: string;
  variable?: string;
  left: number; top: number;
  at: { x: number; y: number };
}

/** The additions a drop from a procedure on an agent block makes: the variable when it is new,
 * and the line that sets it. */
export function setAdditions(d: Diagram, r: SetRequest, name: string, value: string): Addition[] {
  const known = d.blocks.some((b) => b.kind === "variable" && b.owner === r.owner && b.state === "bound" && b.name.toLowerCase() === name.toLowerCase());
  return [
    ...(known ? [] : [{ add: "variable", owner: r.owner, name } as Addition]),
    { add: "set", procedure: r.from, owner: r.owner, name, value },
  ];
}

/** A small box at the drop: the variable's name (one of the owner's, or a new one) and what it
 * starts at. */
export function SetBox({ req, names, onDone, onCancel }: {
  req: SetRequest; names: string[]; onDone: (name: string, value: string) => void; onCancel: () => void;
}) {
  const [name, setName] = useState(req.variable ?? "");
  const [value, setValue] = useState("");
  const first = useRef<HTMLInputElement>(null);
  const second = useRef<HTMLInputElement>(null);
  useEffect(() => { (req.variable ? second : first).current?.focus(); }, []);
  const key = (e: KeyboardEvent) => {
    e.stopPropagation();
    if (e.key === "Escape") { e.preventDefault(); onCancel(); }
    if (e.key === "Enter") {
      e.preventDefault();
      if (name.trim() && value.trim()) onDone(name.trim(), value.trim());
      else if (name.trim()) second.current?.focus();
    }
  };
  const chart = req.from === CHART_SETUP;
  return (
    <div class="fq-pop fs-pop" style={{ left: `${req.left}px`, top: `${req.top}px` }} onPointerDown={(e) => e.stopPropagation()}
      onDblClick={(e) => e.stopPropagation()} onWheel={(e) => e.stopPropagation()}>
      <div class="fq-name">
        <label class="fs-label" for="fs-name">{chart ? `A state of ${req.ownerName}` : `A variable of ${req.ownerName}`}</label>
        <input id="fs-name" ref={first} type="text" class={`fq-input${chart ? "" : " mono"}`} value={name} list="fs-names" spellcheck={false}
          placeholder={chart ? "Soil moisture" : "moisture"} onInput={(e) => setName((e.target as HTMLInputElement).value)} onKeyDown={key} />
        <datalist id="fs-names">{names.map((n) => <option value={n} />)}</datalist>
        <label class="fs-label" for="fs-value">Starts at</label>
        <input id="fs-value" ref={second} type="text" class={`fq-input${chart ? "" : " mono"}`} value={value} spellcheck={false}
          placeholder={chart ? "0.5" : "random-float 1"} onInput={(e) => setValue((e.target as HTMLInputElement).value)} onKeyDown={key} />
        <div class="fq-hint">{chart
          ? "A number. Enter adds the state; Build code sets it in setup. Esc cancels."
          : "Enter shows the code to add to setup. Esc cancels."}</div>
      </div>
    </div>
  );
}
