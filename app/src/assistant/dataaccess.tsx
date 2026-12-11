// The data the assistant may read: the project's grants in logos.toml
// ([data.access]), shown and changed from the chat's "Data" control and from the Project page.
// Grants are the user's: the assistant can read under them and nowhere else, and can't change
// them. A change to them made anywhere else (model code, an editor, a cloned repository) waits
// until the user allows it here; the first grant makes the folder a project.

import { signal } from "@preact/signals";
import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { errorText } from "../ipc";
import { Icon } from "../icons";
import { addActivity, model, refreshProject } from "../state";
import { type Held, grantName, grantWaits, heldMeanwhile, heldQuestion } from "./heldaccess";

export interface DataGrant { path: string; subfolders: boolean }

export interface DataAccessView {
  /** The project folder. */
  dir: string;
  /** Whether the folder has a logos.toml, where grants are kept; the first grant makes one. */
  hasProject: boolean;
  grants: DataGrant[];
  exclude: string[];
  localOnly: boolean;
  /** What is never read, whatever the grants say. */
  defaultExclusions: string[];
  /** [python] interpreter, as logos.toml names it. */
  interpreter: string | null;
  /** What logos.toml asks for that waits for the user; null when it all applies. */
  held: Held | null;
  /** The fingerprint of what logos.toml asks for, given back when the user allows it. */
  asked: string;
}

/** The open model's data access; null until read. */
export const dataAccess = signal<DataAccessView | null>(null);

/** What the user put off with "Not now", per folder: the prompt stays away until logos.toml
 * asks for something else, or Logos starts again, not just while the panel
 * that showed it stays open. */
const putOff = signal<Record<string, string>>({});
const isPutOff = (v: DataAccessView) => putOff.value[v.dir] === v.asked;
const putItOff = (v: DataAccessView) => { putOff.value = { ...putOff.value, [v.dir]: v.asked }; };
const bringBack = (v: DataAccessView) => { const { [v.dir]: _, ...rest } = putOff.value; putOff.value = rest; };

export async function refreshDataAccess(id: number) {
  try { dataAccess.value = await invoke<DataAccessView>("data_access", { id }); } catch { dataAccess.value = null; }
}

async function save(id: number, v: Pick<DataAccessView, "grants" | "exclude" | "localOnly">, what: string): Promise<string | null> {
  try {
    dataAccess.value = await invoke<DataAccessView>("data_access_set", { id, grants: v.grants, exclude: v.exclude, localOnly: v.localOnly });
    addActivity(what, "user");
    void refreshProject();
    return null;
  } catch (e) { return errorText(e); }
}

/** "Data: 2 locations", "Data: none", "Data: allow?" while logos.toml asks for something. */
export function dataLabel(v: DataAccessView | null): string {
  if (v?.held) return "Data: allow?";
  const n = v?.grants.length ?? 0;
  return n === 0 ? "Data: none" : `Data: ${n} location${n === 1 ? "" : "s"}`;
}

/** The user allows what logos.toml asks for, as shown. */
async function allow(id: number, v: DataAccessView): Promise<string | null> {
  try {
    dataAccess.value = await invoke<DataAccessView>("data_access_allow", { id, asked: v.asked });
    addActivity("Allowed the data access this project's logos.toml asks for", "user");
    void refreshProject();
    return null;
  } catch (e) {
    void refreshDataAccess(id);
    return errorText(e);
  }
}

/** "This project's logos.toml grants … (changed outside Logos) — allow?", with the grants and the
 * interpreter listed. "Not now" leaves it waiting, and shows the list as it applies. */
export function HeldPrompt({ v, onLater }: { v: DataAccessView; onLater?: () => void }) {
  const m = model.value;
  const [error, setError] = useState<string | null>(null);
  const held = v.held;
  if (!m || !held) return null;
  return (
    <div class="data-held" role="alert">
      <p class="data-held-question"><strong>{heldQuestion(held)}</strong></p>
      <ul class="data-held-list" aria-label="What logos.toml asks for">
        {v.grants.map((g) => {
          const waits = grantWaits(held, g.path);
          return (
            <li>
              <Icon name="files" />
              <span class="mono" title={g.path}>{grantName(g.path)}</span>
              {g.subfolders && <span class="small"> and its subfolders</span>}
              <span class={`small ${waits ? "data-held-waits" : "muted"}`}> — {waits ?? "allowed before"}</span>
            </li>
          );
        })}
        {v.interpreter && (
          <li>
            <Icon name="code" />
            <span>Python interpreter <span class="mono">{v.interpreter}</span>, started to read SPSS, Stata and SAS files</span>
            <span class={`small ${held.interpreter ? "data-held-waits" : "muted"}`}> — {held.interpreter ? "waits for you" : "allowed before"}</span>
          </li>
        )}
        {held.localOnlyOff && <li><span>Data may go to cloud providers</span><span class="small data-held-waits"> — waits for you</span></li>}
        {held.hardLinksOn && <li><span>Files with other names on disk (hard links) may be read</span><span class="small data-held-waits"> — waits for you</span></li>}
        {held.exclusionsRemoved.length > 0 && (
          <li><span>No longer excluded: <span class="mono">{held.exclusionsRemoved.join(", ")}</span></span><span class="small data-held-waits"> — waits for you</span></li>
        )}
      </ul>
      <p class="muted small">{heldMeanwhile(held)} Allow it only if you made these changes or trust where the project came from.</p>
      <span class="actions">
        <button class="btn small primary" onClick={async () => setError(await allow(m.id, v))}>Allow</button>
        {onLater && <button class="btn small" onClick={onLater}>Not now</button>}
      </span>
      {error && <p class="chat-error" role="alert">{error}</p>}
    </div>
  );
}

/** One click: the model's own folder, without subfolders. */
export async function grantModelFolder(id: number): Promise<string | null> {
  const v = dataAccess.value;
  if (!v) return "The project's data access isn't loaded.";
  if (v.grants.some((g) => g.path === ".")) return null;
  return save(id, { ...v, grants: [...v.grants, { path: ".", subfolders: false }] }, "Granted the assistant read access to the model's folder");
}

/** The grant list with its controls. */
export function DataAccessEditor({ compact = false }: { compact?: boolean }) {
  const m = model.value;
  const v = dataAccess.value;
  const [error, setError] = useState<string | null>(null);
  const [patterns, setPatterns] = useState<string | null>(null);
  useEffect(() => { if (m) void refreshDataAccess(m.id); }, [m?.id]);
  if (!m || !v) return null;
  if (v.held && !isPutOff(v)) {
    return (
      <div class={`data-access${compact ? " compact" : ""}`}>
        <HeldPrompt v={v} onLater={() => putItOff(v)} />
      </div>
    );
  }
  const change = async (next: Partial<DataAccessView>, what: string) => {
    setError(await save(m.id, { grants: v.grants, exclude: v.exclude, localOnly: v.localOnly, ...next }, what));
  };
  const add = async (directory: boolean) => {
    let picked: string | string[] | null = null;
    try {
      picked = await openDialog({ directory, multiple: true, defaultPath: v.dir, title: directory ? "Grant folders" : "Grant files" });
    } catch { return; }
    const paths = picked === null ? [] : Array.isArray(picked) ? picked : [picked];
    if (!paths.length) return;
    const added = paths.filter((p) => !v.grants.some((g) => g.path === p)).map((p) => ({ path: p, subfolders: false }));
    await change({ grants: [...v.grants, ...added] }, `Granted the assistant read access to ${paths.length === 1 ? paths[0] : `${paths.length} locations`}`);
  };
  return (
    <div class={`data-access${compact ? " compact" : ""}`}>
      {!compact && (
        <p class="muted" style="margin-top: 0">
          The assistant and connected agents can read files in these locations, and nothing else. Reading is all they can do here: they
          can't change or delete anything through a grant, and they can't change this list.
        </p>
      )}
      {v.held && (
        <p class="small data-held-waits">Some of this waits for you to allow it.{" "}
          <button class="link-btn" onClick={() => bringBack(v)}>Review</button></p>
      )}
      {v.grants.length === 0 ? (
        <p class="muted small">Nothing is granted: the assistant can read the model, but not your data files.{!v.hasProject && " Granting a location keeps it in a new logos.toml beside the model."}</p>
      ) : (
        <ul class="data-grants" aria-label="Granted locations">
          {v.grants.map((g, i) => (
            <li>
              <Icon name="files" />
              <span class="mono data-grant-path" title={g.path}>{grantName(g.path)}</span>
              {grantWaits(v.held, g.path) && <span class="small data-held-waits">{grantWaits(v.held, g.path)}</span>}
              <label class="small" title="Files in its subfolders count too">
                <input type="checkbox" checked={g.subfolders}
                  onChange={(e) => change({ grants: v.grants.map((x, j) => j === i ? { ...x, subfolders: (e.target as HTMLInputElement).checked } : x) },
                    `${(e.target as HTMLInputElement).checked ? "Included" : "Left out"} the subfolders of ${g.path}`)} />
                subfolders
              </label>
              <button class="icon-btn" title="Remove this grant" aria-label={`Remove the grant of ${g.path}`}
                onClick={() => change({ grants: v.grants.filter((_, j) => j !== i) }, `Removed the assistant's read access to ${g.path}`)}><Icon name="trash" /></button>
            </li>
          ))}
        </ul>
      )}
      <div class="actions">
        {!v.grants.some((g) => g.path === ".") && (
          <button class="btn small" onClick={async () => setError(await grantModelFolder(m.id))}>Grant this model's folder</button>
        )}
        <button class="btn small" onClick={() => void add(true)}>Add a folder...</button>
        <button class="btn small" onClick={() => void add(false)}>Add files...</button>
      </div>
      <label class="data-local">
        <input type="checkbox" checked={v.localOnly}
          onChange={(e) => change({ localOnly: (e.target as HTMLInputElement).checked },
            (e.target as HTMLInputElement).checked ? "Set the project to local only" : "Turned local only off")} />
        Local only: the assistant's data tools and attachments work only with a provider on this computer (Ollama, or a local endpoint)
      </label>
      <p class="muted small data-local-note">
        With a cloud provider, the assistant can't read granted data or take attachments, and before the results of runs (notebook
        cells, commands, experiment results) or the model's code and Info go to the provider, you see them and choose Send or
        Withhold. Scripts and agents get this project's data only with a local agent's key (Settings, Local agents).
      </p>
      <label class="data-exclude">
        <span class="small">Never read, besides the defaults (names or paths with * and ?, separated by commas; a folder's name covers everything in it, and ** is any depth)</span>
        <input type="text" class="mono" placeholder="*.bak, raw, **/cache" value={patterns ?? v.exclude.join(", ")}
          onInput={(e) => setPatterns((e.target as HTMLInputElement).value)}
          onBlur={() => {
            if (patterns === null) return;
            const list = patterns.split(",").map((s) => s.trim()).filter(Boolean);
            setPatterns(null);
            void change({ exclude: list }, "Changed the data exclusions");
          }}
          onKeyDown={(e) => { if (e.key === "Enter") (e.target as HTMLInputElement).blur(); }} />
      </label>
      <p class="muted small">Always left out: {v.defaultExclusions.join(", ")}.</p>
      {error && <p class="chat-error" role="alert">{error}</p>}
    </div>
  );
}

/** The chat header's control: how many locations are granted; opens the list. */
export function DataControl() {
  const m = model.value;
  const [open, setOpen] = useState(false);
  useEffect(() => { if (m) void refreshDataAccess(m.id); }, [m?.id]);
  if (!m) return null;
  const v = dataAccess.value;
  return (
    <span class="data-control">
      <button class="btn small" aria-expanded={open} aria-haspopup="dialog" title="What data the assistant may read"
        onClick={() => setOpen(!open)}>{dataLabel(v)}</button>
      {open && (
        <div class="data-popover" role="dialog" aria-label="Data the assistant may read">
          <div class="data-popover-head">
            <strong>Data the assistant may read</strong>
            <button class="icon-btn" aria-label="Close" onClick={() => setOpen(false)}><Icon name="close" /></button>
          </div>
          <DataAccessEditor compact />
        </div>
      )}
    </span>
  );
}

function stored(key: string): string | null { try { return localStorage.getItem(key); } catch { return null; } }
function store(key: string, v: string) { try { localStorage.setItem(key, v); } catch { /* private window */ } }

/** The chat's one-time offer, while nothing is granted: grant this model's folder in one click. */
export function DataOffer() {
  const m = model.value;
  const v = dataAccess.value;
  const key = v ? `logos.dataOffer.${v.dir}` : "";
  const [hidden, setHidden] = useState(false);
  const [error, setError] = useState<string | null>(null);
  if (m && v?.held && !isPutOff(v)) {
    return (
      <div class="chat-note data-offer" role="note">
        <HeldPrompt v={v} onLater={() => putItOff(v)} />
      </div>
    );
  }
  if (!m || !v || v.grants.length > 0 || v.held || hidden || stored(key)) return null;
  const done = () => { store(key, "1"); setHidden(true); };
  return (
    <div class="chat-note data-offer" role="note">
      <span>Let the assistant read the data files in this model's folder? It can't change them, and you can remove the grant any time from Data.</span>
      <span class="actions">
        <button class="btn small primary" onClick={async () => { const e = await grantModelFolder(m.id); setError(e); if (!e) done(); }}>Grant this folder</button>
        <button class="btn small" onClick={done}>Not now</button>
      </span>
      {error && <span class="chat-error">{error}</span>}
    </div>
  );
}
