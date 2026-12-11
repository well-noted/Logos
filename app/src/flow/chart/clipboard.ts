import { useEffect, useRef } from "preact/hooks";
import { showToast } from "../../state";
import { CLIP_TYPE, type Clip, clipMiddle, clipText, copyOf, pasteEdits, readClip } from "../clip";
import { looksLikeOutline } from "../outline";
import { GRID, snap } from "../types";
import { type S9 } from "./context";

/** The blocks last copied in any chart, with the text the clipboard was given for them: a paste
 * of that text pastes them, as the menu's Copy can't put their own type on the clipboard. */
let held: { clip: Clip; text: string } | null = null;
/** The last paste, so pasting the same copy again lands beside the one before. */
let lastPaste: { json: string; chart: string; n: number } | null = null;

/** Copying and pasting blocks between charts, through the page's clipboard events. */
export function useFlowClipboard(c: Pick<S9,
  "view" | "d" | "proposedBlock" | "selected" | "picked" | "setPicked" | "select" | "setImporting" | "setBlockMenu" | "host" | "middle" |
  "edit" | "freeIds" | "reshape" | "m">) {
  const {
    view, d, proposedBlock, selected, picked, setPicked, select, setImporting, setBlockMenu, host, middle, edit, freeIds, reshape, m
  } = c;
  /** Copies the picked blocks and notes, or the selected one, to paste into any chart; a cut
   * removes them, as one change Undo takes back. Returns the copy, or null when nothing is. */
  const copyBlocks = (cut: boolean): Clip | null => {
    setBlockMenu(null);
    if (!m || !d || !view) return null;
    const ids = (picked.length ? picked : selected ? [selected] : []).filter((id) => !proposedBlock(id));
    const clip = copyOf(d, ids, m.path, view.chart.name);
    if (!clip) return null;
    held = { clip, text: clipText(clip) };
    const n = clip.blocks.filter((b) => !b.container).length;
    const what = n === 1 ? `"${clip.blocks[0].name}"` : `${n} blocks`;
    if (cut) void reshape([{ op: "remove", ids: clip.blocks.map((b) => b.id) }], undefined, false, `Cut ${what}: Ctrl+V pastes into this chart or another. Undo puts ${n === 1 ? "it" : "them"} back.`);
    else showToast(`Copied ${what}: Ctrl+V pastes into this chart or another.`);
    return clip;
  };
  /** Copy from the menu: the clipboard gets the names, which a paste here recognizes. */
  const copyFromMenu = (cut: boolean) => {
    const clip = copyBlocks(cut);
    if (clip) void navigator.clipboard?.writeText(clipText(clip)).catch(() => {});
    host.current?.focus();
  };
  /** Pastes a copy into the chart shown, at the middle of the canvas (beside the blocks copied,
   * pasted into their own chart); the pasted blocks are picked, to move together. Text from
   * elsewhere becomes a note. */
  const pasteInto = async (clip: Clip | null, text: string) => {
    if (!m || !d || !view) return;
    const chart = `${m.path}|${view.chart.name}`;
    if (!clip) {
      const name = text.trim();
      if (!name) return;
      // A list of blocks and lines opens the box that adds it; any other text becomes a note.
      if (looksLikeOutline(text)) { setImporting(text); return; }
      const at = middle();
      const [id] = freeIds(1);
      if (await edit([{ op: "add", block: { id, kind: "note", name, x: at.x, y: at.y } }])) { setPicked([]); select(id); }
      host.current?.focus();
      return;
    }
    const json = JSON.stringify(clip);
    const n = lastPaste && lastPaste.json === json && lastPaste.chart === chart ? lastPaste.n + 1 : 1;
    lastPaste = { json, chart, n };
    const home = clip.model === m.path && clip.chart === view.chart.name;
    const from = clipMiddle(clip);
    const base = home ? from : middle();
    const off = (home ? n : n - 1) * 3 * GRID;
    const { edits, ids } = pasteEdits(clip, d, { dx: snap(base.x + off - from.x), dy: snap(base.y + off - from.y) }, clip.model === m.path);
    if (!edits.length) return;
    if (await edit(edits)) {
      const top = ids.filter((_, k) => !clip.blocks[k].container);
      if (top.length === 1) { setPicked([]); select(top[0]); } else { select(null); setPicked(top); }
    }
    host.current?.focus();
  };
  // The clipboard's own events: they carry the copy's type, and reach the page without asking.
  const clipboard = useRef({ copyBlocks, pasteInto });
  clipboard.current = { copyBlocks, pasteInto };
  useEffect(() => {
    // Anywhere in the shown Flowchart but a field, as the chart picker keeps the focus after a
    // switch to the chart to paste into; not with nothing focused, as when the window has just
    // come to the front, so a paste meant for another window doesn't land here.
    const here = () => {
      const a = document.activeElement, tab = host.current?.closest(".split");
      if (!a || !tab || !host.current!.getClientRects().length) return false;
      return tab.contains(a) && !a.closest("input, textarea, select, [contenteditable]");
    };
    const copy = (cut: boolean) => (e: ClipboardEvent) => {
      // Text picked on the page is copied as text.
      if (!here() || document.getSelection()?.isCollapsed === false) return;
      const clip = clipboard.current.copyBlocks(cut);
      if (!clip || !e.clipboardData) return;
      e.preventDefault();
      e.clipboardData.setData("text/plain", clipText(clip));
      e.clipboardData.setData(CLIP_TYPE, JSON.stringify(clip));
    };
    const paste = (e: ClipboardEvent) => {
      if (!here()) return;
      e.preventDefault();
      const text = e.clipboardData?.getData("text/plain") ?? "";
      const clip = readClip(e.clipboardData?.getData(CLIP_TYPE)) ?? (held && text === held.text ? held.clip : null);
      void clipboard.current.pasteInto(clip, text);
    };
    const onCopy = copy(false), onCut = copy(true);
    document.addEventListener("copy", onCopy);
    document.addEventListener("cut", onCut);
    document.addEventListener("paste", paste);
    return () => { document.removeEventListener("copy", onCopy); document.removeEventListener("cut", onCut); document.removeEventListener("paste", paste); };
  }, []);
  return { copyFromMenu };
}
