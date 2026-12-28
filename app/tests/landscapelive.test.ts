// What the 3D view draws from an agent frame: the patches' own colors, the links, and which frames belong to one tick.
import { test } from "node:test";
import assert from "node:assert/strict";
import type { AgentState } from "../src/view2d/frames";
import { clipSegment, layLinks, readLinks, type LinkInput, type LinkWorld } from "../src/landscape/links";
import { FrameWatch, frameMarkers, frameTick } from "../src/landscape/liveframes";
import { isPatchColor, packPatchColors, patchColorTexels } from "../src/landscape/patchcolors";

const near = (a: ArrayLike<number>, b: number[]) => {
  assert.equal(a.length, b.length);
  b.forEach((x, i) => assert.ok(Math.abs(a[i] - x) < 1e-5, `${Array.from(a)} is not ${b}`));
};

test("a patch's color goes through a 32-bit float and back unchanged", () => {
  const rgba = [0, 0, 0, 255, 255, 255, 255, 255, 254, 1, 253, 255, 17, 34, 51, 255];
  const out = new Uint8Array(16);
  patchColorTexels(packPatchColors(rgba), [9, 9, 9], out);
  assert.deepEqual(Array.from(out), rgba);
  patchColorTexels(Float32Array.from([-9999, NaN]), [1, 2, 3], out);
  assert.deepEqual(Array.from(out.slice(0, 8)), [1, 2, 3, 255, 1, 2, 3, 255]);
  assert.ok(isPatchColor("PCOLOR") && !isPatchColor("pxcor") && !isPatchColor(null));
});

const world: LinkWorld = { w: 11, h: 11, minPxcor: -5, maxPycor: 5, wrapX: false, wrapY: false };
const ends = { n: 3, who: [4, 7, 9], xcor: [-4, 4, 0], ycor: [0, 0, 5], size: [1, 2, 1] };
const link = (end1: number, end2: number, o: Partial<{ thickness: number; hidden: number; directed: number }> = {}): LinkInput =>
  ({ n: 1, end1: [end1], end2: [end2], thickness: [o.thickness ?? 0], color: [10, 20, 30, 255], hidden: [o.hidden ?? 0], directed: [o.directed ?? 0] });

test("a link runs between its turtles, in patches from the terrain's corner", () => {
  const l = readLinks(link(4, 7), ends, world)!;
  assert.equal(l.count, 1);
  near(l.seg, [1, 5, 9, 5]);
  assert.deepEqual(Array.from(l.rgb), [10, 20, 30]);
  assert.equal(l.tip[0], -1);
  assert.equal(readLinks(link(4, 7, { directed: 1 }), ends, world)!.tip[0], 1); // half the second end's size
});

test("hidden links and links to a turtle that is gone are not drawn", () => {
  assert.equal(readLinks(link(4, 7, { hidden: 1 }), ends, world), null);
  assert.equal(readLinks(link(4, 5), ends, world), null);
  assert.equal(readLinks({ ...link(4, 7), n: 0 }, ends, world), null);
});

test("a link across a wrapping edge is two pieces that stop at the edges", () => {
  const l = readLinks(link(4, 7, { directed: 1 }), ends, { ...world, wrapX: true })!;
  assert.equal(l.count, 2);
  near(l.seg, [1, 5, -0.5, 5, 10.5, 5, 9, 5]);
  assert.deepEqual(Array.from(l.tip), [-1, 1]); // the arrowhead is on the piece that arrives
});

test("a segment is cut to the rectangle, or dropped when it misses it", () => {
  assert.deepEqual(clipSegment([-5, 5, 15, 5], 0, 0, 10, 10), [0, 5, 10, 5]);
  assert.deepEqual(clipSegment([2, 2, 3, 3], 0, 0, 10, 10), [2, 2, 3, 3]);
  assert.equal(clipSegment([-5, 5, -1, 5], 0, 0, 10, 10), null);
});

test("links follow the ground, a thick one as a ribbon and a directed one with an arrowhead", () => {
  const heights = new Float32Array(121).fill(0);
  heights[5 * 11 + 5] = 2; // a hill in the middle of the link
  const ground = { heights, w: 11, h: 11, low: 0, factor: 3 };
  const flat = layLinks(readLinks(link(4, 7), ends, world)!, { ...ground, heights: new Float32Array(121) }, 0.1);
  assert.equal(flat.lines.length, 2 * 3); // nothing to follow: one straight line
  const thin = layLinks(readLinks(link(4, 7), ends, world)!, ground, 0.1);
  assert.equal(thin.lines.length, 8 * 2 * 3); // a bend at each patch
  near(thin.lines.slice(0, 3), [-4, 0.1, 0]);
  const top = Math.max(...Array.from(thin.lines).filter((_, i) => i % 3 === 1));
  assert.ok(Math.abs(top - 6.1) < 1e-5);
  assert.equal(thin.faces.length, 0);
  const thick = layLinks(readLinks(link(4, 7, { thickness: 0.5, directed: 1 }), ends, world)!, ground, 0.1);
  assert.equal(thick.faces.length, (8 * 6 + 3) * 3);
  assert.equal(thick.faceLink.length, 8 * 6 + 3);
  const tip = thick.faces.slice(8 * 6 * 3, 8 * 6 * 3 + 3);
  near(tip, [3, 0.1, 0]); // stops at the edge of the turtle it points to
});

test("frames are told apart: a new tick, more of the same tick, and a command that left the ticks alone", () => {
  const w = new FrameWatch();
  assert.equal(w.note(0, false, 0), "tick");
  assert.equal(w.note(0, false, 1000), "command");
  w.runStarted(5000);
  assert.ok(!w.slowTicks(5010)); // the wait before the run is not a slow tick
  assert.equal(w.note(0, true, 5030), "within");
  assert.equal(w.note(1, true, 5060), "tick");
  assert.ok(!w.slowTicks(5080));
  assert.equal(w.note(1, true, 5400), "within");
  assert.ok(w.slowTicks(5400));
  assert.equal(w.note(2, true, 5500), "tick");
  assert.ok(w.slowTicks(5510)); // the tick before took 440 ms
  assert.equal(w.note(0, false, 5600), "tick"); // a setup
  assert.equal(frameTick({ ticks: null }), 0);
});

test("a frame's turtles and links are ready to draw, with the colors the engine sent", () => {
  const none = new Float64Array(0);
  const rgba = (...c: number[]) => new Uint32Array(Uint8Array.from(c).buffer);
  const a: AgentState = {
    seq: 3, ticks: 2, minPx: -5, maxPx: 5, minPy: -5, maxPy: 5, pw: 11, ph: 11, n: 2, patches: new Uint8ClampedArray(484),
    who: Float64Array.of(4, 7), xcor: Float64Array.of(-4, 4), ycor: Float64Array.of(0, 0), heading: Float64Array.of(0, 90), size: Float64Array.of(1, 1),
    color: rgba(1, 2, 3, 255, 4, 5, 6, 255), shape: new Uint16Array(2), breed: new Uint16Array(2), hidden: Uint8Array.of(1, 0),
    links: { n: 1, end1: Float64Array.of(4), end2: Float64Array.of(7), thickness: Float64Array.of(0), color: rgba(7, 8, 9, 255), shape: new Uint16Array(1), breed: new Uint16Array(1), hidden: new Uint8Array(1), directed: new Uint8Array(1) },
  };
  const m = frameMarkers(a, world);
  assert.deepEqual(Array.from(m.who), [7]);
  assert.deepEqual(Array.from(m.rgb), [4, 5, 6]);
  assert.equal(m.links!.count, 1); // drawn though the turtle at one end is hidden, as NetLogo does
  assert.deepEqual(Array.from(m.links!.rgb), [7, 8, 9]);
  assert.equal(frameMarkers({ ...a, links: { ...a.links, n: 0, end1: none, end2: none } }, world).links, null);
});
