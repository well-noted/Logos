import { test } from "node:test";
import assert from "node:assert/strict";
import { monitorLines, stripWraps, wrapLines, wrapProblems, wrapsOf } from "../src/interface/widgetwrap";

test("a wrap line names a monitor by its display name, in any case, and a double semicolon works too", () => {
  const code = 'globals [ a ]\n; @widget-wrap "Story so far"\n;; @widget-wrap count turtles\n  ; @widget-wrap   "  Padded  "\n';
  assert.deepEqual(wrapsOf(code), ["story so far", "count", "padded"]);
  assert.deepEqual(wrapLines(code).map((l) => l.line), [2, 3, 4]);
});

test("only the tag itself counts: @widget-wrapper and a tag mid-comment are not wrap lines", () => {
  assert.deepEqual(wrapsOf('; @widget-wrapper "x"\n; note @widget-wrap "x"\n; @widget-wrap\n; @widget-wrap ""\n'), []);
});

test("stripWraps removes only wrap lines and keeps CRLF", () => {
  const code = 'a\r\n; @widget-wrap "x"\r\n; @widget-wrapper x\r\n; @widget-wrap "y"\r\nb\r\n';
  assert.equal(stripWraps(code), "a\r\n; @widget-wrapper x\r\nb\r\n");
  assert.equal(stripWraps("no tags here\n"), "no tags here\n");
});

test("a monitor's lines follow a name's: room 40, line 14, text 300 wide in 100 gives 2 (fits 2, needs 3)", () => {
  assert.equal(monitorLines(40, 14, 300, 100), 2);
  assert.equal(monitorLines(10, 14, 300, 100), 1);
  assert.equal(monitorLines(100, 14, 80, 100), 1);
});

test("a wrap line that names no monitor is reported with its line", () => {
  const code = 'x\n; @widget-wrap "Story"\n; @widget-wrap "Nope"\n';
  assert.deepEqual(wrapProblems(code, ["story", "Other"]), ['Wrap text, line 3: no monitor is named "Nope".']);
});
