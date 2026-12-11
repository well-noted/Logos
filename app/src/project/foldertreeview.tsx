// The Files pane's read-only folder tree, and the document a file opens in. The listing comes a
// folder at a time from the host (`folder_list`), folders start closed, and nothing here writes.

import { signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { EditorState } from "@codemirror/state";
import { EditorView, lineNumbers } from "@codemirror/view";
import { syntaxHighlighting } from "@codemirror/language";
import { highlight } from "../editor/code";
import { Icon } from "../icons";
import { errorText } from "../ipc";
import { Classifier, languageNames, loadLanguageNames, modelNames, netlogoLanguage } from "../editor/netlogo";
import { model, openDoc, outline, showToast } from "../state";
import { formatSize } from "../notebook/tablogic";
import {
  type FileAction, type FolderListing, type TreeKey, actionFor, cutNote, extensionOf, fullPath, mediaSrc, rowLabel,
  treeKey, visibleRows,
} from "./foldertree";

/** The listings read so far and the folders left open, for one model. */
const tree = signal<{ id: number; listings: Map<string, FolderListing>; expanded: Set<string>; error: string | null }>(
  { id: -1, listings: new Map(), expanded: new Set(), error: null },
);

async function load(id: number, folder: string): Promise<void> {
  try {
    const l = await invoke<FolderListing>("folder_list", { id, path: folder });
    const t = tree.value;
    if (t.id !== id) return;
    const listings = new Map(t.listings);
    listings.set(folder, l);
    tree.value = { ...t, listings, error: null };
  } catch (e) {
    const t = tree.value;
    if (t.id === id) tree.value = { ...t, error: errorText(e) };
  }
}

function toggle(id: number, path: string, open: boolean) {
  const t = tree.value;
  if (t.id !== id) return;
  const expanded = new Set(t.expanded);
  if (open) expanded.add(path); else expanded.delete(path);
  tree.value = { ...t, expanded };
  if (open && !t.listings.has(path)) void load(id, path);
}

function openEntry(path: string, name: string) {
  const m = model.value;
  if (!m) return;
  const what: FileAction = actionFor(name);
  if (what === "notebook") openDoc({ id: `nb-${path}`, kind: "notebook", path });
  else if (what === "reveal") revealItemInDir(fullPath(m.path, path)).catch((e) => showToast(errorText(e)));
  else openDoc({ id: `file-${path}`, kind: "file", path, how: what });
}

/** The tree of the model's folder: folders open on a click or the arrow keys, a file opens in its view. */
export function FolderTree() {
  const m = model.value;
  const t = tree.value;
  const [at, setAt] = useState(0);
  const refs = useRef<(HTMLLIElement | null)[]>([]);

  useEffect(() => {
    if (!m) return;
    if (tree.value.id !== m.id) tree.value = { id: m.id, listings: new Map(), expanded: new Set(), error: null };
    void load(m.id, "");
    setAt(0);
  }, [m?.id]);

  if (!m || t.id !== m.id) return null;
  const rows = visibleRows(t.listings, t.expanded);
  const focusRow = (i: number) => { setAt(i); refs.current[i]?.focus(); };

  const onKey = (e: KeyboardEvent, i: number) => {
    const keys = ["ArrowDown", "ArrowUp", "ArrowRight", "ArrowLeft", "Home", "End", "Enter", " "];
    if (!keys.includes(e.key) || e.ctrlKey || e.metaKey || e.altKey) return;
    e.preventDefault();
    const row = rows[i];
    const mv = treeKey(rows, i, e.key as TreeKey);
    if (mv.toggle !== undefined) toggle(m.id, row.entry.path, mv.toggle);
    if (mv.activate) {
      if (row.entry.isDir) toggle(m.id, row.entry.path, !row.expanded); else openEntry(row.entry.path, row.entry.name);
    }
    if (mv.focus !== i) focusRow(mv.focus);
  };

  if (t.error && rows.length === 0) return <p class="empty-note err" role="alert">Logos couldn't list the folder: {t.error}</p>;
  if (rows.length === 0) return <p class="empty-note">{t.listings.has("") ? "Nothing in the model's folder." : "Reading the folder…"}</p>;

  return (
    <ul class="tree folder-tree" role="tree" aria-label="The model's folder">
      {rows.map((r, i) => (
        <li role="none" key={r.entry.path}>
          <div
            role="treeitem" tabIndex={i === Math.min(at, rows.length - 1) ? 0 : -1} aria-level={r.level}
            aria-expanded={r.entry.isDir ? r.expanded : undefined} aria-label={rowLabel(r)}
            class="folder-row" style={{ paddingInlineStart: `${6 + (r.level - 1) * 14}px` }}
            title={r.entry.isDir ? r.entry.path : `${r.entry.path}, ${formatSize(r.entry.size)}`}
            ref={(el) => { refs.current[i] = el as unknown as HTMLLIElement | null; }}
            onFocus={() => setAt(i)} onKeyDown={(e) => onKey(e, i)}
            onClick={() => {
              setAt(i);
              if (r.entry.isDir) toggle(m.id, r.entry.path, !r.expanded); else openEntry(r.entry.path, r.entry.name);
            }}
          >
            <span class="folder-mark" aria-hidden="true">{r.entry.isDir ? (r.expanded ? "▾" : "▸") : ""}</span>
            <span class={r.entry.isDir ? "folder-name dir" : "folder-name"}>{r.entry.name}{r.entry.isDir ? "/" : ""}</span>
            {!r.entry.isDir && <span class="folder-size muted">{formatSize(r.entry.size)}</span>}
            {r.loading && <span class="muted" role="status"> reading…</span>}
          </div>
          {r.cutAfter && <p class="empty-note" style={{ paddingInlineStart: `${6 + (r.level - 1) * 14}px`, margin: 0 }}>More files are in this folder than are listed.</p>}
        </li>
      ))}
    </ul>
  );
}

// ---- the document a file opens in -------------------------------------------------------------

interface TextView { text: string; size: number; truncated: boolean }

/** A file of the model's folder, read-only: its text, its picture, or its video. */
export function FileDoc({ path, how }: { path: string; how: "text" | "image" | "video" }) {
  const m = model.value;
  const host = useRef<HTMLDivElement>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [media, setMedia] = useState<string | null>(null);

  useEffect(() => {
    if (!m) return;
    let live = true;
    let view: EditorView | null = null;
    let blob: string | null = null;
    setError(null); setNote(null); setMedia(null);
    if (how === "text") {
      loadLanguageNames();
      invoke<TextView>("folder_read_text", { id: m.id, path }).then((t) => {
        if (!live || !host.current) return;
        if (t.truncated) setNote(cutNote(t.size, t.text.length));
        const nls = extensionOf(path) === "nls";
        view = new EditorView({
          parent: host.current,
          state: EditorState.create({
            doc: t.text,
            extensions: [
              lineNumbers(), EditorState.readOnly.of(true), EditorView.editable.of(false),
              ...(nls ? [netlogoLanguage(new Classifier(languageNames.value, modelNames(outline.value, []))), syntaxHighlighting(highlight)] : []),
              EditorView.theme({ "&": { height: "100%", color: "var(--code-text)", backgroundColor: "var(--code-bg)" },
                ".cm-gutters": { backgroundColor: "var(--code-bg)", color: "var(--code-gutter)", borderRight: "1px solid var(--border)" } }),
              EditorView.contentAttributes.of({ "aria-label": `Text of ${path}, read-only`, tabindex: "0" }),
            ],
          }),
        });
      }).catch((e) => { if (live) setError(errorText(e)); });
    } else {
      const src = mediaSrc(path);
      invoke<{ mediaType: string; address: string | null }>("info_media", { id: m.id, src }).then(async (s) => {
        if (s.address) return s.address;
        const bytes = await invoke<ArrayBuffer>("info_video", { id: m.id, src });
        blob = URL.createObjectURL(new Blob([bytes], { type: s.mediaType }));
        return blob;
      }).then((a) => { if (live) setMedia(a); }).catch((e) => { if (live) setError(errorText(e)); });
    }
    return () => { live = false; view?.destroy(); if (blob) URL.revokeObjectURL(blob); };
  }, [m?.id, path, how]);

  return (
    <div class="split">
      <div class="code-bar" role="toolbar" aria-label={path}>
        <Icon name="file" />
        <span class="mono">{path}</span>
        <span style="flex:1" />
        <span class="muted" style="font-size: 12px">Read-only.{note ? ` ${note}` : ""}</span>
      </div>
      {error ? <p class="err" style="padding: 12px" role="alert">{error}</p>
        : how === "text" ? <div class="code-host" ref={host} />
        : (
          <div class="doc-page" style="display: flex; justify-content: center; align-items: flex-start; padding: 16px; overflow: auto">
            {media === null ? <p class="muted">Reading…</p>
              : how === "image" ? <img src={media} alt={path} style="max-width: 100%; height: auto" />
              : <video src={media} controls aria-label={path} style="max-width: 100%" />}
          </div>
        )}
    </div>
  );
}
