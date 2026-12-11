// The plot editor: NetLogo's plot dialog as a Logos dialog. Opens from a plot's property sheet
// ("Edit plot…"), its right-click menu, or a double click on it in edit mode. Every change is
// one interface edit written to the model file at once (undo takes it back), as the property
// sheet's are; the commands fields compile what is typed against the model's code and show
// NetLogo's error at the field.

import { useEffect, useRef, useState } from "preact/hooks";
import { closePlotEditor, plotEditorFor } from "./plotopen";
import {
  PEN_COLORS, PEN_MODES, addPen, argbToHex, asDouble, checkCommands, colorName, hexToArgb, intervalProblem,
  parseNumber, penNameProblem, plotAt, rangeProblem, removePen, setCommands, setPenAttr, setPlotAttr,
  type SnippetCheck,
} from "./plotedit";
import { model } from "../state";
import { widgetName } from "./widgetlabel";
import { $t } from "../i18n";

export function PlotEditor() {
  const index = plotEditorFor.value;
  const w = plotAt(index);
  const ref = useRef<HTMLDivElement>(null);
  const [pen, setPen] = useState(0);
  const [focusPen, setFocusPen] = useState(false);
  const opener = useRef<Element | null>(null);
  // A plot that was deleted (or undone away) closes the editor.
  useEffect(() => { if (index !== null && !w) closePlotEditor(); }, [index, w]);
  useEffect(() => {
    if (index === null) return;
    opener.current = document.activeElement;
    setPen(0);
    ref.current?.querySelector<HTMLElement>("input, textarea, select, button")?.focus();
    return () => { (opener.current as HTMLElement | null)?.focus?.(); };
  }, [index]);
  useEffect(() => {
    if (!focusPen) return;
    setFocusPen(false);
    ref.current?.querySelector<HTMLElement>(`#plotedit-pen-${pen}-name`)?.focus();
  }, [focusPen, pen]);
  if (index === null || !w) return null;
  const d = w.data;
  const pens = d.pens;
  const cur = Math.min(pen, Math.max(0, pens.length - 1));
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") { e.stopPropagation(); closePlotEditor(); return; }
    if (e.key !== "Tab") return;
    // Keep Tab inside the dialog.
    const items = [...(ref.current?.querySelectorAll<HTMLElement>("input:not([disabled]), textarea, select, button:not([disabled])") ?? [])];
    if (!items.length) return;
    const first = items[0], last = items[items.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  };
  const others = (model.value?.widgets ?? []).filter((o) => o.index !== index && o.data.kind === "plot");
  const sameName = others.some((o) => widgetName(o).toLowerCase() === widgetName(w).toLowerCase());
  return (
    <div class="overlay" onKeyDown={onKey}>
      <div class="settings plot-editor" role="dialog" aria-modal="true" aria-labelledby="plotedit-title" ref={ref}>
        <header>
          <h2 id="plotedit-title">{$t("plotedit.title", { name: widgetName(w) })}</h2>
          <button class="btn primary" onClick={closePlotEditor}>{$t("plotedit.done")}</button>
        </header>
        <div class="body">
          <p class="muted small" style="margin: 0">{$t("plotedit.intro")}</p>
          <fieldset class="plot-group">
            <legend>{$t("plotedit.plot")}</legend>
            <div class="form-grid" style="grid-template-columns: 130px 1fr">
              <TextRow id="name" label={$t("plotedit.name")} value={w.display ?? ""} onCommit={(v) => setPlotAttr(index, "display", v)}
                problem={sameName ? $t("plotedit.name_taken") : null} />
              <TextRow id="xaxis" label={$t("plotedit.x_axis_label")} value={d.xAxis ?? ""} onCommit={(v) => setPlotAttr(index, "xAxis", v)} />
              <TextRow id="yaxis" label={$t("plotedit.y_axis_label")} value={d.yAxis ?? ""} onCommit={(v) => setPlotAttr(index, "yAxis", v)} />
              <RangeRows w={w} />
              <Check id="autox" label={$t("plotedit.auto_scale_x")} value={d.autoPlotX} onChange={(v) => setPlotAttr(index, "autoPlotX", String(v))} />
              <Check id="autoy" label={$t("plotedit.auto_scale_y")} value={d.autoPlotY} onChange={(v) => setPlotAttr(index, "autoPlotY", String(v))} />
              <Check id="legend" label={$t("plotedit.show_legend")} value={d.legend} onChange={(v) => setPlotAttr(index, "legend", String(v))} />
            </div>
            <Commands id="plot-setup" label={$t("plotedit.plot_setup")} hint={$t("plotedit.plot_setup_hint")} value={d.setup} onCommit={(v) => setCommands(index, "setup", v)} />
            <Commands id="plot-update" label={$t("plotedit.plot_update")} hint={$t("plotedit.plot_update_hint")} value={d.update} onCommit={(v) => setCommands(index, "update", v)} />
          </fieldset>
          <fieldset class="plot-group">
            <legend>{$t("plotedit.pens")}</legend>
            {pens.length === 0 && <p class="empty-note" role="status">{$t("plotedit.no_pens")}</p>}
            {pens.length > 0 && (
              <table class="pen-table" aria-label={$t("plotedit.pens")}>
                <thead>
                  <tr>
                    <th scope="col"><span class="sr-only">{$t("plotedit.edit_commands")}</span></th>
                    <th scope="col">{$t("plotedit.color")}</th><th scope="col">{$t("plotedit.pen_name")}</th>
                    <th scope="col">{$t("plotedit.mode")}</th><th scope="col">{$t("plotedit.interval")}</th>
                    <th scope="col">{$t("plotedit.in_legend")}</th><th scope="col"><span class="sr-only">{$t("plotedit.remove_pen")}</span></th>
                  </tr>
                </thead>
                <tbody>
                  {pens.map((p, i) => (
                    <PenRow key={i} index={index} i={i} pen={p} names={pens.map((q) => q.display)} selected={i === cur} onSelect={() => setPen(i)}
                      onRemove={async () => { if (await removePen(index, i)) setPen(Math.max(0, Math.min(i, pens.length - 2))); }} />
                  ))}
                </tbody>
              </table>
            )}
            <div class="actions">
              <button class="btn small" onClick={async () => { const n = await addPen(index); if (n !== null) { setPen(n); setFocusPen(true); } }}>{$t("plotedit.add_pen")}</button>
            </div>
            {pens[cur] && (
              <div class="pen-code" role="group" aria-label={$t("plotedit.commands_of_pen", { name: pens[cur].display })}>
                <h3>{$t("plotedit.commands_of_pen", { name: pens[cur].display })}</h3>
                <Commands key={`pen-${cur}-setup`} id={`pen-${cur}-setup`} label={$t("plotedit.pen_setup")} hint={$t("plotedit.pen_setup_hint")} value={pens[cur].setup} onCommit={(v) => setCommands(index, `pen.${cur}/setup`, v)} />
                <Commands key={`pen-${cur}-update`} id={`pen-${cur}-update`} label={$t("plotedit.pen_update")} hint={$t("plotedit.pen_update_hint")} value={pens[cur].update} onCommit={(v) => setCommands(index, `pen.${cur}/update`, v)} />
              </div>
            )}
          </fieldset>
        </div>
      </div>
    </div>
  );
}

function RangeRows({ w }: { w: NonNullable<ReturnType<typeof plotAt>> }) {
  const d = w.data;
  const [xMin, setXMin] = useState(String(d.xMin)), [xMax, setXMax] = useState(String(d.xMax));
  const [yMin, setYMin] = useState(String(d.yMin)), [yMax, setYMax] = useState(String(d.yMax));
  const key = `${d.xMin}|${d.xMax}|${d.yMin}|${d.yMax}|${w.index}`;
  useEffect(() => { setXMin(String(d.xMin)); setXMax(String(d.xMax)); setYMin(String(d.yMin)); setYMax(String(d.yMax)); }, [key]);
  const msg = (p: "number" | "order" | null) => p === "number" ? $t("plotedit.range_number") : p === "order" ? $t("plotedit.range_order") : null;
  const commit = (axis: "x" | "y", lo: string, hi: string, which: "Min" | "Max") => {
    if (rangeProblem(lo, hi)) return;
    const v = parseNumber(which === "Min" ? lo : hi)!;
    void setPlotAttr(w.index, `${axis}${which}`, asDouble(v));
  };
  return (
    <>
      <TextRow id="xmin" label={$t("plotedit.x_min")} value={xMin} mono onInput={setXMin} onCommit={(v) => commit("x", v, xMax, "Min")} problem={msg(rangeProblem(xMin, xMax))} />
      <TextRow id="xmax" label={$t("plotedit.x_max")} value={xMax} mono onInput={setXMax} onCommit={(v) => commit("x", xMin, v, "Max")} problem={null} />
      <TextRow id="ymin" label={$t("plotedit.y_min")} value={yMin} mono onInput={setYMin} onCommit={(v) => commit("y", v, yMax, "Min")} problem={msg(rangeProblem(yMin, yMax))} />
      <TextRow id="ymax" label={$t("plotedit.y_max")} value={yMax} mono onInput={setYMax} onCommit={(v) => commit("y", yMin, v, "Max")} problem={null} />
    </>
  );
}

/** A labeled text field that writes when it loses focus or Enter is pressed. A problem blocks nothing but is read out. */
function TextRow(p: { id: string; label: string; value: string; onCommit: (v: string) => unknown; onInput?: (v: string) => void; mono?: boolean; problem?: string | null }) {
  const [v, setV] = useState(p.value);
  useEffect(() => setV(p.value), [p.value]);
  const id = `plotedit-${p.id}`;
  return (
    <>
      <label for={id}>{p.label}</label>
      <span>
        <input id={id} type="text" class={p.mono ? "mono" : undefined} value={v} aria-invalid={p.problem ? "true" : undefined}
          aria-describedby={p.problem ? `${id}-problem` : undefined} style="width: 100%"
          onInput={(e) => { const s = (e.target as HTMLInputElement).value; setV(s); p.onInput?.(s); }}
          onBlur={() => { if (v !== p.value) void p.onCommit(v); }}
          onKeyDown={(e) => { if (e.key === "Enter" && v !== p.value) void p.onCommit(v); }} />
        {p.problem && <span id={`${id}-problem`} class="field-problem" role="alert">{p.problem}</span>}
      </span>
    </>
  );
}

function Check(p: { id: string; label: string; value: boolean; onChange: (v: boolean) => unknown }) {
  const id = `plotedit-${p.id}`;
  return (
    <>
      <label for={id}>{p.label}</label>
      <input id={id} type="checkbox" checked={p.value} onChange={(e) => void p.onChange((e.target as HTMLInputElement).checked)} />
    </>
  );
}

function PenRow({ index, i, pen, names, selected, onSelect, onRemove }: {
  index: number; i: number; pen: ReturnType<typeof plotAt> extends infer W ? (W extends { data: { pens: (infer P)[] } } ? P : never) : never;
  names: string[]; selected: boolean; onSelect: () => void; onRemove: () => unknown;
}) {
  const [name, setName] = useState(pen.display);
  const [interval, setInterval_] = useState(String(pen.interval));
  useEffect(() => setName(pen.display), [pen.display]);
  useEffect(() => setInterval_(String(pen.interval)), [pen.interval]);
  const nameProblem = penNameProblem(name, names.filter((_, k) => k !== i));
  const intProblem = intervalProblem(interval);
  const id = `plotedit-pen-${i}`;
  const named = colorName(pen.color);
  const custom = named === null;
  return (
    <tr class={selected ? "selected" : undefined} onFocusIn={onSelect}>
      <td>
        <input type="radio" name="plotedit-pen" aria-label={$t("plotedit.edit_commands_of", { name: pen.display })} checked={selected} onChange={onSelect} />
      </td>
      <td>
        <span style="display: inline-flex; gap: 4px; align-items: center">
          <span aria-hidden="true" class="pen-swatch" style={{ background: argbToHex(pen.color) }} />
          <select id={`${id}-color`} aria-label={$t("plotedit.color_of", { name: pen.display })} value={custom ? "custom" : named!}
            onChange={(e) => {
              const s = (e.target as HTMLSelectElement).value;
              if (s === "custom") return;
              void setPenAttr(index, i, "color", String(PEN_COLORS.find((c) => c.name === s)!.argb));
            }}>
            {PEN_COLORS.map((c) => <option value={c.name}>{c.name}</option>)}
            {custom && <option value="custom">{argbToHex(pen.color)}</option>}
          </select>
          <input type="color" aria-label={$t("plotedit.custom_color_of", { name: pen.display })} value={argbToHex(pen.color)}
            onChange={(e) => { const n = hexToArgb((e.target as HTMLInputElement).value); if (n !== null) void setPenAttr(index, i, "color", String(n)); }} />
        </span>
      </td>
      <td>
        <input id={`${id}-name`} type="text" aria-label={$t("plotedit.name_of_pen", { n: i + 1 })} value={name} aria-invalid={nameProblem ? "true" : undefined}
          aria-describedby={nameProblem ? `${id}-problem` : undefined}
          onInput={(e) => setName((e.target as HTMLInputElement).value)}
          onBlur={() => { if (name !== pen.display && !nameProblem) void setPenAttr(index, i, "display", name); }}
          onKeyDown={(e) => { if (e.key === "Enter" && name !== pen.display && !nameProblem) void setPenAttr(index, i, "display", name); }} />
        {nameProblem && <span id={`${id}-problem`} class="field-problem" role="alert">{nameProblem === "empty" ? $t("plotedit.pen_name_empty") : $t("plotedit.pen_name_taken")}</span>}
      </td>
      <td>
        <select aria-label={$t("plotedit.mode_of", { name: pen.display })} value={String(pen.mode)} onChange={(e) => void setPenAttr(index, i, "mode", (e.target as HTMLSelectElement).value)}>
          {PEN_MODES.map((m) => <option value={String(m.value)}>{$t(`plotedit.mode_${m.key}` as "plotedit.mode_line")}</option>)}
        </select>
      </td>
      <td>
        <input type="text" class="mono" size={6} aria-label={$t("plotedit.interval_of", { name: pen.display })} value={interval} aria-invalid={intProblem ? "true" : undefined}
          aria-describedby={intProblem ? `${id}-interval-problem` : undefined}
          onInput={(e) => setInterval_((e.target as HTMLInputElement).value)}
          onBlur={() => { if (!intProblem && Number(interval) !== pen.interval) void setPenAttr(index, i, "interval", interval); }}
          onKeyDown={(e) => { if (e.key === "Enter" && !intProblem && Number(interval) !== pen.interval) void setPenAttr(index, i, "interval", interval); }} />
        {intProblem && <span id={`${id}-interval-problem`} class="field-problem" role="alert">{$t("plotedit.interval_positive")}</span>}
      </td>
      <td>
        <input type="checkbox" aria-label={$t("plotedit.in_legend_of", { name: pen.display })} checked={pen.legend} onChange={(e) => void setPenAttr(index, i, "legend", String((e.target as HTMLInputElement).checked))} />
      </td>
      <td>
        <button class="btn small" aria-label={$t("plotedit.remove_named_pen", { name: pen.display })} onClick={() => void onRemove()}>{$t("plotedit.remove")}</button>
      </td>
    </tr>
  );
}

type State = { kind: "idle" } | { kind: "checking" } | { kind: "done"; result: SnippetCheck };

/** A commands field: a text area that writes on blur, and compiles what is in it a moment after typing stops and when Check is pressed. */
function Commands(p: { id: string; label: string; hint: string; value: string; onCommit: (v: string) => unknown }) {
  const [v, setV] = useState(p.value);
  const [state, setState] = useState<State>({ kind: "idle" });
  const seq = useRef(0);
  const timer = useRef<number | undefined>(undefined);
  const area = useRef<HTMLTextAreaElement>(null);
  useEffect(() => setV(p.value), [p.value]);
  const run = async (text: string) => {
    const mine = ++seq.current;
    setState({ kind: "checking" });
    try {
      const result = await checkCommands(text);
      if (mine === seq.current) setState({ kind: "done", result });
    } catch (e) {
      if (mine === seq.current) setState({ kind: "done", result: { ok: false, message: String((e as { message?: string })?.message ?? e), start: 0, end: 0, inModel: false } });
    }
  };
  // The commands already in the file are checked when the field first shows.
  useEffect(() => { if (p.value.trim()) void run(p.value); return () => window.clearTimeout(timer.current); }, []);
  const id = `plotedit-${p.id}`;
  const r = state.kind === "done" ? state.result : null;
  const show = () => {
    const ta = area.current;
    if (!ta || !r || r.ok || r.inModel) return;
    ta.focus();
    ta.setSelectionRange(r.start, Math.max(r.end, Math.min(r.start + 1, ta.value.length)));
  };
  return (
    <div class="plot-commands">
      <label for={id}>{p.label}</label>
      <textarea id={id} ref={area} class="mono" rows={3} value={v} spellcheck={false} aria-describedby={`${id}-hint ${id}-status`} aria-invalid={r && !r.ok ? "true" : undefined}
        onInput={(e) => {
          const s = (e.target as HTMLTextAreaElement).value;
          setV(s);
          window.clearTimeout(timer.current);
          timer.current = window.setTimeout(() => void run(s), 600);
        }}
        onBlur={() => { if (v !== p.value) void p.onCommit(v); }} />
      <div class="actions">
        <button class="btn small" onClick={() => { window.clearTimeout(timer.current); void run(v); }}>{$t("plotedit.check")}</button>
        <span id={`${id}-hint`} class="muted small">{p.hint}</span>
      </div>
      <div id={`${id}-status`} role={r && !r.ok ? "alert" : "status"} class={r && !r.ok ? "field-problem" : "muted small"}>
        {state.kind === "checking" && $t("plotedit.checking")}
        {r?.ok && v.trim() && $t("plotedit.no_errors")}
        {r && !r.ok && (
          <>
            <span>{r.message}</span>
            {r.inModel ? <span> {$t("plotedit.error_in_model_code")}</span> : <button class="btn small" onClick={show}>{$t("plotedit.show_error")}</button>}
          </>
        )}
      </div>
    </div>
  );
}
