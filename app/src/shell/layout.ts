// Which panels are open, remembered per kind of document: a
// notebook can do without the bottom panel and the Chat panel that a model needs, so closing
// them while a notebook is in front closes them for notebooks only. Going back to the model
// brings back the model's panels. Kept in the settings as `panels`, so it lasts across closing
// and opening documents and Logos itself. Kept free of the page so it can be tested on its own;
// app.tsx connects it to the panels' signals.

/** The panels around the documents: the side panel's view (null when closed), the bottom
 *  panel, the inspectors on the right and the Chat panel. */
export interface Panels {
  side: string | null;
  bottom: boolean;
  right: boolean;
  chat: boolean;
}

/** Per kind of document (`model`, `notebook`, `experiment`, ...), the panels last shown with it. */
export type PanelMemory = Record<string, Panels>;

export function samePanels(a: Panels, b: Panels): boolean {
  return a.side === b.side && a.bottom === b.bottom && a.right === b.right && a.chat === b.chat;
}

/** The memory kept in the settings, with anything unreadable left out. */
export function readMemory(stored: unknown): PanelMemory {
  const out: PanelMemory = {};
  if (!stored || typeof stored !== "object") return out;
  for (const [kind, p] of Object.entries(stored as Record<string, unknown>)) {
    if (!p || typeof p !== "object") continue;
    const v = p as Record<string, unknown>;
    if (typeof v.bottom !== "boolean" || typeof v.right !== "boolean" || typeof v.chat !== "boolean") continue;
    if (v.side !== null && typeof v.side !== "string") continue;
    out[kind] = { side: v.side, bottom: v.bottom, right: v.right, chat: v.chat };
  }
  return out;
}

/**
 * One step of the memory, each time a panel or the document in front changes. `last` is the
 * kind of document that was in front, `kind` the one now (null: none, as on the launcher).
 * When the kind changed and that kind's panels are remembered, `show` is what to open and
 * close; otherwise the panels as they are now are remembered for `kind`.
 */
export function panelStep(memory: PanelMemory, last: string | null, kind: string | null, now: Panels):
  { memory: PanelMemory; show: Panels | null } {
  if (kind === null) return { memory, show: null };
  if (kind !== last) {
    const remembered = memory[kind];
    if (remembered && !samePanels(remembered, now)) return { memory, show: remembered };
  }
  if (memory[kind] && samePanels(memory[kind], now)) return { memory, show: null };
  return { memory: { ...memory, [kind]: now }, show: null };
}

/** The memory with the bottom panel closed for every kind of document. */
export function closeBottoms(memory: PanelMemory): PanelMemory {
  return Object.fromEntries(Object.entries(memory).map(([k, p]) => [k, { ...p, bottom: false }]));
}
