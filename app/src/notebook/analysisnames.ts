// How the analysis picker names things for people:
// a results folder by when it ran and how many runs it has, and whether an analysis is
// already in a notebook with the same settings.

import type { AnalysisItem } from "../experiments/panel";
import { $t } from "../i18n";

/** A results folder as the picker lists it. */
export interface ResultsRef { created: string; complete: boolean; runCount?: number; saved?: number }

/** "Oct 29, 8:09 PM: 70 runs, finished", from a folder's creation time (RFC 3339, often with
 *  nanoseconds, which `Date` doesn't read) and its run counts. */
export function resultsLabel(r: ResultsRef, locale?: string, now: Date = new Date()): string {
  const d = new Date(r.created.replace(/(\.\d{3})\d+/, "$1"));
  const when = Number.isNaN(d.getTime())
    ? r.created
    : d.toLocaleString(locale, {
      month: "short", day: "numeric", hour: "numeric", minute: "2-digit",
      ...(d.getFullYear() !== now.getFullYear() ? { year: "numeric" } : {}),
    });
  if (r.runCount == null) return r.complete ? when : $t("analysisnames.when_not_finished", { when });
  if (r.complete) return $t("analysisnames.when_runs_finished", { when, n: r.runCount });
  return $t("analysisnames.when_saved_of_runs_not_finished", { when, saved: Math.min(r.saved ?? 0, r.runCount), n: r.runCount });
}

/** Whether two analyses draw the same thing: the same kind, settings and metrics. Settings
 *  left empty count as unset, and the schedule the app adds for the ODD protocol is ignored. */
export function sameAnalysis(a: AnalysisItem, b: AnalysisItem): boolean {
  if (a.kind !== b.kind) return false;
  const ab = a.bindings ?? {}, bb = b.bindings ?? {};
  for (const k of new Set([...Object.keys(ab), ...Object.keys(bb)])) {
    if (k === "schedule") continue;
    if ((ab[k] ?? "") !== (bb[k] ?? "")) return false;
  }
  const am = [...new Set(a.metrics ?? [])].sort(), bm = [...new Set(b.metrics ?? [])].sort();
  return am.length === bm.length && am.every((m, i) => m === bm[i]);
}

/** "ODD from the model": drafted from the model itself. */
export const ODD_FROM_MODEL = "odd_from_model";

/** Whether an analysis reads no experiment, so a model without one can have it. */
export const needsNoExperiment = (kind: string): boolean => kind === ODD_FROM_MODEL;

/** The notebook Model > ODD from the model… keeps the ODD in: `<model> ODD.ipynb` beside it. */
export function oddNotebookPath(modelPath: string): string {
  const cut = Math.max(modelPath.lastIndexOf("/"), modelPath.lastIndexOf("\\"));
  const name = modelPath.slice(cut + 1).replace(/\.nlogox?$/i, "");
  return modelPath.slice(0, cut + 1) + `${name} ODD.ipynb`;
}
