// A one-factor sweep made from a short form.

import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../ipc";
import { closeDoc, ensureWritable, model, openDoc, showToast } from "../state";
import { editExperiment, experiments, refreshExperiments } from "../experiments/panel";
import {
  type OneFactor, defaultSweepName, modelStopsItself, defaultSweepMetrics, monitorsOf, parseValues, runCount, startingValues,
} from "./logic";
import { $t } from "../i18n";
import { globals } from "./common";

/** Adds the experiment `spec` describes to the model, links it to `preset`, and opens it. */
export async function createSweep(spec: OneFactor, preset?: string, chosen?: string, open = true): Promise<boolean> {
  if (!(await editExperiment({ op: "create", spec }, `Added the experiment ${spec.name}, varying ${spec.parameter}`))) return false;
  const e = experiments.value?.find((x) => x.name === spec.name);
  if (preset && e) {
    try {
      await invoke("experiment_save_settings", { id: model.value!.id, name: spec.name, settings: { ...e.settings, preset, chosen: chosen ?? null } });
      await refreshExperiments();
    } catch (er) { showToast(errorText(er)); }
  }
  if (open) openDoc({ id: `exp-${spec.name}-${Date.now()}`, kind: "experiment", name: spec.name });
  return true;
}

// ---- metrics picker --------------------------------------------------------------------------

/** The monitors to record as checkboxes, and other reporters one per line. */
export function MetricsPicker({ metrics, onChange, idPrefix }: { metrics: string[]; onChange: (m: string[]) => void; idPrefix: string }) {
  const monitors = monitorsOf(model.value?.widgets ?? []);
  const fromMonitors = metrics.filter((m) => monitors.some((x) => x.reporter === m));
  const others = metrics.filter((m) => !monitors.some((x) => x.reporter === m));
  const [otherText, setOtherText] = useState(others.join("\n"));
  useEffect(() => setOtherText(others.join("\n")), [others.join("\n")]);
  // The box for reporters that aren't monitors opens on request, or when it has some.
  const [moreOpen, setMoreOpen] = useState(false);
  const showOther = moreOpen || monitors.length === 0 || otherText.trim() !== "";
  const set = (mons: string[], text: string) =>
    onChange([...mons, ...text.split("\n").map((x) => x.trim()).filter((x) => x && !mons.includes(x))]);
  return (
    <div data-tour="sweep.metrics">
      {monitors.length === 0 && <p class="muted small" style="margin: 0 0 4px">{$t("sweepform.no_monitors")}</p>}
      {/* The monitors by name, in columns; a monitor's code is in its tooltip. */}
      <div class="metric-picks">
        {monitors.map((mon) => (
          <label title={mon.label !== mon.reporter ? mon.reporter : undefined}>
            <input type="checkbox" checked={fromMonitors.includes(mon.reporter)}
              onChange={(ev) => {
                const on = (ev.target as HTMLInputElement).checked;
                set(on ? [...fromMonitors, mon.reporter] : fromMonitors.filter((x) => x !== mon.reporter), otherText);
              }} />
            {" "}{mon.label === mon.reporter ? <span class="mono">{mon.reporter}</span> : mon.label}
          </label>
        ))}
      </div>
      {showOther ? <>
        <label for={`${idPrefix}-other`} class="small muted" style="display: block; margin-top: 6px">{$t("sweepform.other_reporters_before")} <span class="mono">count turtles</span> {$t("sweepform.other_reporters_after")}</label>
        <textarea id={`${idPrefix}-other`} rows={2} value={otherText} style="width: 100%"
          onInput={(ev) => setOtherText((ev.target as HTMLTextAreaElement).value)}
          onBlur={() => set(fromMonitors, otherText)} />
      </> : (
        <button class="link-btn small" style="margin-top: 6px"
          onClick={() => { setMoreOpen(true); setTimeout(() => document.getElementById(`${idPrefix}-other`)?.focus(), 0); }}>
          {$t("sweepform.another_reporter")}
        </button>
      )}
      <p class="muted small" style="margin: 2px 0 0">{$t("sweepform.tick_recorded_too")}</p>
    </div>
  );
}

// ---- the new sweep form ----------------------------------------------------------------------

/** A short form for an experiment that varies one slider (a classroom sweep). */
export function SweepDoc({ docId }: { docId: string }) {
  const gs = globals();
  const sliders = gs.filter((g) => g.kind === "slider");
  const choices = sliders.length ? sliders : gs;
  const [parameter, setParameter] = useState(choices[0]?.name ?? "");
  const g = gs.find((x) => x.name === parameter);
  const [valuesText, setValuesText] = useState(g ? startingValues(g).join(", ") : "");
  const [name, setName] = useState("");
  const [reps, setReps] = useState(4);
  const [ownStop, setOwnStop] = useState(() => modelStopsItself(model.value?.code ?? ""));
  const [stopTick, setStopTick] = useState(1000);
  const [metrics, setMetrics] = useState<string[]>(() => defaultSweepMetrics(model.value?.widgets ?? [], model.value?.code ?? ""));
  const [hold, setHold] = useState(true);
  const [busy, setBusy] = useState(false);
  if (!model.value) return <div class="doc-page"><p class="muted">{$t("sweepform.open_model_first")}</p></div>;
  if (gs.length === 0) return <div class="doc-page"><p class="muted">{$t("sweepform.no_globals")}</p></div>;
  const values = parseValues(valuesText);
  const taken = (experiments.value ?? []).map((x) => x.name);
  const finalName = name.trim() || defaultSweepName(parameter, taken);
  const choose = (p: string) => {
    setParameter(p);
    const ng = gs.find((x) => x.name === p);
    if (ng) setValuesText(startingValues(ng).join(", "));
  };
  const create = async () => {
    if (typeof values === "string") { showToast(values); return; }
    if (metrics.length === 0) { showToast($t("classroom.choose_at_least_one_monitor_or")); return; }
    // The experiment goes into the model, and its settings beside it: a library model gets
    // the offer of a copy first, and the sweep goes into the copy.
    if (!(await ensureWritable("add this experiment"))) return;
    setBusy(true);
    const spec: OneFactor = {
      name: finalName, parameter, values, repetitions: Math.max(1, Math.floor(reps)), stopTick: ownStop ? 0 : Math.max(1, Math.floor(stopTick)),
      metrics, setup: "setup", go: "go",
      constants: hold ? gs.filter((x) => x.name !== parameter).map((x) => ({ name: x.name, value: x.value })) : [],
    };
    try { if (await createSweep(spec)) closeDoc(docId); } finally { setBusy(false); }
  };
  return (
    <div class="doc-page experiment-editor sweep-page">
      <h2>{$t("sweepform.new_sweep")}</h2>
      <p class="muted">{$t("sweepform.intro")}</p>
      <div class="form-grid" data-tour="sweep.form" style="grid-template-columns: 200px 1fr">
        <label for="sw-param">{$t("sweepform.slider_to_vary")}</label>
        <div><select id="sw-param" data-tour="sweep.vary" value={parameter} onChange={(ev) => choose((ev.target as HTMLSelectElement).value)}>
          {choices.map((x) => <option value={x.name}>{x.name}</option>)}</select>
          {g && <span class="muted small"> {g.min !== undefined && g.max !== undefined ? $t("sweepform.now_from_to", { value: g.value, min: g.min, max: g.max }) : $t("sweepform.now", { value: g.value })}</span>}</div>
        <label for="sw-values">{$t("sweepform.values")}</label>
        <div><input id="sw-values" data-tour="sweep.values" type="text" value={valuesText} onInput={(ev) => setValuesText((ev.target as HTMLInputElement).value)} />
          {typeof values === "string" ? <div class="err small" role="alert">{values}</div> : <span class="muted small">{$t("sweepform.values_count", { n: values.length })}</span>}</div>
        <label for="sw-reps">{$t("sweepform.runs_per_value")}</label>
        <div><input id="sw-reps" data-tour="sweep.runs" type="number" min={1} value={reps} style="width: 80px" onInput={(ev) => setReps(Number((ev.target as HTMLInputElement).value) || 1)} />
          <span class="muted small"> {$t("sweepform.own_seed")} (<span class="mono">random-seed</span> {$t("sweepform.seed_range", { n: Math.max(1, Math.floor(reps)) })}){$t("sweepform.repeat_exactly")}</span></div>
        <label>{$t("sweepform.each_run_stops")}</label>
        <div data-tour="sweep.stop">
          <label><input type="radio" name="sw-stop" checked={!ownStop} onChange={() => setOwnStop(false)} /> {$t("sweepform.at_tick")}{" "}
            <input type="number" min={1} value={stopTick} style="width: 90px" aria-label={$t("sweepform.stop_tick")} data-tour="sweep.stop-tick" disabled={ownStop}
              onInput={(ev) => setStopTick(Number((ev.target as HTMLInputElement).value) || 1)} /></label>
          <label style="margin-inline-start: 14px"><input type="radio" name="sw-stop" checked={ownStop} onChange={() => setOwnStop(true)} /> {$t("sweepform.when_model_stops")}</label>
          {ownStop && <div class="muted small">{$t("sweepform.go_must_call")} <span class="mono">stop</span>{$t("sweepform.or_runs_never_end")}</div>}
        </div>
        <label data-tour="sweep.record">{$t("sweepform.record_at_end")}</label>
        <MetricsPicker metrics={metrics} onChange={setMetrics} idPrefix="sw" />
        <label for="sw-hold">{$t("sweepform.other_sliders")}</label>
        <div><label><input id="sw-hold" type="checkbox" checked={hold} onChange={(ev) => setHold((ev.target as HTMLInputElement).checked)} />
          {" "}{$t("sweepform.hold_them")}</label></div>
        <label for="sw-name">{$t("sweepform.name")}</label>
        <div><input id="sw-name" type="text" placeholder={finalName} value={name} onInput={(ev) => setName((ev.target as HTMLInputElement).value)} /></div>
      </div>
      <div class="card run-bar" style="margin-top: 14px">
        <span><strong>{typeof values === "string" ? "?" : runCount(values, reps)}</strong> {ownStop ? $t("sweepform.runs_stopping_itself") : $t("sweepform.runs_stopping_at", { tick: stopTick })}</span>
        <span style="flex: 1" />
        <button class="btn primary" disabled={busy || typeof values === "string"} data-tour="sweep.create" onClick={create}>{$t("sweepform.create")}</button>
      </div>
      <p class="muted small">{$t("sweepform.undo_note")}</p>
    </div>
  );
}

// ---- presets ---------------------------------------------------------------------------------
