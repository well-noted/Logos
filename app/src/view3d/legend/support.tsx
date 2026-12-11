import { useEffect, useRef, useState } from "preact/hooks";
import { type HintWater } from "../hintdoc";

export const COMPASS = ["north", "northeast", "east", "southeast", "south", "southwest", "west", "northwest"];

/** What a line of the key on the map is, so the panel can change its words and color. */
export type KeyEdit =
  | { kind: "class"; variable: string; value: number }
  | { kind: "tint"; i: number }
  | { kind: "lines"; i: number }
  | { kind: "haze" }
  | { kind: "agents" }
  | { kind: "river" };

/** A line of the key as the map shows it now. */
export interface KeyRow { key: string; label: string; color: [number, number, number]; edit: KeyEdit | null }

/** What is being typed, for the map to show before it goes into the code. */
export type Preview = { key: string; label: string } | { place: number; label: string; note: string | null } | null;

export type PanelTab = "colors" | "labels" | "title" | "water" | "more";

export interface LegendPanelProps {
  code: string;
  setCode: (code: string) => void;
  /** The model's patch variables (what the map can be colored by) and its settings (sliders, switches, choosers, globals). */
  patchVars: string[];
  settingVars: string[];
  /** The variable the map is colored by now. */
  colorVar: string | null;
  /** The key as the map shows it now, in its order. */
  keyRows: KeyRow[];
  /** The whole numbers a patch variable takes now, or null when it takes too many or is not whole. */
  readValues: (variable: string) => Promise<number[] | null>;
  /** The model's settings now, as numbers (switches 1 and 0), for the title's Right now box. */
  readNumbers: (names: string[]) => Promise<Map<string, number>>;
  /** The step shown, in words ("April 1935"), and a number that changes with it (to read the settings again). */
  when: string | null;
  tick: number | null;
  /** Whether the map has a real-world position (a place label needs one), and the click-to-place state. */
  canPlace: boolean;
  placing: boolean;
  setPlacing: (on: boolean) => void;
  /** Click the map to find which kind of land a spot is (the variable being asked about, or null). */
  picking: string | null;
  setPicking: (variable: string | null) => void;
  /** A key line the user clicked on the map (or a kind of land picked there), to open its row. */
  focus: { variable: string; value: number } | { key: string } | null;
  /** How a kind of patch looks on the map now, to show beside its number (null when the map does not color it). */
  swatchFor: (variable: string, value: number) => [number, number, number] | null;
  /** The names being typed, shown on the map at once; the label card open (lit on the map). */
  onPreview: (p: Preview) => void;
  onLit: (place: number | null) => void;
  /** The recording the model's reference line names (the More tab's saved run). */
  recording: { found: boolean; stale: boolean; unsaved: boolean } | null;
  makeRecording: (value: number | null) => Promise<string>;
  settingDefault: (name: string) => number | null;
  /** Saving: whether the model has unsaved changes, and the app's Save (Save As for a model never saved). */
  dirty: boolean;
  onSave: () => Promise<boolean>;
  onClose: () => void;
}

/** A text box that keeps what is being typed, shows it at once (`onLive`), and writes it to the model a moment after typing stops or when left. */
export function Text(p: { value: string; onCommit: (v: string) => void; onLive?: (v: string) => void; placeholder?: string; multiline?: boolean; label: string; wide?: boolean; tour?: string; select?: boolean }) {
  const [v, setV] = useState(p.value);
  const sent = useRef(p.value);
  const timer = useRef<number | undefined>(undefined);
  const el = useRef<HTMLInputElement & HTMLTextAreaElement>(null);
  useEffect(() => { if (p.value !== sent.current) { sent.current = p.value; setV(p.value); } }, [p.value]);
  useEffect(() => { if (p.select && el.current) { el.current.focus(); el.current.select(); } }, [p.select]);
  const send = (x: string) => { window.clearTimeout(timer.current); if (x !== sent.current) { sent.current = x; p.onCommit(x); } };
  const props = {
    ref: el, value: v, placeholder: p.placeholder, "aria-label": p.label, title: p.label, "data-tour": p.tour,
    onInput: (e: Event) => { const x = (e.target as HTMLInputElement).value; setV(x); p.onLive?.(x); window.clearTimeout(timer.current); timer.current = window.setTimeout(() => send(x), 700); },
    onBlur: () => send(v),
    onKeyDown: (e: KeyboardEvent) => { if (e.key === "Enter" && !p.multiline) send(v); },
  };
  return p.multiline ? <textarea class="lp-text lp-wide" rows={3} {...props} /> : <input class={`lp-text${p.wide ? " lp-wide" : ""}`} type="text" {...props} />;
}

export function Select(p: { value: string; options: { value: string; label: string }[]; onChange: (v: string) => void; label: string; tour?: string }) {
  return (
    <select class="lp-select" aria-label={p.label} title={p.label} value={p.value} data-tour={p.tour} onChange={(e) => p.onChange((e.target as HTMLSelectElement).value)}>
      {p.options.map((o) => <option value={o.value}>{o.label}</option>)}
    </select>
  );
}

/** A control with its words above it, so nothing is a box without a name. */
export function Field(p: { caption: string; help?: string; children?: any }) {
  return <label class="lp-field"><span class="lp-cap">{p.caption}</span>{p.children}{p.help && <span class="lp-help">{p.help}</span>}</label>;
}

export const hex = (c: [number, number, number]) => `#${c.map((x) => x.toString(16).padStart(2, "0")).join("")}`;
export const choose = (names: readonly string[], none = "(none)") => [{ value: "", label: none }, ...names.map((n) => ({ value: n, label: n }))];
export const NO_WATER: HintWater = { river: null, above: 0, canal: null, order: null, flow: null, names: null };
