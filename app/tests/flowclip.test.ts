// Copying blocks of a concept chart and pasting them into any chart (flowclip.ts).
import { test } from "node:test";
import assert from "node:assert/strict";
import { type Chart, clipMiddle, clipText, copyOf, pasteEdits, readClip } from "../src/flow/clip";

const monthly: Chart = {
  blocks: [
    { id: "concept:2", kind: "agent", name: "homesteads", x: 0, y: 0 },
    { id: "concept:3", kind: "state", name: "Debt", owner: "concept:2", container: "concept:2", x: 0, y: 40 },
    { id: "concept:5", kind: "decision", name: "Leave this year?", owner: "concept:2", x: 100, y: 200, code: "proc:LEAVE" },
    { id: "concept:6", kind: "process", role: "social", name: "Leave", owner: "concept:2", x: 300, y: 300, parts: ["proc:A", "proc:B"] },
    { id: "concept:7", kind: "state", name: "Rain", owner: "agent:OBSERVER", x: 500, y: 0, slider: true },
    { id: "concept:8", kind: "note", name: "A note", x: 600, y: 100, style: { plain: true, bold: true } },
    { id: "proc:LEAVE", kind: "procedure", name: "leave", x: 0, y: 0 },
  ],
  edges: [
    { from: "concept:5", to: "concept:6", kind: "outcome", label: "leave" },
    { from: "concept:3", to: "concept:5", kind: "influences", sign: "+", slider: true, toSide: "left" },
    { from: "concept:7", to: "concept:5", kind: "influences", sign: "-" },
    { from: "proc:LEAVE", to: "concept:5", kind: "calls" },
  ],
};

test("a copy keeps the blocks picked, an agent type's rows, and only the edges between them", () => {
  const clip = copyOf(monthly, ["concept:2", "concept:5", "concept:6", "proc:LEAVE"], "m.nlogox", "")!;
  assert.deepEqual(clip.blocks.map((b) => b.id), ["concept:2", "concept:3", "concept:5", "concept:6"]);
  assert.deepEqual(clip.edges.map((e) => `${e.from}>${e.to}`), ["concept:5>concept:6", "concept:3>concept:5"]);
  assert.equal(clip.blocks[2].ownerName, "homesteads");
  assert.equal(clipText(clip), "homesteads\nLeave this year?\nLeave", "the agent's rows go with it");
  assert.equal(copyOf(monthly, ["proc:LEAVE"], "m.nlogox", ""), null, "the code's blocks aren't copied");
  assert.deepEqual(readClip(JSON.stringify(clip)), clip);
  assert.equal(readClip("homesteads"), null);
});

test("pasted into another chart of the model, blocks get new ids and keep their code, edges and look", () => {
  const clip = copyOf(monthly, ["concept:5", "concept:6", "concept:7", "concept:8"], "m.nlogox", "")!;
  const annual: Chart = {
    blocks: [{ id: "concept:1", kind: "agent", name: "homesteads", x: 0, y: 0 }, { id: "concept:4", kind: "note", name: "n", x: 0, y: 0 }],
    edges: [],
  };
  const { edits, ids } = pasteEdits(clip, annual, { dx: 10, dy: -20 }, true);
  assert.deepEqual(ids, ["concept:5", "concept:6", "concept:7", "concept:8"]);
  const adds = edits.flatMap((e) => (e.op === "add" ? [e.block] : []));
  assert.equal(adds[0].owner, "concept:1", "the chart's agent type of the same name");
  assert.equal(adds[0].code, "proc:LEAVE");
  assert.deepEqual([adds[0].x, adds[0].y], [110, 180]);
  assert.equal(adds[2].owner, "agent:OBSERVER");
  assert.equal(adds[2].slider, true);
  assert.deepEqual(adds[3].style, { plain: true, bold: true });
  assert.ok(edits.some((e) => e.op === "parts" && e.id === "concept:6" && e.parts.join() === "proc:A,proc:B"));
  assert.ok(edits.some((e) => e.op === "connect" && e.from === "concept:5" && e.to === "concept:6" && e.kind === "outcome" && e.label === "leave"));
  assert.ok(edits.some((e) => e.op === "connect" && e.from === "concept:7" && e.to === "concept:5" && e.sign === "-"));
});

test("pasted again into its own chart, a block doesn't take the code its original stands for", () => {
  const clip = copyOf(monthly, ["concept:3", "concept:5"], "m.nlogox", "")!;
  const { edits, ids } = pasteEdits(clip, monthly, { dx: 24, dy: 24 }, true);
  assert.deepEqual(ids, ["concept:9", "concept:10"]);
  const adds = edits.flatMap((e) => (e.op === "add" ? [e.block] : []));
  assert.equal(adds[1].code, undefined);
  assert.equal(adds[1].owner, "concept:2", "the agent type copied from, there in its own chart");
  assert.ok(edits.some((e) => e.op === "changeEdge" && e.from === "concept:9" && e.to === "concept:10" && e.slider === true));
  assert.ok(edits.some((e) => e.op === "attach" && e.from === "concept:9" && e.to === "concept:10" && e.toSide === "left" && !e.fromSide));
});

test("pasted into another model, blocks are planned: no code or parts, and no agent type it lacks", () => {
  const clip = copyOf(monthly, ["concept:5", "concept:6"], "m.nlogox", "")!;
  const { edits } = pasteEdits(clip, { blocks: [], edges: [] }, { dx: 0, dy: 0 }, false);
  const adds = edits.flatMap((e) => (e.op === "add" ? [e.block] : []));
  assert.equal(adds[0].code, undefined);
  assert.equal(adds[0].owner, null);
  assert.ok(!edits.some((e) => e.op === "parts"));
  assert.deepEqual(clipMiddle(clip), { x: 200, y: 250 });
});
