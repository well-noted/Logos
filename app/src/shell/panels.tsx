// The window's side regions: activity bar, side panel, bottom panel, detached
// panel windows, embedded terminal, and status bar.

import { roleShows } from "../roles/userroles";
import { signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import type { ComponentChildren } from "preact";
import { invoke } from "@tauri-apps/api/core";
import { Icon } from "../icons";
import { aiOn, gabmOn } from "../settings/aisettings";
import { chatOpen, toggleChat } from "../assistant/panel";
import { GitPanel, gitView } from "../project/git";
import type { OutlineEntry } from "../ipc";
import { Compartment, EditorState } from "@codemirror/state";
import { EditorView, keymap, placeholder as placeholderExt } from "@codemirror/view";
import { defaultKeymap } from "@codemirror/commands";
import { syntaxHighlighting } from "@codemirror/language";
import { highlight, revealOffset } from "../editor/code";
import { Classifier, languageNames, loadLanguageNames, modelNames, netlogoLanguage, tokenize } from "../editor/netlogo";
import {
  activeDoc, activity, activityView, bottomDetached, bottomOpen, bottomTab, dirty, engine, llmForceShown, log, model, modelTab, notApplied, outline,
  ccLines, output, problems, project, running, sideDetached, ticks, type Activity, type ActivityEntry, type BottomTab, runCommand, showToast, addActivity,
} from "../state";
import { engineIndicator } from "../engine/enginelabel";
import { SIDE_MAX, SIDE_MIN, clampSide, sideKey, storedSide } from "./panelwidth";
import { errorText } from "../ipc";
import { FilesPanel } from "../project/project";
import { ExperimentsPanel, ResultsPanel } from "../experiments/panel";
import { closeSidePanel } from "./panelclose";
import { SearchPanel } from "../editor/searchpanel";
import { ApprovalStatus, ChangePreview } from "../assistant/approvals";
import { HubNetStatus } from "../engine/hubnet";
import { LlmUsageStatus, usage } from "../assistant/calllog";
import { LlmPanel, bridgeState, hasRecordedLlmRuns, refreshBridge } from "../assistant/bridge";
import { $t, L } from "../i18n";

const ACTIVITIES: { id: Activity; label: string; icon: string }[] = [
  { id: "model", label: "Model", icon: "model" },
  { id: "files", label: "Files", icon: "files" },
  { id: "search", label: "Search", icon: "search" },
  { id: "experiments", label: "Experiments", icon: "experiments" },
  { id: "results", label: "Results", icon: "results" },
  { id: "llm", label: "LLM", icon: "llm" },
  { id: "git", label: "Git", icon: "git" },
];

/** Whether the open model uses the `py` extension, has the LLM bridge, or has recorded LLM calls. */
export function modelUsesLlm(): boolean {
  const m = model.value;
  if (!m) return false;
  const usesPy =
    outline.value.some((e) => e.kind === "extensions" && e.name.toLowerCase() === "py") ||
    /\bextensions\s*\[[^\]]*\bpy\b/i.test(m.code) ||
    /\bpy:/i.test(m.code);
  const hasCalls = Object.keys(usage.value).length > 0 || hasRecordedLlmRuns.value;
  const hasBridge = !!bridgeState.value?.present;
  return usesPy || hasCalls || hasBridge || llmForceShown.value || activityView.value === "llm";
}

/** The activities shown: the LLM activity belongs to GABM features and appears when the
 * model uses `py` or has recorded calls. */
function shownActivities() {
  return ACTIVITIES.filter(
    (a) =>
      (a.id !== "llm" || (gabmOn() && modelUsesLlm()))
      // A role without research keeps Git in Tools › More tools.
      && (a.id !== "git" || a.id === activityView.value || roleShows("git")),
  );
}

export function ActivityBar() {
  const m = model.value;
  useEffect(() => {
    if (!m) {
      hasRecordedLlmRuns.value = false;
      return;
    }
    void refreshBridge();
    invoke<{ dir: string }[]>("results_past", { id: m.id })
      .then(async (list) => {
        for (const r of list.slice(0, 10)) {
          try {
            const runs = await invoke<{ runs: { calls: number }[] }>("llm_runs", { dir: r.dir });
            if (runs.runs.some((x) => x.calls > 0)) {
              hasRecordedLlmRuns.value = true;
              return;
            }
          } catch {}
        }
      })
      .catch(() => {});
  }, [m?.id]);

  return (
    <nav class="activitybar" aria-label={$t("panels.activities")}>
      {shownActivities().map((a) => (
        <button aria-pressed={activityView.value === a.id} aria-label={L(a.label)} title={L(a.label)}
          data-tour={`panel.${a.id}`}
          onClick={() => { activityView.value = activityView.value === a.id ? null : a.id; }}>
          <Icon name={a.icon} />
          <span>{L(a.label)}</span>
        </button>
      ))}
      {aiOn() && (
        // The assistant opens in its own column on the right, beside whatever is open here.
        <button class="activity-assistant" data-tour="assistant.open" aria-pressed={chatOpen.value} aria-label={$t("panels.assistant")} title={$t("panels.assistant_ctrl_alt_i")}
          onClick={() => toggleChat()}>
          <Icon name="assistant" />
          <span>{$t("panels.assistant")}</span>
        </button>
      )}
    </nav>
  );
}

/** A movable, resizable window for any detached panel. */
export function DetachedFrame({
  title,
  initialPos,
  width = 360,
  height = 460,
  onDock,
  children,
}: {
  title: string;
  initialPos: { x: number; y: number };
  width?: number;
  height?: number;
  onDock: () => void;
  children: ComponentChildren;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ x: number; y: number }>(initialPos);
  const start = (e: PointerEvent) => {
    if ((e.target as HTMLElement).closest("button")) return;
    const el = box.current;
    if (!el) return;
    e.preventDefault();
    const r = el.getBoundingClientRect();
    const dx = e.clientX - r.left, dy = e.clientY - r.top;
    const head = e.currentTarget as HTMLElement;
    head.setPointerCapture(e.pointerId);
    const move = (ev: PointerEvent) => {
      const x = Math.min(Math.max(0, ev.clientX - dx), window.innerWidth - 80);
      const y = Math.min(Math.max(0, ev.clientY - dy), window.innerHeight - 40);
      setPos({ x, y });
    };
    const up = () => { head.removeEventListener("pointermove", move); head.removeEventListener("pointerup", up); };
    head.addEventListener("pointermove", move);
    head.addEventListener("pointerup", up);
  };
  const onKey = (e: KeyboardEvent) => {
    const el = box.current;
    if (!el) return;
    const step = e.shiftKey ? 50 : 10;
    const r = el.getBoundingClientRect();
    const moves: Record<string, [number, number]> = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] };
    if (moves[e.key]) {
      e.preventDefault();
      setPos({ x: Math.max(0, r.left + moves[e.key][0]), y: Math.max(0, r.top + moves[e.key][1]) });
    }
  };
  return (
    <div
      class="popout detached-panel"
      role="dialog"
      aria-label={title}
      ref={box}
      style={{ left: `${pos.x}px`, top: `${pos.y}px`, right: "auto", bottom: "auto", width: `${width}px`, height: `${height}px` }}
    >
      <header
        onPointerDown={(e) => start(e as unknown as PointerEvent)}
        tabIndex={0}
        onKeyDown={onKey}
        title="Drag to move; arrow keys move it too"
        aria-label={`Move ${title} panel (arrow keys)`}
      >
        <span>{title}</span>
        <button class="icon-btn" aria-label={`Dock ${title} panel`} title={$t("panels.dock_back_in_the_main_window")} onClick={onDock}>
          <Icon name="close" />
        </button>
      </header>
      <div class="panel-body" style="flex: 1; min-height: 0; overflow: auto; display: flex; flex-direction: column">
        {children}
      </div>
    </div>
  );
}

function storedValue(key: string): string | null { try { return localStorage.getItem(key); } catch { return null; } }

/** The left panel's width, the same for every panel, kept for the next start. */
const sideWidth = signal(storedSide(storedValue("logos.sideWidth")));
sideWidth.subscribe((v) => { try { localStorage.setItem("logos.sideWidth", String(v)); } catch { /* private window */ } });

/** The panel's right edge: drag, or use the arrow keys, to change its width. */
function SideResizeHandle({ label }: { label: string }) {
  const start = (e: PointerEvent) => {
    e.preventDefault();
    const x0 = e.clientX, w0 = sideWidth.value;
    const move = (ev: PointerEvent) => { sideWidth.value = clampSide(w0 + (ev.clientX - x0), window.innerWidth); };
    const up = () => { window.removeEventListener("pointermove", move); window.removeEventListener("pointerup", up); document.body.classList.remove("resizing"); };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    document.body.classList.add("resizing");
  };
  return (
    <div class="side-resize" role="separator" aria-orientation="vertical" aria-label={`Resize the ${label} panel`} tabIndex={0}
      aria-valuenow={sideWidth.value} aria-valuemin={SIDE_MIN} aria-valuemax={SIDE_MAX}
      onPointerDown={(e) => start(e as unknown as PointerEvent)}
      onKeyDown={(e) => {
        const w = sideKey(e.key, sideWidth.value, window.innerWidth);
        if (w === null) return;
        e.preventDefault();
        sideWidth.value = w;
      }} />
  );
}

export function SidePanel() {
  const a = shownActivities().find((x) => x.id === activityView.value);
  if (!a) return null;
  const body =
    a.id === "model" ? <Outline /> :
    a.id === "files" ? <FilesPanel /> :
    a.id === "experiments" ? <ExperimentsPanel /> :
    a.id === "results" ? <ResultsPanel /> :
    a.id === "search" ? <SearchPanel /> :
    a.id === "llm" ? <LlmPanel /> :
    <GitPanel />;

  if (sideDetached.value) {
    return (
      <DetachedFrame title={L(a.label)} initialPos={{ x: 80, y: 60 }} width={340} height={500} onDock={() => { sideDetached.value = false; }}>
        {body}
      </DetachedFrame>
    );
  }
  return (
    <aside class="sidepanel" aria-label={L(a.label)} data-tour="panel.content" style={{ width: `${sideWidth.value}px` }}>
      <SideResizeHandle label={L(a.label)} />
      <div class="panel-head">
        <span>{L(a.label)}</span>
        <span>
          <button class="icon-btn" aria-label={`Detach ${a.label} panel`} title={$t("panels.detach_panel_to_its_own_window")}
            onClick={() => { sideDetached.value = true; }}>
            <Icon name="popout" />
          </button>
          <button class="icon-btn" aria-label={`Close ${a.label}`} title={`Close ${a.label}`} onClick={closeSidePanel}>
            <Icon name="close" />
          </button>
        </span>
      </div>
      <div class="panel-body">{body}</div>
    </aside>
  );
}

const OUTLINE_GROUPS: { kind: string; label: string }[] = [
  { kind: "extensions", label: "Extensions" },
  { kind: "includes", label: "Includes" },
  { kind: "globals", label: "Globals" },
  { kind: "breed", label: "Breeds" },
  { kind: "variables", label: "Agent variables" },
  { kind: "procedure", label: "Procedures" },
  { kind: "reporter", label: "Reporters" },
];
const outlineGrouped = signal(true);
const outlineFilter = signal("");

function kindLabel(e: OutlineEntry): string {
  switch (e.kind) {
    case "extensions": return "extension";
    case "includes": return "include";
    case "globals": return "global";
    case "breed": return e.group ?? "breed";
    case "variables": return e.group ?? "";
    case "procedure": return "to";
    case "reporter": return e.returns ?? "to-report";
    default: return e.kind;
  }
}

function breedDetail(e: OutlineEntry): string {
  const link = e.group === "directed-link-breed" ? "directed link" : e.group === "undirected-link-breed" ? "undirected link" : "";
  return [e.detail, link && `(${link})`].filter(Boolean).join(" ");
}

function OutlineRow({ e, label }: { e: OutlineEntry; label?: string }) {
  const detail = e.kind === "breed" ? breedDetail(e) : e.detail;
  const what = e.kind === "reporter" && e.returns ? `, reports ${e.returns}` : "";
  return (
    <li>
      <button onClick={() => { activeDoc.value = "model"; modelTab.value = "code"; setTimeout(() => revealOffset(e.start), 30); }}
        title={`${e.name}${detail ? " " + detail : ""}${what}, line ${e.line}`}>
        {label !== undefined && <span class="kind">{label}</span>}
        <span>{e.name}</span>
        {detail && <span class="detail">{detail}</span>}
      </button>
    </li>
  );
}

function OutlineGroup({ label, list, sub }: { label: string; list: OutlineEntry[]; sub?: boolean }) {
  const typed = list.some((e) => e.returns);
  return (
    <details open class={sub ? "outline-group outline-subgroup" : "outline-group"}>
      <summary>{label} <span class="muted">({list.length})</span></summary>
      <ul class="tree" aria-label={label}>{list.map((e) => <OutlineRow e={e} label={typed ? e.returns ?? "" : undefined} />)}</ul>
    </details>
  );
}

function VariablesGroup({ label, list }: { label: string; list: OutlineEntry[] }) {
  const owners = [...new Set(list.map((e) => e.group ?? ""))];
  return (
    <details open class="outline-group">
      <summary>{label} <span class="muted">({list.length})</span></summary>
      {owners.map((o) => <OutlineGroup label={o} list={list.filter((e) => (e.group ?? "") === o)} sub />)}
    </details>
  );
}

function Outline() {
  const m = model.value;
  if (!m) return <p class="empty-note">{$t("panels.open_a_model_to_see_its")}</p>;
  const all = outline.value;
  if (all.length === 0) return <p class="empty-note">{$t("panels.the_code_has_no_declarations_or")}</p>;
  const f = outlineFilter.value.trim().toLowerCase();
  const items = f
    ? all.filter((e) => [e.name, e.detail, e.group, e.returns].filter(Boolean).join(" ").toLowerCase().includes(f))
    : all;
  return (
    <div class="outline">
      <div class="outline-bar">
        <input type="search" placeholder={$t("panels.filter")} aria-label={$t("panels.filter_the_outline")} value={outlineFilter.value}
          onInput={(e) => { outlineFilter.value = (e.target as HTMLInputElement).value; }} />
        <button class="btn small" aria-pressed={outlineGrouped.value} title={$t("panels.group_by_kind_or_list_in")}
          onClick={() => { outlineGrouped.value = !outlineGrouped.value; }}>{outlineGrouped.value ? "Grouped" : "In order"}</button>
      </div>
      {items.length === 0 && <p class="empty-note">{$t("panels.nothing_matches")}</p>}
      {outlineGrouped.value ? (
        OUTLINE_GROUPS.map((g) => {
          const list = items.filter((e) => e.kind === g.kind);
          if (!list.length) return null;
          return g.kind === "variables" ? <VariablesGroup label={g.label} list={list} /> : <OutlineGroup label={g.label} list={list} />;
        })
      ) : (
        <ul class="tree" aria-label={$t("panels.outline")}>{items.map((e) => <OutlineRow e={e} label={kindLabel(e)} />)}</ul>
      )}
    </div>
  );
}

// ---- bottom panel -------------------------------------------------------------------------

const TABS: { id: BottomTab; label: string }[] = [
  { id: "command", label: "Command Center" },
  { id: "terminal", label: "Terminal" },
  { id: "output", label: "Output" },
  { id: "problems", label: "Problems" },
  { id: "log", label: "Log" },
  { id: "activity", label: "Activity" },
];

export function BottomPanel() {
  const open = bottomOpen.value;
  const tabContent = (
    <div style="flex:1;min-height:0;display:flex;flex-direction:column" role="tabpanel">
      {bottomTab.value === "command" && <CommandCenter />}
      {bottomTab.value === "terminal" && <TerminalPane />}
      {bottomTab.value === "output" && <ScrollLog text={output.value} label="Model output" />}
      {bottomTab.value === "problems" && (
        <div class="bottom-body" role="list" aria-label={$t("panels.problems")}>
          {problems.value.length === 0 ? <span class="muted">{$t("panels.no_problems")}</span> : problems.value.map((p) => (
            <div class="list-row lvl-error" role="listitem">
              <span class="t">{p.source}</span>
              <button class="btn small" style="border:0;background:transparent;color:inherit;height:auto;padding:0;text-align:left"
                onClick={() => { if (p.span) { activeDoc.value = "model"; modelTab.value = "code"; setTimeout(() => revealOffset(p.span![0]), 30); } }}>
                {p.text}
              </button>
            </div>
          ))}
        </div>
      )}
      {bottomTab.value === "log" && (
        <div class="bottom-body" role="log" aria-label={$t("panels.log")}>
          {log.value.map((l) => (
            <div class={`list-row lvl-${l.level}`}><span class="t">{new Date(l.time).toLocaleTimeString()}</span><span>{l.text}</span></div>
          ))}
        </div>
      )}
      {bottomTab.value === "activity" && (
        <div class="bottom-body" role="log" aria-label={$t("panels.activity")}>
          {activity.value.map((a) => <ActivityRow a={a} />)}
        </div>
      )}
    </div>
  );

  if (bottomDetached.value) {
    return (
      <DetachedFrame title={$t("panels.bottom_panel")} initialPos={{ x: 160, y: 260 }} width={680} height={320} onDock={() => { bottomDetached.value = false; }}>
        <div class="bottom-tabs" role="tablist">
          {TABS.map((t) => (
            <button class="tab" role="tab" aria-selected={bottomTab.value === t.id}
              onClick={() => { bottomTab.value = t.id; }}>
              {L(t.label)}{t.id === "problems" && problems.value.length ? ` (${problems.value.length})` : ""}
            </button>
          ))}
        </div>
        {tabContent}
      </DetachedFrame>
    );
  }

  return (
    <section class={`bottompanel${open ? "" : " collapsed"}`} aria-label={$t("panels.bottom_panel")}>
      <div class="bottom-tabs" role="tablist">
        {TABS.map((t) => (
          <button class="tab" role="tab" aria-selected={open && bottomTab.value === t.id}
            onClick={() => { bottomTab.value = t.id; bottomOpen.value = true; }}>
            {L(t.label)}{t.id === "problems" && problems.value.length ? ` (${problems.value.length})` : ""}
          </button>
        ))}
        <span class="spacer" />
        <button class="icon-btn" aria-label={$t("panels.detach_the_bottom_panel")} title={$t("panels.detach_panel_to_its_own_window")}
          onClick={() => { bottomDetached.value = true; bottomOpen.value = true; }}><Icon name="popout" /></button>
        <button class="icon-btn" aria-label={open ? "Hide the bottom panel" : "Show the bottom panel"} title={$t("panels.ctrl_j")}
          onClick={() => { bottomOpen.value = !open; }}><Icon name="panelBottom" /></button>
      </div>
      {open && tabContent}
    </section>
  );
}

// ---- embedded terminal --------------------------------------

interface TermEntry {
  cwd: string;
  cmd: string;
  stdout: string;
  stderr: string;
  exitCode: number;
}

const termHistory = signal<TermEntry[]>([]);
const termWithSecrets = signal(false);

function TerminalPane() {
  const m = model.value;
  const [cwd, setCwd] = useState("");
  const [shell, setShell] = useState("");
  const [secretNames, setSecretNames] = useState<string[]>([]);
  const [input, setInput] = useState("");
  const [busy, setBusy] = useState(false);
  const cmdHist = useRef<string[]>([]);
  const pos = useRef(-1);
  const outRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!m) return;
    invoke<{ cwd: string; shell: string; secretNames: string[] }>("terminal_info", { id: m.id })
      .then((info) => {
        setCwd(info.cwd);
        setShell(info.shell);
        setSecretNames(info.secretNames);
      })
      .catch(() => {});
  }, [m?.id]);

  useEffect(() => {
    const el = outRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [termHistory.value.length]);

  if (!m) return null;

  const run = async () => {
    const cmd = input.trim();
    if (!cmd || busy) return;
    setInput("");
    cmdHist.current = [cmd, ...cmdHist.current.filter((x) => x !== cmd)].slice(0, 100);
    pos.current = -1;
    setBusy(true);
    try {
      const r = await invoke<{ cwd: string; stdout: string; stderr: string; exitCode: number; secretsPassed: string[] }>(
        "terminal_run",
        { id: m.id, command: cmd, withSecrets: termWithSecrets.value },
      );
      setCwd(r.cwd);
      termHistory.value = [
        ...termHistory.value.slice(-199),
        { cwd: r.cwd, cmd, stdout: r.stdout, stderr: r.stderr, exitCode: r.exitCode },
      ];
    } catch (e) {
      showToast(errorText(e));
    }
    setBusy(false);
  };

  return (
    <div class="cc" aria-label={$t("panels.terminal")}>
      <div style="display: flex; align-items: center; gap: 10px; padding: 2px 10px; border-bottom: 1px solid var(--border); font-size: 11px">
        <span class="mono muted" title={$t("panels.current_working_directory")}>{cwd || m.path}</span>
        {shell && <span class="muted">({shell})</span>}
        <span class="spacer" style="flex: 1" />
        <label style="display: inline-flex; align-items: center; gap: 4px; cursor: pointer"
          title={$t("panels.project_secrets_are_excluded_from_the")}>
          <input
            type="checkbox"
            checked={termWithSecrets.value}
            onChange={(e) => {
              const on = (e.target as HTMLInputElement).checked;
              termWithSecrets.value = on;
              if (on) addActivity("Enabled project secrets for the terminal");
            }}
          />
          Pass project secrets to this terminal
          {secretNames.length > 0 && <span class="muted">({secretNames.join(", ")})</span>}
        </label>
        <button class="btn small" onClick={() => { termHistory.value = []; }}>{$t("panels.clear")}</button>
      </div>
      <div class="cc-out mono" ref={outRef} role="log" aria-label={$t("panels.terminal_output")}>
        {termHistory.value.length === 0 && (
          <span class="muted">
            Shell commands run in the project folder. {termWithSecrets.value ? "Project secrets are passed to this terminal." : "No project secrets are in this terminal's environment."}
          </span>
        )}
        {termHistory.value.map((e) => (
          <div style="margin-bottom: 4px">
            <div class="cc-line cc-input"><span class="muted">{e.cwd}&gt; </span>{e.cmd}</div>
            {e.stdout && <div class="cc-line cc-printed">{e.stdout.replace(/\n$/, "")}</div>}
            {e.stderr && <div class="cc-line cc-error">{e.stderr.replace(/\n$/, "")}</div>}
          </div>
        ))}
      </div>
      <form class="cc-in" onSubmit={(e) => { e.preventDefault(); void run(); }}>
        <span class="mono muted small">&gt;</span>
        <input
          id="terminal-input"
          type="text"
          class="mono"
          placeholder={$t("panels.type_a_shell_command_and_press")}
          aria-label={$t("panels.terminal_command")}
          value={input}
          disabled={busy}
          onInput={(e) => setInput((e.target as HTMLInputElement).value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowUp" && cmdHist.current.length > 0) {
              e.preventDefault();
              pos.current = Math.min(pos.current + 1, cmdHist.current.length - 1);
              setInput(cmdHist.current[pos.current]);
            } else if (e.key === "ArrowDown") {
              e.preventDefault();
              pos.current = Math.max(pos.current - 1, -1);
              setInput(pos.current >= 0 ? cmdHist.current[pos.current] : "");
            }
          }}
        />
        <button class="btn small" type="submit" disabled={busy || !input.trim()}>
          {busy ? "Running…" : "Run"}
        </button>
      </form>
    </div>
  );
}

/** One Activity entry; a client's edit can be opened to see its change. */
function ActivityRow({ a }: { a: ActivityEntry }) {
  const [open, setOpen] = useState(false);
  return (
    <div class="list-row activity-row">
      <span class="t">{new Date(a.time).toLocaleTimeString()}</span><span class="t">{a.actor}</span>
      <span class="grow-text">{a.text}
        {a.change && !a.change.unchanged && (
          <> <button class="link-btn small" aria-expanded={open} onClick={() => setOpen(!open)}>{open ? "Hide change" : "Show change"}</button>
            {open && <ChangePreview ch={a.change} />}</>
        )}
      </span>
    </div>
  );
}

function ScrollLog({ text, label }: { text: string; label: string }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => { const el = ref.current; if (el) el.scrollTop = el.scrollHeight; }, [text]);
  return <div class="bottom-body" ref={ref} role="log" aria-label={label}>{text || <span class="muted">{$t("panels.nothing_printed_yet")}</span>}</div>;
}

function Highlighted({ text, c }: { text: string; c: Classifier }) {
  return <>{tokenize(text, c).map((tk) => (tk.cls ? <span class={`syn-${tk.cls}`}>{tk.text}</span> : tk.text))}</>;
}

function CommandCenter() {
  const [agents, setAgents] = useState("observer");
  const history = useRef<string[]>([]);
  const pos = useRef(-1);
  const out = useRef<HTMLDivElement>(null);
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const agentsRef = useRef(agents);
  agentsRef.current = agents;
  const lines = ccLines.value;
  const globals = (model.value?.widgets ?? []).map((w) => ("variable" in w.data ? w.data.variable : "")).filter(Boolean);
  const classifier = new Classifier(languageNames.value, modelNames(outline.value, globals));
  useEffect(() => { const el = out.current; if (el) el.scrollTop = el.scrollHeight; }, [lines]);
  useEffect(() => { loadLanguageNames(); }, [model.value?.id, engine.value.state]);
  const disabled = !model.value || engine.value.state !== "ready";

  useEffect(() => {
    if (!host.current) return;
    const setDoc = (v: EditorView, text: string) => v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: text }, selection: { anchor: text.length } });
    const send = (v: EditorView) => {
      const text = v.state.doc.toString();
      if (!text.trim()) return true;
      runCommand(text, agentsRef.current);
      history.current = [text, ...history.current.filter((h) => h !== text)].slice(0, 100);
      pos.current = -1;
      setDoc(v, "");
      return true;
    };
    const v = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: "",
        extensions: [
          ccLanguage.of(netlogoLanguage(new Classifier(languageNames.value, null))),
          syntaxHighlighting(highlight),
          ccEditable.of(EditorView.editable.of(true)),
          EditorState.transactionFilter.of((tr) => (tr.newDoc.lines > 1 ? [] : tr)),
          EditorView.contentAttributes.of({ "aria-label": "Command", id: "cc-input" }),
          placeholderExt(`Type a NetLogo command and press Enter`),
          keymap.of([
            { key: "Enter", run: send },
            { key: "ArrowUp", run: (ed) => { if (!history.current.length) return true; pos.current = Math.min(pos.current + 1, history.current.length - 1); setDoc(ed, history.current[pos.current]); return true; } },
            { key: "ArrowDown", run: (ed) => { pos.current = Math.max(pos.current - 1, -1); setDoc(ed, pos.current >= 0 ? history.current[pos.current] : ""); return true; } },
            ...defaultKeymap,
          ]),
        ],
      }),
    });
    view.current = v;
    return () => { v.destroy(); view.current = null; };
  }, []);
  useEffect(() => {
    view.current?.dispatch({ effects: ccLanguage.reconfigure(netlogoLanguage(classifier)) });
  }, [languageNames.value, outline.value, model.value?.widgets]);
  useEffect(() => {
    view.current?.dispatch({ effects: ccEditable.reconfigure(EditorView.editable.of(!disabled)) });
  }, [disabled]);

  return (
    <div class="cc">
      <div class="cc-out mono" ref={out} role="log" aria-label={$t("panels.command_center_output")}>
        {lines.length === 0 && <span class="muted">{$t("panels.type_netlogo_commands_below_they_run", { agents: agents })}</span>}
        {lines.map((l) => l.kind === "input"
          ? <div class="cc-line cc-input"><span class="muted">{l.agents}&gt; </span><Highlighted text={l.text} c={classifier} /></div>
          : l.kind === "error"
            ? <div class="cc-line cc-error" role="alert">{l.text}</div>
            : <div class="cc-line cc-printed">{l.text.replace(/\n$/, "")}</div>)}
      </div>
      <form class="cc-in" onSubmit={(e) => e.preventDefault()}>
        <label class="sr-only" for="cc-agents">{$t("panels.run_as")}</label>
        <select id="cc-agents" value={agents} onChange={(e) => setAgents((e.target as HTMLSelectElement).value)}>
          <option value="observer">{$t("panels.observer")}</option>
          <option value="turtles">{$t("panels.turtles")}</option>
          <option value="patches">{$t("panels.patches")}</option>
          <option value="links">{$t("panels.links")}</option>
        </select>
        <div class={`cc-editor${disabled ? " disabled" : ""}`} ref={host} />
        <button class="btn small" type="button" disabled={disabled}
          onClick={() => { const v = view.current; if (!v) return; const text = v.state.doc.toString(); if (!text.trim()) return;
            runCommand(text, agents); history.current = [text, ...history.current.filter((h) => h !== text)].slice(0, 100);
            v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: "" } }); v.focus(); }}>{$t("panels.run")}</button>
      </form>
    </div>
  );
}

const ccLanguage = new Compartment();
const ccEditable = new Compartment();

// ---- status bar ---------------------------------------------------------------------------

interface GitStatus { branch: string; changed: number }

function useGitStatus(id: number | undefined, saved: boolean): GitStatus | null {
  const [g, setG] = useState<GitStatus | null>(null);
  useEffect(() => {
    if (id === undefined) { setG(null); return; }
    let live = true;
    const load = () => invoke<GitStatus | null>("git_status", { id }).then((r) => { if (live) setG(r); }).catch(() => {});
    load();
    const t = window.setInterval(load, 15000);
    return () => { live = false; clearInterval(t); };
    // gitView changes whenever the Git panel stages, commits or switches branch.
  }, [id, saved, gitView.value]);
  return g;
}

export function StatusBar() {
  const e = engine.value;
  const m = model.value;
  const git = useGitStatus(m?.id, !dirty.value);
  // The engine the open model runs on, with its label.
  const shown = engineIndicator(e, m?.engine, m ? project.value?.engineLabel : null);
  const state = !m ? "" : running.value ? $t("status.running") : m.compiled ? $t("status.compiled") : $t("status.compile_errors");
  return (
    <footer class="statusbar" aria-label={$t("panels.status")}>
      <span title={shown.title} data-tour="status.engine"><span class={`state-dot${e.state === "ready" ? " on" : ""}`} aria-hidden="true" />{shown.text}</span>
      {m && <span>{state}</span>}
      {m && <span>{$t("status.ticks", { n: ticks.value ?? "–" })}</span>}
      {notApplied.value && <span>{$t("panels.changes_not_applied")}</span>}
      <span class="grow" />
      {m && <HubNetStatus id={m.id} />}
      <ApprovalStatus />
      {gabmOn() && <LlmUsageStatus />}
      {problems.value.length > 0 && <span>{$t("status.problems", { n: problems.value.length })}</span>}
      {git && <button class="status-btn" onClick={() => { activityView.value = "git"; }}
        title={$t("status.git_title", { n: git.changed })}>
        <Icon name="git" /> {git.branch}{git.changed ? $t("status.git_changed", { n: git.changed }) : ""}</button>}
      {m && <span>{!m.path ? $t("status.not_saved_yet") : dirty.value ? $t("status.unsaved") : $t("status.saved")}</span>}
      {m && <span title={m.path || m.name} class="status-path" style={{ maxWidth: "40vw", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{m.path || m.name}</span>}
    </footer>
  );
}
