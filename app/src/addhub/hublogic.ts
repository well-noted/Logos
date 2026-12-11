// The "Add to this model" hub: what each of its five rows says and whether its button works. Pure
// functions, so node's test runner covers them; hub.tsx reads the facts from the host and renders.

import { extentText, georefFor, parseEnvelope } from "../landscape/logic";

export type RowId = "place" | "data" | "behavior" | "environment" | "time";

/** The rows in the order a model grows: where, what the land holds, who acts, what the land does, when. */
export const ROW_IDS: readonly RowId[] = ["place", "data", "behavior", "environment", "time"];

/** The command each row's button runs; the hub has no second code path. */
export const ROW_COMMAND: Record<RowId, string> = {
  place: "model.addPlace", data: "model.addData", behavior: "model.behavior", environment: "model.ecology", time: "model.addTime",
};

export const PLACE_COMING_TEXT = "Coming soon";
export const DATA_COMING_TEXT = "Coming soon";
export const ADD_PLACE_FIRST = "Add a place first";
export const TIME_DONE_REASON = "Added already. Undo with Edit > Undo model change.";
export const ENV_NO_PLACE_HINT = "Works on any patches. A real place gives it real land.";

/** What `landscape_world_info` reports (the part the hub reads). */
export interface WorldFacts { name: string | null; eraLabel: string | null; layers: { basis: string | null }[]; /** The georeference, when the folder has one (a place added to a model has no name). */ place?: object | null }

/** `behavior_state` and `ecology_state`, the part the hub reads. */
export interface BehaviorFacts { present: boolean; included: boolean; settings: { breeds?: Record<string, { paradigm: string }> } }
export interface EcologyFacts { present: boolean; included: boolean; settings: { processes?: Record<string, { kind: string }> } }

/** Everything the hub needs to say its five rows; each field is null when it could not be read. */
export interface HubFacts {
  world: WorldFacts | null;
  /** The place's size line from the model's georeference ("40 km by 40 km, 90 m patches"), when it could be worked out. */
  extent: string | null;
  behavior: BehaviorFacts | null;
  /** Module id to its label in the Module Library, for the names in the Behavior line. */
  paradigmLabels: Record<string, string>;
  environment: EcologyFacts | null;
  timeAdded: boolean;
  /** The host can add a place to a model; false when it cannot. */
  canAddPlace: boolean;
  /** The data panel exists in this build; false when it does not. */
  dataStepAvailable: boolean;
  /** The Module Library tab exists in this build. */
  libraryAvailable: boolean;
}

export interface RowView {
  id: RowId;
  title: string;
  sub: string;
  state: string;
  /** Something is there already (the row shows a check). */
  done: boolean;
  button: string;
  disabled: boolean;
  /** Why the button is disabled, as visible text; null when it is not. */
  reason: string | null;
  /** A soft hint under the state line (the button stays enabled). */
  hint: string | null;
  /** The text of the Module Library link, or null for no link. */
  libraryLink: string | null;
  /** The library's `kind` filter the link opens. */
  libraryKind: "data" | "behavior" | "environment" | "time" | null;
  command: string;
}

// ---- state lines -------------------------------------------------------------------------------------

/** "The model has a place" is `landscape_world_info` answering with a name; null or no name is no place. */
export const hasPlace = (w: WorldFacts | null): boolean => !!w && (!!w.name || !!w.place);

/** The Place row's state line: size and patch size with the name, or just the name when the georeference is unknown. */
export function placeLine(w: WorldFacts | null, extent: string | null): string {
  if (!hasPlace(w)) return "No place yet";
  const name = w?.name ?? null;
  if (!name) return extent ? `Place: ${extent}` : "Place added";
  return extent ? `Place: ${extent} (${name})` : `Place: ${name}`;
}

/** The size line from what `model_observe` returned for `gis:world-envelope`, `world-width` and `world-height`; null when any is missing. */
export function extentFromObserve(values: { text: string; ok: boolean }[] | undefined): string | null {
  if (!values || values.length < 3 || values.slice(0, 3).some((v) => !v.ok)) return null;
  const w = Number(values[1].text), h = Number(values[2].text);
  const g = georefFor(parseEnvelope(values[0].text), w, h);
  return g ? extentText(g) : null;
}

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** The Data row's line: "3 layers · AD 1100 · 1 stand-in". */
export function dataLine(w: WorldFacts | null): string {
  if (!w || w.layers.length === 0) return "Not added yet";
  const stand = w.layers.filter((l) => l.basis === "stand-in").length;
  const parts = [plural(w.layers.length, "layer")];
  if (w.eraLabel) parts.push(w.eraLabel);
  if (stand > 0) parts.push(plural(stand, "stand-in"));
  return parts.join(" · ");
}

/** A module's name for people: its label without the citation ("Random utility (McFadden 1974)" is "Random utility"); its id with spaces when the label is not known. */
export function shortModuleName(id: string, label?: string): string {
  if (label) return label.replace(/\s*\([^)]*\d{4}[^)]*\)\s*$/, "").trim();
  const t = id.replace(/[-_]+/g, " ").trim();
  return t.charAt(0).toUpperCase() + t.slice(1);
}

/** The Behavior row's line. */
export function behaviorLine(b: BehaviorFacts | null, labels: Record<string, string> = {}): string {
  if (!b || !b.present) return "Not added yet";
  if (!b.included) return "Saved but not in the model's code. Open to fix.";
  const breeds = Object.entries(b.settings?.breeds ?? {});
  if (breeds.length === 0) return "Added";
  if (breeds.length >= 3) return `Added for ${breeds.length} breeds`;
  return "Added: " + breeds.map(([breed, c]) => `${shortModuleName(c.paradigm, labels[c.paradigm])} for ${breed}`).join(", ");
}

/** The Environment row's line: the kinds of process the model has, in words ("wind erosion"). */
export function environmentLine(e: EcologyFacts | null): string {
  if (!e || !e.present) return "Not added yet";
  if (!e.included) return "Saved but not in the model's code. Open to fix.";
  const kinds = [...new Set(Object.values(e.settings?.processes ?? {}).map((p) => p.kind.replace(/[-_]+/g, " ").trim().toLowerCase()).filter(Boolean))];
  if (kinds.length === 0) return "Added";
  if (kinds.length > 3) return `Added: ${kinds.length} processes`;
  return "Added: " + kinds.join(", ");
}

/** Whether the model's code includes logos-time.nls, which is what Add continuous time does (`__includes`). */
export function continuousTimeAdded(code: string | undefined | null): boolean {
  if (!code) return false;
  const m = /__includes\s*\[([^\]]*)\]/i.exec(code.replace(/;[^\n]*/g, ""));
  return !!m && /"logos-time\.nls"/.test(m[1]);
}

// ---- the rows ----------------------------------------------------------------------------------------

/** The five rows for these facts: wording, state line, button and whether it works, with the reason when not. */
export function hubRows(f: HubFacts): RowView[] {
  const place = hasPlace(f.world);
  const dataDone = !!f.world && f.world.layers.length > 0;
  const behaviorDone = !!f.behavior?.present && f.behavior.included;
  const envDone = !!f.environment?.present && f.environment.included;
  const lib = (text: string) => (f.libraryAvailable ? text : null);

  const placeDisabled = !place && !f.canAddPlace;
  const dataReason = !place ? ADD_PLACE_FIRST : !f.dataStepAvailable ? DATA_COMING_TEXT : null;

  return [
    {
      id: "place", title: "Place", sub: "Where the model happens.",
      state: placeLine(f.world, f.extent), done: place,
      button: place ? "Open the map" : "Add a place…", disabled: placeDisabled, reason: placeDisabled ? PLACE_COMING_TEXT : null, hint: null,
      libraryLink: null, libraryKind: null, command: ROW_COMMAND.place,
    },
    {
      id: "data", title: "Data", sub: "What the land knows: height, rain, vegetation, your own files.",
      state: dataLine(f.world), done: dataDone,
      button: dataDone ? "Change data…" : "Add data…", disabled: dataReason !== null, reason: dataReason, hint: null,
      libraryLink: lib("Browse the Module Library: data"), libraryKind: "data", command: ROW_COMMAND.data,
    },
    {
      id: "behavior", title: "Behavior", sub: "How agents decide. Pick a decision module from the Module Library.",
      state: behaviorLine(f.behavior, f.paradigmLabels), done: behaviorDone,
      button: behaviorDone || f.behavior?.present ? "Change behavior…" : "Add a behavior module…", disabled: false, reason: null, hint: null,
      libraryLink: lib("Browse the Module Library: behavior modules"), libraryKind: "behavior", command: ROW_COMMAND.behavior,
    },
    {
      id: "environment", title: "Environment", sub: "What the land does on its own: wind, water, soil, growth.",
      state: environmentLine(f.environment), done: envDone,
      button: envDone || f.environment?.present ? "Change environment…" : "Add an environmental module…", disabled: false, reason: null,
      hint: !place && !envDone ? ENV_NO_PLACE_HINT : null,
      libraryLink: lib("Browse the Module Library: environmental modules"), libraryKind: "environment", command: ROW_COMMAND.environment,
    },
    {
      id: "time", title: "Time", sub: "How the model counts time.",
      state: f.timeAdded ? "Added: continuous time" : "Ticks only", done: f.timeAdded,
      button: f.timeAdded ? "Added" : "Add continuous time", disabled: f.timeAdded, reason: f.timeAdded ? TIME_DONE_REASON : null, hint: null,
      libraryLink: lib("Learn about continuous time"), libraryKind: "time", command: ROW_COMMAND.time,
    },
  ];
}

/** The row the hub puts focus on: the first one not added and not disabled; the Place row when every row is added or disabled. */
export function firstOpenRow(rows: RowView[]): RowId {
  return rows.find((r) => !r.done && !r.disabled)?.id ?? "place";
}

/** The row Up, Down, Home or End moves to from `current` (no wrap at the ends); null for any other key. */
export function rowAfterKey(key: string, current: RowId, count = ROW_IDS.length): RowId | null {
  const i = ROW_IDS.indexOf(current);
  const at = (n: number) => ROW_IDS[Math.max(0, Math.min(count - 1, n))];
  if (key === "ArrowDown") return at(i + 1);
  if (key === "ArrowUp") return at(i - 1);
  if (key === "Home") return at(0);
  if (key === "End") return at(count - 1);
  return null;
}
