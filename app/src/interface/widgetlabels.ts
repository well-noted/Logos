// A slider's or chooser's `display` in the file must be its variable: NetLogo 7.0.4 names the
// widget's global from that text, so `display="ridge-wear (assumption)"` on
// `variable="ridge-wear"` defines a global called `RIDGE-WEAR (ASSUMPTION)` and the model's code
// no longer compiles there. A label of the user's own is a Logos-only comment line in the code,
// `; @widget-label <variable> <text>` (the spelling `; @logos:label` is also read), which NetLogo
// ignores (it shows the variable's name) and
// which the host reads into `Widget.label`. The host guards its edits (logos-nlogox, labels.rs);
// this finds a file that already has a different `display`, for the warning and its one-click
// repair on the Interface tab, and strips the label lines for telling whether the code changed.

import type { Widget } from "../ipc";

/** The widget kinds NetLogo names by their label (the same list as `NAMED_BY_LABEL` in labels.rs). */
export const NAMED_BY_LABEL = ["slider", "chooser"];

export interface LabelMismatch { index: number; element: string; variable: string; label: string }

/** The tag of a label line, as in labels.rs. The editor writes this spelling. */
export const LABEL_TAG = "@widget-label";
/** The `@logos:label` tag, still read but never written. */
export const LEGACY_LABEL_TAG = "@logos:label";

/** The tag a label line carries (the neutral spelling or the legacy one), or null for any other line. */
function labelTagOf(line: string): string | null {
  const t = line.trimStart();
  if (!t.startsWith(";")) return null;
  const rest = t.replace(/^;+\s*/, "");
  for (const tag of [LABEL_TAG, LEGACY_LABEL_TAG]) {
    if (!rest.startsWith(tag)) continue;
    const after = rest.slice(tag.length);
    if (after === "" || /^\s/.test(after)) return tag;
  }
  return null;
}

function labelLine(line: string): boolean {
  return labelTagOf(line) !== null;
}

/** The code without its label lines, for telling whether the code NetLogo compiles changed. */
export function stripLabels(code: string): string {
  if (!code.includes(LABEL_TAG) && !code.includes(LEGACY_LABEL_TAG)) return code;
  return code.split(/(?<=\n)/).filter((l) => !labelLine(l)).join("");
}

/** The Logos-only labels the code declares, as one string per variable (lower case) for comparing two versions of the code. */
export function labelsOf(code: string): string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  for (const line of code.split("\n")) {
    const tag = labelTagOf(line);
    if (!tag) continue;
    const rest = line.trim().replace(/^;+\s*/, "").slice(tag.length).trim();
    const at = rest.search(/\s/);
    if (at < 0) continue;
    const variable = rest.slice(0, at).toLowerCase();
    const text = rest.slice(at).trim();
    if (!text || seen.has(variable)) continue;
    seen.add(variable);
    out.push(`${variable} ${text}`);
  }
  return out.sort();
}

/** The widgets whose `display` in the file differs from their variable. A widget with no `display` has none. */
export function labelMismatches(widgets: Widget[]): LabelMismatch[] {
  const out: LabelMismatch[] = [];
  for (const w of widgets) {
    if (!NAMED_BY_LABEL.includes(w.element) || w.display === null || w.display === undefined) continue;
    const variable = "variable" in w.data ? w.data.variable : "";
    // NetLogo ignores case, so a label that differs only in case compiles (labels.rs, same_name).
    if (w.display.toLowerCase() !== variable.toLowerCase()) out.push({ index: w.index, element: w.element, variable, label: w.display });
  }
  return out;
}

/** What the warning says, naming what it found. */
export function mismatchText(ms: LabelMismatch[]): string {
  const shown = ms.slice(0, 4).map((m) => `${m.variable} (labeled "${m.label}")`).join(", ");
  const more = ms.length > 4 ? ` and ${ms.length - 4} more` : "";
  const what = ms.length === 1 ? "A widget has a label that differs from its variable" : `${ms.length} widgets have labels that differ from their variables`;
  return `${what}: ${shown}${more}. NetLogo 7.0.4 names such a widget by its label, so this model won't compile in NetLogo.`;
}

/** What the repair button says it will do. */
export function repairText(_ms: LabelMismatch[]): string {
  return "Set each label to its variable in the file and keep the old text as a label that only Logos shows (NetLogo shows the variable name). The widgets look the same in Logos. One undo takes it back.";
}

/** What the property sheet says about a slider's or chooser's Label field. */
export const LABEL_NOTE = "Shown in Logos; NetLogo shows the variable name.";
