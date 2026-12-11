// The Files pane's read-only folder tree: what a click on a file does, the rows a tree shows from
// the folders listed so far, and the keys that move around it (the WAI-ARIA tree pattern).
// No window or host in here, so node tests run it.

/** One entry of a folder, as `folder_list` gives it. */
export interface FolderEntry {
  name: string;
  /** Relative to the model's folder, with `/`. */
  path: string;
  isDir: boolean;
  size: number;
  modifiedMs: number | null;
}

export interface FolderListing {
  path: string;
  entries: FolderEntry[];
  /** The folder held more entries than the host lists. */
  truncated: boolean;
}

export type FileAction = "notebook" | "text" | "image" | "video" | "reveal";

const TEXT = new Set(["csv", "tsv", "toml", "md", "nls", "txt", "py", "json", "yaml", "yml", "nlogo", "nlogox", "lgw", "cfg", "ini", "log", "r", "rs", "html", "css", "js", "xml"]);
const IMAGE = new Set(["png", "jpg", "jpeg", "gif", "svg", "webp", "bmp"]);
const VIDEO = new Set(["mp4", "m4v", "webm", "mov", "ogv"]);

export function extensionOf(name: string): string {
  const i = name.lastIndexOf(".");
  return i > 0 ? name.slice(i + 1).toLowerCase() : "";
}

/** What opening a file does: a notebook in the Notebooks view, text in the read-only text view,
 * a picture or video in its view, anything else is shown in the system's file manager. */
export function actionFor(name: string): FileAction {
  const e = extensionOf(name);
  if (e === "ipynb") return "notebook";
  if (TEXT.has(e)) return "text";
  if (IMAGE.has(e)) return "image";
  if (VIDEO.has(e)) return "video";
  return "reveal";
}

/** A row of the tree as shown: an entry, how deep it is, and whether it is open. */
export interface TreeRow {
  entry: FolderEntry;
  /** 1 for the model's folder's own entries (the `aria-level`). */
  level: number;
  expanded: boolean;
  /** A folder that is open but whose listing hasn't come yet. */
  loading: boolean;
  /** The listing was cut (too many entries); shown as a note after the last entry of that folder. */
  cutAfter: boolean;
}

/** The rows to show: the model's folder's entries, and under each open folder its own entries,
 * as far as they have been listed. Folders are open only when named in `expanded`. */
export function visibleRows(listings: ReadonlyMap<string, FolderListing>, expanded: ReadonlySet<string>): TreeRow[] {
  const rows: TreeRow[] = [];
  const walk = (folder: string, level: number) => {
    const l = listings.get(folder);
    if (!l) return;
    l.entries.forEach((entry, i) => {
      const open = entry.isDir && expanded.has(entry.path);
      rows.push({
        entry, level, expanded: open,
        loading: open && !listings.has(entry.path),
        cutAfter: l.truncated && i === l.entries.length - 1 && !(open && listings.has(entry.path)),
      });
      if (open) walk(entry.path, level + 1);
    });
  };
  walk("", 1);
  return rows;
}

export type TreeKey = "ArrowDown" | "ArrowUp" | "ArrowRight" | "ArrowLeft" | "Home" | "End" | "Enter" | " ";

export interface TreeMove {
  /** The row to focus next. */
  focus: number;
  /** Open (true) or close (false) the folder of the row that had the key. */
  toggle?: boolean;
  /** Activate the row that had the key (open a file, or toggle a folder). */
  activate?: boolean;
}

/** What a key does on row `at`: the arrow keys, Home and End move; Right opens a closed folder or
 * steps into an open one, Left closes an open folder or steps out to its folder; Enter and Space
 * activate. */
export function treeKey(rows: readonly TreeRow[], at: number, key: TreeKey): TreeMove {
  if (rows.length === 0) return { focus: 0 };
  const here = rows[Math.max(0, Math.min(at, rows.length - 1))];
  const i = rows.indexOf(here);
  switch (key) {
    case "ArrowDown": return { focus: Math.min(i + 1, rows.length - 1) };
    case "ArrowUp": return { focus: Math.max(i - 1, 0) };
    case "Home": return { focus: 0 };
    case "End": return { focus: rows.length - 1 };
    case "ArrowRight":
      if (!here.entry.isDir) return { focus: i };
      if (!here.expanded) return { focus: i, toggle: true };
      return { focus: Math.min(i + 1, rows.length - 1) };
    case "ArrowLeft": {
      if (here.entry.isDir && here.expanded) return { focus: i, toggle: false };
      for (let j = i - 1; j >= 0; j--) if (rows[j].level < here.level) return { focus: j };
      return { focus: i };
    }
    case "Enter":
    case " ": return { focus: i, activate: true };
  }
}

/** The text a screen reader says for a row: kind, name, and for a folder whether it is open. */
export function rowLabel(r: TreeRow): string {
  if (r.entry.isDir) return `${r.entry.name}, folder, ${r.expanded ? "open" : "closed"}`;
  return r.entry.name;
}

/** The note under a text file that was cut. */
export function cutNote(size: number, shown: number): string {
  const kb = (n: number) => (n >= 1024 * 1024 ? `${(n / 1024 / 1024).toFixed(1)} MB` : `${Math.round(n / 1024)} KB`);
  return `Showing the first ${kb(shown)} of ${kb(size)}. The rest is in the file.`;
}

/** The address of a file for the media commands (`info_media`, `info_video`): a path beside the model. */
export function mediaSrc(path: string): string {
  return `file:${encodeURI(path)}`;
}

/** The folder that holds a model file, from its path (either kind of separator). */
export function folderOf(modelPath: string): string {
  const i = Math.max(modelPath.lastIndexOf("/"), modelPath.lastIndexOf("\\"));
  return i < 0 ? "." : modelPath.slice(0, i);
}

/** A path inside the model's folder as a full path, with the model path's own separator. */
export function fullPath(modelPath: string, rel: string): string {
  const sep = modelPath.includes("\\") ? "\\" : "/";
  return `${folderOf(modelPath)}${sep}${rel.split("/").join(sep)}`;
}
