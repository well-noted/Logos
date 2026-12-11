// What a widget from the Interface's drawer becomes when it is placed.
// The drawer lists names the code uses but doesn't define, procedures nothing runs, and the
// monitors and plots a concept chart's Build code made, each with the settings Logos inferred
// or the chart gave. Kept free of the page so it can be tested on its own; the drawer itself
// is editor/unbound.tsx.

import type { UnboundItem } from "../ipc";

/** The settings of a widget about to be made; starts from what Logos inferred or the chart gave. */
export interface Draft {
  kind: string;
  min: string;
  max: string;
  step: string;
  value: string;
  choices: string;
  on: boolean;
  forever: boolean;
  /** A monitor's or plot's label. */
  label: string;
  /** A monitor's reporter, or what a plot's pen runs each tick. */
  source: string;
  xAxis: string;
  yAxis: string;
}

export function draftOf(it: UnboundItem): Draft {
  return {
    kind: it.widgetKind,
    min: it.min ?? "0",
    max: it.max ?? "100",
    step: it.step ?? "1",
    value: it.defaultValue != null ? String(it.defaultValue) : it.min ?? "0",
    choices: (it.choices ?? []).map((c) => JSON.stringify(c)).join(" "),
    on: it.on ?? false,
    forever: it.forever ?? false,
    label: it.display ?? it.name,
    source: it.source ?? it.name,
    xAxis: it.xAxis ?? "",
    yAxis: it.yAxis ?? "",
  };
}

/** NetLogo slider numbers are written with a decimal point. */
export function decimal(v: string): string {
  const t = v.trim();
  return /^-?\d+$/.test(t) ? `${t}.0` : t;
}

/** Chooser choices typed as NetLogo values: `"a" "b" 3`. */
export function parseChoices(text: string): string[] {
  return text.match(/"(?:[^"\\]|\\.)*"|\S+/g) ?? [];
}

/** The interface edits (`model_edit_widget`) that make the widget for `it`. */
export type PlaceOp =
  | { op: "add"; kind: string; x: number; y: number; name: string }
  | { op: "attr"; index: number; name: string; value: string }
  | { op: "part"; index: number; part: string; text: string }
  | { op: "choices"; index: number; choices: string[]; current: number };

/** The edits that make the widget for `it` with the settings `d`, as widget number `index`, at
 * `at`. A monitor or plot from the chart gets its label, its code and a plot's axes. */
export function placeOps(it: UnboundItem, d: Draft, index: number, at: { x: number; y: number }): PlaceOp[] {
  const output = it.role === "output";
  // A new widget's text: a slider's variable, a button's commands, a monitor's reporter, a plot's label.
  const name = output && d.kind === "monitor" ? d.source.trim() || it.name : d.kind === "plot" ? d.label.trim() || it.name : it.name;
  const ops: PlaceOp[] = [{ op: "add", kind: d.kind, x: Math.max(0, Math.round(at.x)), y: Math.max(0, Math.round(at.y)), name }];
  if (d.kind === "slider") {
    ops.push(
      { op: "attr", index, name: "min", value: d.min.trim() || "0" },
      { op: "attr", index, name: "max", value: d.max.trim() || "100" },
      { op: "attr", index, name: "step", value: d.step.trim() || "1" },
      { op: "attr", index, name: "default", value: decimal(d.value || "0") },
    );
  } else if (d.kind === "switch") {
    ops.push({ op: "attr", index, name: "on", value: d.on ? "true" : "false" });
  } else if (d.kind === "chooser") {
    const choices = parseChoices(d.choices);
    if (choices.length > 0) ops.push({ op: "choices", index, choices, current: 0 });
  } else if (d.kind === "button" && d.forever) {
    ops.push({ op: "attr", index, name: "forever", value: "true" });
  } else if (d.kind === "monitor" && output && d.label.trim()) {
    ops.push({ op: "attr", index, name: "display", value: d.label.trim() });
  } else if (d.kind === "plot") {
    if (d.xAxis.trim()) ops.push({ op: "attr", index, name: "xAxis", value: d.xAxis.trim() });
    if (d.yAxis.trim()) ops.push({ op: "attr", index, name: "yAxis", value: d.yAxis.trim() });
    if (d.source.trim()) ops.push({ op: "part", index, part: "pen/update", text: d.source.trim() });
  }
  return ops;
}

/** The `setup` and `go` procedures when both are offered, so one click can add both buttons. */
export function setupAndGo(commands: UnboundItem[]): [UnboundItem, UnboundItem] | null {
  const named = (n: string) => commands.find((c) => c.role === "command" && c.name.toLowerCase() === n);
  const setup = named("setup");
  const go = named("go");
  return setup && go ? [setup, go] : null;
}

/** The edits that add the setup button and the go button side by side, as widgets `index` and
 * `index + 1`. Setup runs once (NetLogo's own default for a button); go runs until pressed again
 * unless its draft says otherwise. */
export function pairOps(
  setup: UnboundItem, setupDraft: Draft, go: UnboundItem, goDraft: Draft, index: number, at: { x: number; y: number },
): PlaceOp[] {
  return [
    ...placeOps(setup, setupDraft, index, at),
    ...placeOps(go, goDraft, index + 1, { x: at.x + 100, y: at.y }),
  ];
}

/** How a button runs, in the words of the tray. */
export function buttonModeKey(forever: boolean): "unbound.button_forever" | "unbound.button_once" {
  return forever ? "unbound.button_forever" : "unbound.button_once";
}
