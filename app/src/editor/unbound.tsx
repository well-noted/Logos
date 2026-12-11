// Names the code uses but doesn't define, and procedures nothing runs,
// and the monitors and plots a concept chart's Build code made. NetLogo defines a
// parameter in one place only: as an Interface widget or in `globals`. Logos guesses the widget
// from how the code uses each name, or takes the chart's values when Build code made it; the
// user makes it with a drag, a click or a quick fix on the name in the Code tab.

import { useState } from "preact/hooks";
import { RangeSetBuilder, StateEffect } from "@codemirror/state";
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate, hoverTooltip } from "@codemirror/view";
import type { UnboundItem } from "../ipc";
import { Icon } from "../icons";
import { type Op, editWidget, selected } from "../interface/editor";
import { type Draft, buttonModeKey, draftOf, pairOps, placeOps, setupAndGo } from "../interface/drawer";
import { activeDoc, model, modelTab, unboundReport, unboundTrayOpen } from "../state";
import { revealRange } from "./code";
import { $t } from "../i18n";

export const DRAG_MIME = "application/x-logos-unbound";

export type { Draft };

/** All items, parameters first. */
export function allItems(): UnboundItem[] {
  const r = unboundReport.value;
  return [...r.parameters, ...r.commands, ...r.reporters, ...(r.chart ?? [])];
}

/** An item's key in the tray: a chart's monitor and plot can share a label. */
const keyOf = (it: UnboundItem) => `${it.role}:${it.widgetKind}:${it.name}`;

/** Where a widget placed without a drop point goes: a plot right of the view, below the plots
 * there; anything else below the lowest control. */
function freeSpot(kind: string): { x: number; y: number } {
  const all = model.value?.widgets ?? [];
  if (kind === "plot") {
    const view = all.find((w) => w.data.kind === "view");
    const x = view ? view.x + view.width + 10 : 10;
    const column = all.filter((w) => w.data.kind === "plot" && w.x >= x - 5);
    return { x, y: column.length ? Math.max(...column.map((w) => w.y + w.height)) + 8 : view?.y ?? 10 };
  }
  const ws = all.filter((w) => w.data.kind !== "view" && w.data.kind !== "plot");
  if (ws.length === 0) return { x: 10, y: 10 };
  const left = Math.min(...ws.map((w) => w.x));
  return { x: left, y: Math.max(...ws.map((w) => w.y + w.height)) + 8 };
}

/** Makes the widget for `it` at `at` (or below the other controls), as one undo step. */
export async function place(it: UnboundItem, d: Draft = draftOf(it), at?: { x: number; y: number }): Promise<boolean> {
  const m = model.value;
  if (!m) return false;
  const p = at ?? freeSpot(d.kind);
  const ops: Op[] = placeOps(it, d, m.widgets.length, p);
  const ok = await editWidget(ops.length === 1 ? ops[0] : { op: "batch", ops }, `Added a ${d.kind} for ${it.name}`);
  if (ok) {
    const i = (model.value?.widgets.length ?? 1) - 1;
    selected.value = i;
    // Show the new widget, which may be below or beside the visible part of the Interface.
    const w = model.value?.widgets[i];
    const box = document.querySelector(".canvas-scroll");
    if (w && box) box.scrollTo({ top: Math.max(0, w.y - 60), left: Math.max(0, w.x - 60), behavior: "smooth" });
  }
  return ok;
}

/** Adds the setup button and the go button side by side, as one undo step. */
export async function placePair(setup: UnboundItem, setupDraft: Draft, go: UnboundItem, goDraft: Draft): Promise<boolean> {
  const m = model.value;
  if (!m) return false;
  const ops: Op[] = pairOps(setup, setupDraft, go, goDraft, m.widgets.length, freeSpot("button"));
  const ok = await editWidget({ op: "batch", ops }, "Added setup and go buttons");
  if (ok) selected.value = (model.value?.widgets.length ?? 1) - 1;
  return ok;
}

/** `code` with `name` added to `globals [ ... ]` (a bracket in a comment or string isn't the
 * end), or a new `globals` line at the top. */
export function withGlobal(code: string, name: string): string {
  const mask: boolean[] = [];
  let inString = false, inComment = false;
  for (const ch of code) {
    if (ch === "\n") { inComment = false; inString = false; }
    else if (!inString && ch === ";") inComment = true;
    else if (!inComment && ch === '"') { inString = !inString; mask.push(false); continue; }
    mask.push(!inString && !inComment);
  }
  const re = /(^|[\s\]])globals\s*\[/gi;
  let m: RegExpExecArray | null;
  while ((m = re.exec(code))) {
    const kw = m.index + m[1].length;
    if (!mask[kw]) continue;
    const open = code.indexOf("[", kw);
    let depth = 0;
    for (let i = open; i < code.length; i++) {
      if (!mask[i]) continue;
      if (code[i] === "[") depth++;
      else if (code[i] === "]" && --depth === 0) {
        const before = code.slice(0, i).replace(/ +$/, "");
        return `${before} ${name} ${code.slice(i)}`;
      }
    }
  }
  return `globals [ ${name} ]\n${code}`;
}

export async function addGlobal(name: string): Promise<boolean> {
  const m = model.value;
  if (!m) return false;
  return editWidget({ op: "code", text: withGlobal(m.code, name) }, `Added ${name} to globals`);
}

function showInCode(it: UnboundItem) {
  activeDoc.value = "model";
  modelTab.value = "code";
  // The editor mounts on the tab switch; select once it's there.
  setTimeout(() => revealRange(it.start, it.end), 60);
}

const KIND_LABEL: Record<string, string> = {
  slider: "Slider", switch: "Switch", chooser: "Chooser", input: "Input", button: "Button", monitor: "Monitor", plot: "Plot",
};

/** The Interface's side tray. */
export function UnboundTray() {
  const items = allItems();
  const [open, setOpen] = useState<string | null>(null);
  const [drafts, setDrafts] = useState<Record<string, Draft>>({});
  if (!unboundTrayOpen.value) return null;
  const draft = (it: UnboundItem) => drafts[keyOf(it)] ?? draftOf(it);
  const patch = (it: UnboundItem, p: Partial<Draft>) => setDrafts({ ...drafts, [keyOf(it)]: { ...draft(it), ...p } });
  const groups: [string, UnboundItem[]][] = [
    ["Names not defined", unboundReport.value.parameters],
    ["Procedures nothing runs", [...unboundReport.value.commands, ...unboundReport.value.reporters]],
    ["From the flowchart", unboundReport.value.chart ?? []],
  ];
  return (
    <aside class="ub-tray" aria-label={$t("unbound.widgets_to_add")}>
      <header class="ub-head">
        <strong>{$t("unbound.widgets_to_add")}</strong>
        <button class="icon-btn" aria-label={$t("unbound.close")} title={$t("unbound.close")} onClick={() => { unboundTrayOpen.value = false; }}><Icon name="close" /></button>
      </header>
      <div class="ub-body">
        {items.length === 0 ? (
          <p class="empty-note">{$t("unbound.every_name_the_code_uses_is")}</p>
        ) : (
          <>
            <p class="ub-hint">{$t("unbound.drag_a_widget_onto_the_interface")}</p>
            {groups.filter(([, list]) => list.length > 0).map(([title, list]) => (
              <section class="ub-group" aria-label={title}>
                <h4>{title}</h4>
                {(() => {
                  const pair = title === "Procedures nothing runs" ? setupAndGo(unboundReport.value.commands) : null;
                  return pair ? (
                    <button class="btn small ub-pair" onClick={() => void placePair(pair[0], draft(pair[0]), pair[1], draft(pair[1]))}>
                      {$t("unbound.add_setup_and_go")}
                    </button>
                  ) : null;
                })()}
                <ul>
                  {list.map((it) => {
                    const d = draft(it);
                    const expanded = open === keyOf(it);
                    const parameter = it.role === "parameter";
                    const output = it.role === "output";
                    return (
                      <li class={"ub-item" + (expanded ? " open" : "")}>
                        <div class="ub-row">
                          <span class="ub-grip" draggable title={$t("unbound.drag_onto_the_interface")} aria-hidden="true"
                            onDragStart={(e) => {
                              e.dataTransfer?.setData(DRAG_MIME, JSON.stringify({ item: it, draft: d }));
                              if (e.dataTransfer) e.dataTransfer.effectAllowed = "copy";
                            }}>⋮⋮</span>
                          {output
                            ? <span class="ub-name" title={it.reason}>{d.label}</span>
                            : <button class="ub-name mono" title={`${it.reason}. Line ${it.line}: show in the code`} onClick={() => showInCode(it)}>{it.name}</button>}
                          <button class="ub-kind" aria-expanded={expanded} title={$t("unbound.change_the_widget_s_settings")}
                            onClick={() => setOpen(expanded ? null : keyOf(it))}>
                            {d.kind === "button" ? `${KIND_LABEL.button} (${$t(buttonModeKey(d.forever))})` : KIND_LABEL[d.kind] ?? d.kind} <Icon name={expanded ? "chevronDown" : "chevronRight"} />
                          </button>
                          <button class="icon-btn" title={`Add the ${d.kind}`} aria-label={`Add a ${d.kind} for ${it.name}`} onClick={() => void place(it, d)}>
                            <Icon name="add" />
                          </button>
                        </div>
                        {expanded && (
                          <div class="ub-settings">
                            <label>{$t("unbound.widget")}
                              <select value={d.kind} onChange={(e) => patch(it, { kind: (e.target as HTMLSelectElement).value })}>
                                {(parameter ? ["slider", "switch", "chooser", "input"] : output ? [it.widgetKind] : ["button", "monitor"]).map((k) => (
                                  <option value={k}>{KIND_LABEL[k]}</option>
                                ))}
                              </select>
                            </label>
                            {d.kind === "slider" && (
                              <div class="ub-grid">
                                {(["min", "max", "step", "value"] as const).map((k) => (
                                  <label>{k}<input type="text" class="mono" value={d[k]} onInput={(e) => patch(it, { [k]: (e.target as HTMLInputElement).value })} /></label>
                                ))}
                              </div>
                            )}
                            {d.kind === "chooser" && (
                              <label>{$t("unbound.choices")}<input type="text" class="mono" value={d.choices} placeholder={'"a" "b"'}
                                onInput={(e) => patch(it, { choices: (e.target as HTMLInputElement).value })} /></label>
                            )}
                            {d.kind === "switch" && (
                              <label class="ub-check"><input type="checkbox" checked={d.on} onChange={(e) => patch(it, { on: (e.target as HTMLInputElement).checked })} /> {$t("unbound.on_at_first")}</label>
                            )}
                            {d.kind === "button" && (
                              <label class="ub-check"><input type="checkbox" checked={d.forever} onChange={(e) => patch(it, { forever: (e.target as HTMLInputElement).checked })} /> {$t("unbound.runs_until_pressed_again")}</label>
                            )}
                            {output && (
                              <>
                                <label>{$t("unbound.label")}<input type="text" value={d.label} onInput={(e) => patch(it, { label: (e.target as HTMLInputElement).value })} /></label>
                                <label>{d.kind === "plot" ? "Pen" : "Reporter"}<input type="text" class="mono" value={d.source} onInput={(e) => patch(it, { source: (e.target as HTMLInputElement).value })} /></label>
                                {d.kind === "plot" && (
                                  <div class="ub-grid">
                                    <label>{$t("unbound.x_axis")}<input type="text" value={d.xAxis} onInput={(e) => patch(it, { xAxis: (e.target as HTMLInputElement).value })} /></label>
                                    <label>{$t("unbound.y_axis")}<input type="text" value={d.yAxis} onInput={(e) => patch(it, { yAxis: (e.target as HTMLInputElement).value })} /></label>
                                  </div>
                                )}
                              </>
                            )}
                            <p class="muted small">{it.reason}.</p>
                            {parameter && (
                              <button class="btn small" onClick={() => void addGlobal(it.name)}>{$t("unbound.define_in_globals_instead")}</button>
                            )}
                          </div>
                        )}
                      </li>
                    );
                  })}
                </ul>
              </section>
            ))}
          </>
        )}
      </div>
    </aside>
  );
}

/** The toolbar button that opens the tray; shown only when something isn't defined. */
export function UnboundButton() {
  const n = allItems().length;
  if (n === 0 && !unboundTrayOpen.value) return null;
  return (
    <button class="btn small" aria-pressed={unboundTrayOpen.value} aria-label={`Widgets to add: ${n}`}
      title={$t("unbound.widgets_to_add_names_the_code")}
      onClick={() => { unboundTrayOpen.value = !unboundTrayOpen.value; }}>
      <span class="tb-word">{$t("unbound.widgets_to_add")}</span> <span class="ub-count">{n}</span>
    </button>
  );
}

// ---- The Code tab: a dotted underline on undefined names, and quick fixes on hover ----------

const refresh = StateEffect.define<null>();
const mark = Decoration.mark({ class: "cm-undefined-name" });

/** Whole-word occurrences of the parameters' names outside comments and strings. */
function marks(view: EditorView): DecorationSet {
  const names = new Map(unboundReport.value.parameters.map((p) => [p.name.toLowerCase(), p]));
  const b = new RangeSetBuilder<Decoration>();
  if (names.size === 0) return b.finish();
  for (const { from, to } of view.visibleRanges) {
    const text = view.state.doc.sliceString(from, to);
    let inString = false, inComment = false;
    const re = /[^\s\[\]()";]+|[";\n]/g;
    let m: RegExpExecArray | null;
    while ((m = re.exec(text))) {
      const w = m[0];
      if (w === "\n") { inComment = false; inString = false; continue; }
      if (w === ";" && !inString) { inComment = true; continue; }
      if (w === '"' && !inComment) { inString = !inString; continue; }
      if (inComment || inString) continue;
      if (names.has(w.toLowerCase())) b.add(from + m.index, from + m.index + w.length, mark);
    }
  }
  return b.finish();
}

export function unboundMarks() {
  const plugin = ViewPlugin.fromClass(class {
    decorations: DecorationSet;
    stop: () => void;
    constructor(view: EditorView) {
      this.decorations = marks(view);
      this.stop = unboundReport.subscribe(() => setTimeout(() => view.dispatch({ effects: refresh.of(null) }), 0));
    }
    update(u: ViewUpdate) {
      if (u.docChanged || u.viewportChanged || u.transactions.some((t) => t.effects.some((e) => e.is(refresh)))) {
        this.decorations = marks(u.view);
      }
    }
    destroy() { this.stop(); }
  }, { decorations: (v) => v.decorations });

  const tip = hoverTooltip((view, pos) => {
    const word = view.state.wordAt(pos);
    if (!word) return null;
    // NetLogo names hold characters CodeMirror's words don't (`?`, `-`); widen to the name.
    const line = view.state.doc.lineAt(pos);
    let from = pos, to = pos;
    const isName = (c: string) => !!c && !/[\s\[\]()";]/.test(c);
    while (from > line.from && isName(line.text[from - line.from - 1])) from--;
    while (to < line.to && isName(line.text[to - line.from])) to++;
    const name = view.state.sliceDoc(from, to).toLowerCase();
    const it = unboundReport.value.parameters.find((p) => p.name.toLowerCase() === name);
    if (!it) return null;
    return {
      pos: from, end: to, above: true,
      create() {
        const dom = document.createElement("div");
        dom.className = "cm-undefined-tip";
        const text = document.createElement("p");
        text.textContent = `${it.name} isn't defined. ${it.reason}.`;
        dom.append(text);
        const add = (label: string, run: () => void) => {
          const btn = document.createElement("button");
          btn.className = "btn small";
          btn.textContent = label;
          btn.onclick = run;
          dom.append(btn);
        };
        add(`Add a ${it.widgetKind} on the Interface`, () => void place(it));
        add("Define in globals", () => void addGlobal(it.name));
        return { dom };
      },
    };
  });
  return [plugin, tip];
}
