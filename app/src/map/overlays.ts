// View overlays (docs/view-overlays.md): layers drawn over NetLogo's view from the model's patch
// values, which the host samples and sends as messages of kind 3. A vector overlay is drawn as
// particles that the field carries along at the screen's frame rate, so wind reads as moving
// air between ticks; the field blends from one sample to the next. Whether an overlay is drawn
// is the model's to say, with its `show` reporter (a switch's variable, say, or a reporter that
// is true only while a storm blows); the view has no toggle of its own. The 2D view draws the
// particles on a canvas over NetLogo's frame, the 3D view as streaks over its terrain; both go
// through `OverlayMotion`, so they show the same overlays with the same settings.

export interface OverlayDesc {
  name: string;
  kind: "vector" | "scalar";
  options: Record<string, string>;
  error: string | null;
  /** False while the overlay's `show` reporter reports false. */
  shown?: boolean;
}

export interface OverlayProblem { line: number; message: string }

/** One sample of every overlay: a column per patch value, row by row from the top-left patch. */
export interface OverlayFrame {
  seq: number; ticks: number | null;
  minPx: number; maxPx: number; minPy: number; maxPy: number; pw: number; ph: number;
  overlays: OverlayDesc[];
  problems: OverlayProblem[];
  /** The description as sent, to notice when the overlays themselves change. */
  described: string;
  /** Each overlay's columns: two for a vector, one for a scalar. */
  columns: Float32Array<ArrayBuffer>[][];
}

const HEADER = 32;

export function decodeOverlays(buf: ArrayBuffer, dv: DataView, seq: number, ticks: number | null): OverlayFrame {
  const minPx = dv.getInt32(HEADER, true), maxPx = dv.getInt32(HEADER + 4, true);
  const minPy = dv.getInt32(HEADER + 8, true), maxPy = dv.getInt32(HEADER + 12, true);
  const len = dv.getUint32(HEADER + 16, true);
  const count = dv.getUint32(HEADER + 20, true);
  let off = HEADER + 24;
  const described = new TextDecoder().decode(new Uint8Array(buf, off, len)).trim();
  off += len;
  const d = JSON.parse(described || "{}") as { overlays?: OverlayDesc[]; problems?: OverlayProblem[] };
  const pw = Math.max(0, maxPx - minPx + 1), ph = Math.max(0, maxPy - minPy + 1);
  const all: Float32Array<ArrayBuffer>[] = [];
  for (let i = 0; i < count; i++) { all.push(new Float32Array(buf, off, pw * ph)); off += pw * ph * 4; }
  const overlays = d.overlays ?? [];
  const columns: Float32Array<ArrayBuffer>[][] = [];
  let next = 0;
  for (const o of overlays) {
    const n = o.kind === "vector" ? 2 : 1;
    columns.push(all.slice(next, next + n));
    next += n;
  }
  return { seq, ticks, minPx, maxPx, minPy, maxPy, pw, ph, overlays, problems: d.problems ?? [], described, columns };
}

/** A vector field over the world, in patch coordinates. */
export interface Field {
  minPx: number; maxPy: number; pw: number; ph: number;
  u: ArrayLike<number>; v: ArrayLike<number>;
}

/**
 * The field at a point in patch coordinates, read between the four nearest patch centers.
 * Where one of them has no value, the nearest patch's; null where that has none or the point
 * is outside the world.
 */
export function sampleField(f: Field, x: number, y: number): [number, number] | null {
  const cx = x - f.minPx, cy = f.maxPy - y;
  if (cx < -0.5 || cy < -0.5 || cx > f.pw - 0.5 || cy > f.ph - 0.5) return null;
  const gx = Math.min(Math.max(cx, 0), f.pw - 1), gy = Math.min(Math.max(cy, 0), f.ph - 1);
  const x0 = Math.floor(gx), y0 = Math.floor(gy);
  const x1 = Math.min(x0 + 1, f.pw - 1), y1 = Math.min(y0 + 1, f.ph - 1);
  const tx = gx - x0, ty = gy - y0;
  const i00 = y0 * f.pw + x0, i10 = y0 * f.pw + x1, i01 = y1 * f.pw + x0, i11 = y1 * f.pw + x1;
  const lerp = (a: ArrayLike<number>) =>
    (a[i00] * (1 - tx) + a[i10] * tx) * (1 - ty) + (a[i01] * (1 - tx) + a[i11] * tx) * ty;
  let u = lerp(f.u), v = lerp(f.v);
  if (Number.isNaN(u) || Number.isNaN(v)) {
    const n = Math.round(gy) * f.pw + Math.round(gx);
    u = f.u[n]; v = f.v[n];
    if (Number.isNaN(u) || Number.isNaN(v)) return null;
  }
  return [u, v];
}

/** The largest size of the field's vectors (0 when it has none). */
export function maxMagnitude(u: ArrayLike<number>, v: ArrayLike<number>): number {
  let m = 0;
  for (let i = 0; i < u.length; i++) {
    const s = Math.hypot(u[i], v[i]);
    if (s > m) m = s;
  }
  return m;
}

/** A number option, or the default when it is missing or not a positive number. */
export function numberOption(o: Record<string, string>, name: string, dflt: number): number {
  const v = Number(o[name]);
  return o[name] !== undefined && Number.isFinite(v) && v > 0 ? v : dflt;
}

/** How long a new sample takes to blend in at most, in seconds. */
export const BLEND = 0.33;
/** How long the particles move after a tick that comes while the model is stopped (go once). */
export const STILL_AFTER = 0.8;
/** Samples this soon after a run stops are the run's last, and don't move the particles. */
export const SETTLE = 0.5;

/**
 * When the particles may move: always while the model runs; when it stops, not at all, at once;
 * while it is stopped, for `STILL_AFTER` seconds after a sample whose ticks advanced (go once),
 * except the run's own last samples. A sample that doesn't advance the ticks while stopped (setup,
 * a command) is drawn as a still picture. Times in milliseconds, as animation frames give them.
 */
export class MotionGate {
  private left = 0;
  private stoppedAt = -Infinity;
  constructor(private runs: boolean) {}

  /** The model is running, or not, as of `now`. */
  setRunning(runs: boolean, now: number) {
    if (runs === this.runs) return;
    this.runs = runs;
    if (!runs) { this.stoppedAt = now; this.left = 0; }
  }

  /**
   * A new sample came, with its ticks advanced or not. Says what to draw while stopped: "move"
   * the particles, a "still" picture of the new field, or "keep" what is drawn (the run's last
   * samples).
   */
  sampled(now: number, advanced: boolean): "move" | "still" | "keep" {
    this.left = 0;
    if (this.runs) return "move";
    if (now - this.stoppedAt < SETTLE * 1000) return "keep";
    if (!advanced) return "still";
    this.left = STILL_AFTER;
    return "move";
  }

  /** Whether the particles move `dt` seconds on now. */
  move(dt: number): boolean {
    if (this.runs) return true;
    if (this.left <= 0) return false;
    this.left -= dt;
    return true;
  }
}

/** One move of a particle, in patch coordinates, with the field's size there over `max`. */
export interface Segment { x0: number; y0: number; x1: number; y1: number; strength: number }

/**
 * The particles of a vector overlay. `setField` takes each new sample; `step` moves the
 * particles by the field, blended from the previous sample to the new one, and reports their
 * moves.
 */
export class VectorLayer {
  xs: Float64Array; ys: Float64Array; ages: Float64Array; lives: Float64Array;
  private from: Field | null = null;
  private to: Field | null = null;
  private blend = 1;
  /** How long a new sample takes to blend in: shorter when samples come quicker. */
  blendTime = BLEND;
  /** The size drawn at full speed: the `max` option, or the sample's largest. */
  max = 0;

  constructor(readonly options: Record<string, string>, count: number, private rand: () => number = Math.random) {
    this.xs = new Float64Array(count); this.ys = new Float64Array(count);
    this.ages = new Float64Array(count); this.lives = new Float64Array(count);
  }

  get count() { return this.xs.length; }

  setField(f: Field) {
    const same = this.to && this.to.pw === f.pw && this.to.ph === f.ph && this.to.minPx === f.minPx && this.to.maxPy === f.maxPy;
    // Blend from where the field is now (partway through a blend, that mix), not from the last
    // sample, so a quick run of samples doesn't jump.
    this.from = same && this.to ? this.current() : null;
    this.to = f;
    this.blend = this.from ? 0 : 1;
    const fixed = numberOption(this.options, "max", 0);
    this.max = fixed || maxMagnitude(f.u, f.v);
    if (!same) for (let i = 0; i < this.count; i++) this.respawn(i, true);
  }

  /** The field as drawn now. */
  current(): Field | null {
    const a = this.from, b = this.to;
    if (!b) return null;
    if (!a || this.blend >= 1) return b;
    const t = this.blend, n = b.pw * b.ph;
    const u = new Float32Array(n), v = new Float32Array(n);
    for (let i = 0; i < n; i++) {
      u[i] = a.u[i] + (b.u[i] - a.u[i]) * t;
      v[i] = a.v[i] + (b.v[i] - a.v[i]) * t;
      // A patch that gains or loses its value takes the value it has.
      if (Number.isNaN(u[i]) || Number.isNaN(v[i])) { u[i] = b.u[i]; v[i] = b.v[i]; }
    }
    return { ...b, u, v };
  }

  /** Ends a blend: the field is the new sample. */
  settle() { this.blend = 1; }

  /** Each particle's trail over the last `seconds`, as if it had come along the field, without moving it. */
  trails(seconds: number): Segment[] {
    const out: Segment[] = [];
    const f = this.current();
    const speed = numberOption(this.options, "speed", 6);
    if (!f || this.max <= 0) return out;
    for (let i = 0; i < this.count; i++) {
      const at = sampleField(f, this.xs[i], this.ys[i]);
      const strength = at ? Math.hypot(at[0], at[1]) / this.max : 0;
      if (!at || strength < 1e-6) continue;
      const t = Math.min(seconds, this.ages[i]);
      const x1 = this.xs[i], y1 = this.ys[i];
      out.push({ x0: x1 - (at[0] / this.max) * speed * t, y0: y1 - (at[1] / this.max) * speed * t, x1, y1, strength: Math.min(1, strength) });
    }
    return out;
  }

  private respawn(i: number, anyAge = false) {
    const f = this.to;
    if (!f) return;
    this.xs[i] = f.minPx - 0.5 + this.rand() * f.pw;
    this.ys[i] = f.maxPy + 0.5 - this.rand() * f.ph;
    this.lives[i] = 1 + this.rand() * 2;
    this.ages[i] = anyAge ? this.rand() * this.lives[i] : 0;
  }

  /** Moves the particles `dt` seconds on, and reports the moves. */
  step(dt: number): Segment[] {
    const out: Segment[] = [];
    const t = this.to;
    if (!t) return out;
    if (this.blend < 1) this.blend = Math.min(1, this.blend + dt / this.blendTime);
    const f = this.current()!;
    const speed = numberOption(this.options, "speed", 6);
    const max = this.max;
    for (let i = 0; i < this.count; i++) {
      this.ages[i] += dt;
      const at = max > 0 ? sampleField(f, this.xs[i], this.ys[i]) : null;
      const strength = at ? Math.hypot(at[0], at[1]) / max : 0;
      if (!at || this.ages[i] > this.lives[i] || strength < 1e-6) { this.respawn(i); continue; }
      const x0 = this.xs[i], y0 = this.ys[i];
      const x1 = x0 + (at[0] / max) * speed * dt, y1 = y0 + (at[1] / max) * speed * dt;
      this.xs[i] = x1; this.ys[i] = y1;
      out.push({ x0, y0, x1, y1, strength: Math.min(1, strength) });
    }
    return out;
  }
}

/** How many particles a world of `patches` gets with the `particles` option. */
export function particleCount(options: Record<string, string>, patches: number): number {
  return Math.max(1, Math.min(4000, Math.round(numberOption(options, "particles", 0.5) * patches)));
}

export interface OverlaySource {
  overlays: OverlayFrame | null;
  overlayVersion: number;
  subscribe(l: () => void): () => void;
}

/** The settings both views draw a vector overlay with, from its options. */
export interface VectorSettings {
  /** A CSS color for the streaks. */
  color: string;
  /** Patches a second at `max`. */
  speed: number;
  /** The size drawn at full speed, or 0 for the sample's largest. */
  max: number;
  /** Streaks per patch. */
  particles: number;
}

export function vectorSettings(options: Record<string, string>): VectorSettings {
  return {
    color: options.color || "white",
    speed: numberOption(options, "speed", 6),
    max: numberOption(options, "max", 0),
    particles: numberOption(options, "particles", 0.5),
  };
}

/**
 * The vector overlays a sample says to draw, with their fields: those without an error whose
 * `show` reporter didn't report false. The 2D view and the 3D view both ask this, so an
 * overlay is on in one exactly when it is on in the other.
 */
export function shownVectors(o: OverlayFrame | null): { d: OverlayDesc; cols: Float32Array<ArrayBuffer>[] }[] {
  if (!o) return [];
  return o.overlays
    .map((d, i) => ({ d, cols: o.columns[i] }))
    .filter(({ d, cols }) => d.kind === "vector" && !d.error && d.shown !== false && cols?.length === 2);
}

/** How long the streaks take to fade out when an overlay stops being shown, in seconds. */
export const FADE_OUT = 0.3;

/**
 * How much of what is drawn to erase in a frame of `dt` seconds, so that it is down to a
 * hundredth after `seconds`.
 */
export function fadeErase(dt: number, seconds: number): number {
  return 1 - Math.pow(0.01, dt / seconds);
}

/** What a view does on an animation frame, and whether it asks for another. */
export type OverlayStep =
  /** Nothing is shown: remove what is drawn. */
  | { draw: "clear"; again: false }
  /** The overlays stopped being shown: what is drawn fades, `left` of it (1 to 0) still there. */
  | { draw: "fade"; dt: number; left: number; again: true }
  /** The model is stopped: leave what is drawn. */
  | { draw: "hold"; again: false }
  /** The model is stopped and the field is new: a still picture of it. */
  | { draw: "still"; again: false }
  /** Reduced motion: still arrows. */
  | { draw: "arrows"; again: false }
  /** The particles move `dt` seconds on. */
  | { draw: "move"; dt: number; again: true };

/**
 * The particles of a model's vector overlays and when they move, apart from how a view draws
 * them, so the 2D view and the 3D view show the same thing. `step` takes the source's newest
 * sample (which overlays are shown, with which settings and field) and says what to draw.
 */
export class OverlayMotion {
  readonly layers = new Map<string, VectorLayer>();
  private seen = -1;
  private last = 0;
  /** When the last sample came, and its ticks. */
  private sampledAt = 0;
  private lastTicks: number | null = null;
  /** A still picture of the field is due (a sample while stopped that didn't advance the ticks). */
  private still = false;
  /** Seconds of fade-out left after the last shown overlay went. */
  private fadeLeft = 0;
  private gate: MotionGate;

  constructor(running: boolean, private rand: () => number = Math.random) {
    this.gate = new MotionGate(running);
  }

  /** The model is running, or not, as of `now` (milliseconds). */
  setRunning(runs: boolean, now: number) { this.gate.setRunning(runs, now); }

  /** Starts the time between frames again (after the drawing was cleared). */
  restart() { this.last = 0; }

  private take(source: OverlaySource, now: number) {
    if (this.seen === source.overlayVersion) return;
    this.seen = source.overlayVersion;
    const o = source.overlays;
    if (!o) {
      // The model is gone or declares no overlays any more: nothing to fade from.
      this.layers.clear(); this.fadeLeft = 0; this.sampledAt = 0; this.lastTicks = null;
      return;
    }
    // Blend a sample in over the time since the last one, so quick ticks aren't drawn late.
    const gap = this.sampledAt ? (now - this.sampledAt) / 1000 : BLEND;
    this.sampledAt = now;
    const advanced = o.ticks !== null && this.lastTicks !== null && o.ticks > this.lastTicks;
    this.lastTicks = o.ticks;
    const draw = this.gate.sampled(now, advanced);
    this.still = draw === "still";
    const had = this.layers.size;
    const names = new Set<string>();
    let made = false;
    for (const { d, cols } of shownVectors(o)) {
      names.add(d.name);
      let layer = this.layers.get(d.name);
      const count = particleCount(d.options, o.pw * o.ph);
      if (!layer || layer.count !== count || JSON.stringify(layer.options) !== JSON.stringify(d.options)) {
        layer = new VectorLayer(d.options, count, this.rand);
        this.layers.set(d.name, layer);
        made = true;
      }
      layer.blendTime = Math.min(BLEND, Math.max(0.05, gap));
      layer.setField({ minPx: o.minPx, maxPy: o.maxPy, pw: o.pw, ph: o.ph, u: cols[0], v: cols[1] });
    }
    for (const k of [...this.layers.keys()]) if (!names.has(k)) this.layers.delete(k);
    // An overlay that comes (back) while the particles hold still has nothing drawn yet, or
    // streaks part way through fading: draw it still rather than leave that.
    if (made && draw === "keep") this.still = true;
    if (this.still) for (const l of this.layers.values()) l.settle();
    // The last shown overlay went (its `show` turned false): what is drawn fades out quickly.
    if (this.layers.size > 0) this.fadeLeft = 0;
    else if (had > 0) this.fadeLeft = FADE_OUT;
  }

  /** What to draw at `now` (milliseconds, as animation frames give them). */
  step(source: OverlaySource, now: number, reduced = false): OverlayStep {
    this.take(source, now);
    const dt = this.last ? Math.min(0.1, (now - this.last) / 1000) : 1 / 60;
    if (!source.overlays || this.layers.size === 0) {
      if (this.fadeLeft > 0 && !reduced) {
        this.last = now;
        this.fadeLeft = Math.max(0, this.fadeLeft - dt);
        if (this.fadeLeft > 0) return { draw: "fade", dt, left: this.fadeLeft / FADE_OUT, again: true };
      }
      this.fadeLeft = 0; this.last = 0;
      return { draw: "clear", again: false };
    }
    if (reduced) {
      for (const l of this.layers.values()) l.step(BLEND);
      return { draw: "arrows", again: false };
    }
    if (!this.gate.move(dt)) {
      // Stopped: the streaks stay as they are, or show the new field still (after setup).
      const still = this.still;
      this.still = false; this.last = 0;
      return { draw: still ? "still" : "hold", again: false };
    }
    this.still = false; this.last = now;
    return { draw: "move", dt, again: true };
  }
}

/**
 * Draws a model's vector overlays into `canvas`, which lies over the view's canvas at the same
 * size. Runs on animation frames while a vector overlay is shown and the particles may move
 * (`MotionGate`), so the streaks move only as the model does; `onRunning` tells it at once when
 * the model starts or stops. When the overlays stop being shown (their `show` reporters report
 * false), the streaks fade out in `FADE_OUT` seconds. With reduced motion, draws still arrows
 * when a sample comes instead. Returns a cleanup.
 */
export function bindOverlayCanvas(canvas: HTMLCanvasElement, source: OverlaySource, size: () => { width: number; height: number } | null,
  running: () => boolean = () => true, onRunning?: (l: () => void) => () => void): () => void {
  const ctx = canvas.getContext("2d");
  const motion = new OverlayMotion(running());
  const layers = motion.layers;
  let raf = 0;
  const reduced = typeof matchMedia === "function" ? matchMedia("(prefers-reduced-motion: reduce)") : null;

  const fit = () => {
    const s = size();
    if (s && (canvas.width !== s.width || canvas.height !== s.height)) { canvas.width = s.width; canvas.height = s.height; }
  };
  const toPixels = (o: OverlayFrame) => {
    const sx = canvas.width / o.pw, sy = canvas.height / o.ph;
    return { sx, sy, px: (x: number) => (x - (o.minPx - 0.5)) * sx, py: (y: number) => (o.maxPy + 0.5 - y) * sy };
  };
  const drawArrows = () => {
    if (!ctx) return;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    const o = source.overlays;
    if (!o) return;
    const { sx, sy, px, py } = toPixels(o);
    for (const { d } of shownVectors(o)) {
      const layer = layers.get(d.name);
      const f = layer?.current();
      if (!layer || !f || layer.max <= 0) continue;
      const every = Math.max(1, Math.round(Math.max(o.pw, o.ph) / 20));
      const len = every * 0.45;
      ctx.strokeStyle = vectorSettings(d.options).color;
      ctx.lineWidth = Math.max(1, Math.min(sx, sy) * 0.12);
      ctx.beginPath();
      for (let r = Math.floor(every / 2); r < o.ph; r += every) {
        for (let c = Math.floor(every / 2); c < o.pw; c += every) {
          const x = o.minPx + c, y = o.maxPy - r;
          const at = sampleField(f, x, y);
          if (!at) continue;
          const m = Math.hypot(at[0], at[1]) / layer.max;
          if (m < 0.02) continue;
          const ux = at[0] / Math.hypot(at[0], at[1]), uy = at[1] / Math.hypot(at[0], at[1]);
          const l = len * Math.min(1, 0.3 + m);
          const x0 = px(x - ux * l), y0 = py(y - uy * l), x1 = px(x + ux * l), y1 = py(y + uy * l);
          ctx.moveTo(x0, y0); ctx.lineTo(x1, y1);
          const hx = (x0 - x1) * 0.35, hy = (y0 - y1) * 0.35;
          ctx.moveTo(x1, y1); ctx.lineTo(x1 + hx - hy * 0.5, y1 + hy + hx * 0.5);
          ctx.moveTo(x1, y1); ctx.lineTo(x1 + hx + hy * 0.5, y1 + hy - hx * 0.5);
        }
      }
      ctx.stroke();
    }
  };
  /** Draws an overlay's moves, brighter where the field is stronger. */
  const strokeSegments = (o: OverlayFrame, layer: VectorLayer, segs: Segment[], alpha: number) => {
    if (!ctx) return;
    const { sx, sy, px, py } = toPixels(o);
    ctx.lineWidth = Math.max(1, Math.min(sx, sy) * 0.14);
    ctx.lineCap = "round";
    ctx.strokeStyle = vectorSettings(layer.options).color;
    // Four strengths, a path each, so a few thousand moves are four strokes.
    for (let b = 0; b < 4; b++) {
      ctx.globalAlpha = alpha * (0.3 + 0.7 * ((b + 1) / 4));
      ctx.beginPath();
      for (const s of segs) {
        if (Math.min(3, Math.floor(s.strength * 4)) !== b) continue;
        ctx.moveTo(px(s.x0), py(s.y0)); ctx.lineTo(px(s.x1), py(s.y1));
      }
      ctx.stroke();
    }
    ctx.globalAlpha = 1;
  };
  /** Fades what is drawn: down to a hundredth after `seconds`. */
  const erase = (dt: number, seconds: number) => {
    if (!ctx) return;
    ctx.globalCompositeOperation = "destination-out";
    ctx.fillStyle = `rgba(0,0,0,${fadeErase(dt, seconds)})`;
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.globalCompositeOperation = "source-over";
  };
  const frame = (now: number) => {
    raf = 0;
    if (!ctx) return;
    motion.setRunning(running(), now);
    fit();
    const step = motion.step(source, now, !!reduced?.matches);
    const o = source.overlays;
    if (step.draw === "clear" || !o) ctx.clearRect(0, 0, canvas.width, canvas.height);
    else if (step.draw === "fade") erase(step.dt, FADE_OUT);
    else if (step.draw === "arrows") drawArrows();
    else if (step.draw === "still") {
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      for (const layer of layers.values()) strokeSegments(o, layer, layer.trails(0.25), 0.6);
    } else if (step.draw === "move") {
      // Fade the trails: what was drawn a second ago is down to a hundredth.
      erase(step.dt, 1);
      for (const layer of layers.values()) strokeSegments(o, layer, layer.step(step.dt), 1);
    }
    if (step.again) raf = requestAnimationFrame(frame);
  };
  const schedule = () => { if (!raf) raf = requestAnimationFrame(frame); };
  const off = source.subscribe(schedule);
  const offRunning = onRunning?.(() => { motion.setRunning(running(), performance.now()); schedule(); });
  const onMotion = () => { motion.restart(); ctx?.clearRect(0, 0, canvas.width, canvas.height); schedule(); };
  reduced?.addEventListener?.("change", onMotion);
  schedule();
  return () => { off(); offRunning?.(); reduced?.removeEventListener?.("change", onMotion); if (raf) cancelAnimationFrame(raf); };
}

/** One overlay's streaks for a view that draws them itself (the 3D view). */
export interface Streaks { name: string; color: string; segments: Segment[] }

/** How long a streak a 3D view draws behind each particle is, in seconds of its travel. */
export const STREAK = 0.3;

/**
 * Something that draws streaks given in patch coordinates: `draw` replaces what is drawn with
 * these at this opacity (0 to 1); `fade` keeps what is drawn, at this opacity (0 removes it).
 */
export interface StreakSink {
  draw(o: OverlayFrame, streaks: Streaks[], opacity: number): void;
  fade(opacity: number): void;
}

/**
 * Drives a model's vector overlays for a view that draws the streaks itself, as the 3D view
 * does over its terrain: the same samples, `show` reporters, settings and motion as
 * `bindOverlayCanvas` (both go through `OverlayMotion`). Where the canvas keeps what it drew
 * and fades it, here each frame draws every particle's streak over its last `STREAK` seconds.
 * Returns a cleanup.
 */
export function bindOverlayStreaks(sink: StreakSink, source: OverlaySource, running: () => boolean = () => true,
  onRunning?: (l: () => void) => () => void): () => void {
  const motion = new OverlayMotion(running());
  let raf = 0;
  const reduced = typeof matchMedia === "function" ? matchMedia("(prefers-reduced-motion: reduce)") : null;
  const streaks = (seconds: number): Streaks[] =>
    [...motion.layers].map(([name, layer]) => ({ name, color: vectorSettings(layer.options).color, segments: layer.trails(seconds) }));
  const frame = (now: number) => {
    raf = 0;
    motion.setRunning(running(), now);
    const step = motion.step(source, now, !!reduced?.matches);
    const o = source.overlays;
    if (step.draw === "clear" || !o) sink.fade(0);
    else if (step.draw === "fade") sink.fade(step.left);
    else if (step.draw === "still" || step.draw === "arrows") sink.draw(o, streaks(0.25), 0.6);
    else if (step.draw === "move") {
      for (const layer of motion.layers.values()) layer.step(step.dt);
      sink.draw(o, streaks(STREAK), 1);
    }
    if (step.again) raf = requestAnimationFrame(frame);
  };
  const schedule = () => { if (!raf) raf = requestAnimationFrame(frame); };
  const off = source.subscribe(schedule);
  const offRunning = onRunning?.(() => { motion.setRunning(running(), performance.now()); schedule(); });
  const onMotion = () => { motion.restart(); schedule(); };
  reduced?.addEventListener?.("change", onMotion);
  schedule();
  return () => { off(); offRunning?.(); reduced?.removeEventListener?.("change", onMotion); if (raf) cancelAnimationFrame(raf); sink.fade(0); };
}
