// A stand-in for the Tauri host, so the Flowchart tab can be looked at in a browser. It answers
// `flow_read` with a view written by `cargo run -p logos-project --example flow_view`, and keeps
// blocks moved or hidden on the canvas in memory. It applies the concept chart's edits in memory
// too, roughly as `flow::concept` does (with a simple layout), with undo, and answers
// `flow_draft` with `<view>-draft.json` when there is one, so merging, splitting and drafting
// can be tried. It changes no file and runs no model; the Rust side of each command is tested in
// crates/logos-project and crates/logos-app.

import type { Block, BlockChange, Diagram, Edge, FlowView } from "../../src/flow/types";
import type { ConceptEdit } from "../../src/flow/concept";
import { installHost, type Handlers } from "../host";

/** What the page reads: the view `flow_view` wrote, and the edits Draft from the code returns. */
export const host: { view: FlowView; draft: ConceptEdit[] } = { view: null as unknown as FlowView, draft: [] };

const ROLE: Record<string, [Block["kind"], Block["role"]]> = {
  natural: ["process", "natural"], social: ["process", "social"], decision: ["decision", null],
  state: ["state", null], agent: ["agent", null], note: ["note", null],
};

/** Places the flow's steps again: down a spine, a "no" branch beside it. */
function layout(d: Diagram) {
  const steps = d.blocks.filter((b) => b.id.startsWith("concept:") && (b.kind === "process" || b.kind === "decision"));
  const flow = d.edges.filter((e) => ["leadsTo", "yes", "no"].includes(e.kind));
  const led = new Set(flow.map((e) => e.to));
  const at = new Map<string, { x: number; y: number }>();
  let y = 0;
  const visit = (id: string, x: number) => {
    if (at.has(id)) return;
    at.set(id, { x, y });
    y += 110;
    const out = flow.filter((e) => e.from === id).sort((a, b) => Number(b.kind === "yes") - Number(a.kind === "yes"));
    for (const e of out) visit(e.to, e.kind === "no" && out.length > 1 ? x + 240 : x);
  };
  for (const s of steps.filter((b) => !led.has(b.id)).sort((a, b) => a.y - b.y)) visit(s.id, 0);
  for (const b of steps) {
    const p = at.get(b.id);
    if (p) { b.x = p.x; b.y = p.y; }
  }
}

function concept(edits: ConceptEdit[]) {
  const d = host.view.diagram;
  for (const e of edits) {
    if (e.op === "add") {
      d.blocks.push({ width: 180, height: e.block.kind === "decision" ? 72 : 56, state: e.block.code ? "bound" : "planned", hidden: false, ...e.block } as Block);
    } else if (e.op === "change") {
      const b = d.blocks.find((x) => x.id === e.id);
      if (!b) throw new Error(`${e.id} is not a block of the concept chart`);
      if (e.name !== undefined) b.name = e.name;
      if (e.code !== undefined) { b.code = e.code || null; b.state = e.code ? "bound" : "planned"; }
      if (e.kind) { [b.kind, b.role] = ROLE[e.kind]; }
      // Anything else the edit sets (a note's style, a description), as given; an empty style
      // is none.
      for (const [k, v] of Object.entries(e)) if (!["op", "id", "name", "code", "kind"].includes(k)) (b as unknown as Record<string, unknown>)[k] = v;
      if (e.style && Object.keys(e.style).length === 0) delete b.style;
    } else if (e.op === "parts") {
      const b = d.blocks.find((x) => x.id === e.id);
      if (!b) throw new Error(`${e.id} is not a block of the concept chart`);
      b.parts = e.parts;
      if (e.parts.length) b.state = "bound";
    } else if (e.op === "remove") {
      d.blocks = d.blocks.filter((b) => !e.ids.includes(b.id));
      d.edges = d.edges.filter((x) => !e.ids.includes(x.from) && !e.ids.includes(x.to));
    } else if (e.op === "connect") {
      d.edges = d.edges.filter((x) => !(x.from === e.from && x.to === e.to));
      d.edges.push({ from: e.from, to: e.to, kind: e.kind ?? "leadsTo", count: 1, planned: true });
    } else if (e.op === "disconnect") {
      d.edges = d.edges.filter((x) => !(x.from === e.from && x.to === e.to));
    } else if (e.op === "layout") {
      layout(d);
    } else if (e.op === "chart") {
      d.chart = e.settings;
    }
  }
}

const handlers: Handlers = {
  flow_read: () => structuredClone(host.view),
  flow_proposals: () => null,
  flow_change: (a) => {
    for (const c of a.changes as BlockChange[]) {
      const b = host.view.diagram.blocks.find((x) => x.id === c.id);
      if (!b) continue;
      if (c.x !== undefined && c.y !== undefined) { b.x = c.x; b.y = c.y; }
      if (c.hidden !== undefined) b.hidden = c.hidden;
    }
    return null;
  },
  // Returns the view as it was, which `flow_restore` puts back (Undo).
  flow_concept: (a) => {
    const before = JSON.stringify(host.view);
    concept(a.edits as ConceptEdit[]);
    return before;
  },
  flow_restore: (a) => {
    const was = JSON.stringify(host.view);
    host.view = JSON.parse(a.text as string);
    return was;
  },
  flow_draft: () => structuredClone(host.draft),
};

installHost(handlers);
