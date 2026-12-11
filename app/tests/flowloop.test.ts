import { test } from "node:test";
import assert from "node:assert/strict";
import { END_W, conjuncts, endQuestions, endText, loopPaths, tickLoop, ticksIn } from "../src/flow/loop";

// Dust-Bowl's concept chart, built: go runs each step; the chart says the order.
const step = (n: number, kind = "process", role: string | null = "natural") => ({ id: `concept:${n}`, kind, role, code: `proc:S${n}` });
const diagram = {
  blocks: [
    { id: "proc:GO", kind: "process", entry: "forever button" },
    step(14), step(16, "process", "social"), step(20, "decision", null), step(21, "process", "social"),
    // Run by its own button, not part of the sequence.
    step(22),
  ],
  edges: [
    ...[14, 16, 20, 21].map((n) => ({ from: "proc:GO", to: `proc:S${n}`, kind: "calls" })),
    { from: "concept:14", to: "concept:16", kind: "leadsTo" },
    { from: "concept:16", to: "concept:20", kind: "leadsTo" },
    { from: "concept:20", to: "concept:21", kind: "yes" },
  ],
};

test("go starts the sequence, and its ends lead back for the next time step", () => {
  const t = tickLoop(diagram)!;
  assert.equal(t.entry, "proc:GO");
  assert.deepEqual(t.first, ["concept:14"]);
  // Abandoning ends the year; a homestead whose debt isn't too high goes on to the next one.
  assert.deepEqual(t.last, [{ id: "concept:20", branch: "no" }, { id: "concept:21" }]);
});

test("no loop without go or without built steps", () => {
  assert.equal(tickLoop({ blocks: diagram.blocks.filter((b) => b.id !== "proc:GO"), edges: diagram.edges }), null);
  assert.equal(tickLoop({ blocks: diagram.blocks, edges: diagram.edges.filter((e) => e.kind !== "calls") }), null);
});

test("the lines run at right angles, back along a track below the sequence", () => {
  const go = { x: 0, y: 40, w: 136, h: 28 };
  const weather = { x: 200, y: 0, w: 180, h: 56 }, last = { x: 200, y: 600, w: 180, h: 56 };
  const p = loopPaths(go, [weather], [{ r: last, side: false }], [weather, last], false);
  assert.equal(p.into[0].d, "M136 54L168 54L168 28L200 28");
  assert.equal(p.back[0].d, "M290 656L290 684L68 684L68 68");
  // Across the page the same lines turn the other way.
  const across = loopPaths({ x: 40, y: 0, w: 28, h: 136 }, [{ x: 0, y: 200, w: 56, h: 180 }], [], [], true);
  assert.equal(across.into[0].d, "M54 136L54 168L28 168L28 200");
});

test("each part of the end condition is a question on the way back", () => {
  const go = { x: 0, y: 40, w: 136, h: 28 };
  const last = { x: 200, y: 600, w: 180, h: 56 };
  const p = loopPaths(go, [], [{ r: last, side: false }], [last], false, 2);
  // Down from the last step to the first diamond's far point, level with its middle.
  const right = 68 + END_W / 2, left = 68 - END_W / 2;
  assert.equal(p.back[0].d, `M290 656L290 712L${right} 712`);
  const [first, second] = p.end!.diamonds;
  // The first "no" goes straight up into go; the second goes out of its side and joins it.
  assert.equal(first.no, "M68 684L68 68");
  assert.equal(first.yes, "M68 740L68 780");
  assert.equal(second.no, `M${left} 808L${left - 24} 808L${left - 24} 668L68 668`);
  assert.equal(second.yes, "M68 836L68 872");
  assert.deepEqual(p.end!.finish, [68, 872]);
});

test("Dust-Bowl's end: the switch, then the months; the experiment as a note", () => {
  const ends = [
    { by: "go", condition: "end-with-period? and ticks >= 120" },
    { by: "Homesteads paradigm tournament", after: 120 },
  ];
  assert.deepEqual(endQuestions(ends, "month"), {
    questions: ["end-with-period?", "≥ 120 months?"],
    notes: ["In BehaviorSpace, the experiment Homesteads paradigm tournament also ends after 120 months"],
  });
  // Without an end in go, the experiment's is asked, and said to be only there.
  assert.deepEqual(endQuestions([ends[1]], "month"), {
    questions: ["≥ 120 months?"], notes: ["Only in BehaviorSpace, the experiment Homesteads paradigm tournament"],
  });
  // An experiment ends at its limit or its condition: one question.
  assert.deepEqual(endQuestions([{ by: "e", after: 50, condition: "not any? turtles" }], "tick").questions, ["≥ 50 ticks or not any? turtles?"]);
  // `and` inside brackets or a string is part of one question.
  assert.deepEqual(conjuncts('any? turtles with [ a and b ] and label = "x and y"'), ["any? turtles with [ a and b ]", 'label = "x and y"']);
  assert.equal(endText({ by: "go", condition: "ticks >= 120" }, "month"), "when ticks >= 120 (go)");
});

test("a chart whose step is a year counts the run's months in years, when they make whole years", () => {
  const ends = [
    { by: "go", condition: "end-with-period? and ticks >= 120" },
    { by: "Homesteads paradigm tournament", after: 120 },
  ];
  assert.deepEqual(endQuestions(ends, "month", "year"), {
    questions: ["end-with-period?", "≥ 10 years?"],
    notes: ["In BehaviorSpace, the experiment Homesteads paradigm tournament also ends after 10 years"],
  });
  assert.equal(ticksIn(12, "month", "year"), "1 year");
  assert.equal(ticksIn(130, "month", "year"), "130 months", "not a whole number of years");
  assert.equal(ticksIn(14, "days", "weeks"), "2 weeks");
  assert.equal(ticksIn(5, "tick", "year"), "5 ticks", "a unit with no known length");
});
