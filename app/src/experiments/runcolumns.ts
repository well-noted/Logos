// The run table's setting columns. Runs are matched to columns by name: a run of a
// sub-experiment may lack a setting that another run has, so positions don't line up.

export interface RunSettingsRow {
  settings: [string, string][];
}

const valueOf = (r: RunSettingsRow, name: string) => r.settings.find(([n]) => n === name)?.[1];

/** The settings to show as columns: those that differ between runs, else the first four. */
export function shownSettings(rows: RunSettingsRow[]): string[] {
  const all = [...new Set(rows.flatMap((r) => r.settings.map(([n]) => n)))];
  const varied = all.filter((n) => new Set(rows.map((r) => valueOf(r, n))).size > 1);
  return varied.length ? varied : all.slice(0, 4);
}

/** A run's cells for the columns, empty where it has no such setting. */
export function pickSettings(r: RunSettingsRow, names: string[]): [string, string][] {
  return names.map((n) => [n, valueOf(r, n) ?? ""]);
}
