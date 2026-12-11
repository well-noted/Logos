// The run library's logic ("Kept runs" on the 3D tab): the host's list of runs as the panel shows it, the settings line in plain words,
// the dates, and the folder names the host makes. Pure logic: runs under node's test runner. The panel is runlibrarypanel.tsx; the
// files are the host's (`runs/<name>/` beside the model for kept runs, `reference/<name>/` for the model authors' runs; docs/3d-player.md).

/** A run in the library: kept by someone (`runs/`), or made by the model's authors (`reference/`). */
export interface RunEntry {
  kind: "kept" | "reference";
  /** Its folder inside the model's folder, with forward slashes (`runs/my-run`). */
  folder: string;
  name: string;
  /** When it was kept (RFC 3339, UTC); null for an authors' run. */
  created: string | null;
  settings: Record<string, number | boolean | string>;
  seed: number | null;
  steps: number;
  /** The model has changed since it was made (its stamp differs from the saved model's). */
  stale: boolean;
  /** Kept under an older stamp (an older Logos recorded the model differently), so whether the model changed is not known. */
  olderStamp: boolean;
  hasFrames: boolean;
  hasPicture: boolean;
}

/** The host's entry, whether its fields came camelCase or snake_case. */
export function readEntry(x: Record<string, unknown>): RunEntry {
  const g = (a: string, b: string) => (x[a] !== undefined ? x[a] : x[b]);
  return {
    kind: x.kind === "reference" ? "reference" : "kept",
    folder: String(x.folder ?? ""),
    name: String(x.name ?? x.folder ?? ""),
    created: (x.created as string | null) ?? null,
    settings: (x.settings as RunEntry["settings"]) ?? {},
    seed: typeof x.seed === "number" ? x.seed : null,
    steps: Number(x.steps ?? 0),
    stale: !!x.stale,
    olderStamp: !!g("olderStamp", "older_stamp"),
    hasFrames: !!g("hasFrames", "has_frames"),
    hasPicture: !!g("hasPicture", "has_picture"),
  };
}

/** The authors' runs first, then kept runs newest first (the host sends them so; this keeps it so after a rename). */
export function sortRuns(rs: readonly RunEntry[]): RunEntry[] {
  return [...rs].sort((a, b) => (a.kind !== b.kind ? (a.kind === "reference" ? -1 : 1) : (b.created ?? "").localeCompare(a.created ?? "")));
}

/** "Kept Nov 13, 2026, 3:42 PM" from the stamp, in the user's own time zone. */
export function keptWhen(created: string | null): string {
  if (!created) return "Made by the model's authors";
  const d = new Date(created);
  if (Number.isNaN(d.getTime())) return "Kept";
  return `Kept ${d.toLocaleString("en-US", { month: "short", day: "numeric", year: "numeric", hour: "numeric", minute: "2-digit" })}`;
}

/** The settings in plain words: "Soil conservation: off · Windbreaks: off · Rain: 8". */
export function settingsLine(settings: RunEntry["settings"], plain: (name: string) => string, only?: readonly string[]): string {
  const names = Object.keys(settings).filter((n) => !only || only.includes(n)).sort();
  return names.map((n) => {
    const v = settings[n];
    const t = typeof v === "boolean" ? (v ? "on" : "off") : n.endsWith("?") && (v === 1 || v === 0) ? (v ? "on" : "off") : String(v);
    const p = plain(n);
    return `${p.charAt(0).toUpperCase()}${p.slice(1)}: ${t}`;
  }).join(" · ");
}

/** The settings a run has that differ from the model's own (a switch's true and false match 1 and 0; text ignores quotes). */
export function changedSettings(settings: RunEntry["settings"], defaults: Record<string, number | boolean | string>): string[] {
  const norm = (v: number | boolean | string | undefined) => (typeof v === "boolean" ? (v ? 1 : 0) : typeof v === "string" ? (Number.isFinite(Number(v)) && v.trim() !== "" ? Number(v) : v.replace(/^"|"$/g, "")) : v);
  return Object.keys(settings).filter((n) => {
    const d = Object.keys(defaults).find((k) => k.toLowerCase() === n.toLowerCase());
    return d === undefined || norm(settings[n]) !== norm(defaults[d]);
  });
}

/** How long a run ran: "120 months" for a model with a calendar, else "120 steps". */
export const lengthWords = (steps: number, unit: string) => `${steps} ${unit}${steps === 1 ? "" : "s"}`;

const RESERVED = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/;
/**
 * The folder name the host makes from a run's name (the same rule as `logos_landscape_record::runs`): lowercase a to z, 0 to 9 and
 * dashes, at most 48, never a name Windows keeps for itself, "run" when nothing is left. Shown to say where a run will go.
 */
export function folderName(name: string): string {
  let s = name.normalize("NFKD").replace(/[̀-ͯ]/g, "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "");
  s = s.slice(0, 48).replace(/-+$/g, "");
  if (!s) s = "run";
  if (RESERVED.test(s)) s = `${s}-run`;
  return s;
}

/** The default name for a run being kept, from the settings that make it a case: "My run, no conservation" or "My run, Nov 13, 3:42 PM". */
export function defaultName(caseWords: string | null, now: Date): string {
  if (caseWords) return `My run, ${caseWords}`;
  return `My run, ${now.toLocaleString("en-US", { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" })}`;
}
