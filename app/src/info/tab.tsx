// The Info tab: the model's documentation as rendered Markdown, with an Edit
// toggle that shows the Markdown beside a live preview, as NetLogo does. A double-click on the
// text edits it too; Escape or a click outside the editor goes back to reading. Images and
// videos come from the host (markdown.ts, crates/logos-app/src/infomedia.rs). Images and
// files pasted into the editor are saved in a folder beside the model and named relative to
// it, so they go with the model.

import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { activeDoc, modelTab, model, outline, saveSettings, setInfo, settings, showToast } from "../state";
import { $t } from "../i18n";
import { INFO_VIEW_KEY, INFO_VIEWS, infoViewOf, isLeaveKey, previewDelay, shouldRefresh, showsEditor, showsPreview, syncedTop, syncsScroll, type InfoView } from "./preview";
import { revealOffset } from "../editor/code";
import { codeOffset, parseTarget, scrollPaneTo, TOP_ID } from "./jump";
import { Icon } from "../icons";
import { open as openUrl } from "../links";
import { isWeb, pastedMarkdown, pastedName, renderInfo } from "./markdown";
import { infoOrigins } from "./origin";
import { infoHtmlHints } from "./html";
import { CiteButton } from "../citation/citebutton";
import { CiteNotes, ImportReferences } from "../citation/infocitebar";
import { closeCites, toggleCite } from "../citation/infocite";

export { render, safeMarkdown } from "./markdown";

interface Shown { mediaType: string; address: string | null }

/** What the host gave for each image and video, so typing in the editor doesn't read them
 * again; emptied when editing ends, so a changed file is read once more. */
const media = new Map<string, Promise<string>>();

function address(id: number, src: string): Promise<string> {
  const key = `${id}\n${src}`;
  let p = media.get(key);
  if (!p) {
    p = invoke<Shown>("info_media", { id, src }).then(async (s) => {
      if (s.address) return s.address;
      const bytes = await invoke<ArrayBuffer>("info_video", { id, src });
      return URL.createObjectURL(new Blob([bytes], { type: s.mediaType }));
    });
    media.set(key, p);
  }
  return p;
}

/** Rendered Info text, with its images and videos filled in and web links opened in the browser.
 * A web image or video the user didn't bring is a placeholder until "Load images" (origin.ts). */
function Rendered({ md, id, tag, onDblClick, extra }: { md: string; id: number; tag: "article" | "div"; onDblClick?: () => void; extra?: Record<string, unknown> }) {
  const ref = useRef<HTMLElement>(null);
  const [loads, setLoads] = useState(0);
  // Drawn again only when the text (or what the user has allowed to load) changes, not each time
  // the tab draws while someone types.
  const html = useMemo(() => renderInfo(md, (src) => infoOrigins.allows(id, src)), [md, id, loads]);
  useEffect(() => {
    let live = true;
    for (const el of ref.current?.querySelectorAll<HTMLImageElement | HTMLVideoElement>("[data-info-src]") ?? []) {
      const src = el.dataset.infoSrc!;
      const still = el instanceof HTMLVideoElement ? el.dataset.infoPoster : undefined;
      if (el instanceof HTMLVideoElement && still) {
        // A picture titled `video:` (markdown.ts): the still is the poster, the video plays in
        // its place, and when the video can't be read the still shows, as NetLogo shows it.
        address(id, still).then((url) => { if (live && el.isConnected) el.poster = url; }, () => {});
        address(id, src).then((url) => { if (live) el.src = url; }, () => {
          if (!live || !el.isConnected) return;
          const img = document.createElement("img");
          img.dataset.infoSrc = still;
          img.alt = el.getAttribute("aria-label") ?? "";
          el.replaceWith(img);
          address(id, still).then((u) => { if (live) img.src = u; }, () => {});
        });
        continue;
      }
      address(id, src).then((url) => {
        if (!live) return;
        if (url.startsWith("blob:") && el instanceof HTMLImageElement) {
          // A bundled video, written as an image.
          const v = document.createElement("video");
          v.controls = true;
          v.src = url;
          v.setAttribute("aria-label", el.alt);
          el.replaceWith(v);
        } else {
          el.src = url;
        }
      }, (e: unknown) => {
        if (!live) return;
        const note = document.createElement("span");
        note.className = "info-missing";
        const why = (e as { message?: string })?.message ?? String(e);
        note.textContent = `${el.getAttribute("alt") || el.getAttribute("aria-label") || src}: ${why}`;
        el.replaceWith(note);
      });
    }
    // One on the web that doesn't load (a video's page rather than its file, say) becomes a
    // link that opens in the browser.
    for (const el of ref.current?.querySelectorAll<HTMLImageElement | HTMLVideoElement>("[data-info-web]") ?? []) {
      const failed = () => {
        if (!live || !el.isConnected) return;
        const a = document.createElement("a");
        a.href = el.getAttribute("src") ?? "";
        a.className = "info-weblink";
        a.title = "Opens in the browser";
        a.textContent = el.dataset.infoWeb || a.href;
        el.replaceWith(a);
      };
      el.addEventListener("error", failed);
      if (el instanceof HTMLImageElement && el.complete && el.naturalWidth === 0) failed();
    }
    return () => { live = false; };
  }, [html, id, loads]);
  // The contents block marks the section on show (aria-current) as the text scrolls.
  useEffect(() => markCurrentSection(ref.current), [html]);
  const onClick = (e: MouseEvent) => {
    if ((e.target as HTMLElement).closest("[data-info-load]")) {
      e.preventDefault();
      infoOrigins.loadAll(id, md);
      setLoads(loads + 1);
      return;
    }
    const cite = (e.target as HTMLElement).closest<HTMLElement>("[data-info-cite]");
    if (cite) { e.preventDefault(); toggleCite(cite); return; }
    const jump = (e.target as HTMLElement).closest<HTMLElement>("[data-info-jump]");
    if (jump) {
      e.preventDefault();
      follow(jump.dataset.infoJump ?? "", ref.current);
      return;
    }
    const a = (e.target as HTMLElement).closest("a");
    const href = a?.getAttribute("href") ?? "";
    if (!a || href.startsWith("#")) return;
    // The app's window never leaves the app: web pages open in the browser.
    e.preventDefault();
    if (isWeb(href)) openUrl(href);
    else if (href.startsWith("file:")) {
      invoke("info_open", { id, src: href }).catch((err: { message?: string }) => showToast(err?.message ?? String(err)));
    }
  };
  const Tag = tag;
  return <Tag ref={ref as never} class="info-render" style={tag === "div" ? "overflow:auto" : undefined} {...extra}
    onClick={onClick} onDblClick={onDblClick}
    onKeyDown={(e: KeyboardEvent) => { if (e.key === "Escape" && ref.current && closeCites(ref.current)) e.stopPropagation(); }}
    dangerouslySetInnerHTML={{ __html: html }} />;
}

/** The element of the Info text that scrolls: the reading pane, or the preview beside the editor. */
function infoPane(root: HTMLElement): HTMLElement {
  for (let e: HTMLElement | null = root; e; e = e.parentElement) {
    if (e.scrollHeight > e.clientHeight && /auto|scroll/.test(getComputedStyle(e).overflowY)) return e;
    if (e.classList.contains("info-host")) return e;
  }
  return root;
}

/** The window itself never scrolls (its overflow is hidden), but a script can still push it, and a
 * pushed window takes the tab strip off the screen. Anything that scrolls an element near it puts it back. */
function holdWindow() {
  const w = document.scrollingElement;
  if (w && w.scrollTop !== 0) w.scrollTop = 0;
  if (document.body.scrollTop !== 0) document.body.scrollTop = 0;
}

const reduced = () => typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Goes where a jump link points (jump.ts): a heading in this text, another tab, or a
 * place in the code. A target that names nothing does nothing. Only the Info pane scrolls. */
function follow(target: string, root: HTMLElement | null) {
  const to = parseTarget(target);
  if (!to) return;
  if (to.kind === "heading") {
    if (!root) return;
    const pane = infoPane(root);
    const el = root.querySelector<HTMLElement>(`[id="${to.id}"]`);
    const behavior = reduced() ? "auto" : "smooth";
    if (el) scrollPaneTo(pane, el, behavior);
    else if (to.id === TOP_ID) pane.scrollTo({ top: 0, behavior });
    holdWindow();
  } else if (to.kind === "tab") {
    activeDoc.value = "model";
    modelTab.value = to.tab;
  } else {
    const at = codeOffset(to.name, outline.value);
    if (at === null) { showToast(`The Code tab has no "${to.name}".`); return; }
    activeDoc.value = "model";
    modelTab.value = "code";
    setTimeout(() => { revealOffset(at); holdWindow(); }, 30);
  }
}

/** Sets `aria-current="location"` on the contents link of the section nearest the top of the pane.
 * Returns what stops it. */
function markCurrentSection(root: HTMLElement | null): (() => void) | void {
  const links = [...(root?.querySelectorAll<HTMLElement>(".info-toc a[data-info-jump]") ?? [])];
  if (!root || !links.length || typeof IntersectionObserver !== "function") return;
  const pairs: [HTMLElement, HTMLElement][] = [];
  for (const a of links) {
    const to = parseTarget(a.dataset.infoJump ?? "");
    const h = to?.kind === "heading" ? root.querySelector<HTMLElement>(`[id="${to.id}"]`) : null;
    if (h) pairs.push([a, h]);
  }
  if (!pairs.length) return;
  const seen = new Set<HTMLElement>();
  const show = (cur: HTMLElement | undefined) => {
    for (const [a] of pairs) { if (a === cur) a.setAttribute("aria-current", "location"); else a.removeAttribute("aria-current"); }
  };
  const io = new IntersectionObserver((entries) => {
    for (const e of entries) { if (e.isIntersecting) seen.add(e.target as HTMLElement); else seen.delete(e.target as HTMLElement); }
    // The first heading in the top part of the pane; with none there, the last one scrolled past.
    const top = pairs.find(([, h]) => seen.has(h));
    if (top) show(top[0]);
    else {
      const above = pairs.filter(([, h]) => h.getBoundingClientRect().top < (root.getBoundingClientRect().top + 1));
      if (above.length) show(above[above.length - 1][0]);
    }
  }, { root: infoPane(root), rootMargin: "0px 0px -70% 0px" });
  for (const [, h] of pairs) io.observe(h);
  return () => io.disconnect();
}

/** Saves the files pasted into the editor beside the model and puts their Markdown where the
 * text cursor is; pasted text is left to the editor. */
async function paste(e: ClipboardEvent, id: number) {
  const files = [...(e.clipboardData?.files ?? [])];
  if (!files.length) return;
  e.preventDefault();
  const ta = e.currentTarget as HTMLTextAreaElement;
  const [start, end] = [ta.selectionStart, ta.selectionEnd];
  const added: string[] = [];
  for (const f of files) {
    const name = pastedName(f.name, f.type);
    try {
      const src = await invoke<string>("info_paste", new Uint8Array(await f.arrayBuffer()), {
        headers: { "logos-model": String(id), "logos-name": encodeURIComponent(name) },
      });
      added.push(pastedMarkdown(name, src));
    } catch (err) {
      showToast(`${name} wasn't pasted: ${(err as { message?: string })?.message ?? String(err)}`);
    }
  }
  if (!added.length) return;
  const text = ta.value;
  const insert = added.join("\n\n");
  setInfo(text.slice(0, start) + insert + text.slice(end));
  const at = start + insert.length;
  requestAnimationFrame(() => { ta.focus(); ta.setSelectionRange(at, at); });
}

/** The words on the three view buttons. */
const viewLabel = (v: InfoView) =>
  v === "editor" ? $t("info.view.editor") : v === "split" ? $t("info.view.split") : $t("info.view.preview");

export function InfoTab() {
  const m = model.value;
  const info = m?.info ?? "";
  const id = m?.id ?? -1;
  const [editing, setEditing] = useState(false);
  const view = infoViewOf(settings.value[INFO_VIEW_KEY]);
  // What the preview shows: the text as of the last pause in typing (preview.ts).
  const [shown, setShown] = useState(info);
  const editor = useRef<HTMLDivElement>(null);
  const bar = useRef<HTMLDivElement>(null);
  const composing = useRef(false);
  const latest = useRef(info);
  latest.current = info;
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const clear = () => { if (timer.current !== undefined) clearTimeout(timer.current); timer.current = undefined; };
  const flush = () => { clear(); setShown(latest.current); };
  const stop = () => { clear(); composing.current = false; setEditing(false); media.clear(); };
  const chooseView = (v: InfoView) => {
    if (v !== view) void saveSettings({ [INFO_VIEW_KEY]: v }).catch(() => {});
  };
  // Entering edit, changing the view or switching models shows the current text at once.
  useEffect(flush, [editing, view, id]);
  useEffect(() => clear, []);
  // Typing waits for a pause; an input method's composition waits for its end.
  useEffect(() => {
    if (!editing || !showsPreview(view) || !shouldRefresh(composing.current, shown, info)) return;
    clear();
    timer.current = setTimeout(flush, previewDelay(info.length));
    return clear;
  }, [info]);
  /** The preview goes to the same fraction of its height as the editor (only beside it). */
  const follow = () => {
    const ta = editor.current?.querySelector("textarea");
    const pane = editor.current?.querySelector<HTMLElement>(".info-render");
    if (!ta || !pane || !syncsScroll(view)) return;
    pane.scrollTop = syncedTop(ta.scrollTop, ta.scrollHeight - ta.clientHeight, pane.scrollHeight - pane.clientHeight);
  };
  // The preview's height changes when it is drawn again.
  useEffect(() => { if (editing) requestAnimationFrame(follow); }, [shown]);
  useEffect(() => {
    if (!editing) return;
    editor.current?.querySelector("textarea")?.focus();
    // A click outside the editor and its toolbar goes back to reading.
    const down = (e: PointerEvent) => {
      const t = e.target as Node;
      if (!editor.current?.contains(t) && !bar.current?.contains(t)) stop();
    };
    document.addEventListener("pointerdown", down, true);
    return () => document.removeEventListener("pointerdown", down, true);
  }, [editing]);
  if (!m) return null;
  const hints = infoHtmlHints(m.info);
  return (
    <div class="split">
      <div class="code-bar" role="toolbar" aria-label="Info" ref={bar}>
        <button class="btn small" aria-pressed={editing} onClick={() => (editing ? stop() : setEditing(true))}
          title={editing ? "Back to reading (Escape, or click outside the editor)" : "Edit the Info text (or double-click it)"}>
          <Icon name="edit" /> {editing ? "Done" : "Edit"}
        </button>
        {editing && (
          <div class="info-views" role="group" aria-label={$t("info.view.label")}>
            {INFO_VIEWS.map((v) => (
              <button key={v} type="button" class="btn small" aria-pressed={view === v} onClick={() => chooseView(v)}>{viewLabel(v)}</button>
            ))}
          </div>
        )}
        <CiteButton />
        <ImportReferences />
      </div>
      <CiteNotes />
      {hints.length > 0 && (
        <div class="info-hints" role="note" aria-label="Notes on how NetLogo will show this Info">
          <b>NetLogo will show this differently:</b>
          <ul>{hints.map((h) => <li key={h}>{h}</li>)}</ul>
        </div>
      )}
      <div class="info-host">
        {editing ? (
          <div class="info-edit" data-view={view} ref={editor}
            onKeyDown={(e) => { if (isLeaveKey(e.key, e.isComposing, e.keyCode) && !e.defaultPrevented) { e.preventDefault(); stop(); } }}>
            {showsEditor(view) && (
              <textarea aria-label="Info text (Markdown)" value={m.info}
                onInput={(e) => setInfo((e.target as HTMLTextAreaElement).value)}
                onCompositionStart={() => { composing.current = true; }}
                onCompositionEnd={(e) => { composing.current = false; latest.current = (e.target as HTMLTextAreaElement).value; flush(); }}
                onScroll={follow}
                onPaste={(e) => void paste(e, m.id)} />
            )}
            {showsPreview(view) && (
              shown.trim() ? (
                <Rendered md={shown} id={m.id} tag="div"
                  extra={{ role: "region", "aria-label": $t("info.preview.label"), "aria-live": "off", tabIndex: 0 }} />
              ) : (
                <p class="empty-note info-render" role="region" aria-label={$t("info.preview.label")} aria-live="off" tabIndex={0}>{$t("info.preview.empty")}</p>
              )
            )}
          </div>
        ) : m.info.trim() ? (
          <Rendered md={m.info} id={m.id} tag="article" onDblClick={() => setEditing(true)} />
        ) : (
          <p class="empty-note" onDblClick={() => setEditing(true)}>This model has no Info text yet. Press Edit, or double-click here, to write some.</p>
        )}
      </div>
    </div>
  );
}
