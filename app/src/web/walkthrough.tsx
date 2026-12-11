// A model's walkthrough (*.lgw) in a page made by File > Export as web page: the app's own player
// (tourengine.tsx, tourcard.tsx) over the page's own Interface, Info and Code tabs, with the same
// steps, checks and order as in the app. The walkthrough goes in as its file is written; what
// differs in a page is said on the card (cardNote), never rewritten:
// - a step that has the learner open the model is done already: the page is that model;
// - a step that opens what only the app has (the Models Library, a panel, Settings) can't open
//   it, and the card says why;
// - the hand-off to the next part of a series (a step that points at the app's menus to open the
//   next model and its walkthrough) is a button that does both, here.

import { startTour, tourActions, type Running, type TourEntry } from "../walkthrough/engine";
import { cardNote } from "../walkthrough/card";
import { parseTour, type TourAction } from "../walkthrough/tours";
import { activeDoc, modelTab } from "../state";
import { handle } from "./shim";

/** A walkthrough in the page: its file's name and text, and the pictures its image: lines show. */
export interface PageWalkthrough {
  name: string;
  text: string;
  media: Record<string, { type: string; data: string }>;
}

/** What the page tells this module: its models' titles and walkthroughs, and how to open one. */
interface Series {
  titles: string[];
  walkthroughs: (PageWalkthrough | null)[];
  current: () => number;
  open: (index: number) => Promise<void>;
}

let series: Series | null = null;
const entries = new Map<number, TourEntry | null>();

/** The walkthrough of the page's model `index`, ready for the player, or null. */
export function walkthroughOf(index: number): TourEntry | null {
  if (entries.has(index)) return entries.get(index)!;
  const w = series?.walkthroughs[index];
  const tour = w ? parseTour(w.text).tour : null;
  const entry: TourEntry | null = w && tour ? {
    id: `page:${index}:${tour.title}`,
    tour,
    source: "assignment",
    media: Object.fromEntries(Object.entries(w.media).map(([src, m]) => [src, `data:${m.type};base64,${m.data}`])),
  } : null;
  entries.set(index, entry);
  return entry;
}

/** Starts the walkthrough of the model the page shows, from its goal card. */
export function startWalkthrough(index: number, fresh = false) {
  const e = walkthroughOf(index);
  if (e) startTour(e, { fresh });
}

/** The page's anchors for the app's facts and what only the app can open. */
const APP_ONLY = /^(menu|panel|settings|status|mode|library|titlebar)\./;

/** The next part of the series with a walkthrough, if any. */
function nextPart(): number | null {
  if (!series) return null;
  for (let i = series.current() + 1; i < series.titles.length; i++) if (walkthroughOf(i)) return i;
  return null;
}

async function goOn(index: number) {
  if (!series) return;
  await series.open(index);
  startWalkthrough(index, true);
}

function NextButton({ index }: { index: number }) {
  return (
    <button class="wt-btn go sm" onClick={() => void goOn(index)}>
      Go on here: {series!.titles[index]} and its walkthrough
    </button>
  );
}

function note(r: Running) {
  if (r.phase === "finish") {
    const next = nextPart();
    return next === null ? null : <p class="wt-note page-note" role="note">In this page: <NextButton index={next} /></p>;
  }
  const step = r.entry.tour.steps[r.step];
  if (!step) return null;
  if (step.checks.some((c) => c.subject === "model")) {
    return <p class="wt-note page-note" role="note">In this page the model is open already: press Next.</p>;
  }
  const appOnly = step.point.length > 0 && step.point.every((a) => APP_ONLY.test(a));
  if (!appOnly) return null;
  const next = nextPart();
  const last = r.step === r.entry.tour.steps.length - 1;
  if (last && next !== null) {
    return <p class="wt-note page-note" role="note">In this page the next part is here, with its walkthrough: <NextButton index={next} /></p>;
  }
  return <p class="wt-note page-note" role="note">This step is for the Logos app, whose menus a web page doesn't have: read it, then press Next.</p>;
}

/** What a step opens that only the app has: the player shows this as the step's problem. */
function onlyInTheApp(what: string): never {
  throw new Error(`This step opens ${what} in the Logos app, which a web page doesn't have. Read on, then press Next.`);
}

/** Sets the player up for the page; `s` is the page's series (one model is a series of one). */
export function setUpWalkthroughs(s: Series) {
  series = s;
  entries.clear();
  activeDoc.value = "model";
  cardNote.value = note;
  // Where the learner is in each walkthrough is kept for this visit (the app keeps it in its
  // settings, which a page doesn't have).
  handle("settings_set", () => null);
  handle("walkthrough_record_write", () => { throw new Error("a page can't write files"); });
  const set = tourActions as unknown as Record<TourAction["kind"], (a: TourAction) => void | Promise<void>>;
  set.tab = (a) => {
    const tab = (a as Extract<TourAction, { kind: "tab" }>).tab;
    if (tab === "interface" || tab === "info" || tab === "code") modelTab.value = tab;
    else onlyInTheApp(`the ${tab} tab`);
  };
  set.panel = (a) => onlyInTheApp(`the ${(a as Extract<TourAction, { kind: "panel" }>).panel} panel`);
  set.library = (a) => onlyInTheApp(`${(a as Extract<TourAction, { kind: "library" }>).path.split("/").pop()} from the Models Library`);
  set.settings = () => onlyInTheApp("Settings");
  set.starter = () => onlyInTheApp("a starter model");
  set.mode = () => onlyInTheApp("one of Modern's modes");
  set.command = () => onlyInTheApp("a command");
}
