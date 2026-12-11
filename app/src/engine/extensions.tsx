// Extensions: NetLogo extensions from NetLogo's own list, installed with
// a click into the user's NetLogo folder or the model's folder, and Logos IDE extensions
// (`logos-ext.toml`) that add analysis templates, code snippets and commands.

import { computed, signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { confirmDialog } from "../shell/dialog";
import { Icon } from "../icons";
import { errorText } from "../ipc";
import { open as openUrl } from "../links";
import { resetCatalog, pendingAnalysis } from "../notebook/analysis";
import { insertAtCursor } from "../editor/code";
import type { Command } from "../commands";
import { activeDoc, addActivity, docs, model, modelTab, saveSettings, settings, showToast } from "../state";
import { $t } from "../i18n";

export const extensionsOpen = signal(false);

// ---- NetLogo extensions ----------------------------------------------------------------------

type Place = "bundled" | "netlogo" | "user" | "model";

interface CatalogEntry {
  name: string; codeName: string; shortDescription: string; longDescription: string;
  version: string; homepage: string; minNetlogoVersion: string | null;
}
interface Found { place: Place; path: string; version: string | null }
interface NetLogoExtension { codeName: string; entry: CatalogEntry | null; found: Found[]; usedByModel: boolean }
interface NetLogoExtensions {
  extensions: NetLogoExtension[]; source: "online" | "saved" | "none"; error: string | null;
  userDir: string | null; modelDir: string | null; netlogoHome: string | null;
}

const PLACE_TEXT: Record<Place, string> = {
  bundled: "comes with NetLogo", netlogo: "in NetLogo's folder", user: "in your NetLogo folder", model: "in the model's folder",
};

/** Compares dotted version numbers; text parts compare as text. */
function newer(a: string, b: string): boolean {
  const pa = a.split("."), pb = b.split(".");
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const x = pa[i] ?? "0", y = pb[i] ?? "0";
    const nx = Number(x), ny = Number(y);
    if (!Number.isNaN(nx) && !Number.isNaN(ny)) { if (nx !== ny) return nx > ny; }
    else if (x !== y) return x > y;
  }
  return false;
}

function NetLogoTab() {
  const m = model.value;
  const [view, setView] = useState<NetLogoExtensions | null>(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState<string | null>(null);
  const [status, setStatus] = useState<{ text: string; error?: boolean } | null>(null);
  const [place, setPlace] = useState<"user" | "model">("user");
  const [q, setQ] = useState("");

  const load = (refresh: boolean) => {
    setLoading(true);
    invoke<NetLogoExtensions>("netlogo_extensions", { id: m?.id ?? null, refresh })
      .then(setView)
      .catch((e) => setStatus({ text: errorText(e), error: true }))
      .finally(() => setLoading(false));
  };
  useEffect(() => load(false), [m?.id]);

  const act = async (x: NetLogoExtension, what: "install" | "remove", where: "user" | "model") => {
    const label = x.entry?.name ?? x.codeName;
    if (what === "remove") {
      const r = await confirmDialog({
        title: `Remove ${label}?`,
        message: `This deletes the folder ${x.found.find((f) => f.place === where)?.path ?? ""}. Models that use ${x.codeName} won't open until it is installed again.`,
        okLabel: "Remove",
      });
      if (!r.ok) return;
    }
    setBusy(x.codeName);
    setStatus({ text: what === "install" ? `Downloading ${label} ${x.entry?.version ?? ""}…` : `Removing ${label}…` });
    try {
      const v = await invoke<NetLogoExtensions>(what === "install" ? "netlogo_extension_install" : "netlogo_extension_remove",
        { id: m?.id ?? null, code: x.codeName, place: where });
      setView(v);
      const text = what === "install"
        ? `Installed ${label} ${x.entry?.version ?? ""} ${where === "user" ? "in your NetLogo folder" : "in the model's folder"}.${m ? " Apply the code (Ctrl+Shift+Enter) to load it in the open model." : ""}`
        : `Removed ${label}.`;
      setStatus({ text });
      addActivity(text);
    } catch (e) {
      setStatus({ text: errorText(e), error: true });
    } finally {
      setBusy(null);
    }
  };

  if (!view) return <div class="ext-body"><p class="muted" role="status">{loading ? "Reading NetLogo's list of extensions…" : status?.text}</p></div>;

  const words = q.toLowerCase().split(/\s+/).filter(Boolean);
  const matches = (x: NetLogoExtension) => words.every((w) =>
    `${x.codeName} ${x.entry?.name ?? ""} ${x.entry?.shortDescription ?? ""}`.toLowerCase().includes(w));
  const used = view.extensions.filter((x) => x.usedByModel);
  const target = place === "model" && view.modelDir ? "model" : "user";

  const row = (x: NetLogoExtension) => {
    const e = x.entry;
    const here = x.found.find((f) => f.place === target);
    const user = x.found.find((f) => f.place === "user");
    const update = e && user?.version && newer(e.version, user.version);
    return (
      <li class="ext-row">
        <div class="ext-main">
          <div class="ext-title">
            <strong>{e?.name ?? x.codeName}</strong>
            <span class="mono muted">{x.codeName}{e ? ` ${e.version}` : ""}</span>
            {x.usedByModel && <span class="ext-tag">used by this model</span>}
          </div>
          {e?.shortDescription && <div class="ext-desc">{e.shortDescription}</div>}
          <div class="ext-where">
            {x.found.length === 0
              ? <span class={x.usedByModel ? "err" : "muted"}>Not installed{x.usedByModel ? ": the model can't run until it is" : ""}</span>
              : x.found.map((f, i) => (
                <span title={f.path}>{i > 0 ? "; " : ""}<Icon name="check" /> {PLACE_TEXT[f.place]}{f.version ? ` (${f.version})` : ""}</span>
              ))}
            {!e && <span class="muted"> · not in NetLogo's list</span>}
          </div>
          {e && (e.longDescription || e.homepage) && (
            <details class="ext-more">
              <summary>More</summary>
              {e.longDescription && <p>{e.longDescription}</p>}
              {e.minNetlogoVersion && <p class="muted">Needs {e.minNetlogoVersion} or later.</p>}
              {e.homepage && <button class="link-btn" onClick={() => openUrl(e.homepage)}>{e.homepage}</button>}
            </details>
          )}
        </div>
        <div class="ext-actions">
          {e && (!here || update) && (
            <button class="btn small" disabled={busy !== null} onClick={() => void act(x, "install", target)}>
              {busy === x.codeName ? "Working…" : here && update ? `Update to ${e.version}` : x.found.length > 0 ? "Install here too" : "Install"}
            </button>
          )}
          {x.found.filter((f) => f.place === "user" || f.place === "model").map((f) => (
            <button class="btn small" disabled={busy !== null} title={f.path}
              onClick={() => void act(x, "remove", f.place as "user" | "model")}>
              Remove{x.found.filter((g) => g.place === "user" || g.place === "model").length > 1 ? ` (${f.place === "user" ? "your folder" : "model's folder"})` : ""}
            </button>
          ))}
        </div>
      </li>
    );
  };

  return (
    <div class="ext-body">
      <p class="muted small">
        {view.source === "online" ? "NetLogo's list of extensions for NetLogo 7.0, as NetLogo's Extensions Manager shows it."
          : view.source === "saved" ? "The copy of NetLogo's list saved the last time it was read."
          : "NetLogo's list couldn't be read."}
        {view.error && <span class="err"> {view.error}</span>}
        {" "}<button class="link-btn" disabled={loading} onClick={() => load(true)}>{loading ? "Reading…" : "Read the list again"}</button>
      </p>
      <fieldset class="ext-place">
        <legend>Install into</legend>
        <label><input type="radio" name="ext-place" checked={target === "user"} onChange={() => setPlace("user")} />
          <span><span>Your NetLogo folder: every model can use it, and NetLogo's Extensions Manager installs here too</span>
            <span class="mono muted">{view.userDir ?? "(not found)"}</span></span></label>
        <label><input type="radio" name="ext-place" disabled={!view.modelDir} checked={target === "model"} onChange={() => setPlace("model")} />
          <span><span>The model's folder: only this model uses it, and the project carries it</span>
            <span class="mono muted">{view.modelDir ?? "Open a model first."}</span></span></label>
      </fieldset>
      {m && (
        <section>
          <h3 class="ext-h3">This model</h3>
          {used.length === 0 ? <p class="muted small">The model's code declares no extensions.</p> : <ul class="ext-list">{used.map(row)}</ul>}
        </section>
      )}
      <section>
        <h3 class="ext-h3">All extensions</h3>
        <input type="search" class="ext-search" placeholder="Search extensions" aria-label="Search extensions" value={q}
          onInput={(e) => setQ((e.target as HTMLInputElement).value)} />
        <ul class="ext-list">{view.extensions.filter((x) => !x.usedByModel || !m).filter(matches).map(row)}</ul>
      </section>
      {status && <p class={status.error ? "err ext-status" : "ext-status"} role="status">{status.text}</p>}
    </div>
  );
}

// ---- Logos IDE extensions --------------------------------------------------------------------

type Action =
  | { type: "url"; url: string } | { type: "file"; path: string }
  | { type: "snippet"; snippet: string } | { type: "analysis"; kind: string };

interface IdeExtension {
  id: string; name: string; version: string; description: string; author: string; dir: string;
  enabled: boolean; problems: string[]; templates: string[];
  snippets: { id: string; title: string; description: string; code: string }[];
  commands: { id: string; title: string; action: Action }[];
}
interface LogosExtensions { folder: string | null; extensions: IdeExtension[] }

export const logosExtensions = signal<LogosExtensions | null>(null);

/** Reads the Logos extensions; their templates join the analysis catalog. */
export async function loadLogosExtensions() {
  try {
    logosExtensions.value = await invoke<LogosExtensions>("logos_extensions");
  } catch {}
  resetCatalog();
}

function insertSnippet(code: string) {
  activeDoc.value = "model";
  modelTab.value = "code";
  // The Code tab may need a moment to show its editor.
  if (!insertAtCursor(code)) setTimeout(() => { if (!insertAtCursor(code)) showToast($t("extensions.open_the_code_tab_to_insert")); }, 150);
}

const notebookOpen = () => docs.value.find((d) => d.id === activeDoc.value)?.kind === "notebook";

/** The commands and snippets of the extensions turned on, for the command palette. */
export const extensionCommands = computed<Command[]>(() => {
  const out: Command[] = [];
  for (const e of logosExtensions.value?.extensions ?? []) {
    if (!e.enabled || e.problems.length > 0) continue;
    for (const c of e.commands) {
      const a = c.action;
      out.push({
        id: `ext.${e.id}.${c.id}`, title: `${c.title} (${e.name})`, menu: "Tools",
        enabled: a.type === "snippet" ? () => model.value !== null : a.type === "analysis" ? notebookOpen : undefined,
        run: () => {
          if (a.type === "url") openUrl(a.url);
          else if (a.type === "file") invoke("logos_extension_open_file", { id: e.id, command: c.id }).catch((err) => showToast(errorText(err)));
          else if (a.type === "snippet") { const s = e.snippets.find((x) => x.id === a.snippet); if (s) insertSnippet(s.code); }
          else pendingAnalysis.value = a.kind;
        },
      });
    }
    for (const s of e.snippets) {
      out.push({
        id: `ext.${e.id}.snippet.${s.id}`, title: `Insert snippet: ${s.title} (${e.name})`, menu: "Tools",
        enabled: () => model.value !== null, run: () => insertSnippet(s.code),
      });
    }
  }
  return out;
});

function LogosTab() {
  const v = logosExtensions.value;
  const [status, setStatus] = useState<{ text: string; error?: boolean } | null>(null);
  const disabled = (settings.value.disabledIdeExtensions as string[] | undefined) ?? [];

  const add = async () => {
    const dir = await openDialog({ directory: true, multiple: false, title: "Choose the extension's folder (with logos-ext.toml)" });
    if (typeof dir !== "string") return;
    const go = async (replace: boolean) => {
      logosExtensions.value = await invoke<LogosExtensions>("logos_extension_add", { path: dir, replace });
      resetCatalog();
      setStatus({ text: "Added the extension." });
    };
    try {
      await go(false);
    } catch (e) {
      const text = errorText(e);
      if (text.includes("already installed")) {
        const r = await confirmDialog({ title: "Replace the extension?", message: `${text} Replace it with the one in ${dir}?`, okLabel: "Replace" });
        if (r.ok) await go(true).catch((e2) => setStatus({ text: errorText(e2), error: true }));
      } else setStatus({ text, error: true });
    }
  };
  const remove = async (e: IdeExtension) => {
    const r = await confirmDialog({ title: `Remove ${e.name}?`, message: `This deletes ${e.dir}.`, okLabel: "Remove" });
    if (!r.ok) return;
    try {
      logosExtensions.value = await invoke<LogosExtensions>("logos_extension_remove", { id: e.id });
      resetCatalog();
      setStatus({ text: `Removed ${e.name}.` });
    } catch (err) { setStatus({ text: errorText(err), error: true }); }
  };
  const toggle = async (e: IdeExtension) => {
    const next = e.enabled ? [...disabled, e.id] : disabled.filter((x) => x !== e.id);
    await saveSettings({ disabledIdeExtensions: next });
    await loadLogosExtensions();
  };

  return (
    <div class="ext-body">
      <p class="muted small">
        A Logos extension is a folder with a <span class="mono">logos-ext.toml</span> file. It can add analysis templates to the
        notebook's analysis picker, NetLogo code snippets, and commands in the command palette that open a page or a file,
        insert a snippet or start an analysis. Extensions only add text and links: loading one runs no program.
      </p>
      <div class="actions">
        <button class="btn small" onClick={() => void add()}><Icon name="add" /> Add extension…</button>
        <button class="btn small" onClick={() => void loadLogosExtensions()}>Read again</button>
        {v?.folder && <span class="muted small">Kept in <span class="mono">{v.folder}</span></span>}
      </div>
      {!v || v.extensions.length === 0 ? <p class="muted">No Logos extensions yet.</p> : (
        <ul class="ext-list">
          {v.extensions.map((e) => (
            <li class="ext-row">
              <div class="ext-main">
                <div class="ext-title">
                  <strong>{e.name}</strong>
                  <span class="mono muted">{e.id}{e.version ? ` ${e.version}` : ""}</span>
                  {e.author && <span class="muted">by {e.author}</span>}
                </div>
                {e.description && <div class="ext-desc">{e.description}</div>}
                {e.problems.length > 0 ? (
                  <ul class="ext-problems err">{e.problems.map((p) => <li>{p}</li>)}</ul>
                ) : (
                  <div class="ext-where muted">
                    {[e.templates.length && `${e.templates.length} analysis template${e.templates.length > 1 ? "s" : ""}`,
                      e.snippets.length && `${e.snippets.length} snippet${e.snippets.length > 1 ? "s" : ""}`,
                      e.commands.length && `${e.commands.length} command${e.commands.length > 1 ? "s" : ""}`].filter(Boolean).join(", ") || "Adds nothing"}
                  </div>
                )}
              </div>
              <div class="ext-actions">
                <button class="btn small switch" role="switch" aria-checked={e.enabled} aria-label={`${e.name} on`}
                  disabled={e.problems.length > 0} onClick={() => void toggle(e)}>
                  <span class="knob" aria-hidden="true" />{e.enabled ? "On" : "Off"}
                </button>
                <button class="btn small" onClick={() => void remove(e)}>Remove</button>
              </div>
            </li>
          ))}
        </ul>
      )}
      {status && <p class={status.error ? "err ext-status" : "ext-status"} role="status">{status.text}</p>}
    </div>
  );
}

// ---- the dialog ------------------------------------------------------------------------------

export function ExtensionsDialog() {
  const [tab, setTab] = useState<"netlogo" | "logos">("netlogo");
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => { ref.current?.querySelector<HTMLElement>("[role=tab][aria-selected=true]")?.focus(); }, []);
  const close = () => { extensionsOpen.value = false; };
  return (
    <div class="overlay" onClick={close} onKeyDown={(e) => { if (e.key === "Escape") close(); }}>
      <div class="settings ext" role="dialog" aria-modal="true" aria-labelledby="ext-h" ref={ref} onClick={(e) => e.stopPropagation()}>
        <header>
          <h2 id="ext-h">Extensions</h2>
          <button class="icon-btn" aria-label="Close" onClick={close}><Icon name="close" /></button>
        </header>
        <div class="subtabs" role="tablist" aria-label="Kinds of extension">
          <button role="tab" aria-selected={tab === "netlogo"} onClick={() => setTab("netlogo")}>NetLogo extensions</button>
          <button role="tab" aria-selected={tab === "logos"} onClick={() => setTab("logos")}>Logos extensions</button>
        </div>
        {tab === "netlogo" ? <NetLogoTab /> : <LogosTab />}
      </div>
    </div>
  );
}
