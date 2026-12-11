// Text on a concept chart, on the canvas: a note drawn
// boxed or as plain text, the handles that scale it and set where its lines wrap, the format
// bar beside the selected note, and the editor that edits its words in place, where the bar
// and the format keys style the selected words. The layout is
// in text.ts; tab.tsx places these and makes the chart edits.

import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import type { Block, Diagram } from "./types";
import { CONCEPT_KINDS, CONCEPT_LABEL, type ChartSettings, type ConceptKind, conceptKindOf, shapeOf, shapePath } from "./shapes";
import {
  type CharStyle, FONTS, FONT_LABEL, FONT_STACK, type Look, MAX_SIZE, MIN_SIZE, type NoteStyle, RUN_KEYS, SWATCHES, type TextAlign,
  type TextRun, type Vertical, alignOf, allOn, charStyles, clampSize, clampWidth, cornerScale, italicOf, layoutNote, lookOf, nudgeSize,
  patchOf, runsOf, sameStyle, scaled, sizeOf, styleForKey, styleRange, tidy, turn,
} from "./text";

const IS_MAC = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);

/** A note's words (and its style with their runs) as they are being typed in place
 * (`editing`), or as they were just saved, until the chart is read again. */
export const noteDraft = signal<{ id: string; text: string; style?: NoteStyle; editing: boolean } | null>(null);
/** A note's style while one of its handles is dragged, or as it was just set. */
export const notePreview = signal<{ id: string; style: NoteStyle } | null>(null);

/** Whether a block is a concept chart's note. */
export const isNote = (b: Block | null | undefined): b is Block => !!b && conceptKindOf(b) === "note";

/** A note's text and style with what is being typed or dragged. */
export function liveNote(b: Block): { text: string; style: NoteStyle } {
  const dr = noteDraft.value?.id === b.id ? noteDraft.value : null, pv = notePreview.value;
  return { text: dr ? dr.text : b.name, style: pv?.id === b.id ? pv.style : dr?.style ?? b.style ?? {} };
}

/** The diagram with each note the size of its text. */
export function sizeNotes(d: Diagram): Diagram {
  void noteDraft.value; void notePreview.value;
  let changed = false;
  const blocks = d.blocks.map((b) => {
    if (!isNote(b)) return b;
    const { text, style } = liveNote(b);
    const l = layoutNote(text || " ", style);
    if (l.w === b.width && l.h === b.height) return b;
    changed = true;
    return { ...b, width: l.w, height: l.h };
  });
  return changed ? { ...d, blocks } : d;
}

/** The SVG attributes that draw a piece of text; set on the element, so export keeps them. */
export function lookStyle(l: Look): Record<string, string> {
  const out: Record<string, string> = {
    "font-size": `${l.size}px`, "font-weight": l.bold ? "700" : "400", "font-style": l.italic ? "italic" : "normal",
  };
  if (l.color) out.fill = l.color;
  return out;
}

/** A note on the canvas: a box (the chart's shape for notes) or plain text, its lines turned
 * when it is vertical, each piece of a line in its own look. While it is edited in place, the
 * editor draws its words instead. */
export function NoteShape({ b, chart }: { b: Block; chart: ChartSettings }) {
  const { text, style } = liveNote(b);
  const l = layoutNote(text || " ", style);
  const editing = noteDraft.value?.id === b.id && noteDraft.value.editing;
  const shape = shapeOf(chart, "note");
  return (
    <>
      {style.plain
        ? <rect class="fc-ctextbox" data-screen-only width={l.w} height={l.h} />
        : <path class="fc-cshape" d={shapePath(shape, l.w, l.h)} />}
      {!style.plain && shape === "note" && <path class="fc-cfold" d={`M${l.w - 14} 0V14H${l.w}`} />}
      {!editing && (
        <g transform={turn(style.vertical, l.w, l.h)}>
          <text class="fc-ntext" text-anchor={l.anchor} style={{ "font-family": FONT_STACK[style.font ?? "sans"] }}>
            {l.rows.map((row, i) => row.segs.length === 0
              ? <tspan x={l.x} y={l.baselines[i]}>{"​"}</tspan>
              : row.segs.map((g, j) => (
                <tspan x={j === 0 ? l.x : undefined} y={j === 0 ? l.baselines[i] : undefined} style={lookStyle(g.look)}
                  text-decoration={g.look.underline ? "underline" : undefined}>{g.text}</tspan>
              )))}
            <title>{text}</title>
          </text>
        </g>
      )}
    </>
  );
}

/** The handles of a selected note: its corner scales the text (and its box) and its side sets
 * where the lines wrap. `onStyle` saves the style when the drag ends. */
export function NoteHandles({ b, zoom, onStyle }: { b: Block; zoom: number; onStyle: (s: NoteStyle) => Promise<unknown> }) {
  const { text, style } = liveNote(b);
  const l = layoutNote(text || " ", style);
  const drag = useRef<{ kind: "corner" | "side"; sx: number; sy: number; style: NoteStyle; w: number; h: number; tw: number } | null>(null);
  const down = (kind: "corner" | "side") => (e: PointerEvent) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    e.preventDefault();
    (e.currentTarget as Element).setPointerCapture?.(e.pointerId);
    drag.current = { kind, sx: e.clientX, sy: e.clientY, style: b.style ?? {}, w: l.w, h: l.h, tw: l.tw };
  };
  const move = (e: PointerEvent) => {
    const g = drag.current;
    if (!g) return;
    e.stopPropagation();
    const dx = (e.clientX - g.sx) / zoom, dy = (e.clientY - g.sy) / zoom;
    const next = g.kind === "corner"
      ? scaled(g.style, cornerScale(g.w, g.h, dx, dy), g.tw)
      : { ...g.style, width: clampWidth(g.tw + (g.style.vertical ? dy : dx)) };
    notePreview.value = { id: b.id, style: next };
  };
  const up = (e: PointerEvent) => {
    const g = drag.current;
    drag.current = null;
    if (!g) return;
    e.stopPropagation();
    const pv = notePreview.value;
    if (!pv || pv.id !== b.id) return;
    // The preview stays until the chart is read again, so the note doesn't jump back.
    void onStyle(tidy(pv.style)).finally(() => { if (notePreview.value === pv) notePreview.value = null; });
  };
  const r = 5 / zoom;
  const side = style.vertical ? { x: l.w / 2, y: l.h, cursor: "ns-resize" } : { x: l.w, y: l.h / 2, cursor: "ew-resize" };
  return (
    <g class="fn-handles" data-screen-only onPointerMove={move} onPointerUp={up} onPointerCancel={up}>
      <rect class="fn-handle" x={side.x - r * 0.7} y={side.y - r * 1.4} width={r * 1.4} height={r * 2.8} rx={r * 0.5}
        transform={style.vertical ? `rotate(90 ${side.x} ${side.y})` : undefined} style={{ cursor: side.cursor }}
        onPointerDown={down("side")}>
        <title>Drag to set where the lines wrap</title>
      </rect>
      <rect class="fn-handle" x={l.w - r} y={l.h - r} width={r * 2} height={r * 2} style={{ cursor: "nwse-resize" }} onPointerDown={down("corner")}>
        <title>Drag to make the text bigger or smaller (Ctrl+] and Ctrl+[ step it)</title>
      </rect>
    </g>
  );
}

// ---- the format bar ----------------------------------------------------------------------

const ALIGN_ICON: Record<TextAlign, string> = { left: "M2 3h12M2 6.5h8M2 10h12M2 13.5h8", center: "M2 3h12M4 6.5h8M2 10h12M4 13.5h8", right: "M2 3h12M6 6.5h8M2 10h12M6 13.5h8" };
const ALIGN_LABEL: Record<TextAlign, string> = { left: "Align left", center: "Center", right: "Align right" };
const SIZES = [8, 10, 12, 14, 16, 18, 24, 32, 40, 48, 64, 80, 96, 128, 160, 200];
/** The height of the format bar, for placing it beside a note. */
export const BAR_HEIGHT = 34;

function Glyph({ d }: { d: string }) {
  return <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true"><path d={d} fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" /></svg>;
}

/** A letter A turned as a vertical note is: across, reading up, or reading down. */
function Turned({ v }: { v: Vertical | null }) {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <g transform={v === "up" ? "rotate(-90 8 8)" : v === "down" ? "rotate(90 8 8)" : undefined}>
        <path d="M3.5 13L8 3l4.5 10M5.3 9.2h5.4" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
      </g>
    </svg>
  );
}

/** What the selected words look like, while a note is edited with words selected. */
export type WordsLook = Pick<Look, "bold" | "italic" | "underline" | "color" | "size">;

/** The bar beside the selected note: box or plain text, font, size, bold, italic, underline,
 * color, alignment and turn, then the note's kind, Remove and its details (the one place a
 * selected note is edited). Each change is saved as one step of
 * the chart's Undo. While words of the note are selected in its editor (`words`), bold,
 * italic, underline, color and size show and set theirs. Its buttons keep the focus where it
 * is, so a note being typed stays in its editor. `onPatch` gets what changes. */
export function NoteBar({ left, top, style, words, onPatch, onEdit, onKind, onRemove, onDetails, details }: {
  left: number; top: number; style: NoteStyle; words?: WordsLook | null; onPatch: (p: Partial<NoteStyle>) => void; onEdit?: () => void;
  onKind?: (k: ConceptKind) => void; onRemove?: () => void; onDetails?: () => void; details?: boolean;
}) {
  const look = words ?? { bold: !!style.bold, italic: italicOf(style), underline: !!style.underline, color: style.color ?? null, size: sizeOf(style) };
  const size = look.size;
  const [typed, setTyped] = useState(String(size));
  useEffect(() => setTyped(String(size)), [size]);
  const [colors, setColors] = useState(false);
  // Kept inside the canvas when the note is near its right side.
  const bar = useRef<HTMLDivElement>(null);
  const [shift, setShift] = useState(0);
  useLayoutEffect(() => {
    const el = bar.current, room = (el?.offsetParent as HTMLElement | null)?.clientWidth;
    if (!el || !room) return;
    const over = left + el.offsetWidth - (room - 8);
    setShift(over > 0 ? Math.min(over, left - 4) : 0);
  }, [left, top]);
  const set = (patch: Partial<NoteStyle>) => onPatch(patch);
  const keep = (e: Event) => e.preventDefault();
  const applySize = () => {
    const n = Number(typed);
    if (Number.isFinite(n) && n > 0 && clampSize(n) !== size) set({ size: clampSize(n) });
    else setTyped(String(size));
  };
  const btn = (pressed: boolean, title: string, onClick: () => void, child: preact.ComponentChildren, cls = "fc-chip") => (
    <button class={cls} aria-pressed={pressed} title={title} aria-label={title} onPointerDown={keep} onClick={onClick}>{child}</button>
  );
  const align = alignOf(style);
  const of = words ? " of the selected words" : "";
  return (
    <div ref={bar} class="fq-edgebar fn-bar" role="toolbar" aria-label="Text format" style={{ left: `${left - Math.max(0, shift)}px`, top: `${top}px` }}
      onPointerDown={(e) => e.stopPropagation()} onDblClick={(e) => e.stopPropagation()} onWheel={(e) => e.stopPropagation()}>
      {btn(!style.plain, "A note in a box", () => set({ plain: false }), <Glyph d="M2.5 3.5h11v9h-11z" />)}
      {btn(!!style.plain, "Plain text, no box", () => set({ plain: true }), <span class="fn-t">T</span>)}
      <span class="sep" />
      <select class="fn-font" aria-label="Font" title="Font" value={style.font ?? "sans"}
        onChange={(e) => set({ font: (e.target as HTMLSelectElement).value as NoteStyle["font"] })}>
        {FONTS.map((f) => <option value={f} style={{ fontFamily: FONT_STACK[f] }}>{FONT_LABEL[f]}</option>)}
      </select>
      <span class="sep" />
      {btn(false, `Smaller${of} (Ctrl+[)`, () => set({ size: nudgeSize(size, false) }), <Glyph d="M2.5 8h11" />, "icon-btn")}
      <input class="fn-size" type="text" inputMode="decimal" list="fn-sizes" aria-label={`Text size${of} in pixels`}
        title={`Text size${of} in pixels, ${MIN_SIZE} to ${MAX_SIZE}`} value={typed}
        onInput={(e) => setTyped((e.target as HTMLInputElement).value)}
        onChange={applySize} onBlur={applySize}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (e.key === "Enter") { e.preventDefault(); applySize(); }
          if (e.key === "ArrowUp" || e.key === "ArrowDown") { e.preventDefault(); set({ size: nudgeSize(size, e.key === "ArrowUp") }); }
          if (e.key === "Escape") { setTyped(String(size)); (e.target as HTMLInputElement).blur(); }
        }} />
      <datalist id="fn-sizes">{SIZES.map((s) => <option value={s} />)}</datalist>
      {btn(false, `Bigger${of} (Ctrl+])`, () => set({ size: nudgeSize(size, true) }), <Glyph d="M2.5 8h11M8 2.5v11" />, "icon-btn")}
      <span class="sep" />
      {btn(look.bold, `Bold${of} (Ctrl+B)`, () => set({ bold: !look.bold }), <b>B</b>)}
      {btn(look.italic, `Italic${of} (Ctrl+I)`, () => set({ italic: !look.italic }), <i style="font-family: serif">I</i>)}
      {btn(look.underline, `Underline${of} (Ctrl+U)`, () => set({ underline: !look.underline }), <u>U</u>)}
      <span class="fn-color">
        {btn(colors, `Text color${of}`, () => setColors(!colors),
          <span class="fn-a">A<span class="fn-swatch" style={{ background: look.color ?? "var(--text)" }} /></span>)}
        {colors && (
          <span class="fn-colors" role="group" aria-label="Text colors">
            <button class="fn-dot fn-theme" aria-pressed={!look.color} title="The note's own color" aria-label="The note's own color"
              onPointerDown={keep} onClick={() => { set({ color: null }); setColors(false); }} />
            {SWATCHES.map((c) => (
              <button class="fn-dot" aria-pressed={look.color === c} title={c} aria-label={c} style={{ background: c }}
                onPointerDown={keep} onClick={() => { set({ color: c }); setColors(false); }} />
            ))}
            <input type="color" aria-label="Another color" title="Another color" value={look.color ?? "#808080"}
              onChange={(e) => { set({ color: (e.target as HTMLInputElement).value }); setColors(false); }} />
          </span>
        )}
      </span>
      <span class="sep" />
      {(["left", "center", "right"] as TextAlign[]).map((a) => btn(align === a, ALIGN_LABEL[a], () => set({ align: a }), <Glyph d={ALIGN_ICON[a]} />))}
      <span class="sep" />
      {btn(!style.vertical, "Reads across", () => set({ vertical: null }), <Turned v={null} />)}
      {btn(style.vertical === "up", "Vertical, reading up", () => set({ vertical: "up" }), <Turned v="up" />)}
      {btn(style.vertical === "down", "Vertical, reading down", () => set({ vertical: "down" }), <Turned v="down" />)}
      {(onEdit || onKind || onRemove || onDetails) && <span class="sep" />}
      {onEdit && btn(false, "Edit the text: select words to style them (double-click, Enter or F2)", onEdit, <Glyph d="M3 13l1-3 7-7 2 2-7 7z" />, "icon-btn")}
      {onKind && (
        <select class="fn-kind" aria-label="Kind" title="Make it another kind of block" value="note"
          onChange={(e) => onKind((e.target as HTMLSelectElement).value as ConceptKind)}>
          {CONCEPT_KINDS.map((k) => <option value={k}>{CONCEPT_LABEL[k]}</option>)}
        </select>
      )}
      {onDetails && btn(!!details, "Details: the text, kind and edges", onDetails, <Glyph d="M8 2.5a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11z M8 7v4 M8 5v.5" />, "icon-btn")}
      {onRemove && btn(false, "Remove (Delete)", onRemove, <Glyph d="M3.5 4.5h9 M6.5 4.5V3h3v1.5 M4.5 4.5l.6 8.5h5.8l.6-8.5" />, "icon-btn")}
    </div>
  );
}

// ---- editing in place --------------------------------------------------------------------

export interface NoteEditRequest {
  /** The note edited; none for new text, added when it has words. */
  id: string | null;
  /** Where its block is, in diagram coordinates. */
  x: number;
  y: number;
  text: string;
  style: NoteStyle;
}

/** What the format bar and keys do through the editor: style the selected words, or the whole
 * note when none are selected. */
export interface NoteEditorApi { format: (patch: Partial<NoteStyle>) => void }

/** The CSS of a piece of text in the editor. */
function cssOf(l: Look): string {
  return `font-weight:${l.bold ? 700 : 400};font-style:${l.italic ? "italic" : "normal"};font-size:${l.size}px;`
    + `text-decoration:${l.underline ? "underline" : "none"};${l.color ? `color:${l.color};` : ""}`;
}

/** Where the selection is in the editor, as offsets in its text; null when it is elsewhere. */
function selectionIn(el: HTMLElement): [number, number] | null {
  const sel = getSelection();
  if (!sel || sel.rangeCount === 0) return null;
  const r = sel.getRangeAt(0);
  if (!el.contains(r.startContainer) || !el.contains(r.endContainer)) return null;
  const at = (node: Node, off: number) => {
    const q = document.createRange();
    q.setStart(el, 0);
    q.setEnd(node, off);
    return q.toString().length;
  };
  return [at(r.startContainer, r.startOffset), at(r.endContainer, r.endOffset)];
}

/** Puts the selection at offsets of the editor's text. */
function select(el: HTMLElement, a: number, b: number) {
  const find = (n: number): [Node, number] => {
    const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    let left = n, last: Text | null = null;
    for (let t = w.nextNode() as Text | null; t; t = w.nextNode() as Text | null) {
      if (left <= t.data.length) return [t, left];
      left -= t.data.length;
      last = t;
    }
    return last ? [last, last.data.length] : [el, 0];
  };
  const r = document.createRange();
  const [sn, so] = find(a), [en, eo] = find(b);
  r.setStart(sn, so);
  r.setEnd(en, eo);
  const sel = getSelection();
  sel?.removeAllRanges();
  sel?.addRange(r);
}

/** Edits a note's words where it is drawn, in its own font, size, color and turn, growing as
 * it is typed in. Escape, Ctrl+Enter or a click away finish it; Enter is a new line. Selected
 * words take the format bar's and the format keys' styles; with none selected, they style the
 * whole note (`onWhole`). `onDone` gets the words and their runs, or null when nothing
 * changed. */
export function NoteEditor({ req, left, top, zoom, api, onWords, onWhole, onDone }: {
  req: NoteEditRequest; left: number; top: number; zoom: number; api: { current: NoteEditorApi | null };
  onWords: (w: WordsLook | null) => void; onWhole: (p: Partial<NoteStyle>) => void; onDone: (r: { text: string; runs: TextRun[] } | null) => void;
}) {
  const s = req.style;
  const [text, setText] = useState(req.text);
  // Bumped when the words' styles change, so the note's box follows.
  const [rev, setRev] = useState(0);
  const model = useRef({ text: req.text, cs: charStyles(req.text, req.style) });
  // The words last selected, which the bar's size field and color picker style while they
  // have the focus.
  const lastSel = useRef<[number, number] | null>(null);
  const inBar = () => !!(document.activeElement as Element | null)?.closest?.(".fn-bar");
  const selected = (): [number, number] | null => {
    const el = ed.current;
    const sel = el && selectionIn(el);
    return sel ?? (inBar() ? lastSel.current : null);
  };
  const ed = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const done = useRef(false);
  const style = useRef(s);
  style.current = s;
  const runsNow = () => runsOf(model.current.text, model.current.cs, style.current);

  /** Draws the words as pieces in their looks, and puts the selection back. */
  const paint = (sel: [number, number] | null) => {
    const el = ed.current;
    if (!el) return;
    const { text: t, cs } = model.current;
    el.textContent = "";
    for (let i = 0; i < t.length;) {
      let j = i + 1;
      while (j < t.length && sameStyle(cs[j] ?? {}, cs[i] ?? {})) j++;
      const span = document.createElement("span");
      span.dataset.s = JSON.stringify(cs[i] ?? {});
      span.style.cssText = cssOf(lookOf(style.current, cs[i]));
      span.textContent = t.slice(i, j);
      el.appendChild(span);
      i = j;
    }
    // A last empty line needs something for the caret to stand on.
    if (!t || t.endsWith("\n")) el.appendChild(document.createElement("br"));
    if (sel) select(el, sel[0], sel[1]);
  };
  /** Reads the words back after typing, with the style of the piece each was typed into. */
  const read = () => {
    const el = ed.current;
    if (!el) return;
    let t = "";
    const cs: CharStyle[] = [];
    const walk = (n: Node, st: CharStyle) => {
      for (const c of Array.from(n.childNodes)) {
        if (c.nodeType === Node.TEXT_NODE) {
          const d = (c as Text).data;
          t += d;
          for (let k = 0; k < d.length; k++) cs.push(st);
        } else if (c.nodeName === "BR") {
          if (c !== el.lastChild && c.nextSibling) { t += "\n"; cs.push(st); }
        } else if (c instanceof HTMLElement) {
          if (c.nodeName === "DIV" && t) { t += "\n"; cs.push(st); }
          walk(c, c.dataset.s ? JSON.parse(c.dataset.s) as CharStyle : st);
        }
      }
    };
    walk(el, {});
    model.current = { text: t, cs };
    setText(t);
  };
  /** Puts `str` in place of the selection, in the style of the character before it. */
  const insert = (str: string) => {
    const el = ed.current;
    const sel = el && selectionIn(el);
    if (!el || !sel) return;
    const { text: t, cs } = model.current;
    const st = cs[sel[0] - 1] ?? cs[sel[0]] ?? {};
    model.current = {
      text: t.slice(0, sel[0]) + str + t.slice(sel[1]),
      cs: [...cs.slice(0, sel[0]), ...Array.from({ length: str.length }, () => st), ...cs.slice(sel[1])],
    };
    setText(model.current.text);
    paint([sel[0] + str.length, sel[0] + str.length]);
  };
  /** What the selected words look like, for the format bar. */
  const report = () => {
    const el = ed.current;
    const sel = el && selectionIn(el);
    if (!sel && inBar()) return;
    lastSel.current = sel && sel[0] < sel[1] ? sel : null;
    if (!sel || sel[0] === sel[1]) { onWords(null); return; }
    const { text: t, cs } = model.current;
    const first = lookOf(style.current, cs[sel[0]]);
    onWords({
      bold: allOn(t, cs, style.current, sel[0], sel[1], "bold"), italic: allOn(t, cs, style.current, sel[0], sel[1], "italic"),
      underline: allOn(t, cs, style.current, sel[0], sel[1], "underline"), color: first.color, size: first.size,
    });
  };
  api.current = {
    format: (patch) => {
      const sel = selected();
      const keys = RUN_KEYS.filter((k) => k in patch);
      if (sel && sel[0] < sel[1] && keys.length) {
        // The selected words take the styles that runs can have; the rest is the whole note's.
        let cs = model.current.cs;
        for (const k of keys) cs = styleRange(cs, sel[0], sel[1], k, patch[k] as CharStyle[typeof k]);
        model.current = { ...model.current, cs };
        paint(sel);
        report();
        const rest = { ...patch };
        for (const k of keys) delete rest[k];
        if (Object.keys(rest).length) onWhole(rest);
        setRev((n) => n + 1);
        return;
      }
      // Nothing selected: the whole note, and the words lose what they set for themselves.
      if (keys.length) model.current = { ...model.current, cs: model.current.cs.map((c) => { const o = { ...c }; for (const k of keys) delete o[k]; return o; }) };
      onWhole(patch);
    },
  };
  const finish = () => {
    if (done.current) return;
    done.current = true;
    onWords(null);
    // Trimmed as the host trims a name, the words' styles with them.
    const all = model.current.text, lead = all.length - all.trimStart().length;
    const t = all.trim();
    const runs = runsOf(t, model.current.cs.slice(lead, lead + t.length), style.current);
    const was = runsOf(req.text, charStyles(req.text, req.style), style.current);
    onDone(req.id && t === req.text && JSON.stringify(runs) === JSON.stringify(was) ? null : { text: t, runs });
  };
  useLayoutEffect(() => {
    const el = ed.current;
    if (!el) return;
    paint(null);
    el.focus();
    // Every word selected, as renaming does.
    const r = document.createRange();
    r.selectNodeContents(el);
    getSelection()?.removeAllRanges();
    getSelection()?.addRange(r);
    report();
  }, []);
  // The whole note's style changed (from the bar): drawn again, the selection kept.
  useEffect(() => { const el = ed.current; if (el) paint(selectionIn(el)); }, [JSON.stringify({ ...s, runs: undefined })]);
  useEffect(() => {
    if (req.id) noteDraft.value = { id: req.id, text, style: { ...s, runs: runsNow() }, editing: true };
  }, [text, JSON.stringify({ ...s, runs: undefined }), rev]);
  useEffect(() => {
    // A click anywhere but the editor and the format bar finishes it.
    const away = (e: PointerEvent) => {
      const t = e.target as Element;
      if (!box.current?.contains(t) && !t.closest?.(".fn-bar")) finish();
    };
    const moved = () => report();
    document.addEventListener("pointerdown", away, true);
    document.addEventListener("selectionchange", moved);
    return () => { document.removeEventListener("pointerdown", away, true); document.removeEventListener("selectionchange", moved); };
  });
  const l = layoutNote(text || " ", { ...s, runs: runsNow() });
  const turned = turn(s.vertical, l.w, l.h)?.replace(/translate\(([^ ]+) ([^)]+)\)/, "translate($1px, $2px)").replace(/rotate\(([^)]+)\)/, "rotate($1deg)");
  const wraps = s.width != null || !s.plain;
  return (
    <div ref={box} class={`fn-editor${s.plain ? " plain" : ""}`}
      style={{ left: `${left}px`, top: `${top}px`, width: `${l.w}px`, height: `${l.h}px`, transform: `scale(${zoom})` }}
      onPointerDown={(e) => e.stopPropagation()} onDblClick={(e) => e.stopPropagation()} onContextMenu={(e) => e.stopPropagation()}>
      <div ref={ed} class="fn-ce" contentEditable spellcheck={false} role="textbox" aria-multiline="true" aria-label="Text"
        style={{
          width: wraps ? `${l.tw}px` : "max-content", minWidth: `${l.tw}px`, minHeight: `${l.th}px`, transform: turned,
          fontFamily: FONT_STACK[s.font ?? "sans"], fontSize: `${sizeOf(s)}px`, lineHeight: "1.2",
          padding: `${l.top}px ${l.pad}px 0`, textAlign: alignOf(s), color: s.color ?? undefined, whiteSpace: wraps ? "pre-wrap" : "pre",
        }}
        onInput={read}
        onPaste={(e) => { e.preventDefault(); insert(e.clipboardData?.getData("text/plain") ?? ""); }}
        onDrop={(e) => e.preventDefault()}
        onBlur={(e) => { const to = e.relatedTarget as Element | null; if (!to?.closest?.(".fn-bar")) finish(); }}
        onKeyDown={(e) => {
          // Other shortcuts (Ctrl+S) still work while typing.
          if (e.key === "Escape" || (e.key === "Enter" && (e.ctrlKey || e.metaKey))) { e.preventDefault(); e.stopPropagation(); finish(); return; }
          if (e.key === "Enter") { e.preventDefault(); e.stopPropagation(); insert("\n"); return; }
          const next = styleForKey(e, style.current, IS_MAC);
          if (next) {
            e.preventDefault();
            e.stopPropagation();
            // A toggle follows the selected words, not the note.
            const el = ed.current, sel = el && selectionIn(el);
            const patch = patchOf(style.current, next);
            if (sel && sel[0] < sel[1]) {
              const { text: t, cs } = model.current;
              for (const k of ["bold", "italic", "underline"] as const) if (k in patch) patch[k] = !allOn(t, cs, style.current, sel[0], sel[1], k);
              if ("size" in patch) patch.size = nudgeSize(lookOf(style.current, cs[sel[0]]).size, (next.size ?? 0) > sizeOf(style.current));
            }
            api.current?.format(patch);
          }
        }} />
    </div>
  );
}
