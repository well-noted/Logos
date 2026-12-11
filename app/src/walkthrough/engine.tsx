// The walkthrough player: runs a walkthrough (tours.ts) over the real app. Each step opens
// what it names (a tab, a panel, a model from the Models Library, a Settings page), then dims the
// window around the control it points at and shows its card beside it, with Back, Next and Leave
// the tour; Esc leaves too. The dimming lets clicks through, so the user can do each step for
// real. It needs no AI, and finds controls by their `data-tour` anchors, whatever the layout.
// It mounts itself in a layer of its own over the window.

import { setMode } from "../shell/floating";
import { render } from "preact";
import { signal } from "@preact/signals";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { confirmDialog } from "../shell/dialog";
import { activeDoc, activityView, addActivity, copies, engine, model, modelTab, openModel, saveSettings, settings, settingsOpen, showToast, ticks } from "../state";
import { errorText } from "../ipc";
import { rolesOf, suits } from "../roles/roles";
import { parseTour, type Tour, type TourAction } from "./tours";
import { TourOverlay } from "./card";
import { readChecks } from "./facts";
import { armFreshRun } from "./fresh";
import { setRoomInset } from "./room";
import { STARTERS, starterPath } from "./learnabm";
import { documentDir } from "@tauri-apps/api/path";
import { $t, locale } from "../i18n";
import "./walkthrough.css";
import aiInLogos from "../tours/ai-in-logos.lgw";
import assignmentTolerances from "../tours/assignment-tolerances.lgw";
import experimentsInDepth from "../tours/experiments-in-depth.lgw";
import firstModel from "../tours/first-model.lgw";
import firstSweep from "../tours/first-sweep.lgw";
import nativeEngine from "../tours/native-engine.lgw";
import paradigmsTournament from "../tours/paradigms-tournament.lgw";
import teachAssignment from "../tours/teach-assignment.lgw";
import { TOUR_MEDIA } from "../tours/media";
import learnAbm0 from "../tours/learn-abm/unit-0.lgw";
import learnAbm1 from "../tours/learn-abm/unit-1.lgw";
import learnAbm2 from "../tours/learn-abm/unit-2.lgw";
import learnAbm3 from "../tours/learn-abm/unit-3.lgw";
import learnAbm4 from "../tours/learn-abm/unit-4.lgw";
import learnAbm5 from "../tours/learn-abm/unit-5.lgw";
import learnAbm6 from "../tours/learn-abm/unit-6.lgw";

/** A walkthrough Logos can list: built in, added by the user, or carried by an assignment. */
export interface TourEntry {
  id: string; tour: Tour; source: "built-in" | "added" | "assignment";
  /** Its pictures by their path in the image: lines, as URLs the card can show. */
  media?: Record<string, string>;
  /** The walkthrough's file, for the pictures beside it; none for a built-in one. */
  file?: string;
}

/** The built-in walkthroughs, kept few on purpose (each is a maintenance cost); tests/tours.test.ts
 * checks every anchor they point at. */
export const BUILT_IN_TOURS: TourEntry[] = ([
  ["first-model", firstModel], ["first-sweep", firstSweep], ["experiments-in-depth", experimentsInDepth], ["native-engine", nativeEngine], ["paradigms-tournament", paradigmsTournament], ["ai-in-logos", aiInLogos], ["teach-assignment", teachAssignment], ["assignment-tolerances", assignmentTolerances],
] as const).flatMap(([id, text]) => {
  const t = parseTour(text).tour;
  return t ? [{ id, tour: t, source: "built-in" as const, media: TOUR_MEDIA }] : [];
});

/** The Learn ABM units in the other languages: src/tours/learn-abm/<code>/unit-N.lgw, one chunk per
 * language, loaded the first time a unit is read in it. Each has the English's steps, checks and
 * anchors (tests/learnabmlang.test.ts); only the words differ. */
const LEARN_ABM_LANGS: Record<string, () => Promise<{ default: Record<string, string> }>> = {
  es: () => import("../tours/learn-abm/es/index"),
  "zh-Hans": () => import("../tours/learn-abm/zh-Hans/index"),
  ar: () => import("../tours/learn-abm/ar/index"),
  hi: () => import("../tours/learn-abm/hi/index"),
  "pt-BR": () => import("../tours/learn-abm/pt-BR/index"),
  ru: () => import("../tours/learn-abm/ru/index"),
  ko: () => import("../tours/learn-abm/ko/index"),
  de: () => import("../tours/learn-abm/de/index"),
  sw: () => import("../tours/learn-abm/sw/index"),
};
const learnAbmLocal = signal<Record<string, Record<string, Tour>>>({});
const learnAbmAsked = new Set<string>();

function loadLearnAbm(code: string) {
  const load = LEARN_ABM_LANGS[code];
  if (!load || learnAbmAsked.has(code)) return;
  learnAbmAsked.add(code);
  void load().then((m) => {
    const tours: Record<string, Tour> = {};
    for (const [id, text] of Object.entries(m.default)) { const t = parseTour(text).tour; if (t) tours[id] = t; }
    learnAbmLocal.value = { ...learnAbmLocal.value, [code]: tours };
  }, () => { /* the English stays */ });
}

/** A unit's walkthrough in the reader's language once it is loaded, else the English. */
function learnAbmTour(id: string, english: Tour): Tour {
  const code = locale.value;
  if (code === "en") return english;
  loadLearnAbm(code);
  return learnAbmLocal.value[code]?.[id] ?? english;
}

/** The Learn ABM units' walkthroughs (learnabm.ts): built in like the others, but listed by the course
 * rather than among the walkthroughs, and not counted in the few the test holds to ten. A unit's
 * `tour` is in the reader's language: the same steps in the same order, so a saved place holds. */
export const LEARN_ABM_TOURS: TourEntry[] = ([
  ["learn-abm-0", learnAbm0], ["learn-abm-1", learnAbm1], ["learn-abm-2", learnAbm2], ["learn-abm-3", learnAbm3],
  ["learn-abm-4", learnAbm4], ["learn-abm-5", learnAbm5], ["learn-abm-6", learnAbm6],
] as const).flatMap(([id, text]) => {
  const t = parseTour(text).tour;
  return t ? [{ id, get tour() { return learnAbmTour(id, t); }, source: "built-in" as const }] : [];
});

/** Whether a walkthrough is a Learn ABM unit's. */
export const isLearnAbm = (e: TourEntry): boolean => e.id.startsWith("learn-abm-");

/** A walkthrough the user added from a file, kept in the settings as its text. */
interface AddedTour { text: string; from: string }

function addedTours(): TourEntry[] {
  const list = (settings.value.walkthroughs as AddedTour[] | undefined) ?? [];
  return list.flatMap((a) => {
    const t = parseTour(a.text).tour;
    return t ? [{ id: `added:${t.title}`, tour: t, source: "added" as const, file: a.from }] : [];
  });
}

/** Every walkthrough to list: those for the user's roles first, then the rest, built-in before
 * added within each. Nobody is kept from one that isn't for their role. */
export function allTours(): TourEntry[] {
  const roles = rolesOf(settings.value);
  const all = [...(assignmentTour.value ? [assignmentTour.value] : []), ...BUILT_IN_TOURS, ...LEARN_ABM_TOURS, ...addedTours()];
  return [...all.filter((e) => suits(e.tour.for, roles)), ...all.filter((e) => !suits(e.tour.for, roles))];
}

/** The walkthroughs the user added, by title and the file they came from. */
export function addedList(): { title: string; from: string }[] {
  return ((settings.value.walkthroughs as AddedTour[] | undefined) ?? []).flatMap((a) => {
    const t = parseTour(a.text).tour;
    return t ? [{ title: t.title, from: a.from }] : [];
  });
}

export async function removeAdded(title: string) {
  const list = ((settings.value.walkthroughs as AddedTour[] | undefined) ?? []).filter((a) => parseTour(a.text).tour?.title !== title);
  await saveSettings({ walkthroughs: list });
  addActivity(`Removed the walkthrough ${title}`);
}

/** Help › Walkthroughs › Open a walkthrough file…: reads a *.lgw, adds it to the list (one of
 * the same title is replaced) and offers to start it. */
export async function openTourFile() {
  const path = await openDialog({ multiple: false, directory: false, filters: [{ name: "Logos walkthrough (*.lgw)", extensions: ["lgw"] }] });
  if (typeof path !== "string") return;
  let text: string;
  try { text = await invoke<string>("walkthrough_read", { path }); } catch (e) { showToast(`Can't read the walkthrough: ${errorText(e)}`); return; }
  const { tour, problems } = parseTour(text);
  if (!tour) {
    showToast(`${path.split(/[\\/]/).pop()} isn't a walkthrough Logos can use: ${problems.slice(0, 3).map((p) => `line ${p.line}: ${p.text}`).join(" ")}`);
    return;
  }
  const list = ((settings.value.walkthroughs as AddedTour[] | undefined) ?? []).filter((a) => parseTour(a.text).tour?.title !== tour.title);
  await saveSettings({ walkthroughs: [...list, { text, from: path }] });
  addActivity(`Added the walkthrough ${tour.title}${problems.length ? ` (${problems.length} line${problems.length === 1 ? "" : "s"} skipped)` : ""}`);
  startTour({ id: `added:${tour.title}`, tour, source: "added", file: path });
}

// ---- running a walkthrough -----------------------------------------------------------------

/** What the completion record keeps of a step. */
export interface StepRecord { step: number; title: string; at: number; checks: { label: string; met: boolean }[]; skipped: boolean }

export interface Running {
  entry: TourEntry;
  step: number;
  /** The goal card, the steps, or the finish card. */
  phase: "goal" | "step" | "finish";
  opening: boolean;
  failed: string | null;
  /** Folded to a chip by the user's Pause. */
  paused: boolean;
  startedAt: number;
  records: StepRecord[];
  /** The finish card's answers, by question: right or not. */
  answers: boolean[];
}

export const activeTour = signal<Running | null>(null);

/** Where the user left each walkthrough: its step and when, kept until it is finished. */
export interface TourPlace { step: number; at: number }

export function tourPlaces(): Record<string, TourPlace> {
  return (settings.value.walkthroughProgress as Record<string, TourPlace> | undefined) ?? {};
}

function keepPlace(id: string, step: number | null) {
  const places = { ...tourPlaces() };
  if (step === null) delete places[id]; else places[id] = { step, at: Date.now() };
  void saveSettings({ walkthroughProgress: places });
}

/**
 * What each kind of `open:` does. The interfaces (Classic and Modern) can replace an entry: the
 * Modern interface's modes may open a panel by switching mode. A walkthrough names what to open,
 * never how.
 */
export const tourActions: { [K in TourAction["kind"]]: (a: Extract<TourAction, { kind: K }>) => void | Promise<void> } = {
  // A tab or a panel is in the window, so Settings, opened by a step before, closes.
  tab: (a) => { settingsOpen.value = false; if (!model.value) return; activeDoc.value = "model"; modelTab.value = a.tab; },
  panel: (a) => { settingsOpen.value = false; activityView.value = a.panel; },
  library: async (a) => {
    const dir = engine.value.hello?.modelsDir;
    if (!dir) throw new Error("NetLogo's Models Library isn't available: NetLogo wasn't found.");
    const full = `${dir.replace(/[\\/]+$/, "")}/${a.path}`;
    // The library's model, or the learner's copy of it (saved because the library is
    // read-only), stays open: going back a step doesn't undo the copy.
    if (copies.sameOrCopyOf(model.value?.path, full)) return;
    await openModel(full);
    if (!copies.sameOrCopyOf(model.value?.path, full)) throw new Error(`${a.path.split("/").pop()} didn't open.`);
  },
  settings: (a) => { settingsOpen.value = a.page; },
  // A starter model (Learn ABM): a copy in the learner's Documents, made once (the host never
  // overwrites a copy that exists, so their work stays) and opened; the bundled original isn't opened.
  starter: async (a) => {
    const st = STARTERS[a.name];
    if (!st) throw new Error(`There is no starter model called ${a.name}.`);
    const docs = await documentDir().catch(() => "");
    if (!docs) throw new Error("Logos can't find your Documents folder to put the starter model in.");
    const path = starterPath(docs, st);
    await invoke("starter_copy", { path, text: st.text });
    const same = (x: string) => x.replace(/\\/g, "/").toLowerCase();
    if (model.value && same(model.value.path) === same(path)) return;
    await openModel(path);
    if (!model.value) throw new Error(`${st.file} didn't open.`);
  },
  // Modern's modes (shell/floating.tsx); in Classic a mode opens its side bar and tab.
  mode: (a) => { setMode(a.mode); },
  command: async (a) => {
    const { COMMANDS, runCommand } = await import("../commands");
    const c = COMMANDS.find((x) => x.id === a.id);
    if (c) runCommand(c);
  },
};

export async function enter(step: number) {
  const r = activeTour.value;
  if (!r) return;
  const s = r.entry.tour.steps[step];
  activeTour.value = { ...r, step, phase: "step", paused: false, opening: s.open.length > 0, failed: null };
  keepPlace(r.entry.id, step);
  armFreshRun(ticks.value);
  let failed: string | null = null;
  for (const a of s.open) {
    try { await (tourActions[a.kind] as (a: TourAction) => void | Promise<void>)(a); } catch (e) { failed = e instanceof Error ? e.message : errorText(e); break; }
  }
  // Only if the user is still on this step of this walkthrough.
  const now = activeTour.value;
  if (now && now.entry === r.entry && now.step === step) activeTour.value = { ...now, opening: false, failed };
}

/** The current step's record, taken as the user goes on from it (Next or Skip step). */
export function recordStep(skipped: boolean) {
  const r = activeTour.value;
  if (!r || r.phase !== "step") return;
  const s = r.entry.tour.steps[r.step];
  const states = readChecks(s.checks);
  const rec: StepRecord = { step: r.step + 1, title: s.title, at: Date.now(), skipped, checks: s.checks.map((c, i) => ({ label: c.label, met: states[i].met })) };
  activeTour.value = { ...r, records: [...r.records.filter((x) => x.step !== rec.step), rec] };
}

export function startSteps() {
  const r = activeTour.value;
  if (r) void enter(Math.min(r.step, r.entry.tour.steps.length - 1));
}

export function finishSteps() {
  const r = activeTour.value;
  if (r) activeTour.value = { ...r, phase: "finish", opening: false };
}

export function pauseTour(paused: boolean) {
  const r = activeTour.value;
  if (r) activeTour.value = { ...r, paused };
}

let host: HTMLElement | null = null;

/** Starts a walkthrough: where the user left it, if they did, after its goal card. */
export function startTour(entry: TourEntry, opts: { fresh?: boolean } = {}) {
  if (!host) {
    host = document.createElement("div");
    host.className = "tour-layer";
    document.body.appendChild(host);
    render(<TourOverlay />, host);
  }
  const place = opts.fresh ? undefined : tourPlaces()[entry.id];
  const step = place && place.step < entry.tour.steps.length ? place.step : 0;
  const t = entry.tour;
  const hasGoal = t.goal.length > 0 || t.chapters.length > 0 || !!t.time || !!t.needs;
  void loadMedia(entry);
  activeTour.value = { entry, step, phase: "goal", opening: false, failed: null, paused: false, startedAt: Date.now(), records: [], answers: [] };
  addActivity(place ? `Went on with the walkthrough ${t.title} at step ${step + 1}` : `Started the walkthrough ${t.title}`);
  // A walkthrough picked up again, or one with nothing to say first, goes straight to its step.
  if (!hasGoal || place) void enter(step);
}

/** The pictures of a walkthrough's image: lines, read from beside its file (an added one, or an
 * assignment's) as data URLs; a picture that can't be read shows its description instead. */
async function loadMedia(entry: TourEntry) {
  if (!entry.file || entry.media) return;
  const srcs = [...new Set(entry.tour.steps.flatMap((s) => s.images.map((i) => i.src)))];
  if (!srcs.length) return;
  const media: Record<string, string> = {};
  for (const src of srcs) {
    try { media[src] = await invoke<string>("walkthrough_media", { tour: entry.file, src }); } catch { /* shown as its words */ }
  }
  entry.media = media;
  const r = activeTour.value;
  if (r && r.entry === entry) activeTour.value = { ...r };
}

/** Leaves the walkthrough. Unfinished, Logos keeps the user's place for next time. */
export function leaveTour(finished = false) {
  const r = activeTour.value;
  if (!r) return;
  activeTour.value = null;
  setRoomInset(0);
  if (finished) {
    keepPlace(r.entry.id, null);
    const done = (settings.value.walkthroughsDone as string[] | undefined) ?? [];
    if (!done.includes(r.entry.id)) void saveSettings({ walkthroughsDone: [...done, r.entry.id] });
  }
  addActivity(finished || r.phase === "finish" ? `Finished the walkthrough ${r.entry.tour.title}` : `Left the walkthrough ${r.entry.tour.title} at step ${r.step + 1}`);
}

/** Whether a walkthrough was finished (shown in Help › Walkthroughs). */
export function tourDone(id: string): boolean {
  return ((settings.value.walkthroughsDone as string[] | undefined) ?? []).includes(id);
}

/** The completion record, for an instructor: each step, its checks and their results, the
 * answers, and when. Plain text, so it reads anywhere. */
export function completionRecord(r: Running): string {
  const t = r.entry.tour;
  const when = (ms: number) => new Date(ms).toISOString().replace("T", " ").slice(0, 16);
  const lines = [
    `Logos walkthrough completion record`,
    `Walkthrough: ${t.title}`,
    `Started: ${when(r.startedAt)}`, `Finished: ${when(Date.now())}`,
    `Steps: ${t.steps.length}, done ${r.records.filter((x) => !x.skipped).length}, skipped ${r.records.filter((x) => x.skipped).length}`,
    "",
  ];
  for (const rec of r.records.slice().sort((a, b) => a.step - b.step)) {
    lines.push(`${rec.step}. ${rec.title}${rec.skipped ? " (skipped)" : ""}  ${when(rec.at)}`);
    for (const c of rec.checks) lines.push(`   [${c.met ? "x" : " "}] ${c.label}`);
  }
  if (t.finish.questions.length) {
    lines.push("", "Questions:");
    t.finish.questions.forEach((q, i) => lines.push(`   ${i + 1}. ${q.text}: ${r.answers[i] === undefined ? "not answered" : r.answers[i] ? "right" : "not right"}`));
  }
  return `${lines.join("\n")}\n`;
}

/** Saves the record to a file the user chooses; says how it went, for the finish card. */
export async function saveRecord(): Promise<string> {
  const r = activeTour.value;
  if (!r) return "";
  const text = completionRecord(r);
  const name = `${r.entry.tour.title.replace(/[^\p{L}\p{M}\p{N} _-]+/gu, "").trim() || "walkthrough"} record.txt`;
  try {
    const path = await saveDialog({ defaultPath: name, filters: [{ name: "Text", extensions: ["txt"] }] });
    if (typeof path !== "string") return "";
    await invoke("walkthrough_record_write", { path, text });
    addActivity(`Saved the walkthrough record ${path}`);
    return $t("tourcard.saved");
  } catch {
    // Without the host's command (an older Logos, or a browser): the clipboard.
    try { await navigator.clipboard.writeText(text); return $t("tourcard.copied_instead"); } catch { return $t("tourcard.couldnt_save_record"); }
  }
}

/** The walkthrough the open assignment carries, listed first in Help › Walkthroughs. */
export const assignmentTour = signal<TourEntry | null>(null);

/** When a model opens: finds the walkthrough its assignment carries, lists it, and offers
 * it once, the first time this assignment opens. */
export async function offerAssignmentTour(id: number, title: string) {
  assignmentTour.value = null;
  let found: { name: string; text: string }[];
  try { found = await invoke<{ name: string; text: string }[]>("assignment_walkthroughs", { id }); } catch { return; }
  const firstFound = found.map((f) => ({ f, tour: parseTour(f.text).tour })).find((x) => x.tour !== null);
  const first = firstFound?.tour ?? null;
  if (!first || model.value?.id !== id) return;
  const key = `${model.value.path}#${first.title}`;
  const folder = model.value.path.replace(/[\\/][^\\/]*$/, "");
  const entry: TourEntry = { id: `assignment:${key}`, tour: first, source: "assignment", file: `${folder}/${firstFound!.f.name}` };
  assignmentTour.value = entry;
  const offered = (settings.value.walkthroughsOffered as string[] | undefined) ?? [];
  if (offered.includes(key)) return;
  await saveSettings({ walkthroughsOffered: [...offered, key] });
  const r = await confirmDialog({
    title: `${title} has a walkthrough`,
    message: `${first.title}${first.summary ? `: ${first.summary.replace(/[.!?]+$/, "")}` : ""}. You can leave it at any step, and Help › Walkthroughs starts it again.`,
    okLabel: "Take the tour", cancelLabel: "Not now",
  });
  if (r.ok) startTour(entry);
}
