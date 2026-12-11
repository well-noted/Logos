// Choosing an analysis: the catalog grouped by discipline,
// analyses suited to the model's decision rules first, slots chosen from the experiment's real
// metrics and swept variables, a check of what each analysis needs, and the code it adds. The
// experiment editor and notebooks both use it.

import { signal } from "@preact/signals";
import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../ipc";
import { Icon } from "../icons";
import type { AnalysisCatalogOutput, AnalysisItem, AnalysisTemplateDescriptor } from "../experiments/panel";
import { model } from "../state";
import { ODD_FROM_MODEL, needsNoExperiment, resultsLabel } from "./analysisnames";
import { $t } from "../i18n";
import { analysisText } from "../hosttext";

export interface ExperimentInfo {
  name: string;
  metrics: string[];
  /** (name, values as NetLogo literals) */
  variables: [string, string[]][];
  design: boolean;
}

export interface PastResults { experiment: string; dir: string; created: string; complete: boolean; runCount?: number; saved?: number }

export interface Recommendation extends AnalysisItem { reason: string }

export interface AnalysisContextView {
  experiments: ExperimentInfo[];
  results: PastResults[];
  recommendations: Recommendation[];
}

/** What the picker hands back. */
export interface Picked {
  item: AnalysisItem;
  experiment: string;
  /** The results folder to read, when the notebook has no data cell yet. */
  resultsDir: string | null;
  /** Metrics the analysis needs that the experiment doesn't record yet. */
  missing: string[];
}

let catalogCache: AnalysisCatalogOutput | null = null;
/** Forgets the catalog, after Logos extensions that add templates change. */
export function resetCatalog() { catalogCache = null; }
/** A template kind an extension's command asked the open notebook's picker to start on. */
export const pendingAnalysis = signal<string | null>(null);
export async function loadCatalog(): Promise<AnalysisCatalogOutput> {
  if (!catalogCache) catalogCache = await invoke<AnalysisCatalogOutput>("analysis_catalog");
  return catalogCache;
}

export function titleOf(catalog: AnalysisCatalogOutput | null, kind: string): string {
  const t = catalog?.templates.find((x) => x.kind === kind)?.title;
  return t ? analysisText(t) : kind.replace(/_/g, " ");
}

/** "m1 vs m2 by alpha": the item's bindings in a few words. */
export function bindingSummary(item: AnalysisItem): string {
  const vals = Object.entries(item.bindings ?? {}).filter(([, v]) => v).map(([, v]) => v);
  const ms = item.metrics ?? [];
  const parts = [...vals, ...(ms.length > 0 ? [ms.length > 2 ? $t("analysis.n_metrics", { n: ms.length }) : ms.join(", ")] : [])];
  if (item.metric) parts.unshift(item.metric);
  return parts.join(" · ");
}

const swept = (e: ExperimentInfo) => e.variables.filter(([, v]) => v.length >= 2);

/** Why an analysis can't work on this experiment yet, or null. */
export function needs(t: AnalysisTemplateDescriptor, e: ExperimentInfo | undefined): string | null {
  if (needsNoExperiment(t.kind)) return null;
  if (!e) return $t("analysis.choose_an_experiment");
  if (e.metrics.length === 0) return $t("analysis.the_experiment_records_no_metrics");
  const params = t.slots.filter((s) => s.kind === "parameter" && s.required && s.name !== "paradigm_param").length;
  if (params > swept(e).length) return $t("analysis.needs_swept_parameters", { n: params });
  if (t.slots.some((s) => s.name === "paradigm_param") && !e.variables.some(([n]) => /paradigm/i.test(n))) {
    return $t("analysis.needs_a_decision_model_tournament");
  }
  if (t.kind === "sensitivity_indices" && !e.design) return $t("analysis.needs_a_sobol_or_morris_design");
  return null;
}

/** Bindings filled in from the experiment: the first metrics and swept parameters, or names
 * that fit the slot. */
function autoFill(t: AnalysisTemplateDescriptor, e: ExperimentInfo, keep: Record<string, string> = {}): Record<string, string> {
  const out: Record<string, string> = {};
  const sw = swept(e).map(([n]) => n);
  let mi = 0, pi = 0;
  for (const s of t.slots) {
    if (keep[s.name]) { out[s.name] = keep[s.name]; continue; }
    if (s.kind === "metric") {
      out[s.name] = e.metrics[Math.min(mi++, e.metrics.length - 1)] ?? "";
    } else if (s.kind === "parameter") {
      if (s.name === "paradigm_param") out[s.name] = e.variables.find(([n]) => /paradigm/i.test(n))?.[0] ?? "";
      else out[s.name] = s.required ? sw[Math.min(pi++, Math.max(0, sw.length - 1))] ?? "" : "";
    } else {
      out[s.name] = s.defaultValue ?? "";
    }
  }
  return out;
}

export function AnalysisPicker({ mode, fixedExperiment, initial, startKind, onPick, onClose, findExisting, placement }: {
  mode: "notebook" | "experiment";
  fixedExperiment?: string;
  /** The analysis being changed. */
  initial?: { item: AnalysisItem; experiment?: string };
  /** A template to start on when adding one. */
  startKind?: string;
  onPick: (p: Picked) => void | Promise<void>;
  onClose: () => void;
  /** Where the same analysis already is, if it is, and how to go to it. */
  findExisting?: (item: AnalysisItem) => { where: string; go: () => void } | null;
  /** Where the new cells go, said in the footer. */
  placement?: string;
}) {
  const m = model.value;
  const [catalog, setCatalog] = useState<AnalysisCatalogOutput | null>(catalogCache);
  const [cx, setCx] = useState<AnalysisContextView | null>(null);
  const [expName, setExpName] = useState<string>(initial?.experiment ?? fixedExperiment ?? "");
  const [resultsDir, setResultsDir] = useState<string | null>(null);
  const [kind, setKind] = useState<string>(initial?.item.kind ?? startKind ?? "");
  const [bindings, setBindings] = useState<Record<string, string>>(initial?.item.bindings ?? {});
  const [metrics, setMetrics] = useState<string[]>(initial?.item.metrics ?? []);
  const [search, setSearch] = useState("");
  /** Which list entry is chosen: a suggestion (by index) or a template (by kind). */
  const [sel, setSel] = useState<string>(initial ? `t:${initial.item.kind}` : startKind ? `t:${startKind}` : "");
  const [code, setCode] = useState<string>("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    loadCatalog().then(setCatalog).catch((e) => setError(errorText(e)));
    if (!m) return;
    invoke<AnalysisContextView>("analysis_context", { id: m.id }).then((c) => {
      setCx(c);
      setExpName((cur) => cur || c.experiments[0]?.name || "");
    }).catch((e) => setError(errorText(e)));
    setTimeout(() => searchRef.current?.focus(), 0);
  }, [m?.id]);

  const exp = cx?.experiments.find((e) => e.name === expName);
  const runs = (cx?.results ?? []).filter((r) => r.experiment === expName);
  useEffect(() => { setResultsDir(runs[0]?.dir ?? null); }, [expName, cx]);

  const template = catalog?.templates.find((t) => t.kind === kind) ?? null;

  const choose = (t: AnalysisTemplateDescriptor, preset?: Recommendation, presetIndex?: number) => {
    setKind(t.kind);
    setSel(preset ? `r:${presetIndex}` : `t:${t.kind}`);
    if (preset) {
      setBindings(preset.bindings ?? {});
      setMetrics(preset.metrics ?? []);
    } else if (exp) {
      setBindings(autoFill(t, exp));
      setMetrics(t.acceptsMetricsList ? exp.metrics.slice(0, Math.min(4, exp.metrics.length)) : []);
    }
  };

  // The first template once the catalog and context are in, unless one was given.
  useEffect(() => {
    if (!kind && catalog && exp) {
      // A suggestion this experiment can draw now: its parameters swept and the template ready.
      const ready = (cx?.recommendations ?? []).find((r) => {
        const t = catalog.templates.find((x) => x.kind === r.kind);
        const params = t?.slots.filter((s) => s.kind === "parameter").map((s) => r.bindings?.[s.name]).filter(Boolean) ?? [];
        const ms = [...(t?.slots.filter((s) => s.kind === "metric").map((s) => r.bindings?.[s.name]) ?? []), ...(r.metrics ?? [])].filter(Boolean);
        return t && !needs(t, exp) && params.every((p) => swept(exp).some(([n]) => n === p)) && ms.every((x) => exp.metrics.includes(x!));
      });
      const t = catalog.templates.find((x) => x.kind === (ready?.kind ?? "line_over_ticks"));
      if (t) choose(t, ready, ready ? cx!.recommendations.indexOf(ready) : undefined);
    }
  }, [catalog, exp?.name]);

  const item: AnalysisItem | null = template ? {
    discipline: template.discipline,
    kind: template.kind,
    bindings: Object.fromEntries(Object.entries(bindings).filter(([k, v]) => v && template.slots.some((s) => s.name === k))),
    metrics: template.acceptsMetricsList ? metrics : [],
  } : null;

  // Metrics the item uses that the experiment doesn't record.
  const missing = useMemo(() => {
    if (!item || !exp || !template) return [];
    const used = [
      ...template.slots.filter((s) => s.kind === "metric").map((s) => item.bindings?.[s.name] ?? ""),
      ...(item.metrics ?? []),
    ].filter(Boolean);
    return [...new Set(used.filter((u) => !exp.metrics.includes(u)))];
  }, [JSON.stringify(item), exp?.name]);

  const unswept = useMemo(() => {
    if (!item || !exp || !template) return [];
    return template.slots.filter((s) => s.kind === "parameter")
      .map((s) => item.bindings?.[s.name] ?? "")
      .filter((p) => p && !swept(exp).some(([n]) => n === p));
  }, [JSON.stringify(item), exp?.name]);

  // The code the item adds, for the preview.
  useEffect(() => {
    if (!item || !exp) { setCode(""); return; }
    const t = setTimeout(() => {
      invoke<[string, string][]>("analysis_preview", {
        item, kernel: "python", metrics: exp.metrics, variables: exp.variables.map(([n]) => n),
        // The experiment's design, for a sensitivity analysis's preview.
        id: model.value?.id ?? null, experiment: exp.name,
      }).then((cells) => setCode(cells.filter(([k]) => k === "code").map(([, s]) => s).join("\n"))).catch(() => setCode(""));
    }, 200);
    return () => clearTimeout(t);
  }, [JSON.stringify(item), exp?.name]);

  const existing = !initial && item && findExisting ? findExisting(item) : null;

  const pick = async () => {
    if (!item || !exp) return;
    setBusy(true);
    try {
      await onPick({ item, experiment: exp.name, resultsDir: mode === "notebook" ? resultsDir : null, missing });
    } catch (e) { setError(errorText(e)); }
    setBusy(false);
  };
  /** The ODD on a model with no experiment: drafted from the model alone. */
  const oddTemplate = catalog?.templates.find((t) => t.kind === ODD_FROM_MODEL) ?? null;
  const pickOdd = async () => {
    if (!oddTemplate) return;
    setBusy(true);
    try {
      await onPick({
        item: { discipline: oddTemplate.discipline, kind: oddTemplate.kind, bindings: {}, metrics: [] },
        experiment: "", resultsDir: null, missing: [],
      });
    } catch (e) { setError(errorText(e)); }
    setBusy(false);
  };

  const q = search.trim().toLowerCase();
  const matches = (t: AnalysisTemplateDescriptor) =>
    !q || `${t.title} ${t.purpose} ${t.discipline} ${t.kind} ${analysisText(t.title)} ${analysisText(t.purpose)} ${analysisText(t.discipline)}`.toLowerCase().includes(q);
  const recs = (cx?.recommendations ?? []).map((r, i) => ({ r, i })).filter(({ r }) => {
    const t = catalog?.templates.find((x) => x.kind === r.kind);
    return t && matches(t);
  });

  return (
    <div class="an-backdrop" role="presentation" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div class="an-dialog" role="dialog" aria-modal="true" aria-label={initial ? $t("analysis.change_the_analysis") : $t("analysis.add_an_analysis")}
        onKeyDown={(e) => { if (e.key === "Escape") { e.stopPropagation(); onClose(); } }}>
        <header class="an-head">
          <h2>{initial ? $t("analysis.change_the_analysis") : $t("analysis.add_an_analysis")}</h2>
          <div class="an-data">
            <label>{$t("analysis.experiment")}
              <select value={expName} disabled={!!fixedExperiment} onChange={(e) => setExpName((e.target as HTMLSelectElement).value)}>
                {(cx?.experiments ?? []).map((e) => <option value={e.name}>{e.name}</option>)}
              </select>
            </label>
            {mode === "notebook" && !initial && (
              <label>{$t("analysis.results")}
                <select value={resultsDir ?? ""} onChange={(e) => setResultsDir((e.target as HTMLSelectElement).value || null)}>
                  {runs.map((r) => <option value={r.dir} title={r.dir}>{resultsLabel(r)}</option>)}
                  <option value="">{$t("analysis.the_notebook_s_own_data_cell")}</option>
                </select>
              </label>
            )}
          </div>
          <button class="icon-btn" aria-label={$t("analysis.close")} title={$t("analysis.close_esc")} onClick={onClose}><Icon name="close" /></button>
        </header>

        {cx && cx.experiments.length === 0 ? (
          <div class="an-empty">
            <p>{$t("analysis.the_model_has_no_experiments")}</p>
            {mode === "notebook" && !initial && oddTemplate && (
              <p>
                {$t("analysis.title_needs_no_experiment", { title: analysisText(oddTemplate.title) })}{" "}
                <button class="btn small" disabled={busy} onClick={() => void pickOdd()}>{$t("analysis.insert_title", { title: analysisText(oddTemplate.title) })}</button>
              </p>
            )}
          </div>
        ) : (
          <div class="an-body">
            <nav class="an-list" aria-label={$t("analysis.analyses")}>
              <input ref={searchRef} type="search" placeholder={$t("analysis.search_analyses")} value={search} aria-label={$t("analysis.search_analyses")}
                onInput={(e) => setSearch((e.target as HTMLInputElement).value)} />
              {recs.length > 0 && (
                <section>
                  <h4>{$t("analysis.suggested_for_this_model")}</h4>
                  {recs.map(({ r, i }) => {
                    const t = catalog!.templates.find((x) => x.kind === r.kind)!;
                    const on = sel === `r:${i}`;
                    return (
                      <button class={"an-entry" + (on ? " selected" : "")} aria-pressed={on} onClick={() => choose(t, r, i)}>
                        <strong>{analysisText(t.title)}</strong>
                        <span>{r.reason}</span>
                      </button>
                    );
                  })}
                </section>
              )}
              {(catalog?.disciplines ?? []).map((d) => {
                const ts = catalog!.templates.filter((t) => t.discipline === d && matches(t));
                if (ts.length === 0) return null;
                return (
                  <section>
                    <h4>{analysisText(d)}</h4>
                    {ts.map((t) => {
                      const why = needs(t, exp);
                      return (
                        <button class={"an-entry" + (sel === `t:${t.kind}` ? " selected" : "") + (why ? " unready" : "")} aria-pressed={sel === `t:${t.kind}`}
                          title={why ?? analysisText(t.purpose)} onClick={() => choose(t)}>
                          <strong>{analysisText(t.title)}</strong>
                          {why && <span>{why}</span>}
                        </button>
                      );
                    })}
                  </section>
                );
              })}
            </nav>

            <section class="an-detail" aria-label={$t("analysis.settings_of_the_analysis")}>
              {!template || !exp ? <p class="muted">{error ?? $t("analysis.loading")}</p> : (
                <>
                  <p class="an-kicker">{analysisText(template.discipline)}</p>
                  <h3>{analysisText(template.title)}</h3>
                  <p>{analysisText(template.purpose)}</p>
                  {needs(template, exp) && <p class="an-warn">{needs(template, exp)}.</p>}
                  <div class="an-slots">
                    {template.slots.map((s) => (
                      <label>
                        <span>{s.required ? analysisText(s.label) : $t("analysis.label_optional", { label: analysisText(s.label) })}</span>
                        {s.kind === "metric" ? (
                          <select value={bindings[s.name] ?? ""} title={bindings[s.name] || undefined}
                            onChange={(e) => setBindings({ ...bindings, [s.name]: (e.target as HTMLSelectElement).value })}>
                            {!s.required && <option value="">{$t("analysis.none")}</option>}
                            {[...new Set([...exp.metrics, ...(bindings[s.name] ? [bindings[s.name]] : [])])].map((x) => (
                              <option value={x} title={x}>{exp.metrics.includes(x) ? x : $t("analysis.x_not_recorded", { x })}</option>
                            ))}
                          </select>
                        ) : s.kind === "parameter" ? (
                          <select value={bindings[s.name] ?? ""} onChange={(e) => setBindings({ ...bindings, [s.name]: (e.target as HTMLSelectElement).value })}>
                            {!s.required && <option value="">{$t("analysis.none")}</option>}
                            {exp.variables.map(([n, v]) => <option value={n}>{$t("analysis.n_values", { name: n, n: v.length })}</option>)}
                            {bindings[s.name] && !exp.variables.some(([n]) => n === bindings[s.name]) && <option value={bindings[s.name]}>{$t("analysis.name_not_swept", { name: bindings[s.name] })}</option>}
                          </select>
                        ) : (
                          <input type="text" inputMode={s.kind === "number" ? "decimal" : undefined} class="mono" value={bindings[s.name] ?? ""} placeholder={s.defaultValue ?? ""}
                            onInput={(e) => setBindings({ ...bindings, [s.name]: (e.target as HTMLInputElement).value })} />
                        )}
                      </label>
                    ))}
                  </div>
                  {template.acceptsMetricsList && (
                    <fieldset class="an-metrics">
                      <legend>{$t("analysis.metrics")}</legend>
                      {[...new Set([...exp.metrics, ...metrics])].map((x) => (
                        <label title={x}>
                          <input type="checkbox" checked={metrics.includes(x)} aria-label={x}
                            onChange={(e) => setMetrics((e.target as HTMLInputElement).checked ? [...metrics, x] : metrics.filter((y) => y !== x))} />
                          <span class="mono">{x}</span>{!exp.metrics.includes(x) && <span class="muted small"> {$t("analysis.not_recorded")}</span>}
                        </label>
                      ))}
                    </fieldset>
                  )}
                  {missing.length > 0 && (
                    <p class="an-warn">
                      {$t(mode === "notebook" ? "analysis.missing_metrics_notebook" : "analysis.missing_metrics_experiment", { experiment: exp.name, names: missing.join(", "), n: missing.length })}
                    </p>
                  )}
                  {unswept.length > 0 && (
                    <p class="an-warn">{$t("analysis.unswept", { experiment: exp.name, names: unswept.join(", ") })}</p>
                  )}
                  {existing && (
                    <p class="an-warn" role="status">
                      {$t("analysis.already_in_the_notebook", { where: existing.where })}{" "}
                      <button class="link-btn" onClick={existing.go}>{$t("analysis.go_to_it")}</button>
                    </p>
                  )}
                  <details class="an-code" open>
                    <summary>{$t("analysis.code_it_adds")}</summary>
                    <pre class="mono">{code || "…"}</pre>
                  </details>
                </>
              )}
            </section>
          </div>
        )}

        <footer class="an-foot">
          {error && <span class="an-error" role="alert">{error}</span>}
          <span class="muted small">{initial ? $t("analysis.the_cell_is_made_again") : mode === "notebook" ? $t("analysis.placement_undo", { placement: placement ?? $t("analysis.the_cells_go_below_the_selected_cell") }) : $t("analysis.saved_with_the_experiment")}</span>
          <button class="btn" onClick={onClose}>{$t("analysis.cancel")}</button>
          <button class="btn primary" disabled={busy || !item || !exp} onClick={() => void pick()}>
            {initial ? $t("analysis.change") : mode === "notebook" ? (existing ? $t("analysis.insert_again") : $t("analysis.insert")) : $t("analysis.add_to_the_experiment")}
          </button>
        </footer>
      </div>
    </div>
  );
}
