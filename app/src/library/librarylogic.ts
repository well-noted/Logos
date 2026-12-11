// The Models Library's tree and search (library.tsx), apart from the page so they can be tested.

/** A model in the library. `path` is its place in the tree, folders and name with `/` between
 *  them; for one of Logos's own models, `file` is its file in Logos's models folder. */
export interface LibraryModel {
  name: string; path: string; summary: string; picture: boolean;
  source?: "logos" | "netlogo"; file?: string;
  /** A Logos model's license, from its folder; null when the folder states none. */
  license?: string | null;
}

/** The library's two sources, as the tree's top folders. */
export const LOGOS_ROOT = "Logos models";
export const NETLOGO_ROOT = "NetLogo Models Library";

/** Logos's own models, then NetLogo's library, each under its top folder. Either may be
 *  missing: a build without models of its own, or no NetLogo install. */
export function bothSources(logos: LibraryModel[] | null | undefined, netlogo: LibraryModel[] | null | undefined): LibraryModel[] {
  return [
    ...(logos ?? []).map((m): LibraryModel => ({ ...m, source: "logos", path: `${LOGOS_ROOT}/${m.path}` })),
    ...(netlogo ?? []).map((m): LibraryModel => ({ ...m, source: "netlogo", path: `${NETLOGO_ROOT}/${m.path}` })),
  ];
}

/** A model's path in its own source, without the top folder (NetLogo's path in its library). */
export function sourcePath(path: string): string {
  return path.slice(path.indexOf("/") + 1);
}

export type LibraryRow =
  | { kind: "folder"; name: string; path: string; depth: number; open: boolean }
  | { kind: "model"; name: string; path: string; depth: number; detail?: string };

/** The tree's rows: each folder, and the models of the open ones. `models` come in tree order. */
export function libraryRows(models: LibraryModel[], open: Set<string>): LibraryRow[] {
  const rows: LibraryRow[] = [];
  let shown: string[] = [];
  for (const m of models) {
    const parts = m.path.split("/");
    const folders = parts.slice(0, -1);
    // The folders this model is in that the rows before haven't shown yet.
    let same = 0;
    while (same < folders.length && same < shown.length && folders[same] === shown[same]) same++;
    let visible = true;
    for (let i = 0; i < folders.length; i++) {
      const path = folders.slice(0, i + 1).join("/");
      if (i >= same && visible) rows.push({ kind: "folder", name: folders[i], path, depth: i, open: open.has(path) });
      visible = visible && open.has(path);
    }
    shown = folders;
    if (visible) rows.push({ kind: "model", name: m.name, path: m.path, depth: folders.length });
  }
  return rows;
}

/** The models whose name or description has every word of `query`, names first; each with its
 * folders as detail, the first of which names its source. */
export function searchLibrary(models: LibraryModel[], query: string): LibraryRow[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const has = (text: string) => words.every((w) => text.includes(w));
  const byName: LibraryRow[] = [], bySummary: LibraryRow[] = [];
  // A Logos model listed in two categories is found once, in the first.
  const seen = new Set<string>();
  for (const m of models) {
    const key = m.file ? `file:${m.file}` : m.path;
    if (seen.has(key)) continue;
    seen.add(key);
    const name = m.name.toLowerCase();
    const row: LibraryRow = { kind: "model", name: m.name, path: m.path, depth: 0, detail: m.path.split("/").slice(0, -1).join(" › ") };
    if (has(name)) byName.push(row);
    else if (has(`${name} ${m.summary.toLowerCase()}`)) bySummary.push(row);
  }
  return [...byName, ...bySummary];
}

// ---- read-only models (the Models Library under Program Files) ----------------------------

/** What the "This model is read-only" dialog says before `what` (say, "run this experiment"):
 *  why it can't go on, and what the copy does. */
export function readOnlyMessage(name: string, what: string): string {
  return `${name} is in a folder Logos can't write to: NetLogo installs its Models Library read-only. ` +
    `To ${what}, Logos saves the model first and keeps the settings and results beside it, so it needs a copy of its own.\n\n` +
    "Save a copy in a folder of yours, such as Documents. The copy opens in its place, with your changes; the library's model stays as it was.";
}

/** Where a copy is offered: the same file name in `dir` (the Documents folder), or beside the
 *  model when there is no such folder. */
export function copyPath(modelPath: string, dir: string | null): string {
  const name = modelPath.split(/[\\/]/).pop() ?? modelPath;
  if (!dir) return modelPath;
  const sep = dir.includes("\\") ? "\\" : "/";
  return `${dir.replace(/[\\/]+$/, "")}${sep}${name}`;
}

const norm = (p: string) => p.replace(/\\/g, "/").toLowerCase();

/** Copies made with Save As, by the copy's path: the model each was saved from. A walkthrough
 *  that opens a library model keeps the learner's copy of it open instead (`sameOrCopyOf`). */
export class CopyRegistry {
  private from = new Map<string, string>();
  record(copy: string, original: string) {
    if (norm(copy) === norm(original)) return;
    // A copy of a copy is still a copy of the first.
    this.from.set(norm(copy), this.origin(original));
  }
  /** The first model `path` was copied from, or `path` itself. */
  origin(path: string): string {
    return this.from.get(norm(path)) ?? path;
  }
  /** Whether `open` is `target` or a copy of it. */
  sameOrCopyOf(open: string | undefined, target: string): boolean {
    if (!open) return false;
    return norm(open) === norm(target) || norm(this.origin(open)) === norm(target);
  }
}

// ---- refused opens and failed writes --------------------------------------

/** Whether an error says the file system refused a write: the Models Library under Program
 *  Files, a read-only file or folder. Windows says "Access is denied (os error 5)", other
 *  systems "Permission denied (os error 13)" or "Read-only file system (os error 30)". */
export function isWriteDenied(text: string): boolean {
  return /access is denied|os error (5|13|30|19)\b|permission denied|read-only file ?system|read-only|readonly/i.test(text);
}

/** The line that tells a person whose write was refused that a copy can be edited: `hint` (the
 *  translated sentence) when `text` is a refused write (`isWriteDenied`), else nothing. */
export function saveCopyHint(text: string, hint: string): string {
  return isWriteDenied(text) ? hint : "";
}

/** The words of the "Save changes first?" question before another model opens. */
export function unsavedOpenMessage(current: string, next?: string): string {
  return `${current} has changes that are not saved.` + (next ? `\n\nSave them before ${next} opens? Without saving, they are lost.` : "\n\nSave them before it closes? Without saving, they are lost.");
}

/** What the toast says when an open does not go ahead: the model, then the reason. */
export function openRefusedMessage(name: string, reason: string): string {
  return `Didn't open ${name}: ${reason}`;
}

/** A host error without the operating system's code: "Access is denied. (os error 5)" reads "Access is denied." */
export const withoutOsCode = (text: string): string => text.replace(/\s*\(os error \d+\)/gi, "");

/** What the panel's error banner says: for a refused write, one plain sentence (the explanation follows it); else the host's words without the OS code. */
export function writeErrorWords(text: string): string {
  return isWriteDenied(text) ? "Logos could not write to this model's folder." : withoutOsCode(text);
}
