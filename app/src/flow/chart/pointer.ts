import { useEffect, useRef, useState } from "preact/hooks";
import { boxPick, lockAxis } from "../pick";
import { showToast } from "../../state";
import { CHART_SETUP } from "../setup";
import { type ConceptEdgeKind, nearestSide, conceptKindOf, isConcept, isConceptEdge } from "../shapes";
import { type ConceptEdit } from "../concept";
import { $t } from "../../i18n";
import { type Block, AGENT_HEADER, ROW_HEIGHT, FIXED_OWNERS, linkKey, snap } from "../types";
import { type S7 } from "./context";

/** The pointer on the canvas: panning, dragging blocks, joining them, picking with a box, and moving the ends of lines. */
export function useChartPointer(c: Pick<S7,
  "moved" | "setMoved" | "d" | "setSelected" | "picked" | "setPicked" | "setSelEdge" | "select" | "selectBranch" | "togglePicked" |
  "setAdding" | "setSetting" | "setBox" | "setBlockMenu" | "setConnecting" | "setEndDrag" | "zoom" | "pan" | "setPan" | "host" |
  "toDiagram" | "screen" | "byId" | "vars" | "top" | "visible" | "pos" | "hasCode" | "hasConcepts" | "rect" | "changeBlocks" | "edit" |
  "openQuick">) {
  const {
    moved, setMoved, d, setSelected, picked, setPicked, setSelEdge, select, selectBranch, togglePicked, setAdding, setSetting, setBox,
    setBlockMenu, setConnecting, setEndDrag, zoom, pan, setPan, host, toDiagram, screen, byId, vars, top, visible, pos, hasCode,
    hasConcepts, rect, changeBlocks, edit, openQuick
  } = c;
  // While Ctrl (Cmd) is held, every block that can be joined shows its dots.
  const [linking, setLinking] = useState(false);
  useEffect(() => {
    const key = (e: KeyboardEvent) => setLinking(linkKey(e));
    const off = () => setLinking(false);
    window.addEventListener("keydown", key);
    window.addEventListener("keyup", key);
    window.addEventListener("blur", off);
    return () => { window.removeEventListener("keydown", key); window.removeEventListener("keyup", key); window.removeEventListener("blur", off); };
  }, []);
  const drag = useRef<{ kind: "pan" | "block" | "connect" | "box" | "end"; id?: string; line?: { from: string; to: string; end: "from" | "to" }; sx: number; sy: number; ox: number; oy: number; movedFar: boolean; shift?: boolean; ctrl?: boolean; lock?: boolean; group?: Record<string, { x: number; y: number }> } | null>(null);
  /** The block drawn at a point of the diagram, topmost first. */
  const blockAt = (p: { x: number; y: number }) => [...top].reverse().find((b) => {
    const q = pos(b);
    return p.x >= q.x && p.x <= q.x + b.width && p.y >= q.y && p.y <= q.y + b.height;
  });
  /** The row of a container under a point, if any. */
  const rowAt = (c: Block, p: { x: number; y: number }): Block | undefined => {
    const i = Math.floor((p.y - pos(c).y - AGENT_HEADER) / ROW_HEIGHT);
    return i >= 0 ? (vars.get(c.id) ?? [])[i] : undefined;
  };
  const onHandleDown = (e: PointerEvent, id: string) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    drag.current = { kind: "connect", id, sx: e.clientX, sy: e.clientY, ox: 0, oy: 0, movedFar: false };
    (e.currentTarget as Element).setPointerCapture?.(e.pointerId);
    setConnecting({ from: id, ...toDiagram(e.clientX, e.clientY) });
  };
  /** Starts dragging one end of a line (Ctrl and a drag of its end). */
  const onGripDown = (e: PointerEvent, line: { from: string; to: string }, end: "from" | "to") => {
    if (e.button !== 0) return;
    e.stopPropagation();
    drag.current = { kind: "end", line: { ...line, end }, sx: e.clientX, sy: e.clientY, ox: 0, oy: 0, movedFar: false };
    (host.current as Element | null)?.setPointerCapture?.(e.pointerId);
    setEndDrag({ ...line, end, ...toDiagram(e.clientX, e.clientY) });
  };
  /** The block a line's end is over: by its shape as drawn, and a little around it, as its
   * sides' dots sit on its edge. */
  const lineTargetAt = (p: { x: number; y: number }) => {
    const m = 10 / zoom;
    return [...top].reverse().find((b) => {
      const r = rect(b.id);
      return !!r && p.x >= r.x - m && p.x <= r.x + r.w + m && p.y >= r.y - m && p.y <= r.y + r.h + m;
    });
  };
  /** A line's end dropped: on a side's dot it joins there, of its own block or another (which
   * joins the line to that block instead); elsewhere on a block, at the side the layout gives. */
  const dropEnd = async (line: { from: string; to: string; end: "from" | "to" }, p: { x: number; y: number }) => {
    setEndDrag(null);
    const e = d?.edges.find((x) => x.from === line.from && x.to === line.to && isConceptEdge(x.kind));
    const target = lineTargetAt(p);
    if (!e || !target) return;
    const k = conceptKindOf(target);
    if (!k || k === "note" || k === "agent") { showToast($t("flowchart.a_line_joins_steps_decisions_and")); return; }
    const side = nearestSide(rect(target.id)!, p, 22 / zoom);
    const sides = { from: e.fromSide ?? null, to: e.toSide ?? null, [line.end]: side };
    const from = line.end === "from" ? target.id : e.from, to = line.end === "to" ? target.id : e.to;
    if (from === to) { showToast($t("flowchart.a_line_can_t_join_a")); return; }
    const edits: ConceptEdit[] = [];
    if (from !== e.from || to !== e.to) {
      edits.push({ op: "disconnect", from: e.from, to: e.to },
        { op: "connect", from, to, kind: e.kind as ConceptEdgeKind, ...(e.sign ? { sign: e.sign } : {}), ...(e.label ? { label: e.label } : {}) });
      if (e.slider != null) edits.push({ op: "changeEdge", from, to, slider: e.slider });
    }
    edits.push({ op: "attach", from, to, ...(sides.from ? { fromSide: sides.from } : {}), ...(sides.to ? { toSide: sides.to } : {}) });
    if (await edit(edits)) { setSelected(null); setSelEdge({ from, to }); }
    host.current?.focus();
  };
  /** Whether a drag from the block joins it to another: what has dots on its side. */
  const joinable = (b: Block) => {
    const ck = conceptKindOf(b);
    if (ck) return ck !== "note";
    if (FIXED_OWNERS.has(b.id)) return hasConcepts || !hasCode;
    return b.kind === "process" && b.state === "bound";
  };
  const onPointerDown = (e: PointerEvent, id?: string) => {
    setBlockMenu(null);
    if (e.button !== 0) return;
    // Ctrl (Cmd on macOS) and a drag from anywhere on a block joins it, as its dots do.
    const b0 = id ? byId.get(id) : undefined;
    if (b0 && linkKey(e) && joinable(b0)) { onHandleDown(e, b0.id); if (drag.current) drag.current.ctrl = true; return; }
    e.stopPropagation();
    setSetting(null);
    const b = id ? byId.get(id) : undefined;
    // Shift or Ctrl and a drag on empty canvas picks what is inside a box, in either view.
    if (!b && (e.shiftKey || linkKey(e)) && d) {
      const p0 = toDiagram(e.clientX, e.clientY);
      drag.current = { kind: "box", sx: p0.x, sy: p0.y, ox: 0, oy: 0, movedFar: false };
      setBox({ x0: p0.x, y0: p0.y, x1: p0.x, y1: p0.y });
      (e.currentTarget as Element).setPointerCapture?.(e.pointerId);
      return;
    }
    const p = b ? pos(b) : pan;
    // A drag from a picked block moves every picked block.
    const group = b && picked.length > 1 && picked.includes(b.id)
      ? Object.fromEntries(picked.map((pid) => byId.get(pid)).filter((x): x is Block => !!x && visible.has(x.id)).map((x) => [x.id, pos(x)]))
      : undefined;
    drag.current = { kind: b ? "block" : "pan", id, sx: e.clientX, sy: e.clientY, ox: p.x, oy: p.y, movedFar: false, shift: e.shiftKey, ctrl: linkKey(e), group };
    (e.currentTarget as Element).setPointerCapture?.(e.pointerId);
  };
  const onPointerMove = (e: PointerEvent) => {
    // Ctrl pressed while the window didn't have the keys still shows the dots and grips.
    if (linkKey(e) !== linking) setLinking(linkKey(e));
    const g = drag.current;
    if (!g) return;
    const dx = e.clientX - g.sx, dy = e.clientY - g.sy;
    if (Math.abs(dx) + Math.abs(dy) > 3) g.movedFar = true;
    if (g.kind === "box") { const p = toDiagram(e.clientX, e.clientY); setBox({ x0: g.sx, y0: g.sy, x1: p.x, y1: p.y }); return; }
    if (g.kind === "end" && g.line) { setEndDrag({ ...g.line, ...toDiagram(e.clientX, e.clientY) }); return; }
    if (g.kind === "pan") setPan({ x: g.ox + dx, y: g.oy + dy });
    else if (g.kind === "connect" && g.id) setConnecting({ from: g.id, ...toDiagram(e.clientX, e.clientY) });
    else if (g.id && g.movedFar) {
      // Shift, held or pressed during the drag, keeps it in line.
      g.lock = e.shiftKey;
      const d = lockAxis(dx, dy, e.shiftKey);
      const origins = g.group ?? { [g.id]: { x: g.ox, y: g.oy } };
      setMoved((mv) => ({ ...mv, ...Object.fromEntries(Object.entries(origins).map(([pid, o]) => [pid, { x: o.x + d.dx / zoom, y: o.y + d.dy / zoom }])) }));
    }
  };
  const onPointerUp = (e: PointerEvent) => {
    const g = drag.current;
    drag.current = null;
    if (!g) return;
    if (g.kind === "box") {
      setBox(null);
      const p = toDiagram(e.clientX, e.clientY);
      const ids = boxPick(top.map((b) => ({ id: b.id, r: rect(b.id) })), g.sx, g.sy, p.x, p.y);
      setPicked(ids.length > 1 ? ids : []);
      select(ids[ids.length - 1] ?? null);
      return;
    }
    if (g.kind === "end" && g.line) { void dropEnd(g.line, toDiagram(e.clientX, e.clientY)); return; }
    if (g.kind === "pan") { if (!g.movedFar) { select(null); setPicked([]); } return; }
    if (!g.id) return;
    if (g.kind === "connect") {
      setConnecting(null);
      // Ctrl and a click without a drag adds the block to the picked ones, or takes it out.
      if (!g.movedFar) { if (g.ctrl) togglePicked(g.id); return; }
      const p = toDiagram(e.clientX, e.clientY);
      const target = blockAt(p);
      // From setup (a procedure of the code, or the chart's Setup block) to an agent block: a
      // variable and its starting value (setup.tsx).
      const from = g.id === CHART_SETUP ? null : byId.get(g.id);
      if (g.id === CHART_SETUP || (from && from.kind === "process" && !isConcept(from.id))) {
        const chart = g.id === CHART_SETUP;
        // A procedure dropped on a step runs it: `go`
        // onto Weather adds `weather` to go, before its `tick`, after a preview.
        if (!chart && target && (target.kind === "process" || target.kind === "decision" || target.kind === "reporter")) {
          const to = isConcept(target.id) ? target.code : target.id;
          if (target.kind !== "process") {
            showToast(`${target.name} gives a value, so it can't be a step of ${from!.name}; Build code writes a decision's yes and no lines into the step that makes it.`);
          } else if (!to) {
            showToast(`"${target.name}" has no procedure yet: Build code first, then join ${from!.name} to it.`);
          } else if (to !== g.id) {
            setAdding({ kind: "step", additions: [{ add: "call", from: g.id, to, after: null }], at: pos(target) });
          }
          return;
        }
        // A built agent type of the chart stands for its breed in the code.
        const owner = !target || target.kind !== "agent" ? null
          : chart ? (FIXED_OWNERS.has(target.id) || isConcept(target.id) ? target.id : null)
          : isConcept(target.id) ? target.code ?? null : target.id;
        if (!target || !owner) {
          showToast(chart ? "Drop Setup on patches, globals or an agent type of the chart to give it a state that starts at a value."
            : `Drop ${from?.name} on a step to run it, or on patches, globals or an agent type to set one of its variables there.`);
          return;
        }
        const tp = pos(target);
        const row = rowAt(target, p);
        const variable = chart || !row ? undefined
          : row.kind === "variable" ? row.name : row.code?.split(":").pop()?.toLowerCase();
        setSetting({ from: g.id, owner, ownerName: target.name, variable, ...screen(p), at: { x: snap(tp.x + target.width + 40), y: snap(tp.y) } });
        return;
      }
      // Dropped on another block (or a state's row): join them. On empty space: add a block
      // there, joined.
      const into = target ? rowAt(target, p) ?? target : undefined;
      if (into && into.id !== g.id) {
        const from = g.id, to = into.id;
        void edit([{ op: "connect", from, to }]).then((ok) => { if (ok && byId.get(from)?.kind === "decision") selectBranch(from, to); });
      }
      else if (!target) openQuick({ x: snap(p.x - 90), y: snap(p.y - 20) }, FIXED_OWNERS.has(g.id) ? "state" : undefined, g.id);
      return;
    }
    if (!g.movedFar) {
      // Shift or Ctrl and a click adds a block or note to the ones picked, or takes it out.
      if (g.shift || g.ctrl) { togglePicked(g.id); return; }
      setPicked([]);
      select(g.id);
      return;
    }
    // A move, of one block or of every picked one, is one step of the chart's Undo.
    // Picked blocks keep their places relative to each other: the dragged one lands on the grid
    // and the others move as far.
    const q0 = moved[g.id];
    // Kept in line, the other axis stays where it was rather than going to the grid.
    const held = g.lock ? lockAxis(q0 ? q0.x - g.ox : 0, q0 ? q0.y - g.oy : 0, true) : null;
    const dx = q0 && (!held || held.dx !== 0) ? snap(q0.x) - g.ox : 0;
    const dy = q0 && (!held || held.dy !== 0) ? snap(q0.y) - g.oy : 0;
    const origins = g.group ?? { [g.id]: { x: g.ox, y: g.oy } };
    const changes = q0 ? Object.entries(origins).map(([pid, o]) => ({ id: pid, x: o.x + dx, y: o.y + dy })) : [];
    if (changes.length) {
      setMoved((mv) => ({ ...mv, ...Object.fromEntries(changes.map((c) => [c.id, { x: c.x, y: c.y }])) }));
      void changeBlocks(changes);
    }
  };
  return { linking, drag, onHandleDown, onGripDown, lineTargetAt, onPointerDown, onPointerMove, onPointerUp };
}
