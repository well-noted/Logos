// The Models Library, as NetLogo's own dialog shows it: the library's
// sections as a tree, a search box, and the chosen model's picture and description. It has two
// sources, each a top folder of the tree (crates/logos-app/src/library.rs):
// - Logos's own models, the showcase models Logos ships, always there. Opening one opens the
//   user's own copy of its folder in Documents, so the shipped model stays as it is.
// - NetLogo's Models Library, read at run time from the user's NetLogo install, nothing copied.
//   Without NetLogo, a note in its place says how to point Logos at an install.
// It is a dialog, so it works from the start page and over a model, in Classic and Modern
// alike, and on the native engine alone: it needs NetLogo's files, not NetLogo running.

import { signal } from "@preact/signals";
import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { message } from "@tauri-apps/plugin-dialog";
import { Icon } from "../icons";
import { errorText } from "../ipc";
import { isWeb, render } from "../info/markdown";
import { open as openUrl } from "../links";
import { chooseNetLogoFolder, engine, opening, openModel } from "../state";
import {
  type LibraryModel, type LibraryRow, LOGOS_ROOT, NETLOGO_ROOT, bothSources, libraryRows, searchLibrary, sourcePath,
} from "./librarylogic";

interface LibraryIndex { version: string; dir: string; sections: string[]; models: LibraryModel[] }
interface LogosLibrary { dir: string; categories: string[]; models: LibraryModel[] }
interface LibraryEntry { picture?: string | null; description: string; file: string; copy?: string | null; license?: string | null }

export const libraryOpen = signal(false);

/** A link in a description opens in the browser; the window never leaves the app. */
function followLink(e: MouseEvent) {
  const a = (e.target as HTMLElement).closest("a");
  if (!a) return;
  e.preventDefault();
  const href = a.getAttribute("href") ?? "";
  if (isWeb(href)) openUrl(href);
}

/** Opens the Models Library: Logos's own models, and NetLogo's when it is installed. */
export function openLibrary() { libraryOpen.value = true; }

/** NetLogo's library folder: the one the engine reports, else the chosen install's. */
function netlogoModelsDir(): string | null {
  const e = engine.value;
  if (e.hello?.modelsDir) return e.hello.modelsDir;
  return e.home ? `${e.home.replace(/[\\/]+$/, "")}/models` : null;
}

// What the dialog shows is kept while Logos runs, so it opens where it was left.
const expanded = signal<Set<string>>(new Set([LOGOS_ROOT, `${LOGOS_ROOT}/Showcase`, NETLOGO_ROOT, `${NETLOGO_ROOT}/Sample Models`]));
const chosen = signal<string | null>(null);
const query = signal("");
let indexOf: { dir: string; index: LibraryIndex } | null = null;
let logosOf: LogosLibrary | null | undefined;

/** The folder a path in the user's Documents is shown by: "Documents › Logos models › x". */
function shortPlace(path: string): string {
  const parts = path.split(/[\\/]/);
  const at = parts.lastIndexOf("Logos models");
  return at > 0 ? parts.slice(at - 1, -1).join(" › ") : parts.slice(0, -1).join("\\");
}

export function LibraryDialog() {
  const dir = netlogoModelsDir();
  const [index, setIndex] = useState<LibraryIndex | null>(indexOf && indexOf.dir === dir ? indexOf.index : null);
  const [logos, setLogos] = useState<LogosLibrary | null | undefined>(logosOf);
  const [error, setError] = useState<string | null>(null);
  const [logosError, setLogosError] = useState<string | null>(null);
  const [entry, setEntry] = useState<LibraryEntry | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!libraryOpen.value || !dir || (index && indexOf?.dir === dir)) return;
    setError(null);
    invoke<LibraryIndex>("library_index", { dir })
      .then((x) => { indexOf = { dir, index: x }; setIndex(x); })
      .catch((e) => setError(errorText(e)));
  }, [libraryOpen.value, dir]);
  useEffect(() => {
    if (!libraryOpen.value || logos !== undefined) return;
    invoke<LogosLibrary | null>("logos_library_index")
      .then((x) => { logosOf = x; setLogos(x); })
      .catch((e) => { setLogos(null); setLogosError(errorText(e)); });
  }, [libraryOpen.value]);
  useEffect(() => { if (libraryOpen.value) searchRef.current?.focus(); }, [libraryOpen.value]);
  const netlogo = dir && index && indexOf?.dir === dir ? index : null;
  const models = useMemo(() => bothSources(logos?.models, netlogo?.models), [logos, netlogo]);
  const path = chosen.value;
  const model = models.find((m) => m.path === path) ?? null;
  useEffect(() => {
    setEntry(null);
    // Read again each time the dialog opens: a copy made since changes what Open does.
    if (!model || !libraryOpen.value) return;
    let stale = false;
    const read = model.source === "logos"
      ? invoke<LibraryEntry>("logos_library_entry", { file: model.file })
      : dir ? invoke<LibraryEntry>("library_entry", { dir, path: sourcePath(model.path) }) : null;
    read?.then((e) => { if (!stale) setEntry(e); }).catch(() => {});
    return () => { stale = true; };
  }, [dir, model?.path, libraryOpen.value]);
  // The description's pictures are written as the Info tab reads them (`file:info/x.png`, bare
  // `info/x.png`), so each is asked of the host, which reads it from the model's folder.
  const descRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const root = descRef.current;
    if (!root || !entry || !model || model.source !== "logos") return;
    let live = true;
    for (const el of root.querySelectorAll<HTMLImageElement>("img[data-info-src]")) {
      const src = el.dataset.infoSrc!;
      invoke<{ address: string | null }>("logos_library_media", { file: model.file, src }).then((s) => {
        if (live && s.address) el.src = s.address;
      }, (e: unknown) => {
        if (!live) return;
        const note = document.createElement("span");
        note.className = "info-missing";
        note.textContent = `${el.getAttribute("alt") || src}: ${errorText(e)}`;
        el.replaceWith(note);
      });
    }
    return () => { live = false; };
  }, [entry, model?.file]);
  const q = query.value.trim();
  const rows: LibraryRow[] = useMemo(() => q ? searchLibrary(models, q) : libraryRows(models, expanded.value),
    [models, q, expanded.value]);
  // The chosen row stays in view as the arrow keys move it.
  useEffect(() => {
    listRef.current?.querySelector<HTMLElement>("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  }, [path, q]);
  if (!libraryOpen.value) return null;
  const close = () => { libraryOpen.value = false; };
  const busy = !!opening.value;
  const open = async (m: LibraryModel | null, fresh = false) => {
    if (!m || busy) return;
    if (m.source === "logos") {
      close();
      try {
        const copy = await invoke<string>("logos_library_copy", { file: m.file, fresh });
        await openModel(copy);
      } catch (e) {
        await message(errorText(e), { title: `Can't open ${m.name}`, kind: "error" });
      }
      return;
    }
    if (!dir) return;
    close();
    await openModel(`${dir.replace(/[\\/]+$/, "")}/${sourcePath(m.path)}`);
  };
  const toggle = (folder: string) => {
    const next = new Set(expanded.value);
    if (next.has(folder)) next.delete(folder); else next.add(folder);
    expanded.value = next;
  };
  const move = (by: number) => {
    const shown = rows.filter((r) => r.kind === "model");
    if (!shown.length) return;
    const at = shown.findIndex((r) => r.path === path);
    const next = shown[Math.max(0, Math.min(shown.length - 1, at < 0 ? 0 : at + by))];
    chosen.value = next.path;
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") { e.preventDefault(); close(); }
    else if (e.key === "ArrowDown") { e.preventDefault(); move(1); }
    else if (e.key === "ArrowUp") { e.preventDefault(); move(-1); }
    else if (e.key === "Enter" && model && !(e.target instanceof HTMLButtonElement)) { e.preventDefault(); void open(model); }
  };
  // NetLogo's library in its place in the tree when it can't be listed: not installed, still
  // being read, or unreadable.
  const netlogoNote = !dir ? (
    <div class="lib-note" data-tour="library.no-netlogo">
      <p>NetLogo's own Models Library appears here when NetLogo 7.0.4 is installed. Logos didn't find it on this computer.</p>
      <p>Install NetLogo 7.0.4 from <a href="https://ccl.northwestern.edu/netlogo/download.shtml" onClick={(e) => { e.preventDefault(); openUrl("https://ccl.northwestern.edu/netlogo/download.shtml"); }}>NetLogo's download page</a>, or, if it is installed in another folder, choose that folder.</p>
      <button class="btn small" onClick={() => void chooseNetLogoFolder()}>Choose NetLogo's folder…</button>
    </div>
  ) : error ? <p class="lib-note err">{error}</p>
    : !netlogo ? <p class="lib-note muted">Reading NetLogo's library…</p> : null;
  const netlogoFolder = netlogoNote && (
    <div role="group" aria-label={NETLOGO_ROOT}>
      <div class="lib-folder lib-static"><Icon name="chevronDown" /><span>{NETLOGO_ROOT}</span></div>
      {netlogoNote}
    </div>
  );
  const nothing = !logos && !dir;
  const count = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;
  const logosCount = logos ? new Set(logos.models.map((m) => m.file)).size : 0;
  const summaryLine = [
    logos ? `${count(logosCount, "model")} of Logos's own` : null,
    netlogo ? `${count(netlogo.models.length, "model")} from NetLogo ${netlogo.version}` : null,
  ].filter(Boolean).join(" and ");
  const from = model?.source === "logos" ? logos?.dir : model ? netlogo?.dir : null;
  return (
    <div class="overlay" onClick={close} onKeyDown={onKey}>
      <div class="settings library" role="dialog" aria-modal="true" aria-labelledby="library-h" onClick={(e) => e.stopPropagation()}>
        <header>
          <h2 id="library-h">Models Library</h2>
          <button class="icon-btn" aria-label="Close the Models Library" title="Close (Esc)" onClick={close}><Icon name="close" /></button>
        </header>
        {nothing && logos === undefined ? (
          <div class="body"><p class="muted">Reading the library…</p></div>
        ) : (
          <div class="library-split">
            <div class="library-side">
              <label class="library-search" data-tour="library.search">
                <Icon name="search" />
                <input ref={searchRef} type="search" placeholder="Search names and descriptions" aria-label="Search the Models Library"
                  value={query.value} onInput={(e) => { query.value = (e.target as HTMLInputElement).value; }} />
              </label>
              <div class="library-tree" role="tree" aria-label="Models" ref={listRef} data-tour="library.tree">
                {logosError && <p class="lib-note err">{logosError}</p>}
                {logos === undefined && !netlogo ? <p class="muted small" style="padding: 8px">Reading the library…</p>
                  : q && rows.length === 0 ? <p class="muted small" style="padding: 8px">No model's name or description has “{q}”.</p>
                  : rows.map((r) => r.kind === "folder" ? (
                    <button role="treeitem" aria-expanded={r.open} class="lib-folder" style={{ paddingInlineStart: `${6 + r.depth * 14}px` }}
                      onClick={() => toggle(r.path)}>
                      <Icon name={r.open ? "chevronDown" : "chevronRight"} /><span>{r.name}</span>
                    </button>
                  ) : (
                    <button role="treeitem" aria-selected={r.path === path} class="lib-model" style={{ paddingInlineStart: `${6 + r.depth * 14 + 18}px` }}
                      title={q ? r.path.replace(/\.nlogox$/, "").split("/").join(" › ") : undefined}
                      onClick={() => { chosen.value = r.path; }} onDblClick={() => void open(models.find((m) => m.path === r.path) ?? null)}>
                      <span>{r.name}</span>{q && r.detail && <span class="detail">{r.detail}</span>}
                    </button>
                  ))}
                {netlogoFolder}
              </div>
            </div>
            <div class="library-preview" data-tour="library.preview" aria-live="polite">
              {!model ? (
                <p class="muted">{summaryLine ? `${summaryLine}. Choose one to see its picture and what it is.` : ""}</p>
              ) : <>
                <div class="library-picture">
                  {entry?.picture ? <img src={entry.picture} alt={`${model.name}, as it looks running`} />
                    : <span class="muted small">{entry ? "No picture" : ""}</span>}
                </div>
                <h3>{model.name}</h3>
                <p class="muted small" style="margin-top: 0">{model.path.split("/").slice(0, -1).join(" › ")}</p>
                {model.source === "logos" && entry && (
                  <p class="lib-license small" data-tour="library.license">
                    {entry.license ? <>License: <strong>{entry.license}</strong></> : "License not stated"}
                  </p>
                )}
                {model.source === "logos" && entry && (
                  <p class="lib-copy small" data-tour="library.copy">
                    {entry.copy
                      ? <>Opens your copy in {shortPlace(entry.copy)}, with your changes. <button class="link-btn" disabled={busy} onClick={() => void open(model, true)}>Open a fresh copy</button></>
                      : "Opens as your own copy in Documents › Logos models, so the model that comes with Logos stays as it is."}
                  </p>
                )}
                {entry
                  ? <div class="library-description info-render" ref={descRef} onClick={followLink} dangerouslySetInnerHTML={{ __html: render(entry.description || model.summary) }} />
                  : <p>{model.summary}</p>}
              </>}
            </div>
          </div>
        )}
        <footer class="library-foot">
          <span class="muted small">{from ? `From ${from}` : ""}</span>
          <span class="spacer" />
          <button class="btn" onClick={close}>Cancel</button>
          <button class="btn primary" data-tour="library.open" disabled={!model || busy} onClick={() => void open(model)}>Open</button>
        </footer>
      </div>
    </div>
  );
}
