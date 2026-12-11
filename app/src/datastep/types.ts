// Types of the data panel (By era and By source, one model underneath). Pure: no host calls here.

/** The basis chips of a layer's data. */
export type BasisId = "observed" | "reconstructed" | "corrected" | "analog" | "standin" | "assumed" | "none";

/** The two views of the data panel. The setting `placeDataView` stores these values. */
export type DataView = "eras" | "sources";

/** Where the data panel is shown: the New place page (step 3 of 4), or an existing model's Landscape tab. */
export type DataHost = "picker" | "land";

/**
 * How much of "getting data" works in this build:
 * live = elevation and rain real; cut2 = rain grayed; cut3 = every Get grayed (flat world); offline = built but cannot run now.
 */
export type DownloadMode = "live" | "cut2" | "cut3" | "offline";

// ---- the host's world info, widened -------------------------------------------------

/** One variant of a layer: the same layer held for another era (`data/<layer>/<era-tag>/`). */
export interface VariantInfo {
  eraTag: string;
  era: number | null;
  file: string | null;
  basis: string | null;
  confidence: number | null;
  present: boolean;
}

/** One layer of a landscape model's world. */
export interface LayerInfoWide {
  name: string;
  kind: string;
  /** The era group: land, water, cover, built, weather, soils, records... */
  group: string | null;
  /** The era this layer is recorded for (null: the world's). */
  era: number | null;
  file: string | null;
  /** As recorded: "observed", "stand-in", "reconstructed"... */
  basis: string | null;
  /** Only a score recorded in logos.toml. Never computed here. */
  confidence: number | null;
  description: string | null;
  usedByModel: boolean;
  variants: VariantInfo[];
  /** Optional, from the layer's dictionary.toml; the host may omit them. */
  source?: string | null;
  license?: string | null;
  /** First and last year of a series layer. */
  span?: [number, number] | null;
}

/** The place block of a world. */
export interface PlaceInfo {
  envelope: [number, number, number, number];
  patchSizeM: number;
  width: number;
  height: number;
  utmZone: number;
  south: boolean;
  prj: string;
}

/** What `landscape_world_info` returns. The extra fields are optional, so a host that sends only the basic shape still works. */
export interface WorldInfoWide {
  name: string | null;
  era: number | null;
  eraLabel: string | null;
  eraSet: string | null;
  /** setName -> { groupOrLayer -> era }. */
  eraSets: Record<string, Record<string, number | null>>;
  groups: Record<string, string[]>;
  uses: string[];
  /** As stored in logos.toml. The step shows the flag computed from the current set instead. */
  erasMixed: boolean;
  place: PlaceInfo | null;
  layers: LayerInfoWide[];
}

// ---- the catalog snapshot (catalog.json) ----------------------------------------------------------------------

/** The kinds of status a source has. ready = fetcher built; unchecked = terms not read; later = no fetcher yet. */
export type OfferStatus = "ready" | "in-folder" | "not-checked" | "unavailable" | "later" | "excluded";

export type OfferShape = "edition" | "series" | "static";

export interface CatalogSize {
  /** Low and high, in megabytes. */
  mb: [number, number] | null;
  /** True where it is a guess (a calculation, not a measurement). */
  estimate: boolean;
  /** For a series, per year; the total is this times the years. */
  mbPerYear?: [number, number] | null;
  /** For a tiled source (GLO-30): the size of one 1-degree tile; the total is this times the tiles the area touches. */
  mbPerTile?: number;
  /** For a source asked for by area (OpenStreetMap through Overpass): megabytes per square kilometer, low and high, as an estimate. */
  mbPerKm2?: [number, number];
  /** How far beyond the area's edge the source looks, in degrees (roads: 0.05, about 5 km). */
  bufferDeg?: number;
  /** The least it comes to, in megabytes. */
  minMb?: number;
  /** Seconds it usually takes, low and high, when the server is not busy. */
  seconds?: [number, number];
  note?: string;
}

export interface CatalogSource {
  id: string;
  title: string;
  /** A short name for a choice between versions ("v3"). */
  shortTitle?: string;
  by: string;
  /** What it makes, in plain words: "Height of the land". */
  makes: string;
  /** The patch variable it would fill. Proposed names are marked `variableProposed`. */
  variable: string | null;
  variableProposed?: boolean;
  /** The era group the layer belongs to. */
  group: string;
  resolution: string;
  shape: OfferShape;
  /** Edition or series years. */
  from: number | null;
  to: number | null;
  /** The stop an edition takes on the era slider (midpoint of its acquisition years). */
  stopYear?: number | null;
  stopLabel?: string | null;
  cadence?: "yearly" | "monthly" | "daily" | null;
  size: CatalogSize;
  license: string;
  licenseFull: string;
  /** The credit line that goes into ATTRIBUTION.md and the file's dictionary.toml. */
  credit: string;
  /** A line shown beside the source (v2's end note). */
  endNote?: string | null;
  status: OfferStatus;
  /** Why it is not ready ("Coming soon", "Not checked by the Logos project"...). */
  reason?: string | null;
  /** What it will do, for the tooltip of a grayed row. */
  what?: string | null;
  /** Where it covers: "global", a latitude band, or "us". */
  coverage: { kind: "global" } | { kind: "lat"; north: number; south: number } | { kind: "us" };
  /** The catalog line says when it was last looked at. */
  verified: string | null;
  /** The rain choice: sources that exclude each other (CHIRPS v3, v2). */
  exclusiveGroup?: string | null;
  preselected?: boolean;
  /** A layer the user asks for by ticking it: a new place does not tick it, and "everything is in the folder" does not wait for it (roads, lakes). */
  optional?: boolean;
  /** A historical map or listing (an era stop that is not modern). */
  historical?: boolean;
}

export interface CatalogSnapshot {
  /** "2026-12-01". */
  asOf: string;
  /** The words shown beside the catalog: "Catalog as of 2026-12-01; not checked live". */
  line: string;
  sources: CatalogSource[];
  /** Not offered at all, and why (E-OBS...). */
  excluded: { title: string; why: string }[];
}

/** A catalog source made into a row for one area: coverage worked out, and its status in the current build. */
export interface DataOffer extends CatalogSource {
  coverageNote: string | null;
  /** True when part of the area lies outside what the source covers. */
  partial: boolean;
}

// ---- the user's choices ------------------------------------------------------------------------------------------

/** A file the user will add ("Add mine…"): pending until Build in the picker, immediate on the Landscape tab. */
export interface PendingFile {
  name: string;
  /** The kind of layer, in plain words. */
  kind: string;
  variable: string;
  era: number;
  /** A short label for the stop on the slider. */
  short: string;
  source: string;
  license: string;
  /** "I have the right to use this file". The add is refused without it. */
  attested: boolean;
}

/** A window of years. A point is a window with from = to (one shape for eras and for series). */
export interface EraWindow { from: number; to: number }

/**
 * What the user chose in step 3. One shape for both views, both hosts. Switching views keeps it. In the picker,
 * these are only choices until Build; nothing is written or fetched before.
 */
export interface DataSelection {
  /** The era the thumb is at. `today` means Today. */
  era: number;
  /** Ticked sources, by offer id. A rain layer ticked in the Era view is the chosen rain source ticked here. */
  ticked: Record<string, boolean>;
  /** Which rain source (CHIRPS v3 or v2). Stored per layer in the model's logos.toml as `rainSource`. */
  rainSource: string;
  /** The years the model runs through, for series. Null until a series is ticked. */
  years: EraWindow | null;
  /** Per-group eras, as windows. Read-only (the fold is grayed). */
  windows: Record<string, EraWindow>;
  /** Files to add. */
  added: PendingFile[];
  /** "Always get eras I pick". Off by default. */
  always: boolean;
  /**
   * Stand-in choices: layer or source key -> the id of the node the user picked instead of the nearest one
   * (`setStandIn`, `nodeInUse` in logic.ts). Absent or missing key: the nearest node is used.
   */
  standIns?: Record<string, string>;
}

// ---- derived values the views draw --------------------------------------------------------------------------------

export type StopKind = "folder" | "set" | "base" | "user" | "catalog" | "today";

/** A place on the era slider where data are. */
export interface Stop {
  year: number;
  label: string | null;
  /** Shown with a label even when the slider is crowded (phones show only labeled stops marked keep). */
  keep: boolean;
  user: boolean;
  /** Tooltip lines, one per source merged into this stop. */
  notes: string[];
  kind: StopKind;
  /** The sources that made it, for merging rules. */
  sources: string[];
}

/** A continuous series drawn as a shaded span. */
export interface Band { from: number; to: number; label: string; row: number; gap?: boolean }

/** A year-to-fraction map for drawing (a slider, a ribbon): the axis is stretched where stops crowd. */
export interface Axis {
  start: number;
  end: number;
  toF(year: number): number;
  toY(fraction: number): number;
}

export interface BarView {
  /** 0 to 1, or null when no score is recorded. */
  value: number | null;
  band: "low" | "mid" | "high" | null;
  words: string;
  valueText: string;
  /** What is said under it. */
  caption: string;
}

/** What the layer-card sheet draws (parts: layercard.tsx). Built by `layerCardFor` in logic.ts. */
export interface LayerCardData {
  title: string;
  basis: BasisId | null;
  basisExtra: string | null;
  tags: string[];
  bar: BarView;
  source: string | null;
  license: string | null;
  credit: string | null;
  endNote: string | null;
  file: string | null;
  inModel: string | null;
  variants: { era: string; basis: BasisId | null; score: string; present: boolean }[];
  eraLine: string | null;
  usedByModel: boolean | null;
}
