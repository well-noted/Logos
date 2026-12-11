// State of the Landscape tab's data panel that lives outside one render: whether the Data panel is open, the choices kept
// per model while the tab is closed and reopened, and the hand-off from the New place page. Importing this file registers
// the opener, so the hub's Data row and `model.addData` work as soon as the Landscape tab's module is loaded.

import { signal } from "@preact/signals";
import { openAddHub, placeKnown } from "../addhub/open";
import { registerDataStepOpener } from "../addhub/registry";
import { activeDoc, model, modelTab } from "../state";
import type { BuildPlan, BuildRequest } from "./logic";
import type { DataSelection } from "./types";
import type { GetRun } from "./landlogic";

export interface LandPanelRequest {
  open: boolean;
  /** A source to tick when the panel opens (the Module Library's "Use this data" can pass it). */
  tick: string | null;
  n: number;
}

export const landPanel = signal<LandPanelRequest>({ open: false, tick: null, n: 0 });

let seq = 0;

/** Shows the Data panel on the Landscape tab (the tab's own Data button: with no place yet the panel itself says so). */
export function showLandPanel(o: { tick?: string } = {}): void {
  if (!model.value) return;
  activeDoc.value = "model";
  modelTab.value = "landscape";
  landPanel.value = { open: true, tick: o.tick ?? null, n: ++seq };
}

/** `model.addData` and the hub's Data row. With no place yet, the hub opens on its Place row instead. */
export function openLandData(o: { tick?: string } = {}): void {
  if (!model.value) return;
  if (placeKnown.value === false) { openAddHub({ row: "place" }); return; }
  showLandPanel(o);
}

/** Bumped when the model's world changed outside the panel (a file added from the dialog): the panel reads the folder again. */
export const landWorldStamp = signal(0);
export const bumpLandWorld = () => { landWorldStamp.value += 1; };

export const closeLandData = () => { landPanel.value = { ...landPanel.value, open: false }; };

registerDataStepOpener(() => openLandData());

// ---- what the data panel keeps for a model between closings ----------------------------------------------------------------

const selections = new Map<number, DataSelection>();
export const heldSelection = (id: number): DataSelection | undefined => selections.get(id);
export const holdSelection = (id: number, s: DataSelection) => { selections.set(id, s); };
export const dropSelection = (id: number) => { selections.delete(id); };

// ---- the hand-off from the New place page -------------------------------------------------------------------------

/**
 * What the New place page gives the Landscape tab once Build has created the model. The tab shows the Build card (progress,
 * cancel, retry) and then the World card ("<name> is ready" with Next). `request` and `plan` come from `buildPlanFor`;
 * `run` is optional: pass it when the page already ran some Gets (rows with a finished phase are not run again).
 */
export interface LandHandoff {
  modelId: number;
  name: string;
  request: BuildRequest;
  plan: BuildPlan;
  run?: GetRun;
  n: number;
}

export const landHandoff = signal<LandHandoff | null>(null);

/** Called by the New place page after `model_new_from_place` has created and opened the model. */
export function handOffBuild(h: Omit<LandHandoff, "n">): void {
  landHandoff.value = { ...h, n: ++seq };
  activeDoc.value = "model";
  modelTab.value = "landscape";
  landPanel.value = { open: false, tick: null, n: seq };
}

export const dismissHandoff = () => { landHandoff.value = null; };
