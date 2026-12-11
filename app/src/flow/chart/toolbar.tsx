import { Icon } from "../../icons";
import { saveSettings } from "../../state";
import { TODO_MARK } from "../build";
import { requestFill } from "../../assistant/panel";
import { aiOn } from "../../settings/aisettings";
import { setWatching } from "../live";
import { dropChartHistory, renameChartHistory } from "../concept";
import { ChartPicker } from "../charts";
import { $t } from "../../i18n";
import { EDGE_LABEL, KIND_LABEL, type KindShow, defaultKinds } from "../types";
import { type FlowCtx } from "./context";

/** The row above the canvas: add, Undo and Redo, zoom and Fit, Export, the Show and Code menus, and the buttons that decide the assistant's proposals. */
export function Toolbar({ c }: { c: FlowCtx }) {
  const {
    view, items, d, decide, show, setShow, kinds, setKinds, showHidden, setShowHidden, conceptStates, setConceptStates, setViewChoice,
    menu, setMenu, chartOpen, setChartOpen, setBuilding, setLinking2Code, setImporting, zoom, zoomBy, anyConcept, conceptView, hasCode,
    hasConcepts, fit, switchedChart, resetLayout, undo, add, draftChart, exportOpts, doExport, pdfCharts, setPdfCharts, doPdf, planned,
    hiddenCount, edgeKinds, canUndo, canRedo, legend, keyOpen, watchOn, mainChart, isMain, m
  } = c;
  return (
    <div class="toolbar fc-bar" role="toolbar" aria-label="Flowchart">
      <ChartPicker modelId={m.id} path={m.path} charts={view?.charts ?? []} current={view?.chart ?? null}
        open={menu === "chart"} setOpen={(o) => setMenu(o ? "chart" : null)}
        onChanged={switchedChart}
        onRenamed={(from, to) => renameChartHistory(m.id, from, to)}
        onDeleted={(name) => dropChartHistory(m.id, name)} />
      <span class="sep" />
      <div class="group">
        <button class="btn small" disabled={!d} onClick={() => add({ kind: "process" })}
          title="Add an agent type, variable, parameter, procedure or step, with its code or as a plan. On the canvas, a right-click adds a block of the concept chart, and a double-click writes text."><Icon name="add" /> Add</button>
        <button class="btn small" disabled={!d} onClick={() => setImporting("")} title={$t("flowimport.buttonTitle")}>{$t("flowimport.button")}</button>
        <button class="icon-btn" aria-label="Undo" title="Undo (Ctrl+Z)" disabled={!canUndo} onClick={() => void undo(false)}>↶</button>
        <button class="icon-btn" aria-label="Redo" title="Redo (Ctrl+Y)" disabled={!canRedo} onClick={() => void undo(true)}>↷</button>
      </div>
      <span class="sep" />
      <div class="group">
        <button class="icon-btn" aria-label="Zoom out" title="Zoom out (Ctrl+wheel)" onClick={() => zoomBy(1 / 1.2)}><Icon name="minus" /></button>
        <span class="fc-zoom" aria-live="polite">{Math.round(zoom * 100)}%</span>
        <button class="icon-btn" aria-label="Zoom in" title="Zoom in (Ctrl+wheel)" onClick={() => zoomBy(1.2)}><Icon name="add" /></button>
        <button class="btn small" onClick={() => fit()} title="Show the whole diagram">Fit</button>
      </div>
      <span class="sep" />
      <span class="fc-showwrap">
        <button class="btn small" disabled={!d} aria-expanded={menu === "export"} aria-haspopup="true" onClick={() => setMenu(menu === "export" ? null : "export")}
          title="Save the whole diagram as an image">Export ▾</button>
        {menu === "export" && (
          <div class="fc-showmenu" role="menu" aria-label="Export">
            <button role="menuitem" class="fq-item" onClick={() => void doExport("svg")} title="Save the whole diagram as an SVG image">SVG…</button>
            <button role="menuitem" class="fq-item" onClick={() => void doExport("png")} title="Save the whole diagram as a PNG image">PNG…</button>
            {(() => {
              const ticked = pdfCharts ?? (view ? [view.chart.name] : []);
              const n = view ? view.charts.filter((c) => ticked.includes(c.name)).length : 0;
              return (
                <button role="menuitem" class="fq-item" disabled={n === 0} onClick={() => void doPdf()}
                  title={n > 1 ? `Save the ${n} charts ticked below as one PDF, a page each` : "Save the whole diagram as a PDF, drawn as it is in the PNG"}>
                  {n > 1 ? `PDF of ${n} charts…` : "PDF…"}
                </button>
              );
            })()}
            <div class="fc-menulabel">Include</div>
            {([["setup", "Setup"], ["legend", "Key"], ["notes", "Notes"]] as const).map(([k, label]) => (
              <label class="fc-menucheck">
                <input type="checkbox" checked={exportOpts[k]} onChange={(e) => void saveSettings({ flowchartExport: { ...exportOpts, [k]: (e.target as HTMLInputElement).checked } })} /> {label}
              </label>
            ))}
            {view && view.charts.length > 1 && (() => {
              const ticked = pdfCharts ?? [view.chart.name];
              return (
                <>
                  <div class="fc-menulabel">Charts in a PDF</div>
                  {view.charts.map((c) => (
                    <label class="fc-menucheck">
                      <input type="checkbox" checked={ticked.includes(c.name)}
                        onChange={(e) => setPdfCharts((e.target as HTMLInputElement).checked ? [...ticked, c.name] : ticked.filter((x) => x !== c.name))} /> {c.name}
                    </label>
                  ))}
                </>
              );
            })()}
          </div>
        )}
      </span>
      <span class="fc-showwrap">
        <button class="btn small" disabled={!d} aria-expanded={menu === "show"} aria-haspopup="true" onClick={() => setMenu(menu === "show" ? null : "show")}
          title="The kinds of edge and block the diagram draws, the key, and the chart's settings">Show ▾</button>
        {menu === "show" && (
          <div class="fc-showmenu" role="group" aria-label="Show">
            {edgeKinds.length > 0 && <div class="group" role="group" aria-label="Edges">
              <label>Edges</label>
              {edgeKinds.map((k) => (
                <button class={`fc-chip fc-e-${k}`} aria-pressed={show[k] === "all"}
                  title={show[k] === "all" ? `${EDGE_LABEL[k]}: drawn for every block` : `${EDGE_LABEL[k]}: drawn for the selected block only`}
                  onClick={() => setShow({ ...show, [k]: show[k] === "all" ? "selected" : "all" })}>
                  <span class="fc-swatch" />{EDGE_LABEL[k]}
                </button>
              ))}
            </div>}
            {hasCode && <div class="group" role="group" aria-label="Blocks">
              <label>Blocks</label>
              {(Object.keys(defaultKinds) as (keyof KindShow)[]).map((k) => (
                <button class="fc-chip" aria-pressed={kinds[k]} onClick={() => setKinds({ ...kinds, [k]: !kinds[k] })}>
                  {k === "metric" ? "Outputs" : k === "data" ? "Data files" : k === "analysis" ? "Analyses" : `${KIND_LABEL[k]}s`}
                </button>
              ))}
              {hiddenCount > 0 && (
                <button class="fc-chip" aria-pressed={showHidden} onClick={() => setShowHidden(!showHidden)}>
                  {hiddenCount} hidden
                </button>
              )}
            </div>}
            {hasConcepts && (
              <label class="fc-menucheck" title={$t("flowchart.statesTitle")}>
                <input type="checkbox" checked={conceptStates} onChange={() => setConceptStates(!conceptStates)} /> {$t("flowchart.statesShow")}
              </label>
            )}
            <label class="fc-menucheck" title="The key of shapes and lines, in the corner of the canvas">
              <input type="checkbox" checked={keyOpen} disabled={!legend || legend.items.length === 0}
                onChange={() => void saveSettings({ flowchartKey: !keyOpen })} /> Key
            </label>
            <button class="fq-item" aria-expanded={chartOpen} onClick={() => { setMenu(null); setChartOpen(!chartOpen); }}
              title="The concept chart's time unit, direction, and shape and color for each kind of block">Chart settings…</button>
          </div>
        )}
      </span>
      {(hasCode || hasConcepts) && (
        <span class="fc-showwrap">
          <button class="btn small" aria-pressed={!conceptView || watchOn} aria-expanded={menu === "code"} aria-haspopup="true" onClick={() => setMenu(menu === "code" ? null : "code")}
            title="The model's code and the chart: the Concept and Code views, drafting the chart from the code, building code from it, and watching it run">Code ▾</button>
          {menu === "code" && (
            <div class="fc-showmenu" role="menu" aria-label="Code">
              {anyConcept && (
                <span class="segmented" role="group" aria-label="View">
                  <button class="btn small" aria-pressed={conceptView} title="The concept chart alone: what happens in one time step, from go and back"
                    onClick={() => setViewChoice("concept")}>Concept</button>
                  <button class="btn small" aria-pressed={!conceptView} title="The code, with the concept chart drawn over what it stands for"
                    onClick={() => setViewChoice("code")}>Code</button>
                </span>
              )}
              {hasCode && (
                <button role="menuitem" class="fq-item" onClick={() => { setMenu(null); void draftChart(); }}
                  title="Draft the concept chart from what go does: each procedure it runs is a step, the steps one ask runs together are one concept, conditions are decisions, and what only colors the view is a note. Linked to the code; the code doesn't change. Undo takes it back.">Draft from the code</button>
              )}
              {hasConcepts && isMain && (
                <button role="menuitem" class="fq-item" onClick={() => { setMenu(null); setBuilding(true); }}
                  title="Build as much working code as the concept chart determines: breeds, variables, procedures, decisions, setup and go. Its sliders, monitors and plots wait in the Interface's drawer. A preview comes first; only new lines are added.">Build code</button>
              )}
              {!isMain && (hasConcepts || m.code.includes(TODO_MARK)) && (
                <p class="fc-menunote">
                  Build code and Fill in build from the main chart, "{mainChart?.name}", not from this one. Make this the main chart (in the chart menu) to build from it.
                </p>
              )}
              {hasConcepts && hasCode && (
                <button role="menuitem" class="fq-item" onClick={() => { setMenu(null); setLinking2Code(true); }}
                  title="Link the chart's blocks to the code that has their names (a breed, a variable, a procedure), without changing the code. Blocks with no match stay unlinked.">Link to the code</button>
              )}
              {planned.length > 0 && (
                <button role="menuitem" class="fq-item" onClick={() => { setMenu(null); add({ kind: "process", additions: planned }); }}
                  title="Write the code of every planned block and step, after a preview">Write planned code</button>
              )}
              {m.code.includes(TODO_MARK) && isMain && aiOn() && (
                <button role="menuitem" class="fq-item" onClick={() => { setMenu(null); requestFill(m.id); }}
                  title="Ask the assistant for code for the lines marked TODO (fill in). It sees the chart and the code, can change only those lines, and asks before it does.">Fill in with the assistant</button>
              )}
              <button role="menuitem" class="fq-item" onClick={() => { setMenu(null); void resetLayout(); }}
                title="Forget where blocks were moved and lay the diagram out again. Notes and hidden blocks stay.">Lay out again</button>
              <button role="menuitem" class="fq-item" aria-pressed={watchOn} disabled={!d}
                title={watchOn
                  ? "Stop watching: NetLogo runs the model's own code again, and the run bar and the steps of go close"
                  : "Show which steps run, and the values, while the model runs, with a run bar and the steps of go. NetLogo runs a copy of the code with a marker before each step; the model doesn't change. Below normal speed it pauses at each step."}
                onClick={() => { setMenu(null); if (d) void setWatching(!watchOn, d); }}>{watchOn ? "Stop watching the flow" : "Watch the flow"}</button>
            </div>
          )}
        </span>
      )}
      {items.length > 0 && <span class="sep" />}
      {items.length > 0 && (
        <div class="group" role="group" aria-label="Proposed chart edits">
          <label>{items.length === 1 ? "1 proposed edit" : `${items.length} proposed edits`}</label>
          <button class="btn small primary" onClick={() => void decide(items.map((p) => p.id), [])}
            title={`Approve every edit ${view?.proposals?.by ?? "the assistant"} proposed, as one step that Undo takes back`}>Approve all</button>
          <button class="btn small" onClick={() => void decide([], items.map((p) => p.id))}>Dismiss all</button>
        </div>
      )}
    </div>
  );
}
