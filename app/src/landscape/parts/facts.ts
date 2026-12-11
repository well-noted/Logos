import { runEnd, ticks } from "../../state";
import { calendarOf, runButtons, timeWords } from "../player";
import { countsAt, stepIndexAt } from "../compare";
import { tickLabel } from "../logic";
import { honestyCaption, countText, scenarioOf, settingNumber } from "../publicview";
import { $t } from "../../i18n";
import { type S11 } from "./context";

/** Worked out each time the tab is drawn: the title's words, the timeline's, and what the key and the dust need. */
export function landscapeFacts(c: Pick<S11,
  "m" | "index" | "meta" | "natural" | "shown" | "countLines" | "shownSnaps" | "info" | "airNow" | "history" | "showRef" | "refInfo" |
  "kept" | "keepBusy" | "keepSaid" | "setLibraryOpen" | "solo" | "other" | "comparing" | "keepRun">) {
  const {
    m, index, meta, natural, shown, countLines, shownSnaps, info, airNow, history, showRef, refInfo, kept, keepBusy, keepSaid,
    setLibraryOpen, solo, other, comparing, keepRun
  } = c;
  const captionText = honestyCaption(info, { riverFromGround: !meta.riverWhere && !!meta.water?.river && meta.water.above > 0, relief: meta.relief, own: meta.caption });

  const showingRef = showRef && !!refInfo;

  const scenario = showingRef
    ? scenarioOf(meta.scenarios, new Map(Object.entries(refInfo!.settings)))
    : scenarioOf(meta.scenarios, new Map(shown.map((x) => [x.name, settingNumber(x.text)] as [string, number])));

  const shownCountLines = showingRef ? refInfo!.counts.flatMap((c) => { const t = countText(c.label, String(c.part), String(c.whole)); return t ? [t] : []; }) : countLines;

  const ticksSeen = history.current.ticks();

  /** The words for a tick on the timeline ("April 1935", or "step 64"), from the title's settings as read at that tick. */
  /** A recorded run's own words for a step (Open shows a kept run alone, at steps the live run may not have reached). */
  const recordedShown = (t: number): { name: string; text: string }[] => {
    const f = other?.frames;
    if (!f) return [];
    const st = f.steps[stepIndexAt(f.ticks, t)];
    return st ? Object.entries(st.shows).map(([name, text]) => ({ name, text })) : [];
  };

  const wordsAt = (t: number) => {
    const c = calendarOf(solo ? recordedShown(t) : shownSnaps.current.get(t)?.shown ?? []) ?? calendarOf(recordedShown(t));
    return c || natural ? timeWords(c, t) : tickLabel(t, null).replace(/^Tick/, "tick");
  };

  let calAnchor: { tick: number; month: number; year: number } | null = null;

  for (const t of ticksSeen) { const c = calendarOf(shownSnaps.current.get(t)?.shown ?? []); if (c) { calAnchor = { tick: t, ...c }; break; } }

  /** How long a run is, when the model says (its reference run's `steps:N`); the timeline otherwise grows with the run. */
  const runTotal = (() => { for (const w of meta.reference?.others ?? []) { const x = /^steps:(\d+)$/.exec(w); if (x) return Number(x[1]); } return null; })();

  /** Dust in the air now: how thick (0 to 1), and the month's dust storm days when the title shows them. */
  const hazeNow = natural && meta.haze ? (airNow.current?.haze ?? 0) : 0;

  const dustDays = (() => { const d = shown.find((x) => /dust/i.test(x.name) && /days/i.test(x.name)); const n = d ? Number(d.text) : NaN; return Number.isFinite(n) ? n : null; })();

  const dustLine = hazeNow > 0.05 && meta.haze ? `${meta.haze.label.split(":")[0]}${dustDays !== null ? $t("landscape3d.days_of_dust_storm", { n: dustDays }) : ""}` : null;

  const clouds = hazeNow > 0.05 ? Math.max(1, Math.min(16, Math.round(dustDays ?? hazeNow * 8))) : 0;

  const keepProps = natural || runEnd.value ? { kept: kept?.name ?? null, busy: keepBusy, said: keepSaid, run: () => void keepRun(), library: () => setLibraryOpen(true) } : null;

  /** The model's own names for its setup and go buttons, for the card before setup. */
  /** Before setup the title gives only the picture's name and words: the model's numbers mean nothing yet. */
  const worldMade = ticks.value !== null || showingRef;

  const unsetNames = (() => { const b = runButtons(m?.widgets ?? []); return { setup: b.setup?.name ?? "setup", go: b.go?.name ?? "go" }; })();

  /** The model's own settings, as its file has them (each slider, switch, chooser and input box), so a run lists only what it changed. */
  const widgetDefaults: Record<string, number | boolean | string> = {};

  for (const wd of m?.widgets ?? []) {
    const d = wd.data;
    if (d.kind === "slider") widgetDefaults[d.variable] = d.value;
    else if (d.kind === "switch") widgetDefaults[d.variable] = d.on;
    else if (d.kind === "chooser") { const c = d.choices[d.current]; if (c) widgetDefaults[d.variable] = c.code.replace(/^"|"$/g, ""); }
    else if (d.kind === "input") widgetDefaults[d.variable] = d.value;
  }

  /** Open from the run library: the other run's own steps, for the timeline. */
  const soloTicks = other?.frames?.ticks ?? (other ? [other.steps] : []);

  /** The tick the timeline shows (both sides of Compare show it). */
  const barTick = ticksSeen.length ? ticksSeen[Math.min(index, ticksSeen.length - 1)] : null;

  /** The counts for the line above the two sides: the first of the model's counts, in each run at the step shown. */
  const cmpCounts = (() => {
    if (!comparing || !other || !meta.counts.length) return null;
    const t = barTick ?? 0;
    const mine = shownSnaps.current.get(t)?.numbers[0], theirs = countsAt(other, t)[0];
    if (!mine || !theirs || !Number.isFinite(mine.part) || !Number.isFinite(theirs.part)) return null;
    const label = meta.counts[0].label;
    const whole = (x: { part: number; whole: number }) => $t("landscape3d.part_of_whole_label", { part: x.part, whole: x.whole, label });
    return { label: label.split(/\s+/).slice(0, 2).join(" "), mine: mine.part, theirs: theirs.part, mineText: whole(mine), theirsText: whole(theirs) };
  })();

  const otherScenario = comparing && other ? scenarioOf(meta.scenarios, new Map(Object.entries(other.settings))) : null;
  return { captionText, showingRef, scenario, shownCountLines, ticksSeen, wordsAt, calAnchor, runTotal, hazeNow, dustLine, clouds, keepProps, worldMade, unsetNames, widgetDefaults, soloTicks, barTick, cmpCounts, otherScenario };
}
