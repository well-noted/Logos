// The 3D conversation view's drawing (docs/view3d-points.md): each turn a bubble, a thread through consecutive turns, a ring at the center
// of each speaker's last five shown turns, cones for the model's named places, a ruler from the newest turn to the one before. Two ways
// to stand the turns: "Meaning over time" (two meaning axes on the floor, turns rising) and "Meaning space" (three meaning axes).
// three.js comes from the app's own bundle, never a CDN. Loaded on first use. Everything here is display: the places are the model's
// own numbers scaled by one factor, and the ruler's number is the model's, never a distance measured on the screen.

import * as THREE from "three";
import { SceneCore, webgl2Supported } from "./core";
import { TIME_HEIGHT, timeHeight, type Fit, type Turns } from "./pointslogic";

export interface PointsColors { background: string; plane: string; accent: string; dark: boolean }

export interface MarkerDraw { label: string; x: number; y: number; z: number; trail: { x: number; y: number; z: number; turn: number }[] }

export interface PointsBuild {
  turns: Turns;
  /** Turn numbers from 1: the first and last shown. */
  first: number;
  last: number;
  /** The most turns the model has taken, and how many are kept (0 for all): they set how high a turn stands. */
  now: number;
  keep: number;
  space: boolean;
  fit: Fit;
  /** One `#rrggbb` per speaker, indexed through `groupIndex`. */
  colors: readonly string[];
  groupIndex: (turn: number) => number;
  centers: { group: string; x: number; y: number; z: number; turns: number[] }[];
  markers: MarkerDraw[];
  bars: boolean;
  theme: PointsColors;
  half: number;
}

/** A thing the panel writes a label for; the scene says where it stands on the screen. */
export interface Anchor { id: string; x: number; y: number; z: number }

type Rgb = [number, number, number];
function rgb(hex: string): Rgb {
  const n = parseInt(hex.replace("#", "").padEnd(6, "0").slice(0, 6), 16);
  return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}
const mix = (a: Rgb, b: Rgb, t: number): Rgb => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
const BUBBLE = 0.5;
const NEWEST = 1.0;
const HOVER = 1.5;

export class PointsScene {
  private core: SceneCore;
  private extra: THREE.Object3D[] = [];
  private disposables: { dispose(): void }[] = [];
  private bubbles: THREE.InstancedMesh | null = null;
  private spots: { x: number; y: number; z: number; turn: number }[] = [];
  private anchors: Anchor[] = [];
  private hover = -1;
  private half = 11.2;
  private cam = { theta: 0.75, phi: 1.2, dist: 70, tx: 0, ty: 13, tz: 0 };
  private get renderer() { return this.core.renderer; }
  private get scene() { return this.core.scene; }
  private get camera() { return this.core.camera; }
  /** Called after each drawn frame (the panel moves its labels then). */
  get onDraw() { return this.core.onDraw; }
  set onDraw(f: (() => void) | null) { this.core.onDraw = f; }

  constructor(private host: HTMLElement) {
    this.core = new SceneCore(host, { fov: 40, near: 0.1, far: 600, touchNone: true });
    this.core.start();
  }

  static supported(): boolean {
    return webgl2Supported();
  }

  private clear(): void {
    for (const o of this.extra) this.scene.remove(o);
    for (const d of this.disposables) d.dispose();
    this.extra = [];
    this.disposables = [];
    this.bubbles = null;
    this.spots = [];
    this.anchors = [];
  }

  private lines(pos: number[], color: string, opacity: number): void {
    if (!pos.length) return;
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(Float32Array.from(pos), 3));
    const m = new THREE.LineBasicMaterial({ color, transparent: true, opacity });
    const l = new THREE.LineSegments(g, m);
    l.frustumCulled = false;
    this.scene.add(l);
    this.extra.push(l);
    this.disposables.push(g, m);
  }

  private quads(pos: number[], color: string, opacity: number): void {
    if (!pos.length) return;
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(Float32Array.from(pos), 3));
    const idx: number[] = [];
    for (let q = 0; q < pos.length / 12; q++) idx.push(q * 4, q * 4 + 1, q * 4 + 2, q * 4, q * 4 + 2, q * 4 + 3);
    g.setIndex(new THREE.BufferAttribute(Uint32Array.from(idx), 1));
    const m = new THREE.MeshBasicMaterial({ color, transparent: true, opacity, side: THREE.DoubleSide, depthWrite: false });
    const mesh = new THREE.Mesh(g, m);
    mesh.frustumCulled = false;
    this.scene.add(mesh);
    this.extra.push(mesh);
    this.disposables.push(g, m);
  }

  /** Where a turn stands in the scene. */
  private place(p: PointsBuild, i: number): { x: number; y: number; z: number } {
    const t = p.turns, f = p.fit;
    const X = (t.x[i] - f.cx) * f.scale, Z = -(t.y[i] - f.cy) * f.scale;
    const Y = p.space && t.z ? TIME_HEIGHT / 2 + (t.z[i] - f.cz) * f.scale : timeHeight(i + 1, p.now, p.keep);
    return { x: Number.isFinite(X) ? X : 0, y: Number.isFinite(Y) ? Y : 0, z: Number.isFinite(Z) ? Z : 0 };
  }

  build(p: PointsBuild): void {
    this.clear();
    this.half = p.half;
    const h = p.half, bg = rgb(p.theme.background);
    this.scene.background = new THREE.Color(p.theme.background);
    // The floor, its edge and a faint grid.
    const grid: number[] = [];
    for (let k = -2; k <= 2; k++) { const v = (k * h) / 2; grid.push(-h, 0, v, h, 0, v, v, 0, -h, v, 0, h); }
    this.lines(grid, p.theme.plane, 0.28);
    this.quads([-h, 0, -h, h, 0, -h, h, 0, h, -h, 0, h], p.theme.plane, p.theme.dark ? 0.07 : 0.09);
    // The back wall of the time view, and the bars of the measure on it.
    if (!p.space) {
      this.quads([-h, 0, -h, h, 0, -h, h, TIME_HEIGHT, -h, -h, TIME_HEIGHT, -h], p.theme.plane, p.theme.dark ? 0.05 : 0.06);
      this.lines([-h, 0, -h, -h, TIME_HEIGHT, -h, h, 0, -h, h, TIME_HEIGHT, -h], p.theme.plane, 0.35);
      if (p.bars && p.turns.measure) {
        let max = 0;
        for (let i = p.first - 1; i < p.last; i++) if (Number.isFinite(p.turns.measure[i])) max = Math.max(max, Math.abs(p.turns.measure[i]));
        const quads: number[] = [];
        if (max > 0) {
          for (let i = p.first - 1; i < p.last; i++) {
            const v = p.turns.measure[i];
            if (!Number.isFinite(v) || i === 0) continue;
            const y = timeHeight(i + 1, p.now, p.keep), w = (Math.abs(v) / max) * h, hh = 0.16;
            quads.push(-h, y - hh, -h + 0.01, -h + w, y - hh, -h + 0.01, -h + w, y + hh, -h + 0.01, -h, y + hh, -h + 0.01);
          }
        }
        this.quads(quads, p.theme.accent, 0.7);
      }
    }
    // The turns.
    const shown: number[] = [];
    for (let i = p.first - 1; i < p.last; i++) {
      const q = this.place(p, i);
      if (Number.isFinite(p.turns.x[i]) && Number.isFinite(p.turns.y[i])) { shown.push(i); this.spots.push({ ...q, turn: i + 1 }); }
    }
    const sphere = new THREE.SphereGeometry(1, 12, 8);
    const mat = new THREE.MeshBasicMaterial({});
    const mesh = new THREE.InstancedMesh(sphere, mat, Math.max(1, shown.length));
    mesh.frustumCulled = false;
    mesh.count = shown.length;
    const c = new THREE.Color();
    const span = Math.max(1, p.last - p.first);
    shown.forEach((i, k) => {
      const newest = i + 1 === p.last;
      const base = rgb(p.colors[p.groupIndex(i + 1)] ?? p.theme.accent);
      const age = (i + 1 - p.first) / span;
      const m = mix(base, bg, newest ? 0 : 0.7 * (1 - Math.pow(age, 1.2)));
      c.setRGB(m[0], m[1], m[2], THREE.SRGBColorSpace);
      mesh.setColorAt(k, c);
      this.setMatrix(mesh, k, newest ? NEWEST : BUBBLE);
    });
    mesh.instanceMatrix.needsUpdate = true;
    if (mesh.instanceColor) mesh.instanceColor.needsUpdate = true;
    this.scene.add(mesh);
    this.bubbles = mesh;
    this.extra.push(mesh);
    this.disposables.push(sphere, mat);
    // The thread through consecutive turns, and the lines down to the floor in the time view.
    const thread: number[] = [], stems: number[] = [];
    for (let k = 1; k < shown.length; k++) {
      const a = this.spots[k - 1], b = this.spots[k];
      if (shown[k] === shown[k - 1] + 1) thread.push(a.x, a.y, a.z, b.x, b.y, b.z);
    }
    for (const s of this.spots) stems.push(s.x, 0, s.z, s.x, s.y, s.z);
    this.lines(thread, p.theme.dark ? "#cfd8e6" : "#3a4558", 0.5);
    this.lines(stems, p.theme.plane, 0.12);
    // The ring at the center of each speaker's last five shown turns.
    p.centers.forEach((cn) => {
      const f = p.fit, X = (cn.x - f.cx) * f.scale, Z = -(cn.y - f.cy) * f.scale;
      const newest = cn.turns[cn.turns.length - 1] - 1;
      const Y = p.space && p.turns.z ? TIME_HEIGHT / 2 + (cn.z - f.cz) * f.scale : timeHeight(newest + 1, p.now, p.keep);
      const pos: number[] = [];
      const seg = 28, r = 0.95;
      for (let k = 0; k < seg; k++) {
        const a0 = (k / seg) * Math.PI * 2, a1 = ((k + 1) / seg) * Math.PI * 2;
        pos.push(X + Math.cos(a0) * r, Y, Z + Math.sin(a0) * r, X + Math.cos(a1) * r, Y, Z + Math.sin(a1) * r);
      }
      const gi = p.groupIndex(cn.turns[cn.turns.length - 1]);
      this.lines(pos, p.colors[gi] ?? p.theme.accent, 0.95);
      this.anchors.push({ id: `center:${cn.group}`, x: X, y: Y - 1.3, z: Z });
    });
    // The model's named places: a cone and a dashed trail.
    p.markers.forEach((mk, k) => {
      const f = p.fit;
      const at = (m: { x: number; y: number; z: number }, turn: number) => ({
        x: (m.x - f.cx) * f.scale, z: -(m.y - f.cy) * f.scale,
        y: p.space && p.turns.z ? TIME_HEIGHT / 2 + (m.z - f.cz) * f.scale : timeHeight(turn, p.now, p.keep),
      });
      const tip = at(mk, p.last);
      this.cone(tip.x, tip.y, tip.z, p.theme.accent);
      const trail: number[] = [];
      for (let j = 1; j < mk.trail.length; j++) {
        if (j % 2) continue;
        const a = at(mk.trail[j - 1], mk.trail[j - 1].turn), b = at(mk.trail[j], mk.trail[j].turn);
        trail.push(a.x, a.y, a.z, b.x, b.y, b.z);
      }
      this.lines(trail, p.theme.accent, 0.8);
      this.anchors.push({ id: `marker:${k}`, x: tip.x, y: tip.y + 1.4, z: tip.z });
    });
    // The ruler from the newest turn to the turn before it.
    if (shown.length >= 2 && shown[shown.length - 1] === shown[shown.length - 2] + 1) {
      const a = this.spots[shown.length - 2], b = this.spots[shown.length - 1];
      this.lines([a.x, a.y, a.z, b.x, b.y, b.z], p.theme.dark ? "#ffffff" : "#000000", 1);
      this.anchors.push({ id: "ruler", x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 + 0.4, z: (a.z + b.z) / 2 });
    }
    if (shown.length) { const b = this.spots[shown.length - 1]; this.anchors.push({ id: "newest", x: b.x, y: b.y + 1.2, z: b.z }); }
    // Axis names.
    this.anchors.push({ id: "axis-x", x: h, y: 0, z: h }, { id: "axis-y", x: -h, y: 0, z: -h });
    this.anchors.push(p.space ? { id: "axis-z", x: -h, y: TIME_HEIGHT, z: h } : { id: "axis-t", x: -h, y: TIME_HEIGHT, z: -h });
    this.hover = -1;
    this.requestRender();
  }

  /** A small cone standing on its tip's place: eight sides, point up. */
  private cone(x: number, y: number, z: number, color: string): void {
    const sides = 8, r = 0.5, hgt = 1.2;
    const pos: number[] = [x, y + hgt * 0.5, z], base: number[] = [];
    for (let k = 0; k < sides; k++) { const a = (k / sides) * Math.PI * 2; pos.push(x + Math.cos(a) * r, y - hgt * 0.5, z + Math.sin(a) * r); }
    for (let k = 0; k < sides; k++) base.push(0, 1 + k, 1 + ((k + 1) % sides));
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(Float32Array.from(pos), 3));
    g.setIndex(new THREE.BufferAttribute(Uint16Array.from(base), 1));
    const m = new THREE.MeshBasicMaterial({ color, side: THREE.DoubleSide });
    const mesh = new THREE.Mesh(g, m);
    mesh.frustumCulled = false;
    this.scene.add(mesh);
    this.extra.push(mesh);
    this.disposables.push(g, m);
  }

  private setMatrix(mesh: THREE.InstancedMesh, k: number, size: number): void {
    const a = mesh.instanceMatrix.array, o = k * 16, s = this.spots[k];
    a.fill(0, o, o + 16);
    a[o] = size; a[o + 5] = size; a[o + 10] = size; a[o + 15] = 1;
    a[o + 12] = s.x; a[o + 13] = s.y; a[o + 14] = s.z;
  }

  /** Lights one turn (by number from 1), or none with 0. */
  setHover(turn: number): void {
    if (!this.bubbles) return;
    const idx = turn > 0 ? this.spots.findIndex((s) => s.turn === turn) : -1;
    if (idx === this.hover) return;
    const last = this.spots.length - 1;
    const size = (k: number) => (k === last ? NEWEST : BUBBLE);
    if (this.hover >= 0) this.setMatrix(this.bubbles, this.hover, size(this.hover));
    if (idx >= 0) this.setMatrix(this.bubbles, idx, HOVER);
    this.hover = idx;
    this.bubbles.instanceMatrix.needsUpdate = true;
    this.requestRender();
  }

  // ------------------------------------------------------------------------------------------------ the camera

  private eye(): [number, number, number] {
    const c = this.cam, sp = Math.sin(c.phi);
    return [c.tx + c.dist * sp * Math.sin(c.theta), c.ty + c.dist * Math.cos(c.phi), c.tz + c.dist * sp * Math.cos(c.theta)];
  }

  private placeCamera(): void {
    const e = this.eye();
    this.camera.position.set(e[0], e[1], e[2]);
    this.camera.lookAt(this.cam.tx, this.cam.ty, this.cam.tz);
    this.requestRender();
  }

  reset(): void {
    this.cam = { theta: 0.75, phi: 1.2, dist: Math.max(60, this.half * 5), tx: 0, ty: TIME_HEIGHT / 2, tz: 0 };
    this.placeCamera();
  }

  orbit(dTheta: number, dPhi: number): void {
    this.cam.theta += dTheta;
    this.cam.phi = Math.min(Math.PI - 0.05, Math.max(0.05, this.cam.phi + dPhi));
    this.placeCamera();
  }

  zoom(factor: number): void {
    this.cam.dist = Math.min(300, Math.max(8, this.cam.dist * factor));
    this.placeCamera();
  }

  /** Moves the target across the screen: `dx` and `dy` are fractions of the view's height. */
  pan(dx: number, dy: number): void {
    const c = this.cam, k = c.dist * Math.tan((20 * Math.PI) / 180) * 2;
    const right: [number, number, number] = [Math.cos(c.theta), 0, -Math.sin(c.theta)];
    const up: [number, number, number] = [-Math.cos(c.phi) * Math.sin(c.theta), Math.sin(c.phi), -Math.cos(c.phi) * Math.cos(c.theta)];
    c.tx += (-right[0] * dx + up[0] * dy) * k;
    c.ty += (-right[1] * dx + up[1] * dy) * k;
    c.tz += (-right[2] * dx + up[2] * dy) * k;
    this.placeCamera();
  }

  private screen(x: number, y: number, z: number): { x: number; y: number; depth: number } | null {
    const c = this.cam, e = this.eye();
    let fx = c.tx - e[0], fy = c.ty - e[1], fz = c.tz - e[2];
    const fl = Math.hypot(fx, fy, fz) || 1;
    fx /= fl; fy /= fl; fz /= fl;
    let rx = -fz, rz = fx;
    const rl = Math.hypot(rx, rz) || 1;
    rx /= rl; rz /= rl;
    const ux = -rz * fy, uy = rz * fx - rx * fz, uz = rx * fy;
    const vx = x - e[0], vy = y - e[1], vz = z - e[2];
    const depth = vx * fx + vy * fy + vz * fz;
    if (depth <= 0.1) return null;
    const px = vx * rx + vz * rz, py = vx * ux + vy * uy + vz * uz;
    const th = Math.tan((40 * Math.PI) / 360), w = this.host.clientWidth, hh = this.host.clientHeight;
    return { x: (0.5 + px / depth / (th * (w / hh)) / 2) * w, y: (0.5 - py / depth / th / 2) * hh, depth };
  }

  /** The turn (number from 1) nearest a point of the view (client coordinates) within a few pixels, or 0 when none is near. The nearer turn wins a tie. */
  pick(clientX: number, clientY: number): number {
    const r = this.renderer.domElement.getBoundingClientRect();
    const mx = clientX - r.left, my = clientY - r.top;
    let best = 0, bestScore = Infinity;
    for (const s of this.spots) {
      const p = this.screen(s.x, s.y, s.z);
      if (!p) continue;
      const reach = Math.max(10, (BUBBLE * 1.2 * this.host.clientHeight) / (p.depth * 0.7) + 4);
      const d = Math.hypot(p.x - mx, p.y - my);
      const score = d - 0.001 * (1000 - p.depth);
      if (d <= reach && score < bestScore) { bestScore = score; best = s.turn; }
    }
    return best;
  }

  /** Where each anchor stands in the view (pixels), or null when it is behind the camera. */
  labelSpots(): { id: string; x: number; y: number }[] {
    const out: { id: string; x: number; y: number }[] = [];
    for (const a of this.anchors) {
      const s = this.screen(a.x, a.y, a.z);
      if (s) out.push({ id: a.id, x: s.x, y: s.y });
    }
    return out;
  }

  /** Whether each anchor id is on the screen, for the panel to hide labels of what is not drawn. */
  anchorIds(): string[] { return this.anchors.map((a) => a.id); }

  requestRender(): void {
    this.core.requestRender();
  }

  info(): { webgl2: boolean; triangles: number } {
    return this.core.info();
  }

  dispose(): void {
    this.core.dispose(() => {
      this.clear();
    });
  }
}
