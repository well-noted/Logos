// The Module Library's data: the catalog of modules the library shows, and where
// each part of it comes from.
//
// LIVE: the decision modules and peer networks (host command `behavior_catalog`) and the environmental
// modules (`ecology_catalog`) are read from the running host and laid over the snapshot, so a label,
// description, reference, assumption, input or parameter the host says wins over the saved copy.
// SNAPSHOT: everything else (equations, data, time, the worked examples, the math, the showcase use,
// the recorded citation status) comes from `snapshot.json`, a saved copy of the catalog text.
// It is NOT live, and the pages say so.
// "Use this when" lines come from `uses.json`; a module with no entry shows no line.

import snapshotJson from "./snapshot.json";
import usesJson from "./uses.json";

export type CategoryId = "decisions" | "environment" | "equations" | "data" | "time";
export type Where = "live" | "snapshot";

export interface LibGroup { id: string; name: string; note?: string }
export interface LibCategory { id: CategoryId; name: string; short: string; icon: string; blurb: string; question: string; groups: LibGroup[] }

/** name, min, max, default, step, and where the default comes from (when the catalog says). */
export type Param = [name: string, min: number, max: number, def: number, step: number, source?: string];

export type RefStatus = "full" | "partial" | "none";

export interface LibModule {
  id: string;
  cat: CategoryId;
  group: string;
  /** Which panel or step adds it: "behavior", "ecology", "data", "time", or "code" (an equation). */
  panel: "behavior" | "ecology" | "data" | "time" | "code";
  name: string;
  /** The catalog's label, citation included. */
  label?: string;
  purpose: string;
  /** The catalog's own description. */
  desc?: string;
  /** Short author and year. */
  cite: string | null;
  refStatus: RefStatus;
  refNote: string;
  /** The full reference as the catalog records it. */
  ref?: string;
  tags?: { what: string; inputs: string; output: string };
  params?: Param[];
  /** True when `params` holds every parameter (the host's list), so the shared flux parameters are not added. */
  paramsAll?: boolean;
  vars?: string[];
  reports?: string[];
  analyses?: [string, string][];
  usedBy: string[];
  usedNote?: string;
  holds?: string;
  example?: "logit" | "janssen" | "tobler" | "windtable";
  src: string;
  extraSrc?: string;
  whenFails?: string;
  code?: string;
  kind?: string;
  assumptions?: string[];
  assumptionsMore?: number;
  inputs?: string[];
  output?: "Loss" | "Change";
  alsoAs?: string;
  flux?: boolean;
  janssen?: { gamma: number; gr: number };
  featured?: boolean;
  prim?: string;
  out?: string;
  method?: string;
  checked?: string;
  license?: string;
  status?: string;
  version?: string;
  gives?: string;
  // From uses.json.
  useWhen: string;
  notFit: string;
  checkedAgainst: string[];
  /** The catalog text the saved math was written for: the math is shown only while the live text is the same. */
  snap: { desc?: string; assumptions?: string[]; ref?: string };
  /** Where this module's catalog fields came from. */
  where: Where;
}

export interface EqCode { wave: "1" | "1b" | "later"; lib: string; fn: string; libLine: string; proc?: string; reads?: string[]; result?: string; args?: string; same: string; prim: string }
export interface Showcase { title: string; folder: string }

export interface Snapshot {
  note: string;
  categories: LibCategory[];
  showcases: Record<string, Showcase>;
  holds: Record<string, string>;
  ecoInputs: Record<string, [string, string, string]>;
  fluxAssumptions: string[];
  fluxParams: Param[];
  janssenAssumptions: string[];
  windTable: [string, string, string, string, string, string | null][];
  eqcode: Record<string, EqCode>;
  waveText: Record<string, string>;
  modules: Record<string, unknown>[];
}

interface Use { use_when: string; not_fit_when?: string; checked_against: string[] }

// ---- the host's catalogs (the parts of them the library reads) ----

interface SliderSpec { name: string; min: number; max: number; default: number; step: number }
export interface BehaviorCatalog {
  paradigms: { id: string; label: string; reference: string; description: string; breedOwnVars?: string[]; sliders: SliderSpec[]; defaultReporters?: string[] }[];
  topologies: { id: string; label: string; description: string; sliders: SliderSpec[] }[];
}
export interface EcologyCatalog {
  kinds: { kind: string; label: string; models: { id: string; kind: string; label: string; reference: string; description: string; assumptions: string[]; inputs: string[]; parameters: (SliderSpec & { source: string })[] }[] }[];
}
export interface LiveCatalogs { behavior?: BehaviorCatalog | null; ecology?: EcologyCatalog | null }

export interface Library {
  categories: LibCategory[];
  modules: LibModule[];
  byId: Record<string, LibModule>;
  showcases: Record<string, Showcase>;
  holds: Record<string, string>;
  ecoInputs: Snapshot["ecoInputs"];
  fluxAssumptions: string[];
  fluxParams: Param[];
  janssenAssumptions: string[];
  windTable: Snapshot["windTable"];
  eqcode: Record<string, EqCode>;
  waveText: Record<string, string>;
  /** The default sources the saved snapshot records, by parameter name (the saved math is written for exactly these). */
  paramSources: Record<string, string>;
  /** Where each category's catalog came from. Equations, data and time are always the snapshot. */
  sources: Record<CategoryId, Where>;
}

const SNAP = snapshotJson as unknown as Snapshot;
const USES = usesJson as unknown as Record<string, Use>;

const SNAP_PARAM_SOURCES: Record<string, string> = {};
for (const p of SNAP.fluxParams) if (p[5]) SNAP_PARAM_SOURCES[p[0]] = p[5];
for (const m of SNAP.modules) for (const p of ((m as { params?: Param[] }).params ?? [])) if (p[5]) SNAP_PARAM_SOURCES[p[0]] = p[5];

/** A label without its citation: "Satisficing (Simon 1955)" is "Satisficing". */
export function shortLabel(label: string): string {
  return label.replace(/\s*\([^)]*\d{4}[^)]*\)\s*$/, "");
}

const toParam = (s: SliderSpec, source?: string): Param => (source ? [s.name, s.min, s.max, s.default, s.step, source] : [s.name, s.min, s.max, s.default, s.step]);

/** The first sentence of a description: a purpose line for a module the snapshot does not know. */
export function firstSentence(text: string): string {
  const m = /^.*?[.!?](?=\s|$)/.exec(text.trim());
  return m ? m[0] : text.trim();
}

function base(raw: Record<string, unknown>): LibModule {
  const m = raw as unknown as LibModule;
  const u = USES[m.id];
  return {
    ...m,
    usedBy: m.usedBy ?? [],
    useWhen: u?.use_when ?? "",
    notFit: u?.not_fit_when ?? "",
    checkedAgainst: u?.checked_against ?? [],
    snap: { desc: m.desc, assumptions: m.assumptions, ref: m.ref },
    where: "snapshot",
  };
}

/** A reference that differs from the saved one: its completeness is unknown, and the page says so. */
function withRef(m: LibModule, ref: string): void {
  if (ref === m.snap.ref) { m.ref = ref; return; }
  m.ref = ref;
  m.refStatus = ref ? "partial" : "none";
  m.refNote = ref ? "Read from the host's catalog; whether it is complete has not been reviewed." : "The host's catalog records no reference.";
}

/** The library: the snapshot, with the host's catalogs laid over the modules it serves. */
export function buildLibrary(live: LiveCatalogs = {}): Library {
  const modules = SNAP.modules.map(base);
  const byId: Record<string, LibModule> = Object.fromEntries(modules.map((m) => [m.id, m]));
  const sources: Library["sources"] = { decisions: "snapshot", environment: "snapshot", equations: "snapshot", data: "snapshot", time: "snapshot" };

  if (live.behavior) {
    sources.decisions = "live";
    for (const p of live.behavior.paradigms) {
      let m = byId[p.id];
      if (!m) {
        m = base({ id: p.id, cat: "decisions", group: "decide", panel: "behavior", name: shortLabel(p.label), purpose: firstSentence(p.description), cite: null, refStatus: "none", refNote: "Not in the saved snapshot.", usedBy: [], src: "host catalog (behavior_catalog)" });
        modules.push(m); byId[m.id] = m;
      }
      m.where = "live"; m.name = shortLabel(p.label); m.label = p.label; m.desc = p.description;
      withRef(m, p.reference);
      m.params = p.sliders.map((s) => toParam(s));
      if (p.breedOwnVars?.length) m.vars = p.breedOwnVars;
      if (p.defaultReporters?.length) m.reports = p.defaultReporters;
    }
    for (const t of live.behavior.topologies) {
      let m = byId[t.id];
      if (!m) {
        m = base({ id: t.id, cat: "decisions", group: "peers", panel: "behavior", name: t.label, purpose: firstSentence(t.description), cite: null, refStatus: "none", refNote: "Peer networks have no reference field in the catalog.", usedBy: [], src: "host catalog (behavior_catalog)" });
        modules.push(m); byId[m.id] = m;
      }
      m.where = "live"; m.name = t.label; m.label = t.label; m.desc = t.description;
      m.params = t.sliders.map((s) => toParam(s));
    }
  }

  if (live.ecology) {
    sources.environment = "live";
    const group = (kind: string) => (kind === "soil-quality" ? "soil" : "wind");
    for (const k of live.ecology.kinds) {
      for (const e of k.models) {
        let m = byId[e.id];
        if (!m) {
          m = base({ id: e.id, cat: "environment", group: group(e.kind), panel: "ecology", name: shortLabel(e.label), purpose: firstSentence(e.description), cite: null, refStatus: "none", refNote: "Not in the saved snapshot.", usedBy: [], kind: k.label, src: "host catalog (ecology_catalog)" });
          modules.push(m); byId[m.id] = m;
        }
        m.where = "live"; m.name = shortLabel(e.label); m.label = e.label; m.desc = e.description;
        withRef(m, e.reference);
        m.assumptions = e.assumptions; m.assumptionsMore = undefined;
        m.inputs = e.inputs;
        m.params = e.parameters.map((s) => toParam(s, s.source));
        m.paramsAll = true;
      }
    }
  }

  return {
    categories: SNAP.categories, modules, byId, showcases: SNAP.showcases, holds: SNAP.holds, ecoInputs: SNAP.ecoInputs,
    fluxAssumptions: SNAP.fluxAssumptions, fluxParams: SNAP.fluxParams, janssenAssumptions: SNAP.janssenAssumptions,
    windTable: SNAP.windTable, eqcode: SNAP.eqcode, waveText: SNAP.waveText, paramSources: SNAP_PARAM_SOURCES, sources,
  };
}

/** The saved snapshot alone (no host): what the library shows when the host serves no catalogs. */
export const snapshotLibrary = (): Library => buildLibrary({});
