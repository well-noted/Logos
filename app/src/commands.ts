// Every action in the app, for the command palette, the menus and keyboard shortcuts.
// Shortcuts are stored per action so they can be rebound later.

import { invoke } from "@tauri-apps/api/core";
import {
  activeDoc, activityView, applyCode, bottomOpen, bottomTab, closeActiveTab, closeModel, docs, flushSaves, llmForceShown, model, modelTab, openDoc, newModel, openModelDialog,
  openModel, paletteOpen, rightOpen, running, saveModel, saveModelAs, settings, settingsOpen, sideDoc, stepModel, stopModel, viewPopped, opening,
  PLACE_COMING, placeAvailable,
} from "./state";
import { hostLacks, notInThisBuild } from "./ipc";
import { tOr } from "./i18n";
import { openLibrary } from "./library/library";
import { recordState, recording, toggleRecording } from "./experiments/recordbutton";
import { replayRun, replayingRun } from "./view2d/replayrun";
import { recentEntries } from "./project/recent";
import { isModern, switchMode, toggleInterfaceStyle } from "./shell/floating";
import { assistantFloats, cycleAssistantModel, toggleAsk } from "./assistant/floating";
import { canRedo, canUndo, editMode, undoInterface } from "./interface/editor";
import { describeView } from "./interface/tab";
import { reviewApprovals } from "./assistant/approvals";
import { aiOn, gabmOn } from "./settings/aisettings";
import { toggleChat } from "./assistant/panel";
import { walkthroughOpen } from "./firstrun/setup";
import { draftOdd } from "./notebook/oddcommand";
import { extensionsOpen } from "./engine/extensions";
import { addContinuousTime, exportToNetLogo } from "./export/exportmodel";
import { addPlaceEnabled, markTimeAdded, openAddHub, placeKnown, runAddPlace } from "./addhub/open";
import { openNewPlace } from "./newplace/hooks";
import { DATA_COMING_TEXT, PLACE_COMING_TEXT } from "./addhub/hublogic";
import { dataStepAvailable, openDataStep } from "./addhub/registry";
import { exportWebPage } from "./export/exportpage";
import { revertToSaved } from "./project/recovery";
import { changeZoom } from "./shell/view";
import { toggleInspectors, toggleResults } from "./shell/panelclose";
import { helpPage } from "./shell/help";
import { shown } from "./features";
import { openPublish } from "./export/dialog";
import { inMenus, plainWords, showsLearnAbm, type Audience } from "./roles/roles";
import { userRoles } from "./roles/userroles";
import { LEARN_ABM_TOURS, allTours, isLearnAbm, openTourFile, startTour, tourDone } from "./walkthrough/engine";
import { UNITS } from "./walkthrough/learnabm";
import { openLibrary as openModuleLibrary } from "./library/open";
import { openEquation } from "./equation/open";
import { modelHasNotebooks, newNotebook } from "./notebook/tab";

/** A command's title in the language in use (keys cmd.<id>, written by tools/i18n-dump.mjs from this file). */
export const cmdTitle = (c: { id: string; title: string }): string => tOr(`cmd.${c.id}`, c.title);
/** A menu's name in the language in use. */
export const menuName = (m: string): string => tOr(`menu.${m}`, m);

export interface Command {
  id: string;
  title: string;
  menu: "File" | "Edit" | "View" | "Model" | "Run" | "Tools" | "Help";
  key?: string;
  /** Other keys for the same command (the numeric keypad's +, or Shift for +); not shown in menus. */
  keys?: string[];
  enabled?: () => boolean;
  /** False: the key is left to text fields and the code editor when one has focus. */
  textKey?: boolean;
  /** A build feature the command needs; in a build without it the command is hidden and its key does nothing. */
  feature?: string;
  /** False: hidden from the menus, the palette and the keys (instructor mode's commands when it is off). */
  visible?: () => boolean;
  run: () => void | Promise<void>;
  /** A submenu's entries (File › Open Recent); the menu shows them beside the command, the palette
   * lists each one, and `run` isn't used. */
  items?: () => SubItem[];
  /** A tooltip that says why the command is unavailable (shown on a disabled menu entry). */
  tip?: string;
  /** Words the palette also matches (the hub: "place data behavior"), beside the menu and title. */
  keywords?: string;
}

export interface SubItem { id: string; title: string; detail?: string; /** True: shown but can't be chosen (the command's `enabled` is false). */ disabled?: boolean; /** A tooltip, instead of the title. */ tip?: string; run: () => void }

const hasModel = () => model.value !== null;

async function activateGabmLayout() {
  const m = model.value;
  if (!m) return;
  llmForceShown.value = true;
  activityView.value = "llm";
  activeDoc.value = "model";
  modelTab.value = "interface";
  rightOpen.value = true;
  viewPopped.value = false;
  // Open the most recent LLM call log beside the Interface tab, or the LLM bridge editor if none yet.
  const existingCallLog = docs.value.find((d) => d.kind === "calllog");
  if (existingCallLog) {
    sideDoc.value = existingCallLog.id;
    activeDoc.value = "model";
    return;
  }
  try {
    const past = await invoke<{ experiment: string; dir: string }[]>("results_past", { id: m.id });
    for (const r of past.slice(0, 10)) {
      const runs = await invoke<{ runs: { run: number; calls: number }[] }>("llm_runs", { dir: r.dir });
      const withCalls = runs.runs.find((x) => x.calls > 0);
      if (withCalls) {
        const docId = `calllog-${r.dir}`;
        openDoc({ id: docId, kind: "calllog", dir: r.dir, run: withCalls.run, name: r.experiment });
        sideDoc.value = docId;
        activeDoc.value = "model";
        return;
      }
    }
  } catch {}
  openDoc({ id: "bridge", kind: "bridge" });
  sideDoc.value = "bridge";
  activeDoc.value = "model";
}

// ---- roles and walkthroughs ---------------------------------------------------------
// Who each tool is for: a research or teaching tool shows in its menu for the roles that use it,
// and in Tools › More tools for the others; the palette and its key work for everyone. It tidies
// the menus and guards nothing.

const AUDIENCE: Record<string, Audience> = {
  "file.publish": "research", "view.notebooks": "research", "view.calibration": "research", "view.llmBridge": "research",
  "view.git": "research", "view.layoutGabm": "research",
  "file.makeAssignment": "teaching", "file.checkSubmission": "teaching",
};

/** Titles in plain words, for a student. */
const PLAIN: Record<string, string> = {
  "file.revert": "Go back to the saved model", "view.palette": "Find a command", "view.outline": "Show what the model is made of",
  "view.inspector": "Show or hide agent details", "view.popout": "Show the view in its own window", "model.apply": "Use the changed code",
  "run.step": "Run one step",
};

/** Help › Walkthroughs: those for the user's roles first, then the rest, and adding one from a file. */
const WALKTHROUGHS: Command = {
  id: "help.walkthroughs", title: "Walkthroughs", menu: "Help", run: () => {},
  items: () => [
    ...allTours().filter((e) => !isLearnAbm(e)).map((e) => ({ id: e.tour.summary || e.tour.title, title: e.tour.title, detail: e.source === "assignment" ? "this assignment's" : tourDone(e.id) ? "done" : undefined, run: () => startTour(e) })),
    { id: "A walkthrough file (*.lgw) someone wrote or shared", title: "Open a walkthrough file…", run: () => { void openTourFile(); } },
  ],
};

/** Help › Learn ABM: the course's units, for the Student role and for anyone who has not chosen a role. */
const LEARN_ABM: Command = {
  id: "help.learnAbm", title: "Learn ABM", menu: "Help", run: () => {},
  visible: () => showsLearnAbm(userRoles()),
  items: () => UNITS.map((u) => {
    const e = LEARN_ABM_TOURS.find((t) => t.id === u.tour);
    return { id: u.about, title: u.title, detail: !e ? "coming" : tourDone(e.id) ? "done" : u.time, run: () => { if (e) startTour(e); } };
  }),
};

/** Every command this build and these settings offer, whatever the roles: in the palette and on
 * the keys, so nobody is locked out of a tool their roles keep out of the menus. */
export function reachableCommands(): Command[] {
  const plain = plainWords(userRoles());
  return [...shown(COMMANDS), WALKTHROUGHS, LEARN_ABM].filter((c) => c.visible?.() ?? true).map((c) => (plain && PLAIN[c.id] ? { ...c, title: PLAIN[c.id] } : c));
}

/** View is long, so its commands sit in submenus beside the few used most. The commands keep
 * their ids, keys and palette entries (those use `reachableCommands`); only the menu groups them,
 * and a group with nothing visible is left out. */
const MENU_GROUPS: { id: string; menu: Command["menu"]; title: string; ids: string[] }[] = [
  { id: "view.group.mode", menu: "View", title: "Mode", ids: ["mode.explore", "mode.build", "mode.experiment", "mode.analyze"] },
  { id: "view.group.goto", menu: "View", title: "Go to", ids: ["view.interface", "view.info", "view.code", "view.landscape", "view.notebooksTab", "view.flowchart", "view.commandCenter", "view.terminal"] },
  { id: "view.group.panels", menu: "View", title: "Panels", ids: ["view.notebooks", "view.outline", "view.git", "view.results", "view.bottom", "view.inspector"] },
  { id: "view.group.layout", menu: "View", title: "Layout", ids: ["view.layoutNetLogo", "view.layoutCodeRun", "view.layoutGabm", "view.popout", "view.describe"] },
  { id: "view.group.text", menu: "View", title: "Text size", ids: ["view.textSettings", "view.zoomIn", "view.zoomOut", "view.zoomReset"] },
  { id: "view.group.assistant", menu: "View", title: "Assistant", ids: ["view.assistant", "view.ask", "view.assistantModel", "view.assistantModelBack", "view.approvals", "view.llmBridge"] },
  { id: "view.group.tools", menu: "View", title: "Tools and settings", ids: ["view.calibration", "view.engine", "view.companion"] },
  // Everything you can add to the model.
  { id: "model.group.add", menu: "Model", title: "Add to this model", ids: ["model.addHub", "model.addData", "model.addPlace", "model.behavior", "model.ecology", "model.equation", "model.addTime"] },
];

function groupMenus(all: Command[]): Command[] {
  let out = all;
  for (const menu of [...new Set(MENU_GROUPS.map((g) => g.menu))]) {
    const defs = MENU_GROUPS.filter((g) => g.menu === menu);
    const grouped = new Set(defs.flatMap((g) => g.ids));
    const groups: Command[] = [];
    for (const g of defs) {
      const members = g.ids.map((id) => out.find((m) => m.id === id)).filter((m): m is Command => !!m);
      if (members.length === 0) continue;
      groups.push({
        id: g.id, title: g.title, menu, run: () => {},
        items: () => members.map((m) => ({ id: m.key ? `${m.title} (${m.key})` : m.title, title: m.title, detail: m.key, disabled: m.enabled ? !m.enabled() : false, tip: m.enabled && !m.enabled() ? m.tip : undefined, run: () => runCommand(m) })),
      });
    }
    // The groups, in the order above, where the first grouped command was.
    const inGroup = (c: Command) => c.menu === menu && grouped.has(c.id);
    const first = out.findIndex(inGroup);
    if (first < 0) continue;
    out = [...out.slice(0, first).filter((c) => !inGroup(c)), ...groups, ...out.slice(first).filter((c) => !inGroup(c))];
  }
  return out;
}

/** The commands in the menus: those for the user's roles, and Tools › More tools with the rest. */
export function shownCommands(): Command[] {
  const all = reachableCommands();
  const moved = all.filter((c) => AUDIENCE[c.id] && !inMenus(AUDIENCE[c.id], userRoles()));
  if (moved.length === 0) return groupMenus(all);
  const more: Command = {
    id: "tools.more", title: "More tools", menu: "Tools", run: () => {},
    items: () => moved.map((c) => ({ id: c.key ? `${c.title} (${c.key})` : c.title, title: c.title, detail: c.key, run: () => runCommand(c) })),
  };
  return groupMenus([...all.filter((c) => !moved.includes(c)), more]);
}

export const COMMANDS: Command[] = [
  { id: "file.new", title: "New model", menu: "File", key: "Ctrl+N", enabled: () => !opening.value && !hostLacks("model_new"),
    get tip() { return hostLacks("model_new") ? notInThisBuild("File › New model") : undefined; }, run: () => newModel() },
  // Off until the host has model_new_from_place, as Add a place is (Create would otherwise fail).
  { id: "file.newPlace", title: "New model from a place…", menu: "File", enabled: () => !opening.value && placeAvailable(),
    tip: PLACE_COMING, run: () => { if (placeAvailable()) openNewPlace(); } },
  { id: "file.newNotebook", title: "New notebook…", menu: "File", enabled: () => hasModel() && !hostLacks("notebook_new"),
    get tip() { return hostLacks("notebook_new") ? notInThisBuild("File › New notebook") : hasModel() ? undefined : "Open a model first"; }, run: () => { void newNotebook(); } },
  { id: "file.open", title: "Open model…", menu: "File", key: "Ctrl+O", enabled: () => !opening.value, run: () => openModelDialog() },
  { id: "file.openExample", title: "Models Library…", menu: "File",
    enabled: () => !opening.value, run: () => openLibrary() },
  { id: "file.recent", title: "Open Recent", menu: "File", enabled: () => settings.value.recent.length > 0 && !opening.value, run: () => {},
    items: () => recentEntries(settings.value.recent.filter((p) => p !== model.value?.path)).map((r) => ({ id: r.path, title: r.name, detail: r.folder, run: () => { void openModel(r.path); } })) },
  // Saves the answers typed a moment ago too, then the model.
  { id: "file.save", title: "Save", menu: "File", key: "Ctrl+S", enabled: hasModel, run: async () => { const n = await flushSaves(); await saveModel(n > 0 ? "your answers and " : ""); } },
  { id: "file.saveAs", title: "Save Model As…", menu: "File", key: "Ctrl+Shift+S", enabled: hasModel, run: () => saveModelAs() },
  { id: "file.revert", title: "Revert to saved", menu: "File", enabled: hasModel, run: () => revertToSaved() },
  { id: "file.exportNetLogo", title: "Export to NetLogo…", menu: "File", enabled: hasModel, run: () => exportToNetLogo() },
  // A page that runs the model in a browser with nothing installed; a series has a picker.
  { id: "file.exportPage", title: "Export as web page…", menu: "File", enabled: hasModel, run: () => exportWebPage(false) },
  { id: "file.exportPageSeries", title: "Export series as web page…", menu: "File", enabled: hasModel, run: () => exportWebPage(true) },
  { id: "file.publish", title: "Publish with evidence…", menu: "File", feature: "llm-and-publishing", enabled: hasModel, run: () => openPublish() },
  { id: "file.makeAssignment", title: "Make a Logos assignment (*.lga)…", menu: "File", enabled: hasModel,
    run: () => openDoc({ id: "assignment-make", kind: "assignment" }) },
  { id: "file.checkSubmission", title: "Check a Logos submission (*.lgs)…", menu: "File", enabled: hasModel,
    run: () => { void import("./classroom/tab").then((x) => x.checkSubmissionDialog()); } },
  // Ctrl+W closes a tab, as in VS Code; closing the model has Ctrl+Shift+W, VS Code's "close window".
  { id: "file.closeTab", title: "Close tab", menu: "File", key: "Ctrl+W", keys: ["Ctrl+F4"], enabled: hasModel, run: () => closeActiveTab() },
  { id: "file.close", title: "Close model", menu: "File", key: "Ctrl+Shift+W", enabled: hasModel, run: () => { closeModel(); } },
  { id: "file.settings", title: "Settings…", menu: "File", key: "Ctrl+,", run: () => { settingsOpen.value = true; } },
  { id: "view.palette", title: "Show all commands", menu: "View", key: "Ctrl+Shift+P", run: () => { paletteOpen.value = true; } },
  // Classic and Modern: Ctrl+Alt+L switches; Modern's modes have Alt+1 to Alt+4.
  { id: "view.interfaceStyle", title: "Switch between Classic and Modern", menu: "View", key: "Ctrl+Alt+L", run: () => toggleInterfaceStyle() },
  { id: "mode.explore", title: "Mode: Explore", menu: "View", key: "Alt+1", visible: () => isModern.value, enabled: hasModel, run: () => switchMode("explore") },
  { id: "mode.build", title: "Mode: Build", menu: "View", key: "Alt+2", visible: () => isModern.value, enabled: hasModel, run: () => switchMode("build") },
  { id: "mode.experiment", title: "Mode: Experiment", menu: "View", key: "Alt+3", visible: () => isModern.value, enabled: hasModel, run: () => switchMode("experiment") },
  { id: "mode.analyze", title: "Mode: Analyze", menu: "View", key: "Alt+4", visible: () => isModern.value, enabled: hasModel, run: () => switchMode("analyze") },
  { id: "view.textSettings", title: "Theme and text size…", menu: "View", run: () => { settingsOpen.value = "appearance"; } },
  { id: "view.zoomIn", title: "Larger text", menu: "View", key: "Ctrl+=", keys: ["Ctrl++", "Ctrl+Shift++"], run: () => changeZoom(1) },
  { id: "view.zoomOut", title: "Smaller text", menu: "View", key: "Ctrl+-", keys: ["Ctrl+Shift+_"], run: () => changeZoom(-1) },
  { id: "view.zoomReset", title: "Actual text size", menu: "View", key: "Ctrl+0", run: () => changeZoom(0) },
  { id: "view.approvals", title: "Review approvals", menu: "View", key: "Ctrl+Alt+A", run: () => reviewApprovals() },
  { id: "view.interface", title: "Go to Interface tab", menu: "View", key: "Ctrl+1", enabled: hasModel, run: () => { activeDoc.value = "model"; modelTab.value = "interface"; } },
  { id: "view.info", title: "Go to Info tab", menu: "View", key: "Ctrl+2", enabled: hasModel, run: () => { activeDoc.value = "model"; modelTab.value = "info"; } },
  { id: "view.code", title: "Go to Code tab", menu: "View", key: "Ctrl+3", enabled: hasModel, run: () => { activeDoc.value = "model"; modelTab.value = "code"; } },
  { id: "view.landscape", title: "Go to 3D view tab", menu: "View", enabled: hasModel, run: () => { activeDoc.value = "model"; modelTab.value = "landscape"; } },
  { id: "view.notebooksTab", title: "Go to Notebooks tab", menu: "View", enabled: modelHasNotebooks, tip: "This model has no notebooks yet. File › New notebook… makes one.", run: () => { activeDoc.value = "model"; modelTab.value = "notebooks"; } },
  { id: "view.flowchart", title: "Go to Flowchart tab", menu: "View", enabled: hasModel, run: () => { activeDoc.value = "model"; modelTab.value = "flowchart"; } },
  { id: "view.notebooks", title: "Show notebooks and files", menu: "View", run: () => { activityView.value = "files"; } },
  { id: "view.calibration", title: "Calibration: choose an experiment to calibrate", menu: "View", enabled: hasModel, run: () => { activityView.value = "experiments"; } },
  { id: "view.llmBridge", title: "Open the LLM bridge", menu: "View", enabled: hasModel, run: () => { openDoc({ id: "bridge", kind: "bridge" }); } },
  { id: "view.engine", title: "Engine settings (NetLogo or native)…", menu: "View", run: () => { settingsOpen.value = "engine"; } },
  { id: "view.companion", title: "Mobile companion…", menu: "View", run: () => { settingsOpen.value = "companion"; } },
  { id: "view.outline", title: "Show model outline", menu: "View", key: "Ctrl+Shift+O",
    run: () => { activityView.value = activityView.value === "model" ? null : "model"; } },
  { id: "view.git", title: "Show Git panel", menu: "View", key: "Ctrl+Shift+G", enabled: hasModel,
    run: () => { activityView.value = activityView.value === "git" ? null : "git"; } },
  { id: "view.search", title: "Search and replace in the model", menu: "Edit", key: "Ctrl+Shift+F",
    run: () => { activityView.value = "search"; setTimeout(() => (document.querySelector(".search-panel input") as HTMLInputElement | null)?.focus(), 0); } },
  { id: "view.bottom", title: "Show or hide the bottom panel", menu: "View", key: "Ctrl+J", run: () => { bottomOpen.value = !bottomOpen.value; } },
  { id: "view.commandCenter", title: "Go to Command Center", menu: "View", key: "Ctrl+`",
    run: () => { bottomOpen.value = true; bottomTab.value = "command"; setTimeout(() => document.getElementById("cc-input")?.focus(), 0); } },
  { id: "view.terminal", title: "Go to Terminal", menu: "View", key: "Ctrl+Shift+`", enabled: hasModel,
    run: () => { bottomOpen.value = true; bottomTab.value = "terminal"; setTimeout(() => document.getElementById("terminal-input")?.focus(), 0); } },
  { id: "view.inspector", title: "Show or hide inspectors", menu: "View", key: "Ctrl+I", run: toggleInspectors },
  { id: "view.results", title: "Show or hide Results", menu: "View", run: toggleResults },
  { id: "view.assistant", title: "Show or hide the assistant", menu: "View", key: "Ctrl+Alt+I", enabled: () => aiOn(), run: () => { if (assistantFloats.value) toggleAsk(); else toggleChat(); } },
  // The floating assistant and its model; none of it shows with AI turned off.
  { id: "view.ask", title: "Ask the assistant", menu: "View", key: "Ctrl+K", visible: () => aiOn(), enabled: hasModel, run: () => toggleAsk() },
  { id: "view.assistantModel", title: "Next assistant model (hold Ctrl+Alt and press M to choose)", menu: "View", key: "Ctrl+Alt+M",
    visible: () => aiOn(), enabled: hasModel, run: () => cycleAssistantModel(1) },
  { id: "view.assistantModelBack", title: "Previous assistant model", menu: "View", key: "Ctrl+Shift+Alt+M",
    visible: () => aiOn(), enabled: hasModel, run: () => cycleAssistantModel(-1) },
  { id: "view.popout", title: "Pop out view", menu: "View", key: "Ctrl+Shift+V", enabled: hasModel, run: () => { viewPopped.value = !viewPopped.value; } },
  { id: "view.describe", title: "Describe the view", menu: "View", key: "Ctrl+Shift+D", enabled: hasModel,
    run: () => { activeDoc.value = "model"; modelTab.value = "interface"; void describeView(); } },
  { id: "view.layoutNetLogo", title: "Layout: NetLogo", menu: "View", enabled: hasModel,
    run: () => { sideDoc.value = null; modelTab.value = "interface"; viewPopped.value = false; rightOpen.value = false; bottomOpen.value = true; bottomTab.value = "command"; } },
  { id: "view.layoutCodeRun", title: "Layout: Code and run", menu: "View", enabled: hasModel,
    run: () => { sideDoc.value = null; modelTab.value = "code"; viewPopped.value = true; rightOpen.value = true; } },
  { id: "view.layoutGabm", title: "Layout: GABM (Interface, call log and inspector)", menu: "View",
    enabled: () => hasModel() && gabmOn(), run: () => activateGabmLayout() },
  { id: "edit.undo", title: "Undo model change", menu: "Edit", key: "Ctrl+Z", textKey: false,
    enabled: () => hasModel() && canUndo.value, run: () => undoInterface(false) },
  { id: "edit.redo", title: "Redo model change", menu: "Edit", key: "Ctrl+Y", textKey: false,
    enabled: () => hasModel() && canRedo.value, run: () => undoInterface(true) },
  { id: "edit.redo2", title: "Redo model change", menu: "Edit", key: "Ctrl+Shift+Z", textKey: false,
    enabled: () => hasModel() && canRedo.value, run: () => undoInterface(true) },
  { id: "edit.toggle", title: "Edit the interface", menu: "Edit", key: "Ctrl+E", enabled: hasModel,
    run: () => { activeDoc.value = "model"; modelTab.value = "interface"; editMode.value = !editMode.value; } },
  { id: "interface.tidy", title: "Tidy the interface", menu: "Edit", enabled: hasModel, keywords: "arrange align layout widgets rows grid",
    run: async () => { activeDoc.value = "model"; modelTab.value = "interface"; await (await import("./interface/layoutactions")).tidyInterface(); } },
  { id: "model.apply", title: "Apply code changes", menu: "Model", key: "Ctrl+Shift+Enter", enabled: hasModel, run: () => applyCode() },
  // The hub first: one tab with a row for each of the shortcuts below.
  { id: "model.addHub", title: "Add to this model…", menu: "Model", enabled: hasModel, tip: "Open or create a model first",
    keywords: "add place data behavior environment environmental time module library", run: () => openAddHub() },
  { id: "model.addData", title: "Add data…", menu: "Model", enabled: () => hasModel() && dataStepAvailable(), tip: DATA_COMING_TEXT,
    keywords: "layers elevation rain vegetation place",
    run: () => { if (placeKnown.value === false) openAddHub({ row: "place" }); else openDataStep(); } },
  // Shows the map when the model has a place; adds one when the host supports it; until then it is shown but disabled.
  { id: "model.addPlace", get title() { return placeKnown.value ? "Show the place on the map" : "Add a place to this model…"; }, menu: "Model",
    enabled: addPlaceEnabled, tip: PLACE_COMING_TEXT, run: () => runAddPlace() },
  { id: "model.addTime", title: "Add continuous time", menu: "Model", enabled: hasModel,
    run: async () => { if (await addContinuousTime() && model.value) markTimeAdded(model.value.id, model.value.code); } },
  { id: "model.odd", title: "ODD from the model…", menu: "Model", enabled: hasModel, run: () => { void draftOdd(); } },
  { id: "model.behavior", title: "Add a behavior module…", menu: "Model", enabled: hasModel,
    run: () => { openDoc({ id: "behavior", kind: "behavior" }); } },
  { id: "model.ecology", title: "Add an environmental module…", menu: "Model", enabled: hasModel,
    run: () => { openDoc({ id: "ecology", kind: "ecology" }); } },
  { id: "model.equation", title: "Add an equation to my code…", menu: "Model", enabled: hasModel,
    run: () => { openEquation(); } },
  { id: "run.step", title: "Step one tick", menu: "Run", key: "F10", enabled: () => hasModel() && !running.value, run: () => stepModel() },
  { id: "run.record", get title() { return recording.value ? "Stop recording" : "Record the run…"; }, menu: "Run", key: "F7",
    enabled: () => recordState().enabled, get tip() { return recordState().tip; }, run: () => toggleRecording() },
  { id: "run.pause", title: "Pause", menu: "Run", key: "F6", enabled: () => !!running.value, run: () => stopModel() },
  { id: "run.replay", title: "Replay the run", menu: "Run", enabled: () => hasModel() && !running.value && !replayingRun.value,
    run: () => void replayRun(false) },
  { id: "run.replayFile", title: "Replay a recorded run\u2026", menu: "Run", enabled: () => hasModel() && !running.value && !replayingRun.value,
    run: () => void replayRun(true) },
  { id: "tools.extensions", title: "Extensions…", menu: "Tools", run: () => { extensionsOpen.value = true; } },
  { id: "help.guide", title: "User guide", menu: "Help", key: "F1", run: () => { helpPage.value = "guide"; } },
  { id: "library.open", title: "Module Library", menu: "Help", run: () => openModuleLibrary() },
  { id: "help.shortcuts", title: "Keyboard shortcuts", menu: "Help", run: () => { helpPage.value = "shortcuts"; } },
  { id: "help.welcome", title: "Welcome", menu: "Help", enabled: hasModel, run: () => { if (model.value) openDoc({ id: "welcome", kind: "welcome" }); } },
  { id: "help.walkthrough", title: "First-launch setup…", menu: "Help", run: () => { walkthroughOpen.value = true; } },
  { id: "help.about", title: "About Logos", menu: "Help", run: () => { helpPage.value = "about"; } },
];

function normalize(e: KeyboardEvent): string {
  const parts: string[] = [];
  if (e.ctrlKey || e.metaKey) parts.push("Ctrl");
  if (e.shiftKey) parts.push("Shift");
  if (e.altKey) parts.push("Alt");
  let k = e.key;
  if (k === " ") k = "Space";
  if (k.length === 1) k = k.toUpperCase();
  if (["Control", "Shift", "Alt", "Meta"].includes(k)) return "";
  parts.push(k);
  return parts.join("+");
}

export function runCommand(c: Command) {
  if (c.enabled && !c.enabled()) return;
  void c.run();
}

/** Runs a command by id and waits for it (the hub's buttons: one code path with the menus). */
export async function runCommandId(id: string): Promise<void> {
  const c = COMMANDS.find((x) => x.id === id);
  if (!c || (c.enabled && !c.enabled())) return;
  await c.run();
}

export function installShortcuts() {
  window.addEventListener("keydown", (e) => {
    const k = normalize(e);
    if (!k) return;
    const c = reachableCommands().find((c) => c.key === k || c.keys?.includes(k));
    if (!c) return;
    const t = e.target as HTMLElement | null;
    const editable = !!t && (t.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(t.tagName));
    if (c.textKey === false && editable) return;
    if (c.enabled && !c.enabled()) return;
    e.preventDefault();
    runCommand(c);
  });
}
