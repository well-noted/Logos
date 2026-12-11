// What a Save As keeps of the open tabs. Save As reopens the model under a new id, so without this
// every tool tab would close and the draft typed into it would be lost. Kept apart from the
// components so the tests can run it.

/** The tabs that read files kept in the model's own project (experiments, presets, the parts
 *  of an assignment). Save As to another folder starts a new project there, so these tabs may
 *  point at something the copy does not have. */
const PROJECT_KINDS = new Set(["experiment", "sweep", "preset", "part", "assignment", "dashboard", "calllog"]);

/** The tabs bound to a file beside the model by its full path (an .nls include, a data file, a notebook). Save As
 *  copies none of these, so after a Save As to another folder they would still edit the original's files. */
const FILE_KINDS = new Set(["nls", "data", "notebook"]);

interface TabLike { id: string; kind: string }

/** The folder part of a path, either separator; "" when there is none. */
export function folderOf(path: string): string {
  const i = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return i < 0 ? "" : path.slice(0, i).toLowerCase().split("\\").join("/");
}

/** The tabs, active tab and side tab to show after Save As from `oldPath` to `newPath`: every
 *  tab stays, except that project-bound and file-bound ones go when the copy lands in another folder.
 *  `active` and `side` fall back to the model's own tab when their tab went. */
export function afterSaveAs<T extends TabLike>(
  docs: T[], active: string, side: string | null, oldPath: string, newPath: string,
): { docs: T[]; active: string; side: string | null } {
  const sameFolder = folderOf(oldPath) === folderOf(newPath);
  const kept = docs.filter((d) => sameFolder || !(PROJECT_KINDS.has(d.kind) || FILE_KINDS.has(d.kind)));
  const has = (id: string | null) => !!id && kept.some((d) => d.id === id);
  return { docs: kept, active: has(active) ? active : "model", side: has(side) ? side : null };
}

/** Unsent edits in a tool tab, by model id: they move to the new id when Save As gives the model
 *  one, so the tab still shows what was typed. */
export class DraftStore<D> {
  private byModel = new Map<number, D>();
  get(id: number): D | undefined { return this.byModel.get(id); }
  set(id: number, draft: D): void { this.byModel.set(id, draft); }
  forget(id: number): void { this.byModel.delete(id); }
  /** The draft of model `from` now belongs to model `to`. */
  rekey(from: number, to: number): void {
    if (from === to) return;
    const d = this.byModel.get(from);
    this.byModel.delete(from);
    if (d !== undefined) this.byModel.set(to, d);
  }
}
