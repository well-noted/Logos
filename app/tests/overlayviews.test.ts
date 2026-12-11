// A model's vector overlays in the two views (docs/view-overlays.md): the `show` reporter turns
// them on and off, they fade out when it turns false, and the 2D view's canvas and the 3D
// view's streaks show the same overlays with the same settings (overlays.ts, OverlayMotion).
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  FADE_OUT, OverlayMotion, STREAK, type OverlayDesc, type OverlayFrame, type OverlaySource, type Streaks,
  bindOverlayCanvas, bindOverlayStreaks, fadeErase, particleCount, shownVectors, vectorSettings,
} from "../src/map/overlays";

const OPTIONS = { max: "2", speed: "9", particles: "1.5", color: "#c8a165", show: "dust-wind?" };

/** A sample of a 4 by 3 world from (-1, -1) to (2, 1) with a wind of `u` east everywhere. */
function sample(shown: boolean | undefined, u = 2, ticks: number | null = 1, overlays?: OverlayDesc[]): OverlayFrame {
  const list = overlays ?? [{ name: "dust", kind: "vector" as const, options: OPTIONS, error: null, shown }];
  return {
    seq: 0, ticks, minPx: -1, maxPx: 2, minPy: -1, maxPy: 1, pw: 4, ph: 3, overlays: list, problems: [], described: JSON.stringify(list),
    columns: list.map((d) => (d.kind === "vector" ? [new Float32Array(12).fill(u), new Float32Array(12).fill(0)] : [new Float32Array(12)])),
  };
}

/** A source whose sample a test replaces. */
class Source implements OverlaySource {
  overlays: OverlayFrame | null = null;
  overlayVersion = 0;
  private listeners = new Set<() => void>();
  subscribe(l: () => void) { this.listeners.add(l); return () => { this.listeners.delete(l); }; }
  set(o: OverlayFrame | null) { this.overlays = o; this.overlayVersion++; for (const l of this.listeners) l(); }
}

test("only vector overlays whose show reporter didn't report false are drawn", () => {
  const dust = (shown?: boolean, error: string | null = null): OverlayDesc => ({ name: "dust", kind: "vector", options: OPTIONS, error, shown });
  assert.equal(shownVectors(sample(true)).length, 1);
  assert.equal(shownVectors(sample(false)).length, 0);
  // An overlay without a show reporter is always drawn.
  assert.equal(shownVectors(sample(undefined)).length, 1);
  assert.equal(shownVectors(sample(true, 2, 1, [dust(true, "Nothing named WIND-X has been defined.")])).length, 0);
  assert.equal(shownVectors(sample(true, 2, 1, [{ name: "haze", kind: "scalar", options: {}, error: null, shown: true }])).length, 0);
  assert.equal(shownVectors(null).length, 0);
  // Of two overlays, the one that is shown.
  const two = sample(true, 2, 1, [{ ...dust(false), name: "calm" }, dust(true)]);
  assert.deepEqual(shownVectors(two).map((s) => s.d.name), ["dust"]);
});

test("the show reporter is looked at with every sample: on in a storm, off after it", () => {
  const source = new Source();
  const motion = new OverlayMotion(true);
  let now = 1000;
  const step = () => motion.step(source, (now += 16));
  // A calm month: nothing to draw, and no animation frames asked for.
  source.set(sample(false, 1, 1));
  assert.deepEqual(step(), { draw: "clear", again: false });
  assert.equal(motion.layers.size, 0);
  // The storm's first display: the particles are there and move.
  source.set(sample(true, 2, 1));
  assert.equal(step().draw, "move");
  assert.equal(motion.layers.get("dust")!.count, particleCount(OPTIONS, 12));
  assert.equal(step().draw, "move");
  // The storm is over (the same tick still, or the next): the overlay goes.
  source.set(sample(false, 1, 2));
  const first = step();
  assert.equal(first.draw, "fade");
  assert.equal(motion.layers.size, 0, "no particles move during the fade");
  // The next storm brings it back, mid-fade or not.
  source.set(sample(true, 2, 3));
  assert.equal(step().draw, "move");
  assert.equal(motion.layers.size, 1);
});

test("when show turns false the streaks fade out in a third of a second, then are cleared", () => {
  const source = new Source();
  const motion = new OverlayMotion(true);
  let now = 0;
  source.set(sample(true));
  motion.step(source, (now += 16));
  source.set(sample(false));
  let faded = 0, last = 1, frames = 0;
  for (;;) {
    const s = motion.step(source, (now += 16));
    if (s.draw !== "fade") { assert.deepEqual(s, { draw: "clear", again: false }); break; }
    assert.ok(s.again && s.left < last && s.left > 0, `${s.left}`);
    last = s.left; faded += s.dt; frames++;
    assert.ok(frames < 100);
  }
  assert.ok(Math.abs(faded - FADE_OUT) < 0.02, `${faded}`);
  assert.ok(FADE_OUT <= 0.35, "quickly");
  // What the canvas erases over the fade adds up to all but a hundredth of what was drawn.
  let left = 1;
  for (let i = 0; i < 18; i++) left *= 1 - fadeErase(FADE_OUT / 18, FADE_OUT);
  assert.ok(Math.abs(left - 0.01) < 1e-9, `${left}`);
  // Cleared: it stays cleared, without animation frames, until an overlay is shown again.
  assert.deepEqual(motion.step(source, (now += 16)), { draw: "clear", again: false });
});

test("the fade-out doesn't wait for the model: it runs when the model has stopped, and a closed model clears at once", () => {
  const source = new Source();
  const motion = new OverlayMotion(true);
  source.set(sample(true));
  assert.equal(motion.step(source, 16).draw, "move");
  // The run ends with the storm's overlay hidden by its last sample.
  motion.setRunning(false, 20);
  source.set(sample(false));
  assert.equal(motion.step(source, 32).draw, "fade");
  // Stopped with the overlay still shown, the streaks hold still instead.
  const held = new OverlayMotion(true);
  source.set(sample(true));
  held.step(source, 16);
  held.setRunning(false, 20);
  assert.equal(held.step(source, 32).draw, "hold");
  // The model closes (no sample at all): nothing to fade from.
  source.set(null);
  assert.deepEqual(held.step(source, 48), { draw: "clear", again: false });
});

test("an overlay that comes back while the model is stopped is drawn still, not left half faded", () => {
  const source = new Source();
  const motion = new OverlayMotion(true);
  source.set(sample(true));
  assert.equal(motion.step(source, 16).draw, "move");
  // The run stops; its last sample hides the overlay, and the next one shows it again.
  motion.setRunning(false, 20);
  source.set(sample(false));
  assert.equal(motion.step(source, 32).draw, "fade");
  source.set(sample(true));
  assert.deepEqual(motion.step(source, 48), { draw: "still", again: false });
  assert.deepEqual(motion.step(source, 64), { draw: "hold", again: false });
});

test("an overlay's options give both views the same settings", () => {
  assert.deepEqual(vectorSettings(OPTIONS), { color: "#c8a165", speed: 9, max: 2, particles: 1.5 });
  // The defaults: white streaks, 6 patches a second, the sample's largest, a streak for two patches.
  assert.deepEqual(vectorSettings({}), { color: "white", speed: 6, max: 0, particles: 0.5 });
  assert.deepEqual(vectorSettings({ speed: "fast", max: "-1" }), { color: "white", speed: 6, max: 0, particles: 0.5 });
});

/** What a 2D canvas was asked to draw. */
interface Canvas2D { lines: { color: string; x0: number; y0: number; x1: number; y1: number }[]; clears: number; erases: number[] }

/** A canvas of 40 pixels a patch that records its lines in patch coordinates of `sample`'s world. */
function fakeCanvas(): { canvas: HTMLCanvasElement; drawn: Canvas2D } {
  const drawn: Canvas2D = { lines: [], clears: 0, erases: [] };
  let at: [number, number] = [0, 0];
  const toPatch = (x: number, y: number): [number, number] => [x / 40 - 1.5, 1.5 - y / 40];
  const ctx = {
    strokeStyle: "", fillStyle: "", lineWidth: 1, lineCap: "", globalAlpha: 1, globalCompositeOperation: "source-over",
    clearRect() { drawn.clears++; },
    fillRect() { drawn.erases.push(Number(/,([\d.e-]+)\)$/.exec(this.fillStyle)![1])); },
    beginPath() {}, stroke() {},
    moveTo(x: number, y: number) { at = toPatch(x, y); },
    lineTo(x: number, y: number) { const [x1, y1] = toPatch(x, y); drawn.lines.push({ color: this.strokeStyle, x0: at[0], y0: at[1], x1, y1 }); },
  };
  return { canvas: { width: 160, height: 120, getContext: () => ctx } as unknown as HTMLCanvasElement, drawn };
}

/** Animation frames a test runs by hand, and random numbers that start over for each view. */
function fakeBrowser() {
  let queue: ((now: number) => void)[] = [];
  const g = globalThis as unknown as Record<string, unknown>;
  g.requestAnimationFrame = (f: (now: number) => void) => { queue.push(f); return queue.length; };
  g.cancelAnimationFrame = () => { queue = []; };
  let seed = 1;
  const random = Math.random;
  Math.random = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };
  return {
    frame(now: number) { const due = queue; queue = []; for (const f of due) f(now); },
    waiting: () => queue.length,
    reseed() { seed = 1; },
    restore() { Math.random = random; },
  };
}

test("the 3D view draws the same overlay as the 2D view: the same particles, speed, max, color and show", () => {
  const browser = fakeBrowser();
  try {
    // Each view on its own, given the same samples at the same times.
    const run = <T>(bind: (source: Source) => T, read: (now: number, storm: boolean) => void): T => {
      browser.reseed();
      const source = new Source();
      const bound = bind(source);
      source.set(sample(false, 1, 1));
      let now = 1000;
      for (let i = 0; i < 3; i++) { browser.frame((now += 16)); read(now, false); }
      source.set(sample(true, 2, 1));
      for (let i = 0; i < 20; i++) { browser.frame((now += 16)); read(now, true); }
      source.set(sample(false, 1, 2));
      for (let i = 0; i < 40; i++) { browser.frame((now += 16)); read(now, false); }
      return bound;
    };

    const { canvas, drawn } = fakeCanvas();
    const moves2d = new Map<number, Canvas2D["lines"]>();
    let seen = 0;
    run((source) => bindOverlayCanvas(canvas, source, () => ({ width: 160, height: 120 })), (now) => {
      if (drawn.lines.length > seen) moves2d.set(now, drawn.lines.slice(seen));
      seen = drawn.lines.length;
    });

    const streaks3d = new Map<number, Streaks[]>();
    const fades: number[] = [];
    let latest: Streaks[] | null = null;
    run((source) => bindOverlayStreaks({ draw: (_o, s, opacity) => { assert.equal(opacity, 1); latest = s; }, fade: (opacity) => { fades.push(opacity); } }, source),
      (now) => { if (latest) streaks3d.set(now, latest); latest = null; });

    // Both draw during the storm's frames and at no other time.
    assert.deepEqual([...moves2d.keys()], [...streaks3d.keys()]);
    assert.equal(moves2d.size, 20);
    const count = particleCount(OPTIONS, 12);
    for (const [now, lines] of moves2d) {
      const streaks = streaks3d.get(now)!;
      assert.deepEqual(streaks.map((s) => [s.name, s.color]), [["dust", "#c8a165"]]);
      // The same particles: as many as the `particles` option says, each drawn as a move or as a streak.
      assert.ok(lines.length <= count && streaks[0].segments.length <= count, `${lines.length} and ${streaks[0].segments.length} of ${count}`);
      // Every move the canvas drew ends where a streak's head is, in the same color; a move that
      // ends past the world's edge has no streak (the particle starts again next frame), and a
      // particle that has just started again has a streak with no length yet and no move.
      const heads = new Set(streaks[0].segments.map((s) => `${s.x1.toFixed(6)},${s.y1.toFixed(6)}`));
      const inside = lines.filter((l) => l.x1 <= 2.5);
      const grown = streaks[0].segments.filter((s) => s.x1 > s.x0);
      assert.ok(inside.length > 0 && inside.length === grown.length, `${inside.length} and ${grown.length}`);
      for (const l of lines) {
        assert.equal(l.color, "#c8a165");
        if (l.x1 <= 2.5) assert.ok(heads.has(`${l.x1.toFixed(6)},${l.y1.toFixed(6)}`), `${now}: ${l.x1},${l.y1}`);
        // A wind of 2 with max=2 moves a particle speed=9 patches a second, east (the first
        // frame counts as a sixtieth of a second, the others the 16 ms between them).
        const moved = l.x1 - l.x0;
        assert.ok((Math.abs(moved - 9 * 0.016) < 1e-6 || Math.abs(moved - 9 / 60) < 1e-6) && Math.abs(l.y1 - l.y0) < 1e-9, `${moved}`);
      }
      // A streak is the particle's last moments along the same wind, as long as it has lived.
      for (const s of streaks[0].segments) {
        assert.ok(s.y0 === s.y1 && s.x1 - s.x0 >= 0 && s.x1 - s.x0 <= 9 * STREAK + 1e-9, `${s.x1 - s.x0}`);
        assert.equal(s.strength, 1);
      }
    }
    // When show turns false both fade over the same frames and end cleared, asking for no more frames.
    const fading = fades.filter((f) => f > 0 && f < 1);
    assert.equal(drawn.erases.filter((e) => Math.abs(e - fadeErase(0.016, FADE_OUT)) < 1e-9).length, fading.length);
    assert.ok(fading.length >= 15 && fading.length <= 20, `${fading.length}`);
    assert.ok(fading.every((f, i) => i === 0 || f < fading[i - 1]));
    assert.equal(fades[fades.length - 1], 0);
    assert.ok(drawn.clears > 0);
    assert.equal(browser.waiting(), 0);
  } finally {
    browser.restore();
  }
});
