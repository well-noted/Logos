// The 3D tab's player bar: which of the model's buttons it shows, the run's state, the time words, the year marks and the throttle.
import { test } from "node:test";
import assert from "node:assert/strict";
import { calendarOf, endCardText, monthNumber, runButtons, runState, sampleWait, showingLine, stateWords, timeWords, yearMarks, type ButtonWidget } from "../src/landscape/player";

const btn = (source: string, o: Partial<ButtonWidget["data"]> & { display?: string } = {}): ButtonWidget => ({
  display: o.display ?? null, data: { kind: "button", source, forever: false, agentKind: "Observer", disableUntilTicks: false, ...o },
});

test("the Dust Bowl's buttons: setup, go (forever), go once (go's commands), and not dust storm now", () => {
  const ws = [btn("setup"), btn("go", { forever: true, disableUntilTicks: true }), btn("go", { display: "go once" }), btn("dust-storm", { display: "dust storm now" }), { data: { kind: "slider" } }];
  const b = runButtons(ws);
  assert.deepEqual(b.setup, { index: 0, name: "setup", waits: false });
  assert.deepEqual(b.go, { index: 1, name: "go", waits: true });
  assert.deepEqual(b.once, { index: 2, name: "go once", waits: false });
});

test("turtle forever buttons are left out; a model with no go once uses the host's step", () => {
  const b = runButtons([btn("setup-world"), btn("move", { forever: true, agentKind: "Turtle" }), btn("go\n", { forever: true })]);
  assert.equal(b.setup?.index, 0);
  assert.equal(b.go?.index, 2);
  assert.equal(b.once, null);
});

test("a model with no buttons has none", () => {
  assert.deepEqual(runButtons([]), { setup: null, go: null, once: null });
});

test("the run's state: not set up, ready, running, paused by the user, finished by the model's stop", () => {
  assert.equal(runState({ ticks: null, running: false, end: null, setupDone: false }), "unset");
  assert.equal(runState({ ticks: 0, running: false, end: null, setupDone: true }), "ready");
  assert.equal(runState({ ticks: 12, running: true, end: null, setupDone: true }), "running");
  assert.equal(runState({ ticks: 40, running: false, end: { reason: "halted" }, setupDone: true }), "paused");
  assert.equal(runState({ ticks: 120, running: false, end: { reason: "stopped" }, setupDone: true }), "finished");
  // setup after a finished run: ready again, although the last run's end said "stopped".
  assert.equal(runState({ ticks: 0, running: false, end: { reason: "stopped" }, setupDone: true }), "ready");
  assert.equal(stateWords("unset"), "Not set up yet: press setup");
  assert.equal(stateWords("ready", "setup", "run"), "Ready: press run");
});

test("the calendar comes from the model's month and year, by name or number", () => {
  assert.equal(monthNumber("April"), 4);
  assert.equal(monthNumber("\"dec\""), 12);
  assert.equal(monthNumber("7"), 7);
  assert.equal(monthNumber("13"), null);
  const cal = calendarOf([{ name: "year", text: "1935" }, { name: "month-name", text: "April" }, { name: "dust-days-this-month", text: "16" }]);
  assert.deepEqual(cal, { month: 4, year: 1935 });
  assert.equal(timeWords(cal, 64), "April 1935");
  assert.equal(timeWords(null, 64), "step 64");
  assert.equal(calendarOf([{ name: "year", text: "1935" }]), null);
});

test("year marks sit at the middle of each year from a known month", () => {
  // January 1930 at tick 0, ten years.
  const m = yearMarks({ tick: 0, month: 1, year: 1930 }, 120);
  assert.equal(m.length, 10);
  assert.deepEqual(m[0], { tick: 6, label: "1930" });
  assert.deepEqual(m[9], { tick: 114, label: "1939" });
  // The same from April 1935 at tick 63.
  assert.deepEqual(yearMarks({ tick: 63, month: 4, year: 1935 }, 120), m);
  assert.deepEqual(yearMarks(null, 120), []);
  // Many years are thinned.
  assert.ok(yearMarks({ tick: 0, month: 1, year: 1900 }, 1200).length <= 24);
});

test("the showing line and the end card", () => {
  assert.equal(showingLine({ shown: "April 1935", tick: 64, total: 120, unit: "month", newest: null }), "Showing April 1935, month 64 of 120");
  assert.equal(showingLine({ shown: "April 1935", tick: 64, total: null, unit: "month", newest: "December 1939" }), "Showing April 1935, month 64 · the run reached December 1939");
  assert.equal(showingLine({ shown: "tick 200", tick: 200, total: null, unit: "step", newest: null }), "Showing tick 200");
  assert.equal(showingLine({ shown: "step 64", tick: 64, total: 120, unit: "step", newest: null }), "Showing step 64 of 120");
  assert.match(endCardText({ when: "December 1939", kept: null, setupName: "setup" }), /stays on screen until you press setup\. To keep it with the model for later, press Keep this run\./);
  assert.match(endCardText({ when: "December 1939", kept: "My run", setupName: "setup" }), /kept with the model as "My run"/);
});

test("the throttle waits three times the last read, never more than two seconds", () => {
  assert.equal(sampleWait(2), 0);
  assert.equal(sampleWait(30), 90);
  assert.equal(sampleWait(5000), 2000);
});
