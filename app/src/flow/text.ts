// Text on a concept chart: notes boxed or plain, at
// any size, in a font from a short list that works offline, bold, italic, underlined, in a
// color, aligned, and turned to read up or down a column. The style is
// `logos_project::flow::text::NoteStyle`, kept with the note in `<model>.flow.json`. This file
// lays the text out and is free of the page so it can be tested; the drawing and editing are
// in textui.tsx. Words within a note can have styles of their own:
// the style's `runs` are the note's text in pieces, each with what differs.

export type NoteFont = "sans" | "system" | "serif" | "mono" | "hand";
export type TextAlign = "left" | "center" | "right";
export type Vertical = "up" | "down";

/** A note's style; every field is optional, and `{}` is a note as notes always looked. */
export interface NoteStyle {
  plain?: boolean;
  size?: number | null;
  font?: NoteFont | null;
  bold?: boolean;
  italic?: boolean | null;
  underline?: boolean;
  color?: string | null;
  align?: TextAlign | null;
  vertical?: Vertical | null;
  width?: number | null;
  /** The note's text in pieces with styles of their own; joined, they are its text. */
  runs?: TextRun[];
}

/** What a character's style changes from its note's; a field left out is the note's. */
export interface CharStyle {
  bold?: boolean | null;
  italic?: boolean | null;
  underline?: boolean | null;
  color?: string | null;
  size?: number | null;
}

/** A piece of a note's text with a style of its own (`logos_project::flow::text::TextRun`). */
export interface TextRun extends CharStyle { text: string }

/** How a piece of text is drawn: its note's style with the piece's own on top. */
export interface Look { bold: boolean; italic: boolean; underline: boolean; color: string | null; size: number; font: NoteFont }

/** The styles a run can set, which the format bar sets on selected words. */
export const RUN_KEYS = ["bold", "italic", "underline", "color", "size"] as const;
export type RunKey = typeof RUN_KEYS[number];

export const FONTS: NoteFont[] = ["sans", "system", "serif", "mono", "hand"];
export const FONT_LABEL: Record<NoteFont, string> = { sans: "Plex Sans", system: "System", serif: "Serif", mono: "Mono", hand: "Handwriting" };
/** Fonts the app bundles (IBM Plex) or families every system has: the app loads none from the web. */
export const FONT_STACK: Record<NoteFont, string> = {
  sans: '"IBM Plex Sans", system-ui, sans-serif',
  system: 'system-ui, "Segoe UI", sans-serif',
  serif: 'Georgia, "Times New Roman", Times, serif',
  mono: '"IBM Plex Mono", ui-monospace, monospace',
  hand: '"Segoe Print", "Bradley Hand", "Comic Sans MS", cursive',
};

/** As in `logos_project::flow::text`. */
export const DEFAULT_SIZE = 12;
export const MIN_SIZE = 4;
export const MAX_SIZE = 400;
export const MIN_WIDTH = 16;
export const MAX_WIDTH = 4000;
export const LINE_HEIGHT = 1.2;
export const PLAIN_PAD = 4;
export const BOX_PAD_X = 10;
export const BOX_PAD_Y = 9;
/** A boxed note's width and least height when its style doesn't set them: other blocks' size. */
export const BOX_WIDTH = 180;
export const BOX_HEIGHT = 56;

/** Colors a click away in the format bar; any other comes from the color picker. */
export const SWATCHES = ["#c62828", "#ef6c00", "#f9a825", "#2e7d32", "#00838f", "#1565c0", "#6a1b9a", "#ad1457", "#6d4c41", "#757575"];

export const sizeOf = (s: NoteStyle | null | undefined) => s?.size ?? DEFAULT_SIZE;
export const italicOf = (s: NoteStyle | null | undefined) => s?.italic ?? !s?.plain;
export const alignOf = (s: NoteStyle | null | undefined): TextAlign => s?.align ?? "center";

export const clampSize = (n: number) => Math.min(MAX_SIZE, Math.max(MIN_SIZE, Math.round(n * 2) / 2));
export const clampWidth = (n: number) => Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, Math.round(n)));

/** The CSS font of a style, for measuring and for the editor. */
export function cssFont(s: NoteStyle | null | undefined): string {
  return fontOf(lookOf(s ?? {}));
}

/** The CSS font of a look. */
export const fontOf = (l: Look) => `${l.italic ? "italic " : ""}${l.bold ? 700 : 400} ${l.size}px ${FONT_STACK[l.font]}`;

/** How text with the note's style `s` and its own `c` is drawn. */
export function lookOf(s: NoteStyle, c: CharStyle = {}): Look {
  return {
    bold: c.bold ?? !!s.bold, italic: c.italic ?? italicOf(s), underline: c.underline ?? !!s.underline,
    color: c.color ?? s.color ?? null, size: c.size ?? sizeOf(s), font: s.font ?? "sans",
  };
}

/** Each character's own style (one entry per UTF-16 unit, as the page counts), from the
 * runs when they are the text; none when they aren't. */
export function charStyles(text: string, s: NoteStyle | null | undefined): CharStyle[] {
  const runs = s?.runs ?? [];
  if (!runs.length || runs.map((r) => r.text).join("") !== text) return Array.from({ length: text.length }, () => ({}));
  const out: CharStyle[] = [];
  for (const { text: t, ...own } of runs) for (let i = 0; i < t.length; i++) out.push(own);
  return out;
}

/** A character's style with what equals the note's left out. */
function own(s: NoteStyle, c: CharStyle): CharStyle {
  const base = lookOf(s), out: CharStyle = {};
  for (const k of RUN_KEYS) {
    const v = c[k];
    if (v != null && v !== base[k]) (out as Record<string, unknown>)[k] = v;
  }
  return out;
}

const same = (a: CharStyle, b: CharStyle) => RUN_KEYS.every((k) => (a[k] ?? null) === (b[k] ?? null));
/** Whether two characters' own styles are the same. */
export const sameStyle = same;

/** The runs of a text whose characters have styles `cs`: neighbors with the same style
 * joined, and none when no character differs from the note. */
export function runsOf(text: string, cs: CharStyle[], s: NoteStyle): TextRun[] {
  const runs: TextRun[] = [];
  for (let i = 0; i < text.length; i++) {
    const c = own(s, cs[i] ?? {});
    const last = runs[runs.length - 1];
    if (last && same(last, c)) last.text += text[i];
    else runs.push({ text: text[i], ...c });
  }
  return runs.some((r) => RUN_KEYS.some((k) => r[k] != null)) ? runs : [];
}

/** Sets one style on the characters from `a` to `b`. */
export function styleRange(cs: CharStyle[], a: number, b: number, key: RunKey, value: CharStyle[RunKey]): CharStyle[] {
  return cs.map((c, i) => (i >= a && i < b ? { ...c, [key]: value } : c));
}

/** Whether every character from `a` to `b` is drawn with `key` on (bold, italic, underline). */
export function allOn(text: string, cs: CharStyle[], s: NoteStyle, a: number, b: number, key: "bold" | "italic" | "underline"): boolean {
  for (let i = a; i < b; i++) if (!/\s/.test(text[i]) && !lookOf(s, cs[i])[key]) return false;
  return true;
}

/** A style set for the whole note: words that set the same thing for themselves lose it, so
 * the whole note looks the same. */
export function wholeStyle(s: NoteStyle, patch: Partial<NoteStyle>): NoteStyle {
  const next = { ...s, ...patch };
  const keys = RUN_KEYS.filter((k) => k in patch);
  if (!s.runs?.length || !keys.length) return next;
  const text = s.runs.map((r) => r.text).join("");
  const cs = charStyles(text, s).map((c) => { const o = { ...c }; for (const k of keys) delete o[k]; return o; });
  const runs = runsOf(text, cs, next);
  if (runs.length) next.runs = runs; else delete next.runs;
  return next;
}

/** The style changes from `a` to `b`, as a patch. */
export function patchOf(a: NoteStyle, b: NoteStyle): Partial<NoteStyle> {
  const out: Partial<NoteStyle> = {};
  for (const k of Object.keys({ ...a, ...b }) as (keyof NoteStyle)[]) if (k !== "runs" && a[k] !== b[k]) (out as Record<string, unknown>)[k] = b[k];
  return out;
}

/** How wide a run of text is in a CSS font. */
export type Measure = (text: string, font: string) => number;

/** A measure for tests and for when there is no canvas: an average character width. */
export const roughMeasure: Measure = (text, font) => {
  const px = Number(/(\d+(?:\.\d+)?)px/.exec(font)?.[1] ?? DEFAULT_SIZE);
  return text.length * px * (font.includes("Mono") ? 0.6 : font.includes("700") ? 0.58 : 0.53);
};

let ctx: CanvasRenderingContext2D | null | undefined;
const widths = new Map<string, number>();
/** Measures with a canvas, as the page draws the text; the rough measure where there is none. */
export const canvasMeasure: Measure = (text, font) => {
  const key = `${font}|${text}`;
  const known = widths.get(key);
  if (known !== undefined) return known;
  if (ctx === undefined) ctx = typeof document === "undefined" ? null : document.createElement("canvas").getContext("2d");
  let w: number;
  if (ctx) { ctx.font = font; w = ctx.measureText(text).width; } else w = roughMeasure(text, font);
  if (widths.size > 5000) widths.clear();
  widths.set(key, w);
  return w;
};

/** The lines of `text` no wider than `max` (none: only its own line breaks), broken at spaces,
 * and inside a word longer than a line. */
export function wrapLines(text: string, font: string, max: number | null, measure: Measure): string[] {
  const out: string[] = [];
  for (const para of text.split("\n")) {
    if (max === null) { out.push(para); continue; }
    let cur = "";
    for (const tok of para.split(/(\s+)/)) {
      if (!tok) continue;
      // Spaces stay inside a line and are dropped where it breaks.
      if (/^\s+$/.test(tok)) { if (cur) cur += tok; continue; }
      if (!cur || measure(cur + tok, font) <= max) cur += tok;
      else { out.push(cur.trimEnd()); cur = tok; }
      // A word longer than the line is cut where it fills it.
      while (cur.length > 1 && measure(cur, font) > max) {
        let n = cur.length - 1;
        while (n > 1 && measure(cur.slice(0, n), font) > max) n--;
        out.push(cur.slice(0, n));
        cur = cur.slice(n);
      }
    }
    out.push(cur.trimEnd());
  }
  return out;
}

/** A piece of a line in one look. */
export interface Seg { text: string; look: Look }

/** A line of a note: its pieces, and its own height and baseline (a line with bigger words is
 * taller). */
export interface Row { segs: Seg[]; width: number; height: number; baseline: number }

/** A note laid out: its lines and where they go, in the text's own frame (`tw` along the
 * text, `th` across it), and the block's size (`w` by `h`), turned when it is vertical. */
export interface NoteLayout {
  lines: string[];
  rows: Row[];
  size: number;
  lineHeight: number;
  /** Room at the sides of the text, and above the first line. */
  pad: number;
  top: number;
  tw: number;
  th: number;
  w: number;
  h: number;
  /** Where each line's anchor is along the text, and each baseline. */
  x: number;
  baselines: number[];
  anchor: "start" | "middle" | "end";
  font: string;
}

/** The pieces of `text` from `a` to `b` in one look each. */
function segments(text: string, cs: CharStyle[], s: NoteStyle, a: number, b: number): Seg[] {
  const out: Seg[] = [];
  for (let i = a; i < b; i++) {
    const last = out[out.length - 1];
    const c = cs[i] ?? {};
    if (last && i > a && same(cs[i - 1] ?? {}, c)) last.text += text[i];
    else out.push({ text: text[i], look: lookOf(s, c) });
  }
  return out;
}

/** The lines of a text whose characters have styles, as ranges from `a` to `b`, no wider
 * than `max` (none: only its own line breaks), broken at spaces and inside a word longer than
 * a line, as `wrapLines` does for one font. */
export function wrapRich(text: string, cs: CharStyle[], s: NoteStyle, max: number | null, measure: Measure): [number, number][] {
  const width = (a: number, b: number) => segments(text, cs, s, a, b).reduce((w, g) => w + measure(g.text, fontOf(g.look)), 0);
  const out: [number, number][] = [];
  let p0 = 0;
  for (const para of text.split("\n")) {
    const p1 = p0 + para.length;
    if (max === null) { out.push([p0, p1]); p0 = p1 + 1; continue; }
    let start = -1, end = -1;
    const trim = (a: number, b: number) => { while (b > a && /\s/.test(text[b - 1])) b--; return b; };
    const re = /\s+|\S+/g;
    for (let m = re.exec(para); m; m = re.exec(para)) {
      const a = p0 + m.index, b = a + m[0].length;
      if (/^\s/.test(m[0])) { if (start >= 0) end = b; continue; }
      if (start < 0) { start = a; end = b; } else if (width(start, b) <= max) end = b;
      else { out.push([start, trim(start, end)]); start = a; end = b; }
      // A word longer than the line is cut where it fills it.
      while (end - start > 1 && width(start, end) > max) {
        let n = end - 1;
        while (n > start + 1 && width(start, n) > max) n--;
        out.push([start, n]);
        start = n;
      }
    }
    out.push(start < 0 ? [p0, p0] : [start, trim(start, end)]);
    p0 = p1 + 1;
  }
  return out;
}

export function layoutNote(text: string, style: NoteStyle | null | undefined, measure: Measure = canvasMeasure): NoteLayout {
  const s = style ?? {};
  const size = sizeOf(s), lineHeight = Math.round(size * LINE_HEIGHT), font = cssFont(s);
  const pad = s.plain ? PLAIN_PAD : BOX_PAD_X;
  const wrap = s.width ?? (s.plain ? null : BOX_WIDTH);
  const cs = charStyles(text, s);
  const ranges = wrapRich(text, cs, s, wrap === null ? null : Math.max(1, wrap - 2 * pad), measure);
  const lines = ranges.map(([a, b]) => text.slice(a, b));
  const rows: Row[] = ranges.map(([a, b]) => {
    const segs = segments(text, cs, s, a, b);
    const big = Math.max(size, ...segs.map((g) => g.look.size));
    return { segs, width: segs.reduce((w, g) => w + measure(g.text, fontOf(g.look)), 0), height: Math.round(big * LINE_HEIGHT), baseline: big * 0.3 };
  });
  const longest = Math.max(0, ...rows.map((r) => r.width));
  const tw = wrap ?? Math.ceil(longest + 2 * pad);
  const body = rows.reduce((h, r) => h + r.height, 0);
  const th = s.plain ? body + 2 * PLAIN_PAD : Math.max(BOX_HEIGHT, body + 2 * BOX_PAD_Y);
  const top = (th - body) / 2;
  const align = alignOf(s);
  const x = align === "left" ? pad : align === "right" ? tw - pad : tw / 2;
  let y = top;
  const baselines = rows.map((r) => { const b = y + r.height / 2 + r.baseline; y += r.height; return b; });
  const turned = !!s.vertical;
  return {
    lines, rows, size, lineHeight, pad, top, tw, th, w: turned ? th : tw, h: turned ? tw : th,
    x, baselines, anchor: align === "left" ? "start" : align === "right" ? "end" : "middle", font,
  };
}

/** The SVG transform from the text's own frame to the block's: a quarter turn to the left
 * (reading up) or to the right (reading down). */
export function turn(v: Vertical | null | undefined, w: number, h: number): string | undefined {
  if (v === "up") return `translate(0 ${h}) rotate(-90)`;
  if (v === "down") return `translate(${w} 0) rotate(90)`;
  return undefined;
}

/** The next size up or down from Ctrl+] and Ctrl+[ (or Ctrl+= and Ctrl+-): about a tenth, and
 * at least one pixel. */
export function nudgeSize(size: number, up: boolean): number {
  const step = Math.max(1, Math.round(size * 0.1));
  return clampSize(up ? size + step : size - step);
}

/** A style with empty values left out, as the file keeps it. */
export function tidy(s: NoteStyle): NoteStyle {
  const out = tidyOwn(s);
  // Runs are kept with what they change from the tidied note.
  if (s.runs?.length) {
    const text = s.runs.map((r) => r.text).join("");
    const runs = runsOf(text, charStyles(text, s), out);
    if (runs.length) out.runs = runs;
  }
  return out;
}

function tidyOwn(s: NoteStyle): NoteStyle {
  const out: NoteStyle = {};
  if (s.plain) out.plain = true;
  if (s.size != null && s.size !== DEFAULT_SIZE) out.size = s.size;
  if (s.font && s.font !== "sans") out.font = s.font;
  if (s.bold) out.bold = true;
  if (s.italic != null && s.italic !== !s.plain) out.italic = s.italic;
  if (s.underline) out.underline = true;
  if (s.color) out.color = s.color;
  if (s.align && s.align !== "center") out.align = s.align;
  if (s.vertical) out.vertical = s.vertical;
  if (s.width != null) out.width = s.width;
  return out;
}

/** The style a format shortcut gives: Ctrl+B, Ctrl+I, Ctrl+U, and Ctrl+] / Ctrl+[ (also
 * Ctrl+= / Ctrl+-, and Ctrl+Shift+> / <) for the size; null for any other key. */
export function styleForKey(e: { key: string; ctrlKey: boolean; metaKey: boolean; altKey: boolean; shiftKey: boolean }, s: NoteStyle, mac = false): NoteStyle | null {
  const mod = mac ? e.metaKey : e.ctrlKey;
  if (!mod || e.altKey) return null;
  const k = e.key.toLowerCase();
  if (!e.shiftKey && k === "b") return { ...s, bold: !s.bold };
  if (!e.shiftKey && k === "i") return { ...s, italic: !italicOf(s) };
  if (!e.shiftKey && k === "u") return { ...s, underline: !s.underline };
  const up = k === "]" || k === "=" || k === "+" || k === ">" || (e.shiftKey && k === ".");
  const down = k === "[" || k === "-" || k === "_" || k === "<" || (e.shiftKey && k === ",");
  if (up || down) return { ...s, size: nudgeSize(sizeOf(s), up) };
  return null;
}

/** A note's style scaled from a drag of its corner by `f`: the text and the box grow together. */
export function scaled(s: NoteStyle, f: number, layoutWidth: number): NoteStyle {
  // A drag lands on whole pixels.
  const size = clampSize(Math.round(sizeOf(s) * f));
  const k = size / sizeOf(s);
  const width = s.width != null || !s.plain ? clampWidth((s.width ?? layoutWidth) * k) : null;
  // Words with sizes of their own grow with the note.
  const runs = s.runs?.map((r) => (r.size != null ? { ...r, size: clampSize(Math.round(r.size * k)) } : r));
  return runs ? { ...s, size, width, runs } : { ...s, size, width };
}

/** The note grown or shrunk by `k` from its own text size, at least a pixel when `k` isn't 1;
 * words with sizes of their own grow with it, so the sizes keep their proportions. Several
 * notes grown together each grow from their own size. */
export function resizedBy(s: NoteStyle, k: number): NoteStyle {
  const by = (n: number) => {
    const m = clampSize(Math.round(n * k));
    return m === n && k !== 1 ? clampSize(n + (k > 1 ? 1 : -1)) : m;
  };
  const size = by(sizeOf(s));
  const runs = s.runs?.map((r) => (r.size != null ? { ...r, size: by(r.size) } : r));
  return runs ? { ...s, size, runs } : { ...s, size };
}

/** A style patch from the format bar, applied to a whole note: a new size grows the note by
 * the bar's size against `from` (the size the bar showed), the rest as the bar gives it. */
export function barPatched(s: NoteStyle, patch: Partial<NoteStyle>, from: number): NoteStyle {
  if (patch.size == null) return wholeStyle(s, patch);
  const { size, ...rest } = patch;
  return wholeStyle(resizedBy(s, size / from), rest);
}

/** How much a drag of a block's bottom right corner from (w, h) by (dx, dy) scales it: the drag
 * along the block's diagonal. */
export function cornerScale(w: number, h: number, dx: number, dy: number): number {
  const d2 = w * w + h * h;
  return d2 > 0 ? Math.max(0.02, ((w + dx) * w + (h + dy) * h) / d2) : 1;
}

/** A box on the screen: left, top, width and height. */
export interface Box { x: number; y: number; w: number; h: number }

/** Where the format bar goes beside a note (`note`, on the screen): above it, or below it when
 * above is out of view or covers more of the other blocks (`others`) than below does, and
 * below fits in the canvas `room` pixels tall. Never over the note.
 * Gives the bar's top. */
export function barTop(note: Box, others: Box[], bar: { w: number; h: number }, room: number, gap = 8): number {
  const above = note.y - bar.h - gap, below = note.y + note.h + gap;
  const covered = (t: number) => others.filter((o) => o.x < note.x + bar.w && o.x + o.w > note.x && o.y < t + bar.h && o.y + o.h > t).length;
  const useBelow = above < 4 || (below + bar.h <= room - 4 && covered(below) < covered(above));
  return useBelow ? below : above;
}
