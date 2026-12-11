// What the Flowchart draws in its Concept view, and where a new block goes when the canvas is
// scrolled. Free of the page so it can be tested (`app/tests/flowview.test.ts`).

import { conceptKindOf, isConcept } from "./shapes";

/** The part of a block these rules read. */
export interface ViewBlock { id: string; kind: string; role?: string | null; container?: string | null; hidden?: boolean }

/** The ids of the blocks that hold the chart's states: an agent type of the chart, or the patches
 * or globals when a state of the chart has no owner or is the patches'. A state is a row of its
 * owner, so the owner is drawn whenever it has one. */
export function stateOwners(blocks: ViewBlock[]): Set<string> {
  const out = new Set<string>();
  for (const b of blocks) if (b.container && isConcept(b.id) && b.kind === "state") out.add(b.container);
  return out;
}

/** Whether the Concept view draws the block as a block of its own: the time step's processes and
 * decisions, its notes, and `go` (the entry); with `states` on, also the chart's agent types and
 * the containers (patches, globals) that hold its states. A state is drawn as a row of its
 * container, so it isn't a block here. */
export function inConceptView(b: ViewBlock, entryId: string | undefined, owners: Set<string>, states: boolean): boolean {
  if (b.id === entryId) return true;
  const k = conceptKindOf(b);
  if (k && ["natural", "social", "decision", "note"].includes(k)) return true;
  if (!states) return false;
  return k === "agent" || owners.has(b.id);
}

/** A point on the canvas, in the canvas's own pixels. */
export interface View { panX: number; panY: number; zoom: number; width: number; height: number }

/** Where a block that was meant for `at` (diagram units, its top left) is put so it and the
 * box that names it are on screen, by moving the new block, never the canvas or the blocks
 * already there. `box` is the room the box needs, to the right and below, in pixels. */
export function keepInView(at: { x: number; y: number }, v: View, box = { w: 240, h: 140 }, margin = 10): { x: number; y: number } {
  const maxLeft = Math.max(margin, v.width - box.w), maxTop = Math.max(margin, v.height - box.h);
  const sx = Math.min(Math.max(v.panX + at.x * v.zoom, margin), maxLeft);
  const sy = Math.min(Math.max(v.panY + at.y * v.zoom, margin), maxTop);
  return { x: (sx - v.panX) / v.zoom, y: (sy - v.panY) / v.zoom };
}
