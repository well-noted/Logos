// A sweep's time left and Stop now.
import { test } from "node:test";
import assert from "node:assert/strict";
import { estimateLeft, liveSeconds, offerStopNow } from "../src/experiments/sweepestimate";

test("the estimate counts the steps the runs in progress have made", () => {
  // Four runs done in 9 s each; two at step 63 of 500 after 6 minutes.
  const runs = [
    ...Array.from({ length: 4 }, () => ({ status: "done", steps: 500, seconds: 9 })),
    { status: "running", steps: 63, seconds: 360 },
    { status: "running", steps: 63, seconds: 360 },
  ];
  const e = estimateLeft(runs, 4, 500);
  // (500 - 63) × 360 / 63 ≈ 2497 s, not the 4 min 45 s that finished runs alone gave.
  assert.ok(Math.abs(e.seconds - (437 * 360) / 63) < 1);
  assert.equal(e.atLeast, false);
});

test("runs not started take what the finished ones took, shared over the workers", () => {
  const runs = [
    { status: "done", steps: 100, seconds: 10 },
    { status: "running", steps: 50, seconds: 5 },
    { status: "waiting", steps: 0, seconds: 0 },
    { status: "waiting", steps: 0, seconds: 0 },
  ];
  // 5 s left on the run in progress and 2 × 10 s waiting, on 2 workers: 12.5 s.
  assert.equal(estimateLeft(runs, 2, 100).seconds, 12.5);
});

test("before any run finishes, the runs in progress say what a run takes", () => {
  const runs = [
    { status: "running", steps: 25, seconds: 10 },
    { status: "waiting", steps: 0, seconds: 0 },
  ];
  // 30 s left on the run in progress (40 s in all), then 40 s for the next, on 1 worker.
  assert.equal(estimateLeft(runs, 1, 100).seconds, 70);
});

test("without a step limit the estimate is a lower bound, and unknown before a run ends", () => {
  assert.ok(Number.isNaN(estimateLeft([{ status: "running", steps: 10, seconds: 5 }], 1, 0).seconds));
  const e = estimateLeft([{ status: "done", steps: 10, seconds: 8 }, { status: "running", steps: 3, seconds: 2 }], 1, 0);
  assert.equal(e.seconds, 6);
  assert.equal(e.atLeast, true);
});

test("a run that has outlasted the finished ones, its steps unknown, has no estimate", () => {
  // NetLogo's run 3, stuck in its step, after four runs of 0.1 s.
  const runs = [
    { status: "done", steps: 14, seconds: 0.1 },
    { status: "running", steps: 0, seconds: 8 },
  ];
  const e = estimateLeft(runs, 2, 14);
  assert.ok(Number.isNaN(e.seconds));
  assert.equal(e.overdue, true);
});

test("a run's time keeps moving while its step goes on", () => {
  const seen = new Map<number, { reported: number; at: number }>();
  assert.equal(liveSeconds(1, 12, 1000, seen), 12);
  assert.equal(liveSeconds(1, 12, 4000, seen), 15);
  // A new report starts the count again from it.
  assert.equal(liveSeconds(1, 16, 4500, seen), 16);
});

test("Stop now is offered once no run has made a step for 10 s after Stop", () => {
  assert.equal(offerStopNow(null, 0, 60_000), false);
  assert.equal(offerStopNow(10_000, 0, 15_000), false);
  assert.equal(offerStopNow(10_000, 0, 20_000), true);
  // A step after Stop starts the wait again.
  assert.equal(offerStopNow(10_000, 18_000, 25_000), false);
});
