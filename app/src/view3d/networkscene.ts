// The 3D network view's drawing (docs/view3d-network.md): one translucent floor per layer, a node in the same place on every floor,
// arcs between linked nodes, a column through a node. three.js comes from the app's own bundle, never a CDN. Loaded on first use.
//
// What costs time is built once and kept: the arcs of a floor are one mesh (positions, colors and the two ends of each arc), the
// nodes of a floor are one instanced mesh. Hover and focus change a uniform and a handful of instance matrices, never the geometry,
// so moving the pointer over 10,000 arcs does not rebuild them. The camera is the view's own (drag to turn, wheel or pinch to
// zoom, two fingers or Shift to move, the keys of the panel), so touch and keyboard need nothing from a library.

import * as THREE from "three";
import { SceneCore, webgl2Supported } from "./core";
import { LIFT_TOP, maxFinite, nodeRadius, type Network, type Places } from "./networklogic";

export interface NetColors {
  background: string;
  /** The floors' plane and the columns. */
  plane: string;
  accent: string;
  dark: boolean;
}

export interface BuildParams {
  net: Network;
  places: Places;
  /** Links drawn on each floor, the heaviest first. */
  topN: number;
  colors: NetColors;
  /** One `#rrggbb` per floor. */
  floorColors: readonly string[];
  /** Half of a floor's width, in scene units. */
  half: number;
  /** The lifted view: how high each node stands (scene units). The layers share one ground plane and the arcs run between the lifted nodes. */
  lift?: Float64Array | null;
}

export interface LayoutParams {
  /** The height of each floor in the scene. */
  y: readonly number[];
  visible: readonly boolean[];
  /** Every node's column (a line through all the floors shown). */
  columns: boolean;
  /** The floors lie on one plane, so they have no columns and no labels of their own. */
  project: boolean;
}

const SEG_MAX = 12;
const SEG_MIN = 3;
/** Triangles the arcs may use in all; with more links the arcs get fewer pieces (a straighter curve), so a big network still turns smoothly. */
const ARC_TRIANGLES = 240000;
const SIDES = 4;
const FOCUS_SCALE = 1.6;
const DIM = 0.05;

type Rgb = [number, number, number];
function rgb(hex: string): Rgb {
  const n = parseInt(hex.replace("#", "").padEnd(6, "0").slice(0, 6), 16);
  return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}
const mix = (a: Rgb, b: Rgb, t: number): Rgb => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];

const VERTEX = `
attribute vec4 color4;
attribute vec2 ends;
uniform float uFocus;
uniform float uDim;
varying vec4 vColor;
void main() {
  float touches = (uFocus < 0.0 || ends.x == uFocus || ends.y == uFocus) ? 1.0 : uDim;
  vColor = vec4(color4.rgb, color4.a * touches);
  gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
}`;
const FRAGMENT = `
varying vec4 vColor;
void main() { gl_FragColor = vColor; }`;

interface FloorDraw {
  group: THREE.Group;
  nodes: THREE.InstancedMesh;
  links: THREE.Mesh | null;
}

export class NetworkScene {
  private core: SceneCore;
  private floors: FloorDraw[] = [];
  private extra: THREE.Object3D[] = [];
  private disposables: { dispose(): void }[] = [];
  private linkMaterial = new THREE.ShaderMaterial({ vertexShader: VERTEX, fragmentShader: FRAGMENT, uniforms: { uFocus: { value: -1 }, uDim: { value: DIM } }, transparent: true, depthWrite: false, side: THREE.DoubleSide });
  private seg = SEG_MAX;
  private focus = -1;
  private net: Network | null = null;
  private places: Places | null = null;
  private radii = new Float64Array(0);
  private lift: Float64Array | null = null;
  private half = 11.2;
  private lay: LayoutParams | null = null;
  private colors: NetColors = { background: "#000000", plane: "#888888", accent: "#6aaeea", dark: true };
  private focusColumn: THREE.LineSegments | null = null;
  private allColumns: THREE.LineSegments | null = null;
  /** The camera: where it looks from (angles round the target), how far, and what it looks at. */
  private cam = { theta: 0.75, phi: 1.3, dist: 80, tx: 0, ty: 0, tz: 0 };
  private get renderer() { return this.core.renderer; }
  private get scene() { return this.core.scene; }
  private get camera() { return this.core.camera; }
  /** Called after each drawn frame (the panel moves its labels then). */
  get onDraw() { return this.core.onDraw; }
  set onDraw(f: (() => void) | null) { this.core.onDraw = f; }

  constructor(private host: HTMLElement) {
    this.core = new SceneCore(host, { fov: 40, near: 0.1, far: 600, touchNone: true, timing: true });
    this.core.start();
  }

  /** Whether this WebView can draw at all (WebGL2 is what three.js needs). */
  static supported(): boolean {
    return webgl2Supported();
  }

  // ------------------------------------------------------------------------------------------------ building

  private clear(): void {
    for (const f of this.floors) { this.scene.remove(f.group); f.nodes.dispose(); }
    for (const c of [this.allColumns, this.focusColumn]) if (c) { this.scene.remove(c); c.geometry.dispose(); c.material.dispose(); }
    for (const o of this.extra) this.scene.remove(o);
    for (const d of this.disposables) d.dispose();
    this.floors = [];
    this.extra = [];
    this.disposables = [];
    this.focusColumn = null;
    this.allColumns = null;
  }

  /** Builds the floors, nodes and arcs again (the data, the places, the links shown, the colors or the theme changed). */
  build(p: BuildParams): void {
    this.clear();
    this.net = p.net;
    this.places = p.places;
    this.half = p.half;
    this.colors = p.colors;
    this.lift = p.lift ?? null;
    this.scene.background = new THREE.Color(p.colors.background);
    const net = p.net;
    const bg = rgb(p.colors.background);
    let shown = 0;
    for (const fl of net.floors) shown += Math.min(fl.links.length, p.topN);
    this.seg = Math.max(SEG_MIN, Math.min(SEG_MAX, Math.floor(ARC_TRIANGLES / (Math.max(1, shown) * SIDES * 2))));
    const maxSize = net.sizes ? maxFinite(net.sizes) : 0;
    this.radii = new Float64Array(net.count);
    for (let i = 0; i < net.count; i++) this.radii[i] = net.sizes ? nodeRadius(net.sizes[i], maxSize) : 0.22;
    const sphere = new THREE.SphereGeometry(1, 8, 6);
    const accent = rgb(p.colors.accent);
    this.disposables.push(sphere);
    net.floors.forEach((fl, fi) => {
      const group = new THREE.Group();
      const color = rgb(p.floorColors[fi] ?? "#888888");
      // The plane and its edge.
      const h = p.half;
      const quad = new THREE.BufferGeometry();
      quad.setAttribute("position", new THREE.BufferAttribute(Float32Array.of(-h, 0, -h, h, 0, -h, h, 0, h, -h, 0, h), 3));
      quad.setIndex(new THREE.BufferAttribute(Uint16Array.of(0, 1, 2, 0, 2, 3), 1));
      const planeMat = new THREE.MeshBasicMaterial({ color: p.colors.plane, transparent: true, opacity: p.colors.dark ? 0.07 : 0.09, side: THREE.DoubleSide, depthWrite: false });
      const first = fi === 0 || !this.lift;
      if (first) group.add(new THREE.Mesh(quad, planeMat));
      const edge = new THREE.BufferGeometry();
      edge.setAttribute("position", new THREE.BufferAttribute(Float32Array.of(-h, 0, -h, h, 0, -h, h, 0, -h, h, 0, h, h, 0, h, -h, 0, h, -h, 0, h, -h, 0, -h), 3));
      const edgeMat = new THREE.LineBasicMaterial({ color: p.floorColors[fi] ?? "#888888", transparent: true, opacity: 0.7 });
      if (first) group.add(new THREE.LineSegments(edge, edgeMat));
      this.disposables.push(quad, planeMat, edge, edgeMat);
      // The nodes: one instanced mesh, each node in the same place on every floor.
      const nodeMat = new THREE.MeshBasicMaterial({});
      const nodes = new THREE.InstancedMesh(sphere, nodeMat, net.count);
      if (!first) nodes.count = 0;
      nodes.frustumCulled = false;
      const faint = mix(color, bg, 0.55);
      const c = new THREE.Color();
      for (let i = 0; i < net.count; i++) {
        this.setNodeMatrix(nodes, i, 1);
        const live = net.sizes ? net.sizes[i] > 0 : net.partners[i] > 0;
        const m = this.lift ? (live ? accent : mix(accent, bg, 0.55)) : live ? color : faint;
        c.setRGB(m[0], m[1], m[2], THREE.SRGBColorSpace);
        nodes.setColorAt(i, c);
      }
      nodes.instanceMatrix.needsUpdate = true;
      if (nodes.instanceColor) nodes.instanceColor.needsUpdate = true;
      group.add(nodes);
      this.disposables.push(nodeMat);
      // The arcs of the floor: the heaviest `topN`, one mesh.
      const links = this.buildLinks(net, p, fl.links.slice(0, p.topN), color, bg, fl.directed);
      if (links) { group.add(links); this.disposables.push(links.geometry); }
      this.scene.add(group);
      this.floors.push({ group, nodes, links });
    });
    this.disposables.push(this.linkMaterial);
    if (this.lift) this.addStems(net, p);
    // A focus from before the rebuild stays if its node is still there.
    const f0 = this.focus;
    this.focus = -1;
    this.linkMaterial.uniforms.uFocus.value = -1;
    if (this.lay) this.layout(this.lay);
    if (f0 >= 0 && f0 < net.count) this.setFocus(f0);
    this.fitIfFirst();
    this.requestRender();
  }

  /** A faint stem from each lifted node down to the ground. */
  private addStems(net: Network, p: BuildParams): void {
    const lift = this.lift!;
    const a: number[] = [];
    for (let i = 0; i < net.count; i++) if (lift[i] > 0) a.push(p.places.x[i], 0, p.places.z[i], p.places.x[i], lift[i], p.places.z[i]);
    if (!a.length) return;
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(Float32Array.from(a), 3));
    const m = new THREE.LineBasicMaterial({ color: p.colors.plane, transparent: true, opacity: 0.3 });
    const stems = new THREE.LineSegments(g, m);
    stems.frustumCulled = false;
    this.scene.add(stems);
    this.extra.push(stems);
    this.disposables.push(g, m);
  }

  private fitted = false;
  private fitIfFirst(): void {
    if (this.fitted) return;
    this.fitted = true;
    this.reset();
  }

  private setNodeMatrix(mesh: THREE.InstancedMesh, i: number, scale: number): void {
    const a = mesh.instanceMatrix.array;
    const s = this.radii[i] * scale;
    const o = i * 16;
    a.fill(0, o, o + 16);
    a[o] = s; a[o + 5] = s; a[o + 10] = s; a[o + 15] = 1;
    a[o + 12] = this.places!.x[i]; a[o + 13] = this.lift ? this.lift[i] : 0; a[o + 14] = this.places!.z[i];
  }

  /** The arcs of one floor as one mesh: a thin four-sided tube along each, faint at end1 and strong at end2, and an arrowhead where the link is directed. */
  private buildLinks(net: Network, p: BuildParams, ids: number[], color: Rgb, bg: Rgb, directed: boolean): THREE.Mesh | null {
    const ok = ids.filter((i) => net.a[i] >= 0 && net.b[i] >= 0 && net.a[i] !== net.b[i]);
    if (!ok.length) return null;
    const SEG = this.seg;
    const perLink = (SEG + 1) * SIDES + (directed ? 3 : 0);
    const nv = ok.length * perLink;
    const pos = new Float32Array(nv * 3), col = new Float32Array(nv * 4), ends = new Float32Array(nv * 2);
    const idx = new Uint32Array(ok.length * (SEG * SIDES * 6 + (directed ? 6 : 0)));
    let wmax = 0;
    for (const i of ok) if (Number.isFinite(net.weight[i]) && net.weight[i] > wmax) wmax = net.weight[i];
    if (!(wmax > 0)) wmax = 1;
    const faint = directed ? mix(color, bg, 0.45) : color;
    let v = 0, t3 = 0;
    for (const li of ok) {
      const a = net.a[li], b = net.b[li];
      const ax = p.places.x[a], az = p.places.z[a], bx = p.places.x[b], bz = p.places.z[b];
      const d = Math.hypot(bx - ax, bz - az);
      const my = 0.8 + d * 0.18;
      const w = Number.isFinite(net.weight[li]) ? Math.max(0, net.weight[li]) : 0;
      const t = Math.sqrt(w / wmax);
      const r = 0.05 + 0.14 * t;
      const alpha = 0.45 + 0.5 * t;
      const first = v;
      const ya = 0.05 + (this.lift ? this.lift[a] : 0), yb = 0.05 + (this.lift ? this.lift[b] : 0);
      let px = ax, py = ya, pz = az;
      for (let k = 0; k <= SEG; k++) {
        const u = k / SEG, o = 1 - u;
        // A quadratic curve from end1 over a point above the middle to end2.
        const x = o * o * ax + 2 * o * u * ((ax + bx) / 2) + u * u * bx;
        const y = o * o * ya + 2 * o * u * ((ya + yb) / 2 + my) + u * u * yb;
        const z = o * o * az + 2 * o * u * ((az + bz) / 2) + u * u * bz;
        const c = mix(faint, color, u);
        for (let j = 0; j < SIDES; j++) {
          const ang = (j * Math.PI) / 2;
          pos.set([x + Math.cos(ang) * r, y + Math.sin(ang) * r, z + Math.cos(ang) * r * 0.6], v * 3);
          col.set([c[0], c[1], c[2], alpha], v * 4);
          ends[v * 2] = a; ends[v * 2 + 1] = b;
          v++;
        }
        if (k === SEG) { px = x; py = y; pz = z; }
      }
      for (let k = 0; k < SEG; k++) for (let j = 0; j < SIDES; j++) {
        const a0 = first + k * SIDES + j, b0 = first + k * SIDES + ((j + 1) % SIDES), a1 = a0 + SIDES, b1 = b0 + SIDES;
        idx.set([a0, b0, a1, b0, b1, a1], t3); t3 += 6;
      }
      if (directed) {
        // An arrowhead at end2, along the last piece of the curve.
        const k = SEG - 1, u = k / SEG, o = 1 - u;
        const qx = o * o * ax + 2 * o * u * ((ax + bx) / 2) + u * u * bx, qy = o * o * ya + 2 * o * u * ((ya + yb) / 2 + my) + u * u * yb, qz = o * o * az + 2 * o * u * ((az + bz) / 2) + u * u * bz;
        let dx = px - qx, dy = py - qy, dz = pz - qz;
        const len = Math.hypot(dx, dy, dz) || 1;
        dx /= len; dy /= len; dz /= len;
        let sx = -dz, sz = dx;
        const sl = Math.hypot(sx, sz);
        if (sl < 1e-6) { sx = 1; sz = 0; } else { sx = (sx / sl) * 0.3; sz = (sz / sl) * 0.3; }
        const back = [px - dx * 0.8, py - dy * 0.8 + 0.22, pz - dz * 0.8];
        const tip = v;
        const verts = [[px, py, pz], [back[0] + sx, back[1], back[2] + sz], [back[0] - sx, back[1], back[2] - sz]];
        for (const q of verts) {
          pos.set(q, v * 3);
          col.set([color[0], color[1], color[2], Math.min(1, alpha + 0.1)], v * 4);
          ends[v * 2] = a; ends[v * 2 + 1] = b;
          v++;
        }
        idx.set([tip, tip + 1, tip + 2, tip, tip + 2, tip + 1], t3); t3 += 6;
      }
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    g.setAttribute("color4", new THREE.BufferAttribute(col, 4));
    g.setAttribute("ends", new THREE.BufferAttribute(ends, 2));
    g.setIndex(new THREE.BufferAttribute(idx, 1));
    const m = new THREE.Mesh(g, this.linkMaterial);
    m.frustumCulled = false;
    return m;
  }

  /** Where the floors stand and which show; the columns follow. Cheap: no geometry of the arcs or nodes is made again. */
  layout(l: LayoutParams): void {
    this.lay = l;
    this.floors.forEach((f, i) => {
      f.group.position.y = l.project || this.lift ? 0 : (l.y[i] ?? 0);
      // Lifted, the nodes and the ground belong to the first group, which stays; a layer then shows or hides its arcs only.
      f.group.visible = this.lift ? true : !!l.visible[i];
      if (f.links) f.links.visible = !!l.visible[i];
    });
    this.rebuildColumns();
    this.requestRender();
  }

  private shownRange(): { lo: number; hi: number } | null {
    if (!this.lay) return null;
    let lo = Infinity, hi = -Infinity;
    this.floors.forEach((f, i) => {
      if (!this.lay!.visible[i]) return;
      const y = this.lay!.project ? 0 : (this.lay!.y[i] ?? 0);
      lo = Math.min(lo, y); hi = Math.max(hi, y);
    });
    return hi >= lo ? { lo, hi } : null;
  }

  private rebuildColumns(): void {
    for (const c of [this.allColumns, this.focusColumn]) if (c) { this.scene.remove(c); c.geometry.dispose(); c.material.dispose(); }
    this.allColumns = null; this.focusColumn = null;
    const range = this.shownRange();
    if (!range || !this.net || !this.places || !this.lay || this.lay.project) return;
    const n = this.net.count;
    if (this.lay.columns) {
      const a = new Float32Array(n * 6);
      for (let i = 0; i < n; i++) a.set([this.places.x[i], range.lo, this.places.z[i], this.places.x[i], range.hi, this.places.z[i]], i * 6);
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.BufferAttribute(a, 3));
      const m = new THREE.LineBasicMaterial({ color: this.colors.plane, transparent: true, opacity: this.focus >= 0 ? 0.04 : 0.18 });
      this.allColumns = new THREE.LineSegments(g, m);
      this.allColumns.frustumCulled = false;
      this.scene.add(this.allColumns);
    }
    // The focus column: four close lines so it reads as a thicker one.
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(4 * 6), 3));
    const m = new THREE.LineBasicMaterial({ color: this.colors.accent, transparent: true, opacity: 1 });
    this.focusColumn = new THREE.LineSegments(g, m);
    this.focusColumn.frustumCulled = false;
    this.scene.add(this.focusColumn);
    this.placeFocusColumn();
  }

  private placeFocusColumn(): void {
    const c = this.focusColumn, range = this.shownRange();
    if (!c || !range || !this.places) return;
    const a = c.geometry.getAttribute("position");
    a.array.fill(0);
    c.visible = this.focus >= 0;
    if (this.focus >= 0) {
      const x = this.places.x[this.focus], z = this.places.z[this.focus];
      [[0.06, 0], [0, 0.06], [-0.06, 0], [0, -0.06]].forEach(([dx, dz], k) => a.array.set([x + dx, range.lo, z + dz, x + dx, range.hi, z + dz], k * 6));
    }
    a.needsUpdate = true;
  }

  // ------------------------------------------------------------------------------------------------ hover

  /** The node whose links stay strong, its column lit and its dots larger (-1 for none). Changes a uniform and a few matrices only. */
  setFocus(node: number): void {
    if (node === this.focus || !this.net) return;
    const old = this.focus;
    this.focus = node;
    this.linkMaterial.uniforms.uFocus.value = node;
    for (const f of this.floors) {
      if (old >= 0) { this.setNodeMatrix(f.nodes, old, 1); }
      if (node >= 0) this.setNodeMatrix(f.nodes, node, FOCUS_SCALE);
      f.nodes.instanceMatrix.needsUpdate = true;
    }
    if (this.allColumns) this.allColumns.material.opacity = node >= 0 ? 0.04 : 0.18;
    this.placeFocusColumn();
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

  /** The first view, and Reset view: the whole stack from a little above and to one side. */
  reset(): void {
    const n = this.floors.length;
    const mid = this.lift ? LIFT_TOP / 2 : this.lay ? this.middleY() : 0;
    this.cam = { theta: 0.75, phi: 1.3, dist: Math.min(380, Math.max(60, this.half * 5 + n * 3, this.stackHeight() * 2.1 + this.half * 3)), tx: 0, ty: mid, tz: 0 };
    this.placeCamera();
  }

  private stackHeight(): number {
    const r = this.shownRange();
    return r ? r.hi - r.lo : 0;
  }

  private middleY(): number {
    const r = this.shownRange();
    return r ? (r.lo + r.hi) / 2 : 0;
  }

  orbit(dTheta: number, dPhi: number): void {
    this.cam.theta += dTheta;
    this.cam.phi = Math.min(Math.PI - 0.05, Math.max(0.05, this.cam.phi + dPhi));
    this.placeCamera();
  }

  zoom(factor: number): void {
    this.cam.dist = Math.min(400, Math.max(8, this.cam.dist * factor));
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

  /** A point of the scene on the screen, in pixels of the view, or null when it is behind the camera. */
  private screen(x: number, y: number, z: number): { x: number; y: number; depth: number } | null {
    const c = this.cam, e = this.eye();
    let fx = c.tx - e[0], fy = c.ty - e[1], fz = c.tz - e[2];
    const fl = Math.hypot(fx, fy, fz) || 1;
    fx /= fl; fy /= fl; fz /= fl;
    // right = forward x up(0,1,0), then up' = right x forward
    let rx = -fz, rz = fx;
    const rl = Math.hypot(rx, rz) || 1;
    rx /= rl; rz /= rl;
    const ux = -rz * fy, uy = rz * fx - rx * fz, uz = rx * fy;
    const vx = x - e[0], vy = y - e[1], vz = z - e[2];
    const depth = vx * fx + vy * fy + vz * fz;
    if (depth <= 0.1) return null;
    const px = vx * rx + vz * rz, py = vx * ux + vy * uy + vz * uz;
    const th = Math.tan((40 * Math.PI) / 360), w = this.host.clientWidth, h = this.host.clientHeight;
    return { x: (0.5 + px / depth / (th * (w / h)) / 2) * w, y: (0.5 - py / depth / th / 2) * h, depth };
  }

  /** The node nearest a point of the view (client coordinates) within a few pixels, and the floor it was found on; null when none is near. */
  pick(clientX: number, clientY: number): { node: number; floor: number } | null {
    if (!this.net || !this.places || !this.lay) return null;
    const r = this.renderer.domElement.getBoundingClientRect();
    const mx = clientX - r.left, my = clientY - r.top;
    let best: { node: number; floor: number } | null = null, bestD = Infinity;
    const n = this.net.count;
    this.floors.forEach((f, fi) => {
      if (!f.group.visible && !(this.lift && fi === 0)) return;
      if (this.lift && fi > 0) return;
      const y = f.group.position.y;
      for (let i = 0; i < n; i++) {
        const s = this.screen(this.places!.x[i], y + (this.lift ? this.lift[i] : 0), this.places!.z[i]);
        if (!s) continue;
        const reach = Math.max(9, (this.radii[i] * this.host.clientHeight) / (s.depth * 0.7) + 4);
        const d = Math.hypot(s.x - mx, s.y - my);
        // A nearer floor wins a tie (smaller depth): the one in front.
        const score = d - 0.001 * (1000 - s.depth);
        if (d <= reach && score < bestD) { bestD = score; best = { node: i, floor: fi }; }
      }
    });
    return best;
  }

  /** Where each floor's label goes in the view (pixels), or null for a floor that is not shown. Its near left corner. */
  labelSpots(): ({ x: number; y: number } | null)[] {
    return this.floors.map((f) => {
      if (!f.group.visible || this.lay?.project || this.lift) return null;
      const s = this.screen(-this.half, f.group.position.y + 0.2, this.half);
      return s ? { x: s.x, y: s.y } : null;
    });
  }

  // ------------------------------------------------------------------------------------------------ drawing

  requestRender(): void {
    this.core.requestRender();
  }

  /** The mean frames per second over the frames drawn since the last call, or null when there were too few. */
  takeFps(): number | null {
    return this.core.takeFps();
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
