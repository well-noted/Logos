import { test } from "node:test";
import assert from "node:assert/strict";
import { classifyBound, contextFor, draftFrom, validateDraft, opsFor, toOp, canApply, parseF64, formatValue,
  type SliderDraft, type SliderContext } from "../src/interface/sliderdialog";

const ctx: SliderContext = { otherVariables: ["speed"], names: ["max-n", "setup"], namesUnknown: false };
const base: SliderDraft = { variable: "n", min: "0", max: "100", step: "1", value: "50", units: "", vertical: false };
const keys = (d: Partial<SliderDraft>, c = ctx) => validateDraft({ ...base, ...d }, c).map(p => p.key);

test("parseF64 mirrors Rust", () => {
  assert.equal(parseF64("1e3"), 1000);
  assert.equal(parseF64(".5"), 0.5);
  assert.equal(parseF64("5."), 5);
  assert.equal(parseF64("+2"), 2);
  assert.equal(parseF64("-inf"), -Infinity);
  assert.ok(Number.isNaN(parseF64("NaN")!));
  for (const s of ["", "0x10", "1_0", "e5", ".", "1e", "Infinityx"]) assert.equal(parseF64(s), null, s);
});

test("classifyBound", () => {
  assert.deepEqual(classifyBound("  "), { kind: "empty" });
  assert.deepEqual(classifyBound(" 0.10 "), { kind: "number", n: 0.1 });
  assert.deepEqual(classifyBound("1e309"), { kind: "nonfinite" });
  assert.deepEqual(classifyBound("inf"), { kind: "nonfinite" });
  assert.deepEqual(classifyBound("max-n"), { kind: "name", name: "max-n" });
  assert.deepEqual(classifyBound("_x?"), { kind: "name", name: "_x?" });
  assert.deepEqual(classifyBound("-x"), { kind: "expr" });
  assert.deepEqual(classifyBound("(max-pxcor)"), { kind: "expr" });
  assert.deepEqual(classifyBound("count turtles"), { kind: "expr" });
});

test("valid draft has no problems", () => assert.deepEqual(keys({}), []));

test("variable rules", () => {
  assert.deepEqual(keys({ variable: "  " }), ["variable.empty"]);
  for (const v of ["a b", "a(", "x]", "{", 'q"', "it's", "a;b"]) assert.deepEqual(keys({ variable: v }), ["variable.invalid"], v);
  assert.deepEqual(keys({ variable: "SPEED" }), ["variable.duplicate"]);
});

test("min/max/step rules", () => {
  assert.deepEqual(keys({ min: "" }), ["min.empty"]);
  assert.deepEqual(keys({ max: "1e400" }), ["max.notFinite"]);
  assert.deepEqual(keys({ step: "nope" }), ["step.unknownName"]);
  assert.deepEqual(keys({ max: "MAX-N" }), []);
  assert.deepEqual(keys({ max: "nope" }, { ...ctx, namesUnknown: true }), []);
  assert.deepEqual(keys({ max: "count turtles" }), []);
  assert.deepEqual(keys({ step: "0" }), ["step.notPositive"]);
  assert.deepEqual(keys({ step: "-1", max: "max-n" }), ["step.notPositive"]);
});

test("range and value", () => {
  assert.deepEqual(keys({ min: "10", max: "5", value: "7" }), ["range.minAboveMax"]);
  assert.deepEqual(keys({ value: "101" }), ["value.outOfRange"]);
  assert.deepEqual(keys({ min: "5", max: "5", value: "5" }), []);
  assert.deepEqual(keys({ max: "max-n", value: "1e6" }), []);
  assert.deepEqual(keys({ value: "" }), ["value.notNumber"]);
  assert.deepEqual(keys({ value: "abc" }), ["value.notNumber"]);
  assert.deepEqual(keys({ value: "inf" }), ["value.notNumber"]);
});

test("pre-existing errors do not block unrelated edits", () => {
  const bad = { ...base, variable: "speed" };                    // duplicate on disk
  const to = { ...bad, units: "m/s" };
  const ps = validateDraft(to, ctx, bad);
  assert.equal(ps.length, 1);
  assert.equal(ps[0].blocking, false);
  assert.ok(canApply(bad, to, ctx));
  assert.ok(!canApply(bad, { ...bad, variable: "Speed" }, ctx)); // touched -> blocks
  const oor = { ...base, value: "200" };
  assert.ok(!canApply(oor, { ...oor, max: "150" }, ctx));        // range involves max
  assert.ok(canApply(oor, { ...oor, max: "250" }, ctx));
});

test("opsFor: only changed, normalized, fixed order", () => {
  assert.deepEqual(opsFor(3, base, { ...base }), []);
  assert.deepEqual(opsFor(3, base, { ...base, value: "50.0", min: " 0 " }), []);
  assert.deepEqual(opsFor(3, base, { ...base, variable: " N ", max: "1e3", step: "0.10", value: "+7", units: "m", vertical: true }), [
    { op: "attr", index: 3, name: "variable", value: "N" },
    { op: "attr", index: 3, name: "max", value: "1e3" },
    { op: "attr", index: 3, name: "step", value: "0.10" },
    { op: "attr", index: 3, name: "default", value: "7.0" },
    { op: "attr", index: 3, name: "units", value: "m" },
    { op: "attr", index: 3, name: "direction", value: "Vertical" },
  ]);
});

test("toOp wraps", () => {
  assert.equal(toOp(0, base, base), null);
  assert.deepEqual(toOp(0, base, { ...base, value: "2.5" }), { op: "attr", index: 0, name: "default", value: "2.5" });
  const b = toOp(0, base, { ...base, min: "1", max: "2", value: "1" });
  assert.equal(b?.op, "batch");
});

test("draftFrom / formatValue", () => {
  const d = draftFrom({ kind: "slider", variable: "n", min: "0", max: "10", step: "1", value: -0, units: null, vertical: true } as any);
  assert.equal(d.value, "0");
  assert.equal(d.units, "");
  assert.equal(formatValue(1000), "1000.0");
  assert.equal(formatValue(1e21), "1e+21");
  assert.equal(formatValue(0.1), "0.1");
});

test("contextFor leaves out the slider itself and reads __includes", () => {
  const ws = [
    { index: 0, data: { kind: "slider", variable: "n", min: "0", max: "1", step: "1", value: 0, vertical: false } },
    { index: 1, data: { kind: "switch", variable: "On?", on: false } },
    { index: 2, data: { kind: "note", text: "", fontSize: 11, markdown: false } },
  ] as any;
  const c = contextFor(ws, ["setup"], "to setup end", 0);
  assert.deepEqual(c.otherVariables, ["On?"]);
  assert.deepEqual(c.names, ["setup", "On?"]);
  assert.equal(c.namesUnknown, false);
  assert.equal(contextFor(ws, [], "__includes [ \"a.nls\" ]", 0).namesUnknown, true);
});
