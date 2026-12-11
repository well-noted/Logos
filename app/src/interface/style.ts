// The two interface styles: Classic (panels side by side, everything in view,
// VS Code's habits) and Modern (one mode at a time, with floating tools). Ctrl+Alt+L switches
// between them. Also where floating things are, as each user left them. Kept free of the page so
// the tests can run it.

export type InterfaceStyle = "classic" | "modern";

/** The interface a stored setting names; Classic when there's none. */
export function styleOf(stored: unknown): InterfaceStyle {
  return stored === "modern" ? "modern" : "classic";
}

export const STYLE_NAMES: Record<InterfaceStyle, { name: string; line: string }> = {
  classic: { name: "Classic", line: "Panels side by side, everything in view." },
  modern: { name: "Modern", line: "One mode at a time, with floating tools." },
};

// ---- Modern's modes ---------------------------------------------------------------------------

export type Mode = "explore" | "build" | "experiment" | "analyze";
export const MODES: { id: Mode; name: string; key: string }[] = [
  { id: "explore", name: "Explore", key: "Alt+1" },
  { id: "build", name: "Build", key: "Alt+2" },
  { id: "experiment", name: "Experiment", key: "Alt+3" },
  { id: "analyze", name: "Analyze", key: "Alt+4" },
];

/** What a mode shows: the side bar's view (null: none), and the model's tab when the model is in
 * front. Documents of the mode's own kinds come forward when one is open (`docKinds`, most recent
 * first). */
export interface ModeView { side: string | null; tab: "interface" | "code" | null; docKinds: string[] }

export function modeView(mode: Mode): ModeView {
  switch (mode) {
    case "explore": return { side: null, tab: "interface", docKinds: [] };
    case "build": return { side: "model", tab: "code", docKinds: [] };
    case "experiment": return { side: "experiments", tab: null, docKinds: ["experiment", "sweep", "preset", "part", "assignment", "submission"] };
    case "analyze": return { side: "results", tab: null, docKinds: ["dashboard", "notebook", "data", "calllog"] };
  }
}

/** The mode a document in front belongs to, or null for one of no mode (it keeps the last). */
export function modeOfDoc(kind: string | null, tab: string): Mode | null {
  if (kind === "model") return tab === "code" || tab === "flowchart" ? "build" : "explore";
  for (const m of MODES) if (modeView(m.id).docKinds.includes(kind ?? "")) return m.id;
  if (kind === "nls" || kind === "behavior" || kind === "ecology" || kind === "equation" || kind === "addhub" || kind === "newplace" || kind === "bridge" || kind === "gitdiff" || kind === "diff") return "build";
  return null;
}

// ---- floating things, where each user left them ----------------------------------------------

/** A floating thing's place: its top-left corner in the window, in CSS pixels. */
export interface Place { x: number; y: number }
/** Every floating thing's place, by name, kept in the app's settings as `floatingPlaces`: one
 * record for the user, so it can move into a profile that follows them later. */
export type Places = Record<string, Place>;

export function readPlaces(stored: unknown): Places {
  const out: Places = {};
  if (!stored || typeof stored !== "object") return out;
  for (const [k, v] of Object.entries(stored as Record<string, unknown>)) {
    const p = v as Record<string, unknown> | null;
    if (p && typeof p.x === "number" && typeof p.y === "number" && Number.isFinite(p.x) && Number.isFinite(p.y)) out[k] = { x: p.x, y: p.y };
  }
  return out;
}

/** `p` moved so a thing `w` × `h` stays wholly in a window `ww` × `wh` (a smaller window, or a
 * screen of another size, never loses it). */
export function clampPlace(p: Place, w: number, h: number, ww: number, wh: number): Place {
  return {
    x: Math.round(Math.max(0, Math.min(p.x, ww - w))),
    y: Math.round(Math.max(0, Math.min(p.y, wh - h))),
  };
}
