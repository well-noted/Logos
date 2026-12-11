// A model's flowcharts (logos_project::flow::charts): the first, `<model>.flow.json`, and more
// beside it, `<model>.<name>.flow.json`, each with its own settings, notes, layout, saved places
// and Undo. The Flowchart shows one at a time; the picker at the start of its toolbar switches
// between them, adds one (blank or a copy), renames one, deletes one and makes one the main
// chart, the one Build code and Fill in build from. The chart last open is remembered for each
// model file.

import { signal } from "@preact/signals";
import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { confirmDialog } from "../shell/dialog";
import { errorText } from "../ipc";
import { showToast } from "../state";

/** What `logos_project::flow::charts::Chart` gives. */
export interface ChartRef { name: string; file: string; first: boolean; main: boolean }

/** The chart each open model's Flowchart shows, by model id. */
export const shownCharts = signal<Record<number, string>>({});

const KEY = (path: string) => `logos.flowchart.chart:${path}`;
function stored(path: string): string | null { try { return localStorage.getItem(KEY(path)); } catch { return null; } }
function store(path: string, name: string | null) {
  try { if (name === null) localStorage.removeItem(KEY(path)); else localStorage.setItem(KEY(path), name); } catch { /* kept for this visit only */ }
}

/** The chart the Flowchart of model `id` shows: the one picked, else the one last open for the
 * model's file `path`; `null` for the main chart. */
export function shownChart(id: number, path?: string): string | null {
  return shownCharts.value[id] ?? (path ? stored(path) : null);
}

/** Shows chart `name` for model `id`, and remembers it for the model's file. */
export function showChart(id: number, path: string, name: string) {
  if (shownCharts.value[id] !== name) shownCharts.value = { ...shownCharts.value, [id]: name };
  store(path, name);
}

/** Forgets the chart remembered for a model's file, so it opens on its main chart. */
export function forgetChart(id: number, path: string) {
  const { [id]: _, ...rest } = shownCharts.value;
  shownCharts.value = rest;
  store(path, null);
}

/** A flow command's model and chart: the chart model `id`'s Flowchart shows. */
export const onChart = (id: number) => ({ id, chart: shownCharts.value[id] ?? null });

/** "Chart 2", or the next number no chart has, as `charts::next_name` gives it. */
export function nextChartName(charts: ChartRef[]): string {
  for (let n = 2; ; n++) {
    const name = `Chart ${n}`;
    if (!charts.some((c) => c.name.toLowerCase() === name.toLowerCase())) return name;
  }
}

/** The picker: the chart shown, a menu of the model's charts, and what can be done to them.
 * `onChanged` reads the diagram again after a switch or a change. */
export function ChartPicker({ modelId, path, charts, current, open, setOpen, onChanged, onRenamed, onDeleted }: {
  modelId: number; path: string; charts: ChartRef[]; current: ChartRef | null; open: boolean; setOpen: (open: boolean) => void;
  onChanged: () => void; onRenamed: (from: string, to: string) => void; onDeleted: (name: string) => void;
}) {
  const [form, setForm] = useState<{ kind: "new" | "rename"; name: string; copy: boolean } | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => { if (!open) setForm(null); }, [open]);
  const several = charts.length > 1;

  const run = async (f: () => Promise<void>) => {
    setBusy(true);
    try { await f(); } catch (e) { showToast(errorText(e)); } finally { setBusy(false); }
  };
  const switchTo = (c: ChartRef) => {
    setOpen(false);
    if (c.name === current?.name) return;
    showChart(modelId, path, c.name);
    onChanged();
  };
  const submit = () => run(async () => {
    if (!form || !current) return;
    if (form.kind === "new") {
      const c = await invoke<ChartRef>("flow_chart_new", { id: modelId, name: form.name, copy: form.copy ? current.name : null });
      showChart(modelId, path, c.name);
      showToast(form.copy ? `Added the chart "${c.name}", a copy of "${current.name}".` : `Added the chart "${c.name}".`);
    } else {
      const c = await invoke<ChartRef>("flow_chart_rename", { id: modelId, chart: current.name, name: form.name });
      onRenamed(current.name, c.name);
      showChart(modelId, path, c.name);
    }
    setOpen(false);
    onChanged();
  });
  const makeMain = () => run(async () => {
    if (!current) return;
    await invoke("flow_chart_main", { id: modelId, chart: current.name });
    setOpen(false);
    showToast(`"${current.name}" is the main chart: Build code and Fill in build from it.`);
    onChanged();
  });
  const remove = () => run(async () => {
    if (!current) return;
    setOpen(false);
    const r = await confirmDialog({
      title: "Delete the chart",
      message: `Delete the chart "${current.name}" (${current.file})? Its blocks, notes, settings and layout go, and Undo can't bring them back. The model's code and its other charts stay.${current.main ? " The first chart becomes the main chart again." : ""}`,
      okLabel: "Delete", cancelLabel: "Keep it",
    });
    if (!r.ok) return;
    await invoke("flow_chart_delete", { id: modelId, chart: current.name });
    onDeleted(current.name);
    forgetChart(modelId, path);
    showToast(`Deleted the chart "${current.name}".`);
    onChanged();
  });

  return (
    <span class="fc-showwrap">
      <button class="btn small fc-chartpick" aria-expanded={open} aria-haspopup="true" disabled={!current}
        onClick={() => setOpen(!open)}
        title={current ? `The chart shown: "${current.name}" (${current.file})${current.main && several ? ", the main chart, which Build code builds from" : ""}. Switch to another chart, or add, rename or delete one.` : "The model's charts"}>
        <span class="fc-chartname">{current?.name ?? "Chart"}</span>{current?.main && several && <span class="fc-tag">main</span>} ▾
      </button>
      {open && current && (
        <div class="fc-showmenu" role="menu" aria-label="Charts">
          <div class="fc-menulabel">Charts of this model</div>
          {charts.map((c) => (
            <button role="menuitemradio" aria-checked={c.name === current.name} class="fq-item" disabled={busy} onClick={() => switchTo(c)} title={c.file}>
              <span class="fc-check" aria-hidden="true">{c.name === current.name ? "✓" : ""}</span>
              <span class="fc-chartname">{c.name}</span>
              {c.main && several && <span class="fc-tag" title="Build code and Fill in build from this chart">main</span>}
            </button>
          ))}
          <div class="fc-menusep" role="separator" />
          {form ? (
            <form class="fc-chartform" onSubmit={(e) => { e.preventDefault(); void submit(); }}>
              <label>
                {form.kind === "new" ? "Name of the new chart" : `Rename "${current.name}"`}
                <input type="text" value={form.name} maxLength={60} autoFocus aria-label={form.kind === "new" ? "Name of the new chart" : "New name"}
                  onFocus={(e) => (e.target as HTMLInputElement).select()}
                  onInput={(e) => setForm({ ...form, name: (e.target as HTMLInputElement).value })}
                  onKeyDown={(e) => { if (e.key === "Escape") { e.stopPropagation(); setForm(null); } }} />
              </label>
              {form.kind === "new" && (
                <span class="segmented" role="group" aria-label="Start from">
                  <button type="button" class="btn small" aria-pressed={!form.copy} onClick={() => setForm({ ...form, copy: false })}
                    title="A blank chart, with your default chart settings once you add to it">Blank</button>
                  <button type="button" class="btn small" aria-pressed={form.copy} onClick={() => setForm({ ...form, copy: true })}
                    title={`A copy of "${current.name}": its blocks, links, notes, settings and layout`}>Copy of "{current.name}"</button>
                </span>
              )}
              <div class="actions">
                <button type="button" class="btn small" onClick={() => setForm(null)}>Cancel</button>
                <button type="submit" class="btn small primary" disabled={busy || !form.name.trim()}>{form.kind === "new" ? "Add" : "Rename"}</button>
              </div>
            </form>
          ) : (
            <>
              <button role="menuitem" class="fq-item" disabled={busy} onClick={() => setForm({ kind: "new", name: nextChartName(charts), copy: false })}
                title="Add a chart beside this one, blank or a copy of it, such as an annual summary beside a monthly chart. Each chart has its own settings, notes and layout.">New chart…</button>
              <button role="menuitem" class="fq-item" disabled={busy} onClick={() => setForm({ kind: "rename", name: current.name, copy: false })}
                title={current.first ? "Rename this chart; its file stays the model's first chart file" : "Rename this chart and its file"}>Rename…</button>
              {!current.main && (
                <button role="menuitem" class="fq-item" disabled={busy} onClick={() => void makeMain()}
                  title="Build code and Fill in build from the main chart only. Make this chart the main one instead.">Make it the main chart</button>
              )}
              {!current.first && (
                <button role="menuitem" class="fq-item" disabled={busy} onClick={() => void remove()}
                  title={`Delete "${current.name}" and its file, after asking`}>Delete…</button>
              )}
            </>
          )}
        </div>
      )}
    </span>
  );
}
