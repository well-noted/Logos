// The Git panel: the branch and its remote,
// a commit box, staged and unstaged changes with their actions, and the history. A file's
// changes open as a tab in the editor area, where a model file shows its changes by element
// and any other file its changed lines. Logos runs the user's git and never rewrites history.

import { signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../ipc";
import { Icon } from "../icons";
import { confirmDialog } from "../shell/dialog";
import { addActivity, closeDoc, dirty, docs, model, openDoc, showToast } from "../state";
import type { DiffLine, ElementChange } from "../assistant/approvals";
import { ElementList, LineDiff, summarize } from "../editor/diffview";

interface GitFile {
  path: string;
  status: string;
  index: string;
  worktree: string;
  staged: boolean;
  unstaged: boolean;
  untracked: boolean;
  conflicted: boolean;
}

interface GitView {
  isRepo: boolean;
  branch: string;
  detached: boolean;
  branches: string[];
  remotes: string[];
  upstream?: string | null;
  ahead: number;
  behind: number;
  files: GitFile[];
  prefix: string;
}

interface ConflictedElement { name: string; ours: string[]; theirs: string[] }

interface GitDiff {
  path: string;
  staged: boolean;
  isModel: boolean;
  conflicted: boolean;
  elements: ElementChange[];
  conflicts: ConflictedElement[];
  lines: DiffLine[];
  binary: boolean;
}

interface GitCommitEntry { hash: string; shortHash: string; author: string; date: string; relative: string; subject: string }
interface CommitFile { path: string; status: string }

/** What a diff tab shows: a file's working or staged changes, or what a commit changed in it. */
export type GitDiffSource = { path: string; staged: boolean } | { path: string; commit: string; subject: string };

/** The repository as last read; the panel and the diff tabs share it. */
export const gitView = signal<GitView | null>(null);
const gitBusy = signal(false);

export async function refreshGit() {
  const m = model.value;
  if (!m) { gitView.value = null; return; }
  try { gitView.value = await invoke<GitView>("git_view", { id: m.id }); }
  catch (e) { showToast(errorText(e)); }
}

/** Runs a git command that returns the new view, with the panel marked busy. */
async function act(cmd: string, args: Record<string, unknown>, activity?: string) {
  const m = model.value;
  if (!m) return;
  gitBusy.value = true;
  try {
    gitView.value = await invoke<GitView>(cmd, { id: m.id, ...args });
    if (activity) addActivity(activity);
  } catch (e) { showToast(errorText(e)); }
  gitBusy.value = false;
}

const stage = (path: string) => act("git_stage", { path });
const unstage = (path: string) => act("git_unstage", { path });

async function discard(f: GitFile) {
  const name = baseName(f.path);
  const r = await confirmDialog({
    title: f.untracked ? `Delete ${name}?` : `Discard changes in ${name}?`,
    message: f.untracked
      ? `${f.path} is a new file that git doesn't track yet. Deleting it can't be undone.`
      : `The changes to ${f.path} that aren't staged go back to the last staged or committed version. This can't be undone.`,
    okLabel: f.untracked ? "Delete" : "Discard",
  });
  if (r.ok) await act("git_discard", { path: f.path }, `Discarded changes in ${f.path}`);
}

function baseName(p: string) { return p.split("/").pop() ?? p; }
function folderOf(p: string) { const i = p.lastIndexOf("/"); return i < 0 ? "" : p.slice(0, i); }

/** The letter git shows and what it means, for a file as staged or as in the working tree. */
function statusOf(f: GitFile, staged: boolean): { letter: string; cls: string; title: string } {
  if (f.conflicted) return { letter: "!", cls: "conflict", title: "Merge conflict" };
  if (f.untracked) return { letter: "N", cls: "added", title: "New file, not tracked yet" };
  const c = staged ? f.index : f.worktree;
  switch (c) {
    case "A": return { letter: "A", cls: "added", title: "Added" };
    case "D": return { letter: "D", cls: "deleted", title: "Deleted" };
    case "R": return { letter: "R", cls: "renamed", title: "Renamed" };
    case "C": return { letter: "C", cls: "renamed", title: "Copied" };
    default: return { letter: "M", cls: "modified", title: "Modified" };
  }
}

function commitStatus(s: string): { letter: string; cls: string; title: string } {
  switch (s) {
    case "A": return { letter: "A", cls: "added", title: "Added" };
    case "D": return { letter: "D", cls: "deleted", title: "Deleted" };
    default: return { letter: "M", cls: "modified", title: "Modified" };
  }
}

function openDiff(src: GitDiffSource) {
  const id = "commit" in src ? `git-${src.commit}-${src.path}` : `git-${src.staged ? "staged" : "work"}-${src.path}`;
  // One working-tree tab per file: replace a staged or unstaged tab of the same file.
  if (!("commit" in src)) {
    for (const d of docs.value) {
      if (d.kind === "gitdiff" && !("commit" in d.source) && d.source.path === src.path && d.id !== id) closeDoc(d.id);
    }
  }
  openDoc({ id, kind: "gitdiff", source: src });
}

// ---- the side panel ---------------------------------------------------------------------

export function GitPanel() {
  const m = model.value;
  const view = gitView.value;
  const busy = gitBusy.value;
  const [tab, setTab] = useState<"changes" | "history">("changes");

  useEffect(() => { void refreshGit(); }, [m?.id, dirty.value]);

  if (!m) return <p class="empty-note">Open a model to use Git.</p>;
  if (!view) return <p class="empty-note">Reading the repository…</p>;
  if (!view.isRepo) {
    return (
      <div class="git-panel">
        <div class="git-empty">
          <Icon name="branch" />
          <p>This model's folder isn't in a git repository.</p>
          <p class="muted small">Run <code>git init</code> in the project folder (the Terminal tab opens there), then press Refresh.</p>
          <button class="btn small" onClick={() => void refreshGit()}><Icon name="refresh" /> Refresh</button>
        </div>
      </div>
    );
  }
  const changed = view.files.length;
  return (
    <div class="git-panel" aria-busy={busy}>
      <BranchBar view={view} busy={busy} />
      <div class="git-tabs" role="tablist" aria-label="Git views">
        <button role="tab" aria-selected={tab === "changes"} onClick={() => setTab("changes")}>
          Changes{changed > 0 && <span class="git-count">{changed}</span>}
        </button>
        <button role="tab" aria-selected={tab === "history"} onClick={() => setTab("history")}>History</button>
      </div>
      {tab === "changes" ? <Changes view={view} busy={busy} /> : <History view={view} />}
    </div>
  );
}

/** Branch picker, ahead and behind, and fetch, pull and push. */
function BranchBar({ view, busy }: { view: GitView; busy: boolean }) {
  const [open, setOpen] = useState(false);
  const [newBranch, setNewBranch] = useState("");
  const [remote, setRemote] = useState(view.remotes[0] ?? "origin");
  const menu = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => { if (!menu.current?.contains(e.target as Node)) setOpen(false); };
    document.addEventListener("mousedown", close);
    return () => document.removeEventListener("mousedown", close);
  }, [open]);
  useEffect(() => { if (!view.remotes.includes(remote) && view.remotes.length) setRemote(view.remotes[0]); }, [view.remotes.join()]);

  const m = model.value!;
  const switchTo = async (branch: string, create: boolean) => {
    setOpen(false);
    await act("git_switch_branch", { branch, create }, create ? `Created branch ${branch}` : `Switched to branch ${branch}`);
    if (create) setNewBranch("");
  };
  const remoteOp = async (op: "fetch" | "pull" | "push") => {
    gitBusy.value = true;
    try {
      const out = await invoke<string>("git_remote_op", { id: m.id, op, remote, branch: view.detached ? null : view.branch });
      addActivity(`Git ${op} (${remote})`);
      showToast(out.split("\n").filter(Boolean).pop() ?? `git ${op} done`);
    } catch (e) { showToast(errorText(e)); }
    gitBusy.value = false;
    await refreshGit();
  };
  const hasRemote = view.remotes.length > 0;
  return (
    <div class="git-branchbar">
      <div class="git-branch-wrap" ref={menu}>
        <button class="git-branch" aria-haspopup="menu" aria-expanded={open} disabled={busy}
          title={view.upstream ? `${view.branch}, tracking ${view.upstream}` : view.branch}
          onClick={() => setOpen(!open)}>
          <Icon name="branch" />
          <span class="git-branch-name">{view.detached ? `detached at ${view.branch}` : view.branch}</span>
          <Icon name="chevronDown" />
        </button>
        {open && (
          <div class="git-menu" role="menu" aria-label="Branches">
            <div class="git-menu-label">Switch branch</div>
            {view.branches.map((b) => (
              <button role="menuitemradio" aria-checked={b === view.branch} class="git-menu-item"
                onClick={() => b !== view.branch && void switchTo(b, false)}>
                <span class="git-check">{b === view.branch ? <Icon name="check" /> : null}</span>{b}
              </button>
            ))}
            <form class="git-menu-new" onSubmit={(e) => { e.preventDefault(); if (newBranch.trim()) void switchTo(newBranch.trim(), true); }}>
              <input type="text" placeholder="New branch name" aria-label="New branch name" value={newBranch}
                onInput={(e) => setNewBranch((e.target as HTMLInputElement).value)} />
              <button class="btn small" type="submit" disabled={!newBranch.trim()}>Create</button>
            </form>
            {view.remotes.length > 1 && (
              <label class="git-menu-remote">Remote
                <select value={remote} onChange={(e) => setRemote((e.target as HTMLSelectElement).value)}>
                  {view.remotes.map((r) => <option value={r}>{r}</option>)}
                </select>
              </label>
            )}
          </div>
        )}
      </div>
      <div class="git-sync">
        {hasRemote && (
          <>
            <button class="icon-btn git-sync-btn" disabled={busy} onClick={() => void remoteOp("pull")}
              title={`Pull from ${remote}${view.behind ? ` (${view.behind} new)` : ""}`} aria-label={`Pull from ${remote}`}>
              <Icon name="arrowDown" />{view.behind > 0 && <span>{view.behind}</span>}
            </button>
            <button class="icon-btn git-sync-btn" disabled={busy} onClick={() => void remoteOp("push")}
              title={`Push to ${remote}${view.ahead ? ` (${view.ahead} to send)` : ""}`} aria-label={`Push to ${remote}`}>
              <Icon name="arrowUp" />{view.ahead > 0 && <span>{view.ahead}</span>}
            </button>
          </>
        )}
        <button class="icon-btn" disabled={busy} title={hasRemote ? `Fetch from ${remote} and refresh` : "Refresh"}
          aria-label={hasRemote ? "Fetch and refresh" : "Refresh"}
          onClick={() => void (hasRemote ? remoteOp("fetch") : refreshGit())}>
          <span class={busy ? "git-spin" : ""}><Icon name="refresh" /></span>
        </button>
      </div>
    </div>
  );
}

function Changes({ view, busy }: { view: GitView; busy: boolean }) {
  const m = model.value!;
  const [message, setMessage] = useState("");
  const staged = view.files.filter((f) => f.staged);
  const working = view.files.filter((f) => f.unstaged || f.untracked || f.conflicted);
  const willCommit = staged.length > 0 ? staged.length : working.length;
  const commit = async () => {
    const text = message.trim();
    if (!text || willCommit === 0) return;
    gitBusy.value = true;
    try {
      const out = await invoke<string>("git_commit", { id: m.id, message: text, stageAll: staged.length === 0 });
      setMessage("");
      addActivity(`Committed: ${text.split("\n")[0]}`);
      // The committed files' change tabs have nothing left to show.
      for (const d of docs.value) {
        if (d.kind === "gitdiff" && !("commit" in d.source) && (staged.length === 0 || d.source.staged)) closeDoc(d.id);
      }
      showToast(out.split("\n")[0] || "Committed");
    } catch (e) { showToast(errorText(e)); }
    gitBusy.value = false;
    await refreshGit();
  };
  return (
    <div class="git-changes">
      <div class="git-commit">
        <textarea rows={3} placeholder={`Message (Ctrl+Enter to commit on ${view.branch})`} aria-label="Commit message"
          value={message} disabled={busy}
          onInput={(e) => setMessage((e.target as HTMLTextAreaElement).value)}
          onKeyDown={(e) => { if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); void commit(); } }} />
        <button class="btn primary git-commit-btn" disabled={busy || !message.trim() || willCommit === 0} onClick={() => void commit()}>
          <Icon name="check" />
          {willCommit === 0 ? "Nothing to commit" : staged.length > 0
            ? `Commit ${staged.length} staged ${staged.length === 1 ? "file" : "files"}`
            : `Commit all ${working.length} ${working.length === 1 ? "change" : "changes"}`}
        </button>
      </div>
      {view.files.length === 0 && (
        <div class="git-clean"><Icon name="check" /><span>No changes. Everything is committed.</span></div>
      )}
      {staged.length > 0 && (
        <FileGroup title="Staged" files={staged} staged prefix={view.prefix}
          groupActions={<button class="icon-btn" title="Unstage all" aria-label="Unstage all" onClick={() => void act("git_unstage_all", {}, "Unstaged all changes")}><Icon name="minus" /></button>} />
      )}
      {working.length > 0 && (
        <FileGroup title="Changes" files={working} staged={false} prefix={view.prefix}
          groupActions={<button class="icon-btn" title="Stage all" aria-label="Stage all" onClick={() => void act("git_stage_all", {}, "Staged all changes")}><Icon name="add" /></button>} />
      )}
    </div>
  );
}

function FileGroup({ title, files, staged, prefix, groupActions }: {
  title: string; files: GitFile[]; staged: boolean; prefix: string; groupActions: preact.ComponentChildren;
}) {
  const [open, setOpen] = useState(true);
  const active = docs.value.find((d) => d.kind === "gitdiff" && !("commit" in d.source));
  return (
    <div class="git-group">
      <div class="git-group-head">
        <button class="git-group-toggle" aria-expanded={open} onClick={() => setOpen(!open)}>
          <Icon name={open ? "chevronDown" : "chevronRight"} />
          <span>{title}</span>
          <span class="git-count">{files.length}</span>
        </button>
        <span class="git-row-actions">{groupActions}</span>
      </div>
      {open && (
        <ul class="git-files" role="list">
          {files.map((f) => {
            const st = statusOf(f, staged);
            const folder = folderOf(f.path);
            const isActive = active?.kind === "gitdiff" && active.source.path === f.path;
            return (
              <li class={`git-file${isActive ? " active" : ""}`}>
                <button class="git-file-main" title={`${f.path}: ${st.title}`}
                  onClick={() => openDiff({ path: f.path, staged })}>
                  <Icon name="file" />
                  <span class="git-file-name">{baseName(f.path)}</span>
                  {folder && <span class="git-file-dir">{folder === prefix.replace(/\/$/, "") ? "" : folder}</span>}
                </button>
                <span class="git-row-actions">
                  {!staged && (
                    <button class="icon-btn" title={f.untracked ? "Delete this new file" : "Discard changes"}
                      aria-label={`${f.untracked ? "Delete" : "Discard changes in"} ${f.path}`} onClick={() => void discard(f)}>
                      <Icon name="discard" />
                    </button>
                  )}
                  {staged
                    ? <button class="icon-btn" title="Unstage" aria-label={`Unstage ${f.path}`} onClick={() => void unstage(f.path)}><Icon name="minus" /></button>
                    : <button class="icon-btn" title="Stage" aria-label={`Stage ${f.path}`} onClick={() => void stage(f.path)}><Icon name="add" /></button>}
                </span>
                <span class={`git-status git-status-${st.cls}`} title={st.title} aria-label={st.title}>{st.letter}</span>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

function History({ view }: { view: GitView }) {
  const m = model.value!;
  const [onlyModel, setOnlyModel] = useState(false);
  const [commits, setCommits] = useState<GitCommitEntry[] | null>(null);
  const [openCommit, setOpenCommit] = useState<string | null>(null);
  const [files, setFiles] = useState<Record<string, CommitFile[]>>({});
  const modelPath = view.prefix + m.name;
  useEffect(() => {
    invoke<GitCommitEntry[]>("git_file_log", { id: m.id, path: onlyModel ? modelPath : null })
      .then(setCommits).catch((e) => { showToast(errorText(e)); setCommits([]); });
  }, [m.id, onlyModel, view]);
  const toggle = async (c: GitCommitEntry) => {
    if (openCommit === c.hash) { setOpenCommit(null); return; }
    setOpenCommit(c.hash);
    if (!files[c.hash]) {
      try { const list = await invoke<CommitFile[]>("git_commit_files", { id: m.id, commit: c.hash }); setFiles({ ...files, [c.hash]: list }); }
      catch (e) { showToast(errorText(e)); }
    }
  };
  return (
    <div class="git-history">
      <label class="git-filter"><input type="checkbox" checked={onlyModel} onChange={(e) => setOnlyModel((e.target as HTMLInputElement).checked)} /> Only commits that change {m.name}</label>
      {commits === null ? <p class="empty-note">Reading history…</p>
        : commits.length === 0 ? <p class="empty-note">No commits yet.</p> : (
        <ol class="git-commits">
          {commits.map((c) => (
            <li class={`git-commit-item${openCommit === c.hash ? " open" : ""}`}>
              <button class="git-commit-row" aria-expanded={openCommit === c.hash} onClick={() => void toggle(c)}>
                <span class="git-dot" aria-hidden="true" />
                <span class="git-commit-text">
                  <span class="git-commit-subject" title={c.subject}>{c.subject}</span>
                  <span class="git-commit-meta"><code>{c.shortHash}</code> · {c.relative} · {c.author}</span>
                </span>
              </button>
              {openCommit === c.hash && (
                <ul class="git-files git-commit-files">
                  {(files[c.hash] ?? []).map((f) => {
                    const st = commitStatus(f.status);
                    return (
                      <li class="git-file">
                        <button class="git-file-main" title={`${f.path}: ${st.title}`}
                          onClick={() => openDiff({ path: f.path, commit: c.hash, subject: c.subject })}>
                          <Icon name="file" />
                          <span class="git-file-name">{baseName(f.path)}</span>
                          <span class="git-file-dir">{folderOf(f.path)}</span>
                        </button>
                        <span class={`git-status git-status-${st.cls}`} title={st.title}>{st.letter}</span>
                      </li>
                    );
                  })}
                  {!files[c.hash] && <li class="muted small" style="padding: 2px 8px">Reading…</li>}
                </ul>
              )}
            </li>
          ))}
        </ol>
      )}
    </div>
  );
}

// ---- the diff tab -------------------------------------------------------------------------

export function GitDiffDoc({ source }: { source: GitDiffSource }) {
  const m = model.value;
  const [d, setD] = useState<GitDiff | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [mode, setMode] = useState<"elements" | "lines">("elements");
  const view = gitView.value;
  const isCommit = "commit" in source;
  const file = view?.files.find((f) => f.path === source.path);
  useEffect(() => {
    if (!m) return;
    setError(null);
    const p = isCommit
      ? invoke<GitDiff>("git_commit_diff", { id: m.id, commit: source.commit, path: source.path })
      : invoke<GitDiff>("git_diff", { id: m.id, path: source.path, staged: source.staged });
    p.then(setD).catch((e) => setError(errorText(e)));
  }, [m?.id, source.path, isCommit ? source.commit : source.staged, view]);

  if (!m) return null;
  const byElement = d?.isModel && d.elements.length > 0;
  const added = d?.lines.filter((l) => l.kind === "added").length ?? 0;
  const removed = d?.lines.filter((l) => l.kind === "removed").length ?? 0;
  const gone = !isCommit && view && !file;
  return (
    <div class="doc-page git-diff-doc">
      <header class="gd-head">
        <div class="gd-title">
          <Icon name="file" />
          <h2>{baseName(source.path)}</h2>
          {folderOf(source.path) && <span class="muted mono small">{folderOf(source.path)}/</span>}
          <span class={`gd-chip${isCommit ? "" : source.staged ? " gd-staged" : " gd-work"}`}>
            {isCommit ? <><Icon name="commit" /> {source.commit.slice(0, 7)}</> : source.staged ? "Staged" : "Working tree"}
          </span>
        </div>
        <div class="gd-actions">
          {!isCommit && file && !source.staged && (
            <>
              <button class="btn small" onClick={() => void discard(file)}><Icon name="discard" /> {file.untracked ? "Delete" : "Discard"}</button>
              <button class="btn small primary" onClick={() => void stage(file.path).then(() => openDiff({ path: file.path, staged: true }))}><Icon name="add" /> Stage</button>
            </>
          )}
          {!isCommit && file && source.staged && (
            <button class="btn small" onClick={() => void unstage(file.path).then(() => openDiff({ path: file.path, staged: false }))}><Icon name="minus" /> Unstage</button>
          )}
        </div>
      </header>
      {isCommit && <p class="gd-sub">{source.subject}</p>}
      {error && <p class="err" role="alert">{error}</p>}
      {gone && <p class="muted">This file has no changes any more.</p>}
      {d && !gone && (
        <>
          <div class="gd-summary">
            {byElement
              ? <span>{d.elements.length} {d.elements.length === 1 ? "element" : "elements"} changed: {summarize(d.elements)}</span>
              : <span>{d.binary ? "Binary file" : added + removed === 0 ? "No line changes" : "Line changes"}</span>}
            {!d.binary && <span class="gd-stat"><span class="gd-plus">+{added}</span> <span class="gd-minus">−{removed}</span> lines</span>}
            {byElement && (
              <div class="gd-mode" role="radiogroup" aria-label="Show changes">
                <button role="radio" aria-checked={mode === "elements"} onClick={() => setMode("elements")}>By element</button>
                <button role="radio" aria-checked={mode === "lines"} onClick={() => setMode("lines")}>File lines</button>
              </div>
            )}
          </div>
          {d.conflicted && (
            <div class="gd-conflict" role="alert">
              <b>Merge conflict.</b> Both branches changed these elements. Edit the model to keep the version you want, then stage the file.
              {d.conflicts.length > 0 && (
                <table class="el-settings">
                  <thead><tr><th>Element</th><th>This branch</th><th>The other branch</th></tr></thead>
                  <tbody>{d.conflicts.map((c) => (
                    <tr><td class="el-key">{c.name}</td><td class="mono">{c.ours.join("\n")}</td><td class="mono">{c.theirs.join("\n")}</td></tr>
                  ))}</tbody>
                </table>
              )}
            </div>
          )}
          {byElement && mode === "elements"
            ? <ElementList elements={d.elements} />
            : d.binary ? <p class="muted">Logos doesn't show the contents of binary files such as Parquet tables or images.</p>
            : <div class="gd-lines"><LineDiff lines={d.lines} label={`Line changes in ${source.path}`} /></div>}
        </>
      )}
      {!d && !error && <p class="muted">Reading the changes…</p>}
    </div>
  );
}

/** The tab title for a diff tab. */
export function gitDiffTitle(source: GitDiffSource): string {
  const name = baseName(source.path);
  return "commit" in source ? `${name} @ ${source.commit.slice(0, 7)}` : `${name} (${source.staged ? "staged" : "changes"})`;
}
