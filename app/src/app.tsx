// The project window: menus, activity bar, side panel, the model document
// with its Interface, Info and Code tabs, the right and bottom panels, and the status bar.

import { useEffect, useRef, useState } from "preact/hooks";
import { ContextMenu, type MenuItem, isMenuKey, showContextMenu } from "./shell/menu";
import { DiffDoc, compareCode } from "./editor/diff";
import { ConfirmDialog, UserDialog } from "./shell/dialog";
import { PlotEditor } from "./interface/plotui";
import { SliderEditor } from "./interface/sliderdialogui";
import { DiskBanner, RecoveryDialog } from "./project/recovery";
import { NetLogoOfferBanner } from "./engine/fallback";
import { HelpDialog, helpPage } from "./shell/help";
import { cmdTitle, menuName, runCommand, shownCommands, type Command } from "./commands";
import { Icon, LogosMark } from "./icons";
import { InterfaceTab, PopOutView } from "./interface/tab";
import { InfoTab } from "./info/tab";
import { CodeTab } from "./editor/code";
import { FlowchartTab } from "./flow/tab";
import { View3DTab } from "./view3d/tab";
import { NewNotebookDialog, NotebooksTab, useModelNotebooks } from "./notebook/tab";
import { withNotebooksTab } from "./notebook/tablogic";
import { RightPanel } from "./shell/inspector";
import { ActivityBar, BottomPanel, SidePanel, StatusBar } from "./shell/panels";
import { Palette } from "./shell/palette";
import { SettingsDialog } from "./settings/settings";
import { Walkthrough, walkthroughOpen } from "./firstrun/setup";
import { ExtensionsDialog, extensionsOpen } from "./engine/extensions";
import { PublishDialog, publishOpen } from "./export/dialog";
import { featureOn } from "./features";
import { Launcher } from "./firstrun/launcher";
import { ProjectDoc, SecretsDoc } from "./project/project";
import { DashboardDoc, ExperimentDoc } from "./experiments/panel";
import { MakeAssignmentDoc, PartDoc, PresetDoc, SubmissionDoc, SweepDoc } from "./classroom/tab";
import { CallLogDoc } from "./assistant/calllog";
import { BridgeDoc } from "./assistant/bridge";
import { BehaviorDoc } from "./toolpanels/behavior";
import { EcologyDoc } from "./toolpanels/ecology";
import { AddHubDoc } from "./addhub/hub";
import { LibraryDoc, LibraryStandalone } from "./library/page";
import { libraryStandalone } from "./library/open";
import { EquationDoc } from "./equation/tab";
import { DataDoc } from "./project/data";
import { NotebookDoc } from "./notebook/document";
import { NlsDoc } from "./editor/nlsdoc";
import { FileDoc } from "./project/foldertreeview";
import { aiOn } from "./settings/aisettings";
import { ChatPanel, chatOpen, requestChart, toggleChat } from "./assistant/panel";
import { GitDiffDoc, gitDiffTitle } from "./project/git";
import { frames } from "./view2d/frames";
import { ipc } from "./ipc";
import { ApprovalTray } from "./assistant/approvals";
import { RemoteSwitch } from "./settings/companion";
import { isModern, ModeRow } from "./shell/floating";
import { assistantFloats, FloatingAssistant, floatOpen, ModelPicker, toggleAsk } from "./assistant/floating";
import { LibraryDialog } from "./library/library";
import { NewPlaceDoc, NewPlaceStandalone } from "./newplace/page";
import { newPlaceStandalone } from "./newplace/hooks";
import { AddPlacePage, addPlaceFor } from "./newplace/addplace";
import { toggleInspectors } from "./shell/panelclose";
import {
  activeDoc, closeDoc, closeModel, dirty, docs, engine, model, modelTab, notApplied, opening, paletteOpen, rightOpen, settingsOpen, sideDoc,
  saveFailure, saveModelAs, toast, viewPopped, type Doc, type ModelTab,
} from "./state";
import { $t, tOr } from "./i18n";
import { saveCopyHint, writeErrorWords } from "./library/librarylogic";
import { UpdateNotice } from "./update/update";

/** "Opening Dust-Bowl-fixed…" while a model opens, with the time it has taken. */
function OpeningNote() {
  const o = opening.value;
  const [, setNow] = useState(0);
  useEffect(() => {
    if (!o) return;
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, [o?.since]);
  if (!o) return null;
  const seconds = Math.floor((Date.now() - o.since) / 1000);
  const netlogo = !!engine.value.hello?.netlogoVersion;
  return (
    <div class="opening-note" role="status" aria-live="polite">
      <div><strong>{$t("app.opening_name", { name: o.name })}</strong>{seconds >= 1 && <span class="muted"> {seconds} s</span>}</div>
      <div class="bar indeterminate" aria-hidden="true"><span /></div>
      {seconds >= 4 && netlogo && <div class="muted small">NetLogo reads and compiles the model; a large one takes up to half a minute.</div>}
    </div>
  );
}

const MENUS: Command["menu"][] = ["File", "Edit", "View", "Model", "Run", "Tools", "Help"];

function Menus() {
  const [open, setOpen] = useState<string | null>(null);
  const bar = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const close = (e: MouseEvent) => { if (!bar.current?.contains(e.target as Node)) setOpen(null); };
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, []);
  /** Left and Right move to the neighboring menu, opened when one is open. */
  const moveMenu = (e: KeyboardEvent, from: string, step: number) => {
    e.preventDefault();
    const i = MENUS.indexOf(from as (typeof MENUS)[number]);
    const next = MENUS[(i + step + MENUS.length) % MENUS.length];
    if (open !== null) setOpen(next);
    const buttons = bar.current?.querySelectorAll<HTMLButtonElement>(":scope > .menu > button");
    buttons?.[MENUS.indexOf(next)]?.focus();
  };
  return (
    <div class="menubar" role="menubar" ref={bar}>
      {MENUS.map((name) => {
        const items = shownCommands().filter((c) => c.menu === name);
        const extra: Command[] = name === "Help"
          ? [{ id: "help.palette", title: "All commands…", menu: "Help" as const, key: "Ctrl+Shift+P", run: () => { paletteOpen.value = true; } }]
          : name === "Edit" ? [{ id: "edit.note", title: "In the code editor, Ctrl+Z, Ctrl+Y and Ctrl+F work on the code", menu: "Edit" as const, enabled: () => false, run: () => {} }]
          : name === "Tools" ? [{ id: "tools.settings", title: "Settings…", menu: "Tools" as const, run: () => { settingsOpen.value = true; } }]
          : [];
        // About stays last in Help, as in other apps.
        const last = items.filter((c) => c.id === "help.about");
        const all = [...items.filter((c) => !last.includes(c)), ...extra, ...last];
        return (
          <div class="menu">
            <button role="menuitem" aria-haspopup="true" aria-expanded={open === name}
              data-tour={`menu.${name.toLowerCase()}`}
              onClick={() => setOpen(open === name ? null : name)}
              // Once a menu is open, pointing at another opens that one instead, as in other apps.
              onMouseEnter={(e) => { if (open !== null && open !== name) { setOpen(name); (e.currentTarget as HTMLButtonElement).focus(); } }}
              onKeyDown={(e) => {
                if (e.key === "Escape") setOpen(null);
                else if (e.key === "ArrowRight" || e.key === "ArrowLeft") moveMenu(e, name, e.key === "ArrowRight" ? 1 : -1);
              }}>{menuName(name)}</button>
            {open === name && (
              <ul class="menu-list" role="menu" aria-label={menuName(name)}>
                {all.map((c) => c.items ? <SubMenu c={c} close={() => setOpen(null)} /> : (
                  <li role="none">
                    <button role="menuitem" disabled={c.enabled ? !c.enabled() : false} title={c.tip && c.enabled && !c.enabled() ? c.tip : undefined}
                      onClick={() => { setOpen(null); runCommand(c); }}
                      onKeyDown={(e) => {
                        if (e.key === "Escape") setOpen(null);
                        else if (e.key === "ArrowRight" || e.key === "ArrowLeft") moveMenu(e, name, e.key === "ArrowRight" ? 1 : -1);
                      }}>
                      <span>{cmdTitle(c)}</span>{c.key && <span class="kbd">{c.key}</span>}
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        );
      })}
    </div>
  );
}

/** A menu entry with a submenu beside it (File › Open Recent): shown while it's pointed
 * at or has focus; Right goes into it, Left and Escape come back. */
function SubMenu({ c, close }: { c: Command; close: () => void }) {
  const li = useRef<HTMLLIElement>(null);
  // Open by a click or Right as well as by pointing, so the keyboard can reach a list that is
  // otherwise hidden (a hidden button can't take focus).
  const [open, setOpen] = useState(false);
  const items = c.items!();
  const disabled = items.length === 0;
  // Steps over greyed-out entries, which can't take focus.
  const focusItem = (i: number, step = 1) => {
    const bs = li.current?.querySelectorAll<HTMLButtonElement>(".submenu button");
    if (!bs?.length) return;
    for (let k = 0; k < bs.length; k++) {
      const b = bs[(((i + k * step) % bs.length) + bs.length) % bs.length];
      if (!b.disabled) { b.focus(); return; }
    }
  };
  const enter = () => { setOpen(true); setTimeout(() => focusItem(0), 0); };
  return (
    <li role="none" class={`has-submenu${open ? " open" : ""}`} ref={li}>
      <button role="menuitem" aria-haspopup="true" aria-expanded={open} disabled={disabled}
        onClick={enter}
        onKeyDown={(e) => {
          if (e.key === "ArrowRight") { e.preventDefault(); e.stopPropagation(); enter(); }
          else if (e.key === "Escape") close();
        }}>
        <span>{cmdTitle(c)}</span><Icon name="chevronRight" />
      </button>
      {!disabled && (
        <ul class="menu-list submenu" role="menu" aria-label={cmdTitle(c)}>
          {items.map((it, i) => (
            <li role="none">
              <button role="menuitem" title={it.tip ?? it.id} disabled={it.disabled}
                onClick={() => { close(); it.run(); }}
                onKeyDown={(e) => {
                  const n = items.length;
                  if (e.key === "ArrowDown") { e.preventDefault(); focusItem((i + 1) % n); }
                  else if (e.key === "ArrowUp") { e.preventDefault(); focusItem((i - 1 + n) % n, -1); }
                  else if (e.key === "ArrowLeft" || e.key === "Escape") {
                    e.preventDefault(); e.stopPropagation();
                    setOpen(false);
                    li.current?.querySelector<HTMLButtonElement>(":scope > button")?.focus();
                  }
                }}>
                <span>{it.title}</span>{it.detail && <span class="kbd">{it.detail}</span>}
              </button>
            </li>
          ))}
        </ul>
      )}
    </li>
  );
}

function docTitle(d: Doc): string {
  switch (d.kind) {
    case "model": return model.value?.name ?? "Model";
    case "project": return "Project";
    case "secrets": return "Secrets";
    case "experiment": return `Experiment ${d.name}`;
    case "sweep": return "New sweep";
    case "preset": return d.name ? `Preset ${d.name}` : "New preset";
    case "part": return d.name;
    case "assignment": return "Make an assignment";
    case "submission": return `Submission ${d.path.split(/[\\/]/).pop() ?? ""}`;
    case "dashboard": return `Run: ${d.name}`;
    case "calllog": return `LLM calls: ${d.name}`;
    case "gitdiff": return gitDiffTitle(d.source);
    case "bridge": return "LLM bridge";
    case "behavior": return "Agent behavior";
    case "ecology": return "Environmental modules";
    case "addhub": return "Add to this model";
    case "newplace": return addPlaceFor.value !== null ? "Add a place" : "New place";
    case "equation": return "Equation in code";
    case "welcome": return "Welcome";
    case "library": return "Module Library";
    case "data": return d.path.split("/").pop() ?? d.path;
    case "notebook": return d.path.split("/").pop() ?? d.path;
    case "nls": return d.path.split("/").pop() ?? d.path;
    case "file": return d.path.split("/").pop() ?? d.path;
    case "diff": return `Compare: ${d.label}`;
  }
}

function tabMenu(e: MouseEvent | KeyboardEvent, d: Doc) {
  const items: MenuItem[] = [];
  const isSide = sideDoc.value === d.id;
  const isActive = activeDoc.value === d.id;
  if (isSide) items.push({ label: $t("app.item.close_the_side_view"), run: () => { sideDoc.value = null; } });
  else if (!isActive) items.push({ label: $t("app.item.open_to_the_side"), run: () => { sideDoc.value = d.id; } });
  else {
    const other = docs.value.find((x) => x.id !== d.id && x.id !== sideDoc.value);
    items.push({
      label: $t("app.item.open_to_the_side"), disabled: !other,
      run: () => { sideDoc.value = d.id; if (other) activeDoc.value = other.id; },
    });
  }
  if (sideDoc.value && !isSide) items.push({ label: $t("app.item.swap_sides"), run: () => { const s = sideDoc.value!; sideDoc.value = activeDoc.value; activeDoc.value = s; } });
  if (d.kind === "model") {
    items.push("separator",
      { label: $t("app.item.compare_saved"), run: () => void compareCode({ kind: "saved" }) },
      { label: $t("app.item.compare_head"), run: () => void compareCode({ kind: "head" }) },
      { label: $t("app.item.compare_other"), run: () => void compareCode("pick") });
  }
  items.push("separator", { label: $t("app.item.close"), run: () => { if (d.kind === "model") closeModel(); else closeDoc(d.id); } });
  showContextMenu(e, `${docTitle(d)} tab`, items);
}

function DocTabs() {
  const m = model.value!;
  const bar = useRef<HTMLDivElement>(null);
  // With more tabs than fit, the bar scrolls: the active one is kept in view.
  useEffect(() => {
    bar.current?.querySelector<HTMLElement>('[aria-selected="true"]')?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [activeDoc.value, docs.value.length]);
  return (
    <div class="doc-tabs" role="tablist" aria-label={$t("app.documents")} ref={bar}>
      {docs.value.map((d) => {
        const active = activeDoc.value === d.id;
        return (
          <div class={`doc-tab${active ? "" : " inactive"}${sideDoc.value === d.id ? " side" : ""}`} role="tab" aria-selected={active} tabIndex={0}
            title={d.kind === "model" ? m.path : docTitle(d)}
            onClick={() => { if (sideDoc.value === d.id) return; activeDoc.value = d.id; }}
            onContextMenu={(e) => tabMenu(e, d)}
            onKeyDown={(e) => {
              if (e.key === "Enter" || e.key === " ") activeDoc.value = d.id;
              if (isMenuKey(e)) tabMenu(e, d);
            }}>
            {d.kind === "model" && dirty.value && <span class="dot" aria-label={$t("app.unsaved_changes")} />}
            <span class="tab-title">{docTitle(d)}</span>
            {d.kind === "model" && m.readOnly && <span class="ro-tag" title={$t("app.logos_can_t_write_to_this")}>read-only</span>}
            <button class="icon-btn close" aria-label={`Close ${docTitle(d)}`}
              onClick={(e) => { e.stopPropagation(); if (d.kind === "model") closeModel(); else closeDoc(d.id); }}>
              <Icon name="close" />
            </button>
          </div>
        );
      })}
    </div>
  );
}

function ModelDocument() {
  const m = model.value;
  const viewRef = useRef<number | null>(null);
  // Attach the view stream once per model.
  useEffect(() => {
    if (!m) return;
    if (viewRef.current === m.id) return;
    viewRef.current = m.id;
    frames.reset();
    ipc.attachView(m.id, frames.receive).catch(() => {});
  }, [m?.id]);
  const nbs = useModelNotebooks();
  // The Notebooks tab goes when its model has no notebook (another model opened, or the last one removed).
  useEffect(() => { if (m && nbs.loaded && nbs.entries.length === 0 && modelTab.value === "notebooks") modelTab.value = "interface"; }, [m?.id, nbs.loaded, nbs.entries.length]);
  if (!m) return null;
  const tabs: { id: ModelTab; label: string }[] = withNotebooksTab<ModelTab>([
    { id: "interface", label: "Interface" }, { id: "info", label: "Info" }, { id: "code", label: "Code" },
    { id: "flowchart", label: "Flowchart" }, { id: "landscape", label: "3D view" },
  ], nbs.entries);
  const doc = docs.value.find((d) => d.id === activeDoc.value) ?? docs.value[0];
  const side = docs.value.find((d) => d.id === sideDoc.value && d.id !== doc?.id);
  return (
    <div class="split">
      <DocTabs />
      <div class={side ? "doc-split" : "doc-single"}>
        <div class="doc-pane" data-tour="page.content" aria-label={doc ? docTitle(doc) : "Document"}>{doc ? <DocContent doc={doc} tabs={tabs} /> : null}</div>
        {side && (
          <div class="doc-pane side" aria-label={`${docTitle(side)}, beside`}>
            <div class="side-head"><span>{docTitle(side)}</span>
              <button class="icon-btn" aria-label={$t("app.close_the_side_view")} onClick={() => { sideDoc.value = null; }}><Icon name="close" /></button></div>
            {side.kind === "model" && doc?.kind === "model" ? null : <DocContent doc={side} tabs={tabs} />}
          </div>
        )}
      </div>
    </div>
  );
}

function DocContent({ doc, tabs }: { doc: Doc; tabs: { id: ModelTab; label: string }[] }) {
  return (
    <>
      {doc.kind === "model" ? (
        <>
          <div class="subtabs" role="tablist" aria-label={$t("app.model_tabs")}>
            {tabs.map((t) => (
              <button role="tab" aria-selected={modelTab.value === t.id} data-tour={`tab.${t.id}`} onClick={() => { modelTab.value = t.id; }}>{tOr(`tab.${t.id}`, t.label)}</button>
            ))}
            <span class="spacer" />
            {notApplied.value && modelTab.value !== "code" && <span class="note">{$t("app.changes_not_applied")}</span>}
            {model.value && <RemoteSwitch id={model.value.id} />}
            <button class="icon-btn" aria-label={$t("app.inspectors")} title={$t("app.inspectors_ctrl_i")} aria-pressed={rightOpen.value}
              onClick={toggleInspectors}><Icon name="panelRight" /></button>
          </div>
          {modelTab.value === "interface" && <InterfaceTab />}
          {modelTab.value === "info" && <InfoTab />}
          {modelTab.value === "code" && <CodeTab />}
          {modelTab.value === "flowchart" && <FlowchartTab />}
          {modelTab.value === "landscape" && <View3DTab />}
          {modelTab.value === "notebooks" && <NotebooksTab />}
        </>
      ) : doc.kind === "project" ? <ProjectDoc />
        : doc.kind === "secrets" ? <SecretsDoc />
        : doc.kind === "experiment" ? <ExperimentDoc name={doc.name} docId={doc.id} />
        : doc.kind === "sweep" ? <SweepDoc docId={doc.id} />
        : doc.kind === "preset" ? <PresetDoc key={doc.id} docId={doc.id} name={doc.name} />
        : doc.kind === "part" ? <PartDoc key={doc.id} name={doc.name} />
        : doc.kind === "assignment" ? <MakeAssignmentDoc />
        : doc.kind === "submission" ? <SubmissionDoc key={doc.id} path={doc.path} />
        : doc.kind === "data" ? <DataDoc path={doc.path} />
        : doc.kind === "notebook" ? <NotebookDoc path={doc.path} />
        : doc.kind === "nls" ? <NlsDoc path={doc.path} />
        : doc.kind === "file" ? <FileDoc key={doc.id} path={doc.path} how={doc.how} />
        : doc.kind === "gitdiff" ? <GitDiffDoc source={doc.source} />
        : doc.kind === "diff" ? <DiffDoc label={doc.label} code={doc.code} />
        : doc.kind === "calllog" ? <CallLogDoc dir={doc.dir} run={doc.run} name={doc.name} />
        : doc.kind === "bridge" ? <BridgeDoc />
        : doc.kind === "behavior" ? <BehaviorDoc />
        : doc.kind === "ecology" ? <EcologyDoc />
        : doc.kind === "addhub" ? <AddHubDoc />
        : doc.kind === "newplace" ? (addPlaceFor.value !== null ? <AddPlacePage /> : <NewPlaceDoc />)
        : doc.kind === "equation" ? <EquationDoc />
        : doc.kind === "welcome" ? <Launcher />
        : doc.kind === "library" ? <LibraryDoc />
        : <DashboardDoc runId={doc.runId} dir={doc.dir} />}
    </>
  );
}

export function App() {
  const m = model.value;
  return (
    <>
      <div class={`window${isModern.value ? " modern" : ""}`}>
        <header class="titlebar">
          {/* The mark at the left of the title bar, as VS Code has its own. */}
          <span class="titlebar-mark" title={$t("app.logos")}><LogosMark size={16} /></span>
          <Menus />
          <span class="title" title={m?.path || undefined}>{m ? `${m.name}${m.readOnly ? " (read-only)" : ""}${dirty.value ? " ●" : ""}${m.path ? ` — ${m.path.replace(/[\/][^\/]*$/, "")}` : ""}` : "Logos"}</span>
          <span class="titlebar-actions">
            {aiOn() && m && activeDoc.value === "model" && modelTab.value === "flowchart" && (
              // Beside the assistant, out of the Flowchart's own bar.
              <button class="btn small" title="Start a chat about the concept chart. The assistant sees the chart and can change it; its edits wait on the canvas for you to approve, unless Settings says otherwise."
                onClick={() => requestChart(m.id)}>{$t("app.work_on_the_chart")}</button>
            )}
            {aiOn() && (
              <button class="icon-btn" aria-label={$t("app.assistant")} aria-pressed={assistantFloats.value ? floatOpen.value : chatOpen.value}
                title={assistantFloats.value ? "Ask the assistant (Ctrl+K)" : "Assistant (Ctrl+Alt+I)"}
                onClick={() => { if (assistantFloats.value) toggleAsk(); else toggleChat(); }}>
                <Icon name="chat" />
              </button>
            )}
            <button class="icon-btn" aria-label={$t("app.all_commands")} title={$t("app.all_commands_ctrl_shift_p")} onClick={() => { paletteOpen.value = true; }}>
              <Icon name="palette" />
            </button>
          </span>
        </header>
        <div class="main">
          <ActivityBar />
          <SidePanel />
          <div class="center">
            {m && <DiskBanner />}
            {m && <NetLogoOfferBanner />}
            <div class="editor-area">
              {m ? <ModelDocument /> : newPlaceStandalone.value ? <NewPlaceStandalone /> : libraryStandalone.value ? <LibraryStandalone /> : <Launcher />}
              {m && rightOpen.value && <RightPanel />}
            </div>
            {m && <BottomPanel />}
          </div>
          {aiOn() && chatOpen.value && !assistantFloats.value && <ChatPanel />}
        </div>
        <StatusBar />
      </div>
      <ModeRow />
      <FloatingAssistant />
      <ModelPicker />
      {m && viewPopped.value && <PopOutView />}
      {paletteOpen.value && <Palette />}
      {settingsOpen.value && <SettingsDialog />}
      {walkthroughOpen.value && <Walkthrough />}
      {helpPage.value && <HelpDialog />}
      {extensionsOpen.value && <ExtensionsDialog />}
      {featureOn("llm-and-publishing") && publishOpen.value && <PublishDialog />}
      <RecoveryDialog />
      <LibraryDialog />
      <OpeningNote />
      <ConfirmDialog />
      <PlotEditor />
      <SliderEditor />
      <NewNotebookDialog />
      <UserDialog />
      <ContextMenu />
      <ApprovalTray />
      {saveFailure.value && saveFailure.value.id === model.value?.id && (
        <div class="toast toast-error" role="alert" data-save-failure>
          <span><strong>{$t("app.can_t_save_name", { name: saveFailure.value.name })}</strong> {writeErrorWords(saveFailure.value.reason)} {saveCopyHint(saveFailure.value.reason, $t("app.use_save_as_to_make_a_copy_you_can_edit"))}</span>
          <button class="btn small primary" onClick={() => { void saveModelAs(); }}>{$t("app.save_as")}</button>
          <button class="btn small" aria-label={$t("app.dismiss")} onClick={() => { saveFailure.value = null; }}>{$t("app.dismiss")}</button>
        </div>
      )}
      <UpdateNotice />
      {toast.value && <div class="toast" role="alert">{toast.value}</div>}
    </>
  );
}
