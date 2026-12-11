// Markdown for an assignment's instructions: an editor (the app's CodeMirror with a
// formatting toolbar and a live preview beside it, as the Info tab shows its text), the view
// that every page renders the instructions with, and the same HTML with its pictures inside it,
// for a report or a handout that travels. Pictures pasted, dropped or chosen are saved beside the
// model as the Info tab saves them (`<model> files/`, named by `file:` paths), so a package
// carries them.

import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { EditorState } from "@codemirror/state";
import { EditorView, keymap, drawSelection, highlightSpecialChars } from "@codemirror/view";
import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { HighlightStyle, StreamLanguage, syntaxHighlighting } from "@codemirror/language";
import { tags as t } from "@lezer/highlight";
import { errorText } from "../ipc";
import { open as openUrl } from "../links";
import { showToast } from "../state";
import { pastedMarkdown, pastedName } from "../info/markdown";
import { type Edit, heading, insertBlock, link, picturesIn, prefixLines, renderMarkdown, withPictures, wrap } from "./mdformat";

/** The host's address for a picture beside the model: a `data:` one. */
async function pictureAddress(id: number, src: string): Promise<string> {
  const shown = await invoke<{ mediaType: string; address: string | null }>("info_media", { id, src });
  if (!shown.address) throw new Error(`${src} isn't a picture`);
  return shown.address;
}

/** `md` as HTML with its pictures inside it, for a page that leaves the app (a report, a handout). */
export async function exportHtml(md: string, id: number): Promise<string> {
  const html = renderMarkdown(md);
  const addresses: Record<string, string> = {};
  for (const src of picturesIn(html)) {
    try { addresses[src] = await pictureAddress(id, src); } catch { /* left out: the picture is missing */ }
  }
  return withPictures(html, addresses);
}

/** An assignment's instructions, rendered: pictures from beside the model filled in, links to
 * the web opened in the system browser, and nothing else followed. */
export function MarkdownView({ md, id, class: cls }: { md: string; id: number; class?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const html = renderMarkdown(md);
  useEffect(() => {
    let live = true;
    for (const el of ref.current?.querySelectorAll<HTMLImageElement>("img[data-info-src]") ?? []) {
      const src = el.dataset.infoSrc!;
      pictureAddress(id, src).then((a) => { if (live) el.src = a; }, (e: unknown) => {
        if (!live) return;
        const note = document.createElement("span");
        note.className = "info-missing";
        note.textContent = `${el.alt || src}: ${(e as { message?: string })?.message ?? String(e)}`;
        el.replaceWith(note);
      });
    }
    return () => { live = false; };
  }, [html, id]);
  const onClick = (e: MouseEvent) => {
    const a = (e.target as HTMLElement).closest("a");
    const href = a?.getAttribute("href") ?? "";
    if (!a || href.startsWith("#")) return;
    e.preventDefault();
    openUrl(href);
  };
  return <div ref={ref} class={`info-render md-view${cls ? ` ${cls}` : ""}`} onClick={onClick} dangerouslySetInnerHTML={{ __html: html }} />;
}

/** Headings, emphasis, lists, links and code, for the editor's colors. */
const markdownMode = StreamLanguage.define<{ code: boolean }>({
  startState: () => ({ code: false }),
  token(stream, state) {
    if (stream.sol() && stream.match(/^```/)) { state.code = !state.code; stream.skipToEnd(); return "monospace"; }
    if (state.code) { stream.skipToEnd(); return "monospace"; }
    if (stream.sol() && stream.match(/^#{1,6} .*/)) return "heading";
    if (stream.sol() && stream.match(/^\s*([-*+]|\d+\.) /)) return "list";
    if (stream.match(/^\*\*[^*]+\*\*/) || stream.match(/^__[^_]+__/)) return "strong";
    if (stream.match(/^\*[^*\s][^*]*\*/) || stream.match(/^_[^_\s][^_]*_/)) return "emphasis";
    if (stream.match(/^!?\[[^\]]*\]\([^)]*\)/)) return "link";
    if (stream.match(/^`[^`]*`/)) return "monospace";
    stream.next();
    return null;
  },
});

const markdownHighlight = HighlightStyle.define([
  { tag: t.heading, color: "var(--syn-keyword)", fontWeight: "700" },
  { tag: t.strong, fontWeight: "700" },
  { tag: t.emphasis, fontStyle: "italic" },
  { tag: t.link, color: "var(--syn-string)" },
  { tag: t.monospace, color: "var(--syn-number)" },
  { tag: t.list, color: "var(--syn-procedure)" },
]);

const editorTheme = EditorView.theme({
  "&": { color: "var(--code-text)", backgroundColor: "var(--bg-input, transparent)", fontSize: "var(--code-font-size, 13px)", height: "100%" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { fontFamily: "var(--code-font)", lineHeight: "1.5", overflow: "auto" },
  ".cm-content": { padding: "8px 0", caretColor: "var(--code-text)" },
  ".cm-line": { padding: "0 10px" },
  ".cm-cursor": { borderLeftColor: "var(--code-text)" },
  "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection": { backgroundColor: "var(--selection) !important" },
});

/** Saves pictures given as files beside the model and returns their Markdown. */
async function savePictures(files: File[], id: number): Promise<string[]> {
  const out: string[] = [];
  for (const f of files) {
    const name = pastedName(f.name, f.type);
    try {
      const src = await invoke<string>("info_paste", new Uint8Array(await f.arrayBuffer()), {
        headers: { "logos-model": String(id), "logos-name": encodeURIComponent(name) },
      });
      out.push(pastedMarkdown(name, src));
    } catch (err) {
      showToast(`${name} wasn't added: ${errorText(err)}`);
    }
  }
  return out;
}

/** Markdown instructions: the toolbar (heading, bold, italic, lists, link, picture, and what the
 * caller adds, such as importing), the editor and a live preview beside it. `onChange` gets every
 * edit; the caller saves when it likes. */
export function MarkdownEditor({ value, onChange, id, label, extra, rows = 10 }: {
  value: string; onChange: (md: string) => void; id: number; label: string;
  extra?: preact.ComponentChildren; rows?: number;
}) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const change = useRef(onChange);
  change.current = onChange;
  useEffect(() => {
    const pictures = (files: File[], at: number) => {
      void savePictures(files, id).then((md) => {
        const v = view.current;
        if (!v || md.length === 0) return;
        apply((e) => insertBlock({ ...e, from: at, to: at }, md.join("\n\n")));
      });
    };
    const v = new EditorView({
      parent: host.current!,
      state: EditorState.create({
        doc: value,
        extensions: [
          history(), drawSelection(), highlightSpecialChars(), keymap.of([...defaultKeymap, ...historyKeymap]),
          markdownMode, syntaxHighlighting(markdownHighlight), editorTheme, EditorView.lineWrapping,
          EditorView.contentAttributes.of({ "aria-label": label, "aria-multiline": "true" }),
          EditorView.updateListener.of((u) => { if (u.docChanged) change.current(u.state.doc.toString()); }),
          EditorView.domEventHandlers({
            paste: (e, v) => {
              const files = [...(e.clipboardData?.files ?? [])];
              if (!files.length) return false;
              e.preventDefault();
              pictures(files, v.state.selection.main.from);
              return true;
            },
            drop: (e, v) => {
              const files = [...(e.dataTransfer?.files ?? [])];
              if (!files.length) return false;
              e.preventDefault();
              const at = v.posAtCoords({ x: e.clientX, y: e.clientY }) ?? v.state.selection.main.from;
              pictures(files, at);
              return true;
            },
          }),
        ],
      }),
    });
    view.current = v;
    return () => { v.destroy(); view.current = null; };
  }, [id]);
  // Text set from outside (an import, say) replaces the editor's.
  useEffect(() => {
    const v = view.current;
    if (v && v.state.doc.toString() !== value) v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: value } });
  }, [value]);
  const apply = (f: (e: Edit) => Edit) => {
    const v = view.current;
    if (!v) return;
    const sel = v.state.selection.main;
    const next = f({ text: v.state.doc.toString(), from: sel.from, to: sel.to });
    v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: next.text }, selection: { anchor: next.from, head: next.to } });
    v.focus();
  };
  const choosePicture = async () => {
    const path = await openDialog({ multiple: false, filters: [{ name: "Pictures (*.png, *.jpg, *.gif, *.svg, *.webp)", extensions: ["png", "jpg", "jpeg", "gif", "svg", "webp"] }] });
    if (typeof path !== "string") return;
    try {
      const md = await invoke<string>("assignment_add_picture", { id, path });
      apply((e) => insertBlock(e, md));
    } catch (er) { showToast(errorText(er)); }
  };
  const button = (text: string, title: string, run: () => void) =>
    <button type="button" class="btn small" title={title} aria-label={title} onMouseDown={(e) => e.preventDefault()} onClick={run}>{text}</button>;
  return (
    <div class="md-editor" aria-label={label}>
      <div class="md-toolbar" role="toolbar" aria-label={`Format ${label}`}>
        {button("H", "Heading", () => apply(heading))}
        {button("B", "Bold", () => apply((e) => wrap(e, "**", "bold")))}
        {button("I", "Italic", () => apply((e) => wrap(e, "_", "italic")))}
        {button("• List", "Bulleted list", () => apply((e) => prefixLines(e, "- ")))}
        {button("1. List", "Numbered list", () => apply((e) => prefixLines(e, "", true)))}
        {button("Link", "Link to a web page", () => apply(link))}
        {button("Picture…", "Add a picture (or paste or drop one in the text)", () => void choosePicture())}
        {extra}
      </div>
      <div class="md-panes" style={`height: ${rows * 1.5 + 1}em`} title="Drag the corner to make it taller">
        <div class="md-source" ref={host} />
        <MarkdownView md={value} id={id} class="md-preview" />
      </div>
    </div>
  );
}

/** The editor's state for a value saved elsewhere: what it shows, and when it changed. */
export function useDraft(saved: string): [string, (v: string) => void] {
  const [draft, setDraft] = useState(saved);
  useEffect(() => setDraft(saved), [saved]);
  return [draft, setDraft];
}
