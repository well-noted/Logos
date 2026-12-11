// What Apply says when it did not apply a model whose widgets can't work.
import { test } from "node:test";
import assert from "node:assert/strict";
import { applyToastText } from "../src/toolpanels/applylogic";

const ok = "Code applied";
const bad = "The code has errors; see Problems";

test("an Apply that worked says so", () => {
  assert.equal(applyToastText(true, [], ok, bad), ok);
});

test("code errors keep their message", () => {
  assert.equal(applyToastText(false, [{ message: "Nothing named X" }], ok, bad), bad);
});

test("a widget problem is named in the message", () => {
  const e = { message: 'slider "rate" (widget 4): has no variable', detail: "widget" };
  assert.equal(applyToastText(false, [e], ok, bad), 'Not applied: slider "rate" (widget 4): has no variable');
  assert.equal(
    applyToastText(false, [e, { message: "second", detail: "widget" }], ok, bad),
    'Not applied: 2 widget problems, the first is slider "rate" (widget 4): has no variable',
  );
});

test("a single code error with a span says where, when the caller can", () => {
  const located = (e: { message: string }) => e.message + " [in to-report f, line 3]";
  assert.equal(
    applyToastText(false, [{ message: "Boom", span: [0, 4] } as never], ok, bad, located),
    bad + " (Boom [in to-report f, line 3])",
  );
  assert.equal(applyToastText(false, [{ message: "Boom" }], ok, bad, located), bad);
});
