// The Notebooks model tab: when it shows, how its list reads, and what a new notebook is called.
// No host or UI here, so node tests cover it.

/** One notebook of the model, as `notebooks_list` answers. */
export interface NotebookEntry {
  /** Relative to the model's folder, with `/`. */
  path: string;
  /** The file name without `.ipynb`. */
  name: string;
  size: number;
  modifiedMs: number | null;
  /** The first line of the first markdown cell; "" when there is none. */
  summary: string;
}

export interface TabSpec<T extends string = string> { id: T; label: string }

/** The tab shows only when the model's folder has a notebook. */
export const showNotebooksTab = (entries: readonly NotebookEntry[]): boolean => entries.length > 0;

/** The model tabs, with Notebooks last when the model has notebooks. */
export function withNotebooksTab<T extends string>(tabs: TabSpec<T>[], entries: readonly NotebookEntry[]): TabSpec<T | "notebooks">[] {
  return showNotebooksTab(entries) ? [...tabs, { id: "notebooks", label: "Notebooks" }] : tabs;
}

/** "12 KB", "1.4 MB". */
export function formatSize(bytes: number): string {
  if (bytes < 1000) return `${bytes} B`;
  if (bytes < 1_000_000) return `${Math.round(bytes / 1000)} KB`;
  return `${(bytes / 1_000_000).toFixed(1)} MB`;
}

/** The modified time in words: "today", "yesterday", "3 days ago", else the date. `now` is for tests. */
export function formatWhen(ms: number | null, now: number = Date.now()): string {
  if (ms == null) return "";
  const day = 86_400_000;
  const startOf = (t: number) => { const d = new Date(t); d.setHours(0, 0, 0, 0); return d.getTime(); };
  const days = Math.round((startOf(now) - startOf(ms)) / day);
  if (days <= 0) return "today";
  if (days === 1) return "yesterday";
  if (days < 7) return `${days} days ago`;
  const d = new Date(ms);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

/** The model's file name without its extension: `C:\x\Hohokam.nlogox` is "Hohokam". */
export function modelBaseName(modelPath: string): string {
  const file = modelPath.slice(Math.max(modelPath.lastIndexOf("/"), modelPath.lastIndexOf("\\")) + 1);
  return file.replace(/\.nlogox?$/i, "") || "model";
}

/** The name offered for a new notebook: `<model> analysis`, then `<model> analysis 2`… when taken. */
export function defaultNotebookName(modelPath: string, entries: readonly NotebookEntry[]): string {
  const base = `${modelBaseName(modelPath)} analysis`;
  const taken = new Set(entries.map((e) => e.name.toLowerCase()));
  if (!taken.has(base.toLowerCase())) return base;
  for (let n = 2; ; n++) if (!taken.has(`${base} ${n}`.toLowerCase())) return `${base} ${n}`;
}

/** Why `name` cannot be a notebook's name, or "" when it can (the host checks again). */
export function nameProblem(name: string): string {
  const n = name.trim().replace(/\.ipynb$/i, "").trim();
  if (!n) return "Give the notebook a name.";
  if (/[<>:"/\\|?*\u0000-\u001f]/.test(n)) return "A notebook name cannot hold any of  < > : \" / \\ | ? *";
  if (n.endsWith(".")) return "A notebook name cannot end with a dot.";
  return "";
}

/** Whether the host refused a name because the file exists (so the user is asked again). */
export const isTakenError = (text: string): boolean => /already a notebook called/i.test(text);
