// The 3D landscape view's three.js side: a height-field mesh with a color per vertex,
// an orbit camera, and drawing only when something changed. Loaded on first use (the Landscape
// tab imports it with `import()`), so a model that never opens the tab doesn't pay for the library.
// The data work is in logic.ts; this file is only what needs WebGL.

import * as THREE from "three";
import { SceneCore, webgl2Supported } from "../view3d/core";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { Lattice, buildMesh, colorTexels, compositeTexels, mixSize, type Background, heightAt, textureCoords, valueRange, type ColorScale, type Markers, drawAsShape, type TurtleStyle } from "./logic";
import { applyOverlay, heightBilinear, paintPolygons, rgbOf, segmentsOf, totalLength, type PatchGeometry } from "./gislayerslogic";
import { isNoData } from "./logic";
import { layLinks, type LinkMarks } from "./links";
import { patchColorTexels } from "./patchcolors";
import { PointGrid, cellFor } from "../view2d/pickgrid";
import { distToSegment } from "../view2d/linkpick";
import { arrowShapes, buildRibbons, rippleShapes, smoothCanal, streakShapes, type Canal, type FlowStreaks } from "./water";
import { shapeHeight, shapeSolids, standUp, standsUp, type ShapeDef, type Solid, type StandMode } from "./shapes";
import type { OverlayFrame, Streaks } from "../map/overlays";
import { RIBBON_COLORS, RIBBON_POSITIONS, ribbonIndices, streakSize, writeRibbons } from "./streaks";

type Rgb = [number, number, number];

export interface SceneColors { background: string; noData: Rgb; dark: boolean }

export class LandscapeScene {
  private core: SceneCore;
  private controls: OrbitControls;
  private mesh: THREE.Mesh | null = null;
  private texels = new Uint8Array(0);
  private texture: THREE.DataTexture | null = null;
  private texW = 0;
  private texH = 0;
  // A background drawn under the patch colors: the two are mixed on the CPU into a second texture
  // (the background's size, smooth filtering), which the terrain shows instead of the flat patch colors.
  private bg: Background | null = null;
  private bgOpacity = 0.6;
  private mixTexels = new Uint8Array(0);
  private mixTexture: THREE.DataTexture | null = null;
  private mixW = 0;
  private overlay: Uint8ClampedArray | null = null;
  private gis: { color: string; geometry: PatchGeometry }[] = [];
  private gisLines: THREE.LineSegments[] = [];
  // The public look: a picture of the ground in natural colors, and the canals as ribbons with arrows that run along them.
  private natural: THREE.DataTexture | null = null;
  private canals: Canal[] = [];
  private flowMax: number | undefined;
  private waterMeshes: THREE.Mesh[] = [];
  private arrowMeshes: THREE.Mesh[] = [];
  /** The flowing lines: one mesh of light streaks along the canals and ripples on the river, redrawn as they drift (about 20 times a second). */
  private streakMesh: THREE.Mesh | null = null;
  private streakTime = 0;
  private showArrows = false;
  private riverGrid: { r: Float32Array; w: number; h: number; dir: [number, number] | null } | null = null;
  private arrowPhase = 0;
  private arrowSize = 0;
  private smoothed: Canal[] = [];
  private flowing = false;
  private mixH = 0;
  // The model's vector overlays (map/overlays.ts): each particle's streak as a ribbon over the terrain.
  private streaks: THREE.Mesh | null = null;
  private streakRoom = 0;
  private streakPositions = new Float32Array(0);
  private streakColors = new Float32Array(0);
  private streakShown = 0;
  // The two lights add up to full white on flat ground (the lights' intensities are in units of pi),
  // so a patch is drawn in its own color, as the legend shows it, and slopes shade it darker or lighter.
  private hemi = new THREE.HemisphereLight(0xffffff, 0xffffff, 0.6 * Math.PI);
  private sun = new THREE.DirectionalLight(0xffffff, 0.49 * Math.PI);
  private fitted = false;
  private markerMesh: THREE.InstancedMesh | null = null;
  private markerCapacity = 0;
  private markerWho: ArrayLike<number> = [];
  private markers: Markers | null = null;
  private style: TurtleStyle = "shapes";
  private shapeDefs: ShapeDef[] | null = null;
  private shapeMeshes = new Map<string, { mesh: THREE.InstancedMesh; capacity: number }>();
  private shapeWho = new Map<THREE.InstancedMesh, number[]>();
  private drawn = { shapes: 0, spheres: 0 };
  private layoutDirty = false;
  private terrain: { heights: Float32Array; w: number; h: number; low: number; factor: number } | null = null;
  private links: LinkMarks | null = null;
  private linkLines: THREE.LineSegments | null = null;
  private linkFaces: THREE.Mesh | null = null;
  private raycaster = new THREE.Raycaster();
  private look: SceneColors = { background: "#ffffff", noData: [200, 200, 200], dark: false };
  /** Extent of the terrain in world units (the larger side, in patches). */
  extent = 1;
  private get renderer() { return this.core.renderer; }
  private get scene() { return this.core.scene; }
  private get camera() { return this.core.camera; }
  private get disposed() { return this.core.disposed; }
  /** Called after each drawn frame (the panel moves its labels then). */
  get onDraw() { return this.core.onDraw; }
  set onDraw(f: (() => void) | null) { this.core.onDraw = f; }
  /** The natural look's picture as last given (the run library's picture of a kept run is made from it). */
  private naturalImg: { w: number; h: number; rgba: Uint8ClampedArray } | null = null;
  /** Called when the user moves the camera (not when `setView` moves it): Compare side by side keeps the other picture's camera the same. */
  onCamera: ((view: number[]) => void) | null = null;
  private syncing = false;

  /** Where the camera is and what it looks at, as six numbers. */
  getView(): number[] {
    const p = this.camera.position, t = this.controls.target;
    return [p.x, p.y, p.z, t.x, t.y, t.z];
  }

  /** Puts the camera where another picture's is (Compare side by side), without calling `onCamera` back. */
  setView(v: readonly number[]): void {
    if (v.length !== 6) return;
    this.syncing = true;
    this.camera.position.set(v[0], v[1], v[2]);
    this.controls.target.set(v[3], v[4], v[5]);
    this.controls.update();
    this.syncing = false;
    this.fitted = true;
    this.requestRender();
  }

  constructor(private host: HTMLElement) {
    this.core = new SceneCore(host, { fov: 45, near: 0.1, far: 1e7, timing: true });
    this.core.beforeDraw = () => { if (this.layoutDirty) this.layoutTurtles(); };
    this.sun.position.set(-1, 2, 1);
    this.scene.add(this.hemi, this.sun);
    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.addEventListener("change", () => { if (this.style === "shapes" && this.markers) this.layoutDirty = true; this.refreshArrows(); this.requestRender(); if (!this.syncing) this.onCamera?.(this.getView()); });
    this.core.start();
  }

  /** Whether this WebView can draw at all (WebGL2 is what three.js needs). */
  static supported(): boolean {
    return webgl2Supported();
  }

  setLook(look: SceneColors): void {
    this.look = look;
    this.paintBackground();
    this.requestRender();
  }

  /** The dust in the air, as the page around the picture: its color mixed into the background (see `setHaze`). */
  private hazeBackground: { amount: number; color: [number, number, number] } | null = null;

  private paintBackground(): void {
    const base = new THREE.Color(this.look.background);
    const h = this.hazeBackground;
    if (h && h.amount > 0) {
      const a = Math.min(1, h.amount) * 0.9;
      base.setRGB(base.r * (1 - a) + (h.color[0] / 255) * a, base.g * (1 - a) + (h.color[1] / 255) * a, base.b * (1 - a) + (h.color[2] / 255) * a);
    }
    this.scene.background = base;
  }

  /**
   * Builds the terrain from the heights (a value per patch in view order), drawing every
   * `step`th patch; returns the cells drawn. `scale` multiplies the automatic height scale
   * (which makes the relief about a fifth of the terrain's width).
   */
  setTerrain(heights: Float32Array, w: number, h: number, step: number, scale: number): number {
    if (this.mesh) {
      this.scene.remove(this.mesh);
      this.mesh.geometry.dispose();
      (this.mesh.material as THREE.Material).dispose();
      this.mesh = null;
    }
    const range = valueRange(heights);
    const low = range ? range[0] : 0;
    const relief = range ? Math.max(1e-9, range[1] - range[0]) : 1;
    this.extent = Math.max(w, h);
    const grid = new Lattice(w, h, step);
    const m = buildMesh(heights, grid, 1, ((0.2 * this.extent) / relief) * scale, low);
    this.terrain = { heights, w, h, low, factor: ((0.2 * this.extent) / relief) * scale };
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(m.positions, 3));
    g.setAttribute("uv", new THREE.BufferAttribute(textureCoords(grid), 2));
    g.setIndex(new THREE.BufferAttribute(m.indices, 1));
    g.computeVertexNormals();
    // The colors are one texel per patch, drawn with no blending, so each patch is one flat color.
    if (!this.texture || this.texW !== w || this.texH !== h) {
      this.texture?.dispose();
      this.texels = new Uint8Array(w * h * 4);
      const tex = new THREE.DataTexture(this.texels, w, h, THREE.RGBAFormat, THREE.UnsignedByteType);
      tex.colorSpace = THREE.SRGBColorSpace;
      tex.magFilter = THREE.NearestFilter;
      tex.minFilter = THREE.NearestFilter;
      tex.generateMipmaps = false;
      tex.needsUpdate = true;
      this.texture = tex;
      this.texW = w;
      this.texH = h;
    }
    this.mesh = new THREE.Mesh(g, new THREE.MeshLambertMaterial({ map: this.shownTexture() ?? undefined }));
    this.scene.add(this.mesh);
    if (this.gis.length) this.applyGis();
    if (this.canals.length) this.drawCanals();
    this.drawLinks();
    if (!this.fitted) this.fit();
    this.requestRender();
    return m.cells;
  }

  /** Haze over the picture (dust in the air): the scene grows thick in the distance, tinted by the color; none clears it. */
  setHaze(haze: { amount: number; color: [number, number, number] } | null): void {
    this.hazeBackground = haze && haze.amount > 0 ? haze : null;
    this.paintBackground();
    if (!haze || !(haze.amount > 0)) {
      if (this.scene.fog) { this.scene.fog = null; this.requestRender(); }
      return;
    }
    const [r, g, b] = haze.color;
    const color = new THREE.Color(`rgb(${r},${g},${b})`);
    const density = (0.5 * Math.min(1, haze.amount)) / Math.max(1, this.extent);
    if (this.scene.fog instanceof THREE.FogExp2) { this.scene.fog.color = color; this.scene.fog.density = density; }
    else this.scene.fog = new THREE.FogExp2(color, density);
    this.requestRender();
  }

  /** Colors the terrain from a value per patch under a scale. Call after `setTerrain`. */
  setColors(values: Float32Array, scale: ColorScale | null): void {
    if (!this.texture || values.length !== this.texW * this.texH) return;
    colorTexels(values, scale, this.look.noData, this.texels);
    this.showTexels();
  }

  /** Paints the terrain in the patches' own colors (patchcolors.ts). Call after `setTerrain`. */
  setPatchColors(values: Float32Array): void {
    if (!this.texture || values.length !== this.texW * this.texH) return;
    patchColorTexels(values, this.look.noData, this.texels);
    this.showTexels();
  }

  private showTexels(): void {
    this.texture!.needsUpdate = true;
    this.mix();
    this.requestRender();
  }

  /** The patch colors as a PNG at a blob URL (one pixel a patch), for the map; null before the terrain exists. The caller revokes the URL. */
  async patchImage(): Promise<string | null> {
    if (!this.texW || !this.texH) return null;
    const c = document.createElement("canvas");
    c.width = this.texW;
    c.height = this.texH;
    const ctx = c.getContext("2d");
    if (!ctx) return null;
    ctx.putImageData(new ImageData(new Uint8ClampedArray(this.texels), this.texW, this.texH), 0, 0);
    const blob = await new Promise<Blob | null>((r) => c.toBlob(r, "image/png"));
    return blob ? URL.createObjectURL(blob) : null;
  }

  /** A small picture of the land as drawn now (seen from above), as PNG bytes: the run library's picture of a kept run. */
  async picturePng(maxW = 320): Promise<Uint8Array | null> {
    // The natural look's own picture when it shows one, else the patch colors.
    const n = this.naturalImg;
    const w = n ? n.w : this.texW, h = n ? n.h : this.texH;
    if (!w || !h) return null;
    const src = document.createElement("canvas");
    src.width = w; src.height = h;
    const sctx = src.getContext("2d");
    if (!sctx) return null;
    const rgba = new Uint8ClampedArray(n ? n.rgba : this.texels);
    for (let i = 3; i < rgba.length; i += 4) rgba[i] = 255; // opaque: a texture's alpha is not a picture's
    sctx.putImageData(new ImageData(rgba, w, h), 0, 0);
    const k = Math.min(1, maxW / w);
    const c = document.createElement("canvas");
    c.width = Math.max(1, Math.round(w * k)); c.height = Math.max(1, Math.round(h * k));
    const ctx = c.getContext("2d");
    if (!ctx) return null;
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(src, 0, 0, c.width, c.height);
    const blob = await new Promise<Blob | null>((r) => c.toBlob(r, "image/png"));
    return blob ? new Uint8Array(await blob.arrayBuffer()) : null;
  }

  /** Changes how much of the patch colors shows over the background. */
  setBackgroundOpacity(opacity: number): void {
    this.bgOpacity = opacity;
    this.mix();
    this.requestRender();
  }

  /** The texture the terrain shows: the patch colors, or their mix with the background. */
  private shownTexture(): THREE.DataTexture | null {
    if (this.natural) return this.natural;
    return this.mixActive() && this.mixTexture ? this.mixTexture : this.texture;
  }

  /** Whether the terrain shows the mix: there is a background or something painted over the patches. */
  private mixActive(): boolean { return !!(this.bg || this.overlay); }

  /** Mixes the patch colors into the background texture, when there is a background or an overlay (and a terrain to size it by). */
  private mix(): void {
    if (!this.mixActive() || !this.texW) return;
    const size = mixSize(this.texW, this.texH);
    if (!this.mixTexture || this.mixW !== size.w || this.mixH !== size.h) {
      this.mixTexture?.dispose();
      this.mixW = size.w;
      this.mixH = size.h;
      this.mixTexels = new Uint8Array(size.w * size.h * 4);
      const tex = new THREE.DataTexture(this.mixTexels, size.w, size.h, THREE.RGBAFormat, THREE.UnsignedByteType);
      tex.colorSpace = THREE.SRGBColorSpace;
      // Nearest: a patch's color stops at its edge; the background's own smoothness is in the texels.
      tex.magFilter = THREE.NearestFilter;
      tex.minFilter = THREE.NearestFilter;
      tex.generateMipmaps = false;
      this.mixTexture = tex;
      this.showTexture();
    }
    // With no background the patch colors show alone: a clear background.
    const bg = this.bg ?? { w: 1, h: 1, rgba: new Uint8Array(4) };
    compositeTexels(this.texels, this.texW, this.texH, bg, this.bg ? this.bgOpacity : 1, this.mixTexels, this.mixW, this.mixH);
    if (this.overlay && this.overlay.length === this.mixTexels.length) applyOverlay(this.mixTexels, this.overlay);
    this.mixTexture.needsUpdate = true;
  }

  /** Points the terrain at the texture it should show. */
  private showTexture(): void {
    if (!this.mesh) return;
    const m = this.mesh.material as THREE.MeshLambertMaterial;
    m.map = this.shownTexture();
    m.needsUpdate = true;
  }

  /**
   * Draws a background (pixels over the whole terrain) under the patch colors, or none for null.
   * `opacity` is how much of the patch colors shows over it (1 is the patches alone).
   */
  setBackground(bg: Background | null, opacity: number): void {
    this.bgOpacity = opacity;
    this.bg = bg;
    if (!bg && !this.overlay) { this.mixTexture?.dispose(); this.mixTexture = null; this.mixW = this.mixH = 0; }
    this.mix();
    this.showTexture();
    this.requestRender();
  }

  /**
   * Draws the terrain as a picture (RGBA, any size, one texel in k by k a patch) in natural colors instead of the patch
   * colors, with the light set to read as hills; null goes back to the patch colors.
   */
  setNaturalLook(img: { w: number; h: number; rgba: Uint8ClampedArray } | null): void {
    this.natural?.dispose();
    this.natural = null;
    this.naturalImg = img;
    if (img) {
      const tex = new THREE.DataTexture(new Uint8Array(img.rgba.buffer, img.rgba.byteOffset, img.rgba.byteLength), img.w, img.h, THREE.RGBAFormat, THREE.UnsignedByteType);
      tex.colorSpace = THREE.SRGBColorSpace;
      tex.magFilter = THREE.LinearFilter;
      tex.minFilter = THREE.LinearFilter;
      tex.generateMipmaps = false;
      tex.needsUpdate = true;
      this.natural = tex;
    }
    // A low sun from the north-west, with enough sky light that the shadow side is still ground.
    this.hemi.intensity = (img ? 0.55 : 0.6) * Math.PI;
    this.sun.intensity = (img ? 0.78 : 0.49) * Math.PI;
    this.sun.position.set(-1, img ? 0.85 : 2, 1);
    this.showTexture();
    this.requestRender();
  }

  /**
   * Draws the canals as ribbons on the ground that follow the water in them, with arrows along them (moving when `animate`
   * is true). An empty list takes them away.
   */
  setCanals(canals: Canal[], animate: boolean, flowMax?: number): void {
    this.canals = canals;
    this.flowMax = flowMax;
    this.drawCanals();
    this.flowing = animate && (canals.length > 0 || !!this.riverGrid?.dir) && !window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    this.drawFlowLines();
    if (this.flowing) this.runFlow();
  }

  /** The river's band (how much of each patch is river, 0 to 1) and the way it runs, for the ripples on it; none takes them away. */
  setRiver(river: Float32Array | null, w: number, h: number, dir: [number, number] | null): void {
    this.riverGrid = river && dir ? { r: river, w, h, dir } : null;
  }

  /** Arrowheads along the canals as a layer over the streaks (off to begin with). */
  setShowArrows(on: boolean): void {
    this.showArrows = on;
    this.drawArrows();
    this.requestRender();
  }

  /**
   * The water as light streaks drifting downstream along each canal's centerline, and gentler ripples along the river: thin lines, a pixel
   * or two across at any zoom, more and brighter where the water is strong, none on a dry stretch. One mesh, built from a fixed hash (no random numbers).
   */
  private drawFlowLines(): void {
    if (this.streakMesh) { this.scene.remove(this.streakMesh); this.streakMesh.geometry.dispose(); this.streakMesh.material.dispose(); this.streakMesh = null; }
    const t = this.terrain;
    if (!t) return;
    const unit = this.patchesPerPixel();
    const parts: FlowStreaks[] = [];
    if (this.smoothed.length) parts.push(streakShapes(this.smoothed, this.streakTime, unit, this.flowMax));
    if (this.riverGrid?.dir) parts.push(rippleShapes(this.riverGrid.r, this.riverGrid.w, this.riverGrid.dir, this.streakTime, unit));
    const nv = parts.reduce((n, p) => n + p.alpha.length, 0);
    if (!nv) { this.requestRender(); return; }
    const lift = Math.max(0.2, this.extent * 0.0012) * 1.4;
    const pos = new Float32Array(nv * 3), col = new Float32Array(nv * 4);
    const index: number[] = [];
    let v = 0;
    for (const p of parts) {
      for (let i = 0; i < p.alpha.length; i++, v++) {
        const px = p.xy[i * 2], py = p.xy[i * 2 + 1];
        const hgt = heightBilinear(t.heights, t.w, t.h, px, py, isNoData);
        pos[v * 3] = px - (t.w - 1) / 2;
        pos[v * 3 + 1] = ((hgt ?? t.low) - t.low) * t.factor + lift;
        pos[v * 3 + 2] = py - (t.h - 1) / 2;
        col[v * 4] = 1; col[v * 4 + 1] = 1; col[v * 4 + 2] = 1; col[v * 4 + 3] = p.alpha[i];
      }
      const base = v - p.alpha.length;
      for (const k of p.indices) index.push(base + k);
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    g.setAttribute("color", new THREE.BufferAttribute(col, 4));
    g.setIndex(new THREE.BufferAttribute(Uint32Array.from(index), 1));
    const mesh = new THREE.Mesh(g, new THREE.MeshBasicMaterial({ vertexColors: true, transparent: true, depthWrite: false, side: THREE.DoubleSide }));
    mesh.frustumCulled = false;
    this.scene.add(mesh);
    this.streakMesh = mesh;
  }

  private drawCanals(): void {
    for (const m of this.waterMeshes) { this.scene.remove(m); m.geometry.dispose(); m.material.dispose(); }
    this.waterMeshes = [];
    const t = this.terrain;
    if (!t || !this.canals.length) { this.smoothed = []; this.drawArrows(); this.requestRender(); return; }
    const smooth = this.canals.map((c) => smoothCanal(c, 2));
    const r = buildRibbons(smooth, 3, this.flowMax);
    const lift = Math.max(0.2, this.extent * 0.0012);
    const n = r.xz.length / 2;
    const pos = new Float32Array(n * 3);
    for (let i = 0; i < n; i++) {
      const px = r.xz[i * 2], py = r.xz[i * 2 + 1];
      const hgt = heightBilinear(t.heights, t.w, t.h, px, py, isNoData);
      pos[i * 3] = px - (t.w - 1) / 2;
      pos[i * 3 + 1] = ((hgt ?? t.low) - t.low) * t.factor + lift;
      pos[i * 3 + 2] = py - (t.h - 1) / 2;
    }
    const base = new THREE.BufferGeometry();
    base.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    base.setAttribute("color", new THREE.BufferAttribute(r.rgb, 3));
    base.setIndex(new THREE.BufferAttribute(r.indices, 1));
    const solid = new THREE.Mesh(base, new THREE.MeshBasicMaterial({ vertexColors: true, side: THREE.DoubleSide }));
    solid.frustumCulled = false;
    this.scene.add(solid);
    this.waterMeshes = [solid];
    this.smoothed = smooth;
    this.arrowSize = 0;
    this.drawArrows();
    this.requestRender();
  }

  /**
   * The arrowheads along the canals, as shapes on the ground: sized for the zoom (about 22 pixels across, whatever the distance),
   * turning with each canal, sliding downstream with `arrowPhase`.
   */
  private drawArrows(): void {
    for (const m of this.arrowMeshes) { this.scene.remove(m); m.geometry.dispose(); m.material.dispose(); }
    this.arrowMeshes = [];
    const t = this.terrain;
    if (!this.showArrows || !t || !this.smoothed.length) return;
    const size = Math.min(8, Math.max(0.7, this.patchesPerPixel() * 22));
    this.arrowSize = size;
    // Farther along the view the same canal length is fewer pixels, so arrowheads there are made larger and spaced wider to look alike on screen.
    const dT = this.camera.position.distanceTo(this.controls.target) || 1, here = new THREE.Vector3();
    const scaleAt = (x: number, y: number) => {
      here.set(x - (t.w - 1) / 2, 0, y - (t.h - 1) / 2);
      return Math.min(2.5, Math.max(0.6, this.camera.position.distanceTo(here) / dT));
    };
    const shapes = arrowShapes(this.smoothed, size * 4.5, size, this.arrowPhase, scaleAt);
    const lift = Math.max(0.2, this.extent * 0.0012);
    for (const [xy, rgb, up] of [[shapes.outline, [0.08, 0.23, 0.47], 1.6], [shapes.fill, [1, 1, 1], 2.4]] as const) {
      const n = xy.length / 2;
      if (!n) continue;
      const pos = new Float32Array(n * 3), col = new Float32Array(n * 3);
      for (let i = 0; i < n; i++) {
        const px = xy[i * 2], py = xy[i * 2 + 1];
        const hgt = heightBilinear(t.heights, t.w, t.h, px, py, isNoData);
        pos[i * 3] = px - (t.w - 1) / 2;
        pos[i * 3 + 1] = ((hgt ?? t.low) - t.low) * t.factor + lift * up;
        pos[i * 3 + 2] = py - (t.h - 1) / 2;
        col[i * 3] = rgb[0]; col[i * 3 + 1] = rgb[1]; col[i * 3 + 2] = rgb[2];
      }
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
      g.setAttribute("color", new THREE.BufferAttribute(col, 3));
      const mesh = new THREE.Mesh(g, new THREE.MeshBasicMaterial({ vertexColors: true, side: THREE.DoubleSide }));
      mesh.frustumCulled = false;
      this.scene.add(mesh);
      this.arrowMeshes.push(mesh);
    }
  }

  /** Redraws the arrowheads when the zoom has changed their size by more than a sixth. */
  private refreshArrows(): void {
    if (!this.flowing && (this.smoothed.length || this.riverGrid?.dir)) this.drawFlowLines(); // a new zoom: the lines are a pixel or two thick whatever the distance
    if (!this.showArrows || !this.smoothed.length) return;
    const size = Math.min(8, Math.max(0.7, this.patchesPerPixel() * 22));
    if (Math.abs(size - this.arrowSize) > this.arrowSize / 6) this.drawArrows();
  }

  /** Moves the arrows downstream a little each frame while the canals are shown (about 20 frames a second). */
  private runFlow(): void {
    if (this.flowTimer) return;
    this.flowTimer = setInterval(() => {
      if (this.disposed || !this.flowing || (!this.smoothed.length && !this.riverGrid?.dir) || document.hidden) return;
      this.streakTime += 0.05;
      this.drawFlowLines();
      if (this.showArrows) {
        this.arrowPhase = (this.arrowPhase + 0.06) % 1;
        this.drawArrows();
      }
      this.requestRender();
    }, 50);
  }
  private flowTimer: ReturnType<typeof setInterval> | null = null;

  /** Where a point of the terrain (patch units) is on screen, in pixels from the view's top left; null when it is behind the camera. */
  project(px: number, py: number, lift = 0.5): { x: number; y: number } | null {
    const t = this.terrain;
    if (!t) return null;
    const hgt = heightBilinear(t.heights, t.w, t.h, px, py, isNoData);
    const v = new THREE.Vector3();
    v.set(px - (t.w - 1) / 2, ((hgt ?? t.low) - t.low) * t.factor + lift, py - (t.h - 1) / 2);
    v.project(this.camera);
    if (v.z > 1 || v.z < -1) return null;
    return { x: ((v.x + 1) / 2) * this.host.clientWidth, y: ((1 - v.y) / 2) * this.host.clientHeight };
  }

  /**
   * Shows the model's gis vector layers (geometry in patch units): lines, outlines and points are draped just above
   * the terrain, and polygons are painted over the patch colors in the terrain's texture. An empty list clears them.
   */
  setGisLayers(layers: { color: string; geometry: PatchGeometry }[]): void {
    this.gis = layers;
    this.applyGis();
  }

  private applyGis(): void {
    for (const l of this.gisLines) { this.scene.remove(l); l.geometry.dispose(); (l.material as THREE.Material).dispose(); }
    this.gisLines = [];
    const had = this.mixActive();
    const t = this.terrain;
    const polys = this.gis.filter((l) => l.geometry.polygons.length);
    if (polys.length && this.texW) {
      const { w, h } = mixSize(this.texW, this.texH);
      const scale = w / this.texW;
      const o = new Uint8ClampedArray(w * h * 4);
      for (const l of polys) paintPolygons(o, w, h, scale, l.geometry.polygons, rgbOf(l.color), 0.45);
      this.overlay = o;
    } else this.overlay = null;
    if (t) {
      const lift = Math.max(0.15, this.extent * 0.0015);
      for (const l of this.gis) {
        const lines = [...l.geometry.lines];
        const length = totalLength(lines);
        const seg = segmentsOf(l.geometry, Math.max(0.5, length / 150000));
        const pos: number[] = [];
        for (let i = 0; i + 3 < seg.length; i += 4) {
          const ha = heightBilinear(t.heights, t.w, t.h, seg[i], seg[i + 1], isNoData);
          const hb = heightBilinear(t.heights, t.w, t.h, seg[i + 2], seg[i + 3], isNoData);
          if (ha === null || hb === null) continue;
          pos.push(
            seg[i] - (t.w - 1) / 2, (ha - t.low) * t.factor + lift, seg[i + 1] - (t.h - 1) / 2,
            seg[i + 2] - (t.w - 1) / 2, (hb - t.low) * t.factor + lift, seg[i + 3] - (t.h - 1) / 2,
          );
        }
        if (!pos.length) continue;
        const g = new THREE.BufferGeometry();
        g.setAttribute("position", new THREE.BufferAttribute(Float32Array.from(pos), 3));
        const ls = new THREE.LineSegments(g, new THREE.LineBasicMaterial({ color: parseInt(l.color.replace("#", ""), 16) }));
        this.scene.add(ls);
        this.gisLines.push(ls);
      }
    }
    if (had || this.mixActive()) {
      if (!this.mixActive() && !this.bg) { this.mixTexture?.dispose(); this.mixTexture = null; this.mixW = this.mixH = 0; }
      this.mix();
      this.showTexture();
    }
    this.requestRender();
  }

  /**
   * Draws the model's vector overlays (docs/view-overlays.md) as streaks carried a little above
   * the terrain: `streaks` in patch coordinates, from the overlay sample `o`, at this opacity.
   * Replaces the streaks drawn before. Nothing is drawn before the terrain exists, or over a
   * terrain of another size than the sample's world.
   */
  drawStreaks(o: OverlayFrame, streaks: Streaks[], opacity: number): void {
    const t = this.terrain;
    const total = streaks.reduce((n, s) => n + s.segments.length, 0);
    if (!t || t.w !== o.pw || t.h !== o.ph || total === 0) { this.fadeStreaks(0); return; }
    if (!this.streaks || this.streakRoom < total) {
      this.disposeStreaks();
      this.streakRoom = Math.max(total, 256);
      this.streakPositions = new Float32Array(this.streakRoom * RIBBON_POSITIONS);
      this.streakColors = new Float32Array(this.streakRoom * RIBBON_COLORS);
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.BufferAttribute(this.streakPositions, 3));
      g.setAttribute("color", new THREE.BufferAttribute(this.streakColors, 4));
      g.setIndex(new THREE.BufferAttribute(ribbonIndices(this.streakRoom), 1));
      // Not lit, and not written to the depth buffer: dust over the ground, behind the hills in front of it.
      this.streaks = new THREE.Mesh(g, new THREE.MeshBasicMaterial({ vertexColors: true, transparent: true, depthWrite: false, side: THREE.DoubleSide }));
      // The ribbons move every frame, so the mesh's first bounds would cull them wrongly.
      this.streaks.frustumCulled = false;
      this.scene.add(this.streaks);
    }
    const size = streakSize(this.extent);
    let n = 0;
    for (const s of streaks) {
      const c = new THREE.Color(s.color);
      n = writeRibbons(s.segments, o, t, [c.r, c.g, c.b], opacity, size, this.streakPositions, this.streakColors, n);
    }
    const g = this.streaks.geometry;
    g.getAttribute("position").needsUpdate = true;
    g.getAttribute("color").needsUpdate = true;
    g.setDrawRange(0, n * 6);
    this.streakShown = n;
    this.streaks.material.opacity = 1;
    this.streaks.visible = n > 0;
    this.requestRender();
  }

  /** Keeps the streaks as they are at this opacity (1 as drawn, 0 gone), as they fade out. */
  fadeStreaks(opacity: number): void {
    if (!this.streaks) return;
    this.streaks.visible = opacity > 0;
    this.streaks.material.opacity = opacity;
    this.requestRender();
  }

  /** How many streaks are drawn now, for the checks. */
  streakCount(): number {
    return this.streaks?.visible ? this.streakShown : 0;
  }

  private disposeStreaks(): void {
    if (!this.streaks) return;
    this.scene.remove(this.streaks);
    this.streaks.geometry.dispose();
    this.streaks.material.dispose();
    this.streaks = null;
    this.streakRoom = 0;
  }

  /**
   * Gives the scene the model's turtle shapes (in the order agent frames number them), or none to
   * draw only spheres. Each shape's solids are built the first time a turtle needs them.
   */
  setShapes(defs: ShapeDef[] | null): void {
    this.disposeShapeMeshes();
    for (const s of this.shapeSolids) { s?.marked?.dispose(); s?.fixed?.dispose(); }
    this.shapeSolids = [];
    this.shapeDefs = defs;
    this.layoutDirty = true;
    this.requestRender();
  }

  /** How turtles are drawn: as solids of their shapes (far ones as spheres), or all as spheres. */
  setTurtleStyle(style: TurtleStyle): void {
    if (style === this.style) return;
    this.style = style;
    this.layoutDirty = true;
    this.requestRender();
  }

  /** How many turtles are drawn as solid shapes and how many as spheres, for the view's caption. */
  turtleCounts(): { shapes: number; spheres: number } {
    return { ...this.drawn };
  }

  /**
   * Draws the turtles standing on the terrain and the links between them, or none for null. Which are drawn as shapes and
   * which as spheres depends on how far each is from the camera, and is decided again when the
   * camera moves.
   */
  setMarkers(m: Markers | null): void {
    this.markers = m && m.count > 0 ? m : null;
    this.pickGrid = null;
    this.layoutDirty = true;
    if (!this.markers) this.layoutTurtles();
    this.links = m?.links ?? null;
    this.drawLinks();
    this.requestRender();
  }

  /** How many links are drawn now, for the checks. */
  linkCount(): number {
    return this.linkLines ? this.links?.count ?? 0 : 0;
  }

  /** Lays the links over the terrain as it is now (links.ts); called again when either changes. */
  private drawLinks(): void {
    this.disposeLinks();
    const l = this.links, t = this.terrain;
    if (!l || !t) return;
    const shapes = layLinks(l, t, Math.max(0.15, this.extent * 0.0015));
    const c = new THREE.Color();
    const geometry = (positions: Float32Array, owner: Uint32Array) => {
      const colors = new Float32Array(positions.length);
      owner.forEach((i, k) => c.setRGB(l.rgb[i * 3] / 255, l.rgb[i * 3 + 1] / 255, l.rgb[i * 3 + 2] / 255, THREE.SRGBColorSpace).toArray(colors, k * 3));
      const g = new THREE.BufferGeometry();
      g.setAttribute("position", new THREE.BufferAttribute(positions, 3));
      g.setAttribute("color", new THREE.BufferAttribute(colors, 3));
      return g;
    };
    this.linkLines = new THREE.LineSegments(geometry(shapes.lines, shapes.lineLink), new THREE.LineBasicMaterial({ vertexColors: true }));
    this.scene.add(this.linkLines);
    if (shapes.faces.length) {
      this.linkFaces = new THREE.Mesh(geometry(shapes.faces, shapes.faceLink), new THREE.MeshBasicMaterial({ vertexColors: true, side: THREE.DoubleSide }));
      this.scene.add(this.linkFaces);
    }
  }

  private disposeLinks(): void {
    for (const o of [this.linkLines, this.linkFaces]) {
      if (!o) continue;
      this.scene.remove(o);
      o.geometry.dispose();
      (o.material as THREE.Material).dispose();
    }
    this.linkLines = this.linkFaces = null;
  }

  private solidsOf(i: number): { marked: THREE.BufferGeometry | null; fixed: THREE.BufferGeometry | null; height: number; upright: boolean } | null {
    const def = this.shapeDefs?.[i] ?? this.shapeDefs?.[0];
    if (!def) return null;
    const upright = standsUp(def.rotatable, this.stand);
    const key = (this.shapeDefs?.[i] ? i : 0) * 2 + (upright ? 1 : 0);
    let cached = this.shapeSolids[key];
    if (!cached) {
      const s = shapeSolids(def);
      const geo = (solid: Solid | null) => {
        if (!solid) return null;
        const g = new THREE.BufferGeometry();
        g.setAttribute("position", new THREE.BufferAttribute(solid.positions, 3));
        g.setAttribute("color", new THREE.BufferAttribute(solid.colors, 3));
        g.setIndex(new THREE.BufferAttribute(solid.indices, 1));
        g.computeVertexNormals();
        return g;
      };
      cached = {
        marked: geo(upright ? standUp(s.marked) : s.marked), fixed: geo(upright ? standUp(s.fixed) : s.fixed),
        height: shapeHeight(def), upright,
      };
      this.shapeSolids[key] = cached;
    }
    return cached;
  }

  private shapeSolids: ({ marked: THREE.BufferGeometry | null; fixed: THREE.BufferGeometry | null; height: number; upright: boolean } | undefined)[] = [];
  private stand: StandMode = "auto";

  /** How shapes stand: see `StandMode`. */
  setStand(mode: StandMode): void {
    if (mode === this.stand) return;
    this.stand = mode;
    this.disposeShapeMeshes();
    for (const c of this.shapeSolids) { c?.marked?.dispose(); c?.fixed?.dispose(); }
    this.shapeSolids = [];
    this.layoutDirty = true;
    this.requestRender();
  }

  /** The instanced mesh for a shape's marked or fixed solid, with room for `need` instances. */
  private meshFor(key: string, geo: THREE.BufferGeometry, fixed: boolean, need: number): THREE.InstancedMesh {
    let mesh = this.shapeMeshes.get(key);
    if (!mesh || mesh.capacity < need) {
      if (mesh) { this.scene.remove(mesh.mesh); mesh.mesh.material.dispose(); }
      const capacity = Math.max(16, Math.ceil(need * 1.5));
      const im = new THREE.InstancedMesh(geo, new THREE.MeshLambertMaterial(fixed ? { vertexColors: true, emissive: 0x6a6a6a } : { emissive: 0x6a6a6a }), capacity);
      this.scene.add(im);
      mesh = { mesh: im, capacity };
      this.shapeMeshes.set(key, mesh);
    }
    return mesh.mesh;
  }

  private disposeShapeMeshes(): void {
    for (const { mesh } of this.shapeMeshes.values()) { this.scene.remove(mesh); mesh.material.dispose(); }
    this.shapeMeshes.clear();
  }

  /** Puts every turtle in its place: a shape solid up close, a sphere when it would cover only a few pixels. */
  private layoutTurtles(): void {
    this.layoutDirty = false;
    const t = this.terrain, m = this.markers;
    this.drawn = { shapes: 0, spheres: 0 };
    if (!m || !t) {
      this.clearMarkers();
      for (const { mesh } of this.shapeMeshes.values()) mesh.count = 0;
      return;
    }
    const useShapes = this.style === "shapes" && !!this.shapeDefs?.length;
    const ppu = this.host.clientHeight / (2 * Math.tan((22.5 * Math.PI) / 180));
    const cam = this.camera.position;
    const dummy = new THREE.Object3D();
    const color = new THREE.Color();
    const base = Math.max(0.5, this.extent * 0.004);
    const groups = new Map<number, number[]>();
    const spheres: number[] = [];
    const at = (i: number): [number, number, number] => {
      const hgt = heightAt(t.heights, t.w, t.h, m.px[i], m.py[i]);
      return [m.px[i] - (t.w - 1) / 2, ((hgt ?? t.low) - t.low) * t.factor, m.py[i] - (t.h - 1) / 2];
    };
    for (let i = 0; i < m.count; i++) {
      let asShape = useShapes;
      if (asShape) {
        const [x, y, z] = at(i);
        const d = Math.hypot(cam.x - x, cam.y - y, cam.z - z);
        asShape = drawAsShape(m.size[i], d, ppu);
      }
      if (asShape) {
        const g = groups.get(m.shape[i]);
        if (g) g.push(i); else groups.set(m.shape[i], [i]);
      } else spheres.push(i);
    }
    // The shapes.
    for (const mesh of this.shapeMeshes.values()) mesh.mesh.count = 0;
    const who = new Map<THREE.InstancedMesh, number[]>();
    for (const [shape, list] of groups) {
      const solids = this.solidsOf(shape);
      if (!solids) { spheres.push(...list); continue; }
      for (const fixed of [false, true]) {
        const geo = fixed ? solids.fixed : solids.marked;
        if (!geo) continue;
        const mesh = this.meshFor(`${shape}:${fixed ? "f" : "m"}`, geo, fixed, list.length);
        list.forEach((i, k) => {
          const [x, y, z] = at(i);
          dummy.position.set(x, y, z);
          // An upright shape turns to face the camera about the vertical axis; a flat one turns with the turtle's heading.
          dummy.rotation.y = solids.upright ? Math.atan2(cam.x - x, cam.z - z) : shapeRotatable(this.shapeDefs, shape) ? (-m.heading[i] * Math.PI) / 180 : 0;
          dummy.scale.set(m.size[i], m.size[i], m.size[i]);
          dummy.updateMatrix();
          mesh.setMatrixAt(k, dummy.matrix);
          if (!fixed) mesh.setColorAt(k, color.setRGB(m.rgb[i * 3] / 255, m.rgb[i * 3 + 1] / 255, m.rgb[i * 3 + 2] / 255, THREE.SRGBColorSpace));
        });
        mesh.count = list.length;
        mesh.instanceMatrix.needsUpdate = true;
        if (!fixed && mesh.instanceColor) mesh.instanceColor.needsUpdate = true;
        mesh.computeBoundingSphere();
        who.set(mesh, list.map((i) => m.who[i]));
      }
      this.drawn.shapes += list.length;
    }
    this.shapeWho = who;
    // The spheres.
    this.drawn.spheres = spheres.length;
    if (!spheres.length) { this.clearMarkers(); return; }
    if (!this.markerMesh || this.markerCapacity < spheres.length) {
      this.clearMarkers();
      this.markerCapacity = Math.max(16, Math.ceil(spheres.length * 1.5));
      this.markerMesh = new THREE.InstancedMesh(new THREE.SphereGeometry(1, 8, 6), new THREE.MeshLambertMaterial({}), this.markerCapacity);
      this.scene.add(this.markerMesh);
    }
    spheres.forEach((i, k) => {
      const [x, y, z] = at(i);
      const r = base * Math.min(4, Math.sqrt(m.size[i]));
      dummy.rotation.y = 0;
      dummy.position.set(x, y + r, z);
      dummy.scale.set(r, r, r);
      dummy.updateMatrix();
      this.markerMesh!.setMatrixAt(k, dummy.matrix);
      this.markerMesh!.setColorAt(k, color.setRGB(m.rgb[i * 3] / 255, m.rgb[i * 3 + 1] / 255, m.rgb[i * 3 + 2] / 255, THREE.SRGBColorSpace));
    });
    this.markerMesh.count = spheres.length;
    this.markerMesh.instanceMatrix.needsUpdate = true;
    if (this.markerMesh.instanceColor) this.markerMesh.instanceColor.needsUpdate = true;
    this.markerMesh.computeBoundingSphere();
    this.markerWho = spheres.map((i) => m.who[i]);
  }

  private clearMarkers(): void {
    if (!this.markerMesh) return;
    this.scene.remove(this.markerMesh);
    this.markerMesh.geometry.dispose();
    this.markerMesh.material.dispose();
    this.markerMesh = null;
    this.markerCapacity = 0;
  }

  /** The patch (column and row from the top, fractional) under a point of the canvas, or null off the terrain. */
  pickTerrain(clientX: number, clientY: number): { px: number; py: number } | null {
    const t = this.terrain;
    if (!t) return null;
    const r = this.renderer.domElement.getBoundingClientRect();
    this.raycaster.setFromCamera(new THREE.Vector2(((clientX - r.left) / r.width) * 2 - 1, -(((clientY - r.top) / r.height) * 2 - 1)), this.camera);
    const { origin: o, direction: d } = this.raycaster.ray;
    if (Math.abs(d.y) < 1e-9) return null;
    // Cut the ray with a horizontal plane, then with the plane at the height found there, a few times.
    let y = 0, px = 0, py = 0;
    for (let i = 0; i < 4; i++) {
      const s = (y - o.y) / d.y;
      if (s < 0) return null;
      px = o.x + s * d.x + (t.w - 1) / 2;
      py = o.z + s * d.z + (t.h - 1) / 2;
      if (px < -0.5 || py < -0.5 || px > t.w - 0.5 || py > t.h - 0.5) return null;
      const hgt = heightAt(t.heights, t.w, t.h, px, py);
      if (hgt === null) return null;
      y = (hgt - t.low) * t.factor;
    }
    return { px, py };
  }

  /** How many patches one pixel covers at the middle of the view (for a scale bar). */
  patchesPerPixel(): number {
    const dist = this.camera.position.distanceTo(this.controls.target);
    return (2 * dist * Math.tan((22.5 * Math.PI) / 180)) / Math.max(1, this.host.clientHeight);
  }

  /** The camera's angle around the terrain, in radians: 0 looking from the south, so north is up the screen. */
  azimuth(): number {
    return this.controls.getAzimuthalAngle();
  }

  /** A grid over the turtles' places, built when the first pick after new markers asks for it (O(n), once per sample). */
  private pickGrid: PointGrid | null = null;

  /**
   * The `who` of the turtle nearest a point of the canvas (client coordinates) within `radiusPx` screen pixels, or null: a bounded search,
   * not a ray test. The turtles near the ground point under the pointer (at most 256, from the grid) are projected to the screen, as a
   * short vertical stroke from their feet to their tops, and the one whose stroke passes nearest the pointer wins. Adds no draw pass.
   */
  pickNear(clientX: number, clientY: number, radiusPx: number): number | null {
    const m = this.markers, t = this.terrain;
    if (!m || !t) return null;
    const ground = this.pickTerrain(clientX, clientY);
    if (!ground) return null;
    if (!this.pickGrid) {
      this.pickGrid = new PointGrid(m.px, m.py, 0, 0, t.w, t.h, cellFor(t.w * t.h), m.count);
      this.biggest = 1;
      for (let i = 0; i < m.count; i++) if (m.size[i] > this.biggest) this.biggest = m.size[i];
    }
    const r = this.renderer.domElement.getBoundingClientRect();
    const sx = clientX - r.left, sy = clientY - r.top;
    // A standing turtle shows above its ground point, so its ground point can be some way toward the camera from the pointer's.
    const reach = this.patchesPerPixel() * radiusPx * 1.5 + 2 + Math.min(10, this.biggest);
    let best = -1, bd = radiusPx;
    for (const i of this.pickGrid.near(ground.px, ground.py, reach)) {
      const a = this.project(m.px[i], m.py[i]), b = this.project(m.px[i], m.py[i], 0.5 + Math.min(10, m.size[i]));
      if (!a || !b) continue;
      const d = distToSegment(sx, sy, a.x, a.y, b.x, b.y);
      if (d <= bd) { bd = d; best = i; }
    }
    return best < 0 ? null : m.who[best];
  }

  private biggest = 1;

  /** The `who` of up to `max` turtles drawn now, nearest the middle of the world first (for stepping through them with the keys). */
  nearCenter(max = 50): number[] {
    const m = this.markers, t = this.terrain;
    if (!m || !t) return [];
    const cx = (t.w - 1) / 2, cy = (t.h - 1) / 2;
    const order = Array.from({ length: m.count }, (_, i) => i).sort((a, b) => Math.hypot(m.px[a] - cx, m.py[a] - cy) - Math.hypot(m.px[b] - cx, m.py[b] - cy));
    return order.slice(0, max).map((i) => m.who[i]);
  }

  /** Where a turtle drawn now stands (column and row, fractional) and how big it is, or null when it is not drawn. */
  markerPoint(who: number): { px: number; py: number; size: number } | null {
    const m = this.markers;
    if (!m) return null;
    for (let i = 0; i < m.count; i++) if (m.who[i] === who) return { px: m.px[i], py: m.py[i], size: m.size[i] };
    return null;
  }

  /** The `who` of the turtle drawn under a point of the canvas (client coordinates), or null. */
  pick(clientX: number, clientY: number): number | null {
    const meshes: THREE.InstancedMesh[] = [...this.shapeWho.keys()];
    if (this.markerMesh) meshes.push(this.markerMesh);
    if (!meshes.length) return null;
    const r = this.renderer.domElement.getBoundingClientRect();
    this.raycaster.setFromCamera(new THREE.Vector2(((clientX - r.left) / r.width) * 2 - 1, -(((clientY - r.top) / r.height) * 2 - 1)), this.camera);
    const hit = this.raycaster.intersectObjects(meshes)[0] as unknown as { instanceId?: number; object?: THREE.InstancedMesh } | undefined;
    if (!hit || hit.instanceId === undefined || !hit.object) return null;
    return hit.object === this.markerMesh ? this.markerWho[hit.instanceId] : this.shapeWho.get(hit.object)?.[hit.instanceId] ?? null;
  }

  /** Puts the camera where the whole terrain shows, looking from the south. */
  /** The tilt from straight down (degrees) that Reset view and the first view use: about 20 is a map's, 49 the oblique. */
  private tilt = 49;
  setDefaultTilt(deg: number): void {
    if (deg === this.tilt) return;
    this.tilt = deg;
    if (this.terrain) this.fit();
  }

  fit(): void {
    const e = this.extent;
    // A narrow picture (each half of Compare side by side) stands farther back, so the whole terrain fits across it.
    const aspect = this.camera.aspect || 1;
    const a = (this.tilt * Math.PI) / 180, d = (this.tilt < 35 ? e * 1.5 : e * 1.063) * Math.max(1, 1.3 / aspect);
    this.camera.position.set(0, d * Math.cos(a), d * Math.sin(a));
    this.camera.near = e / 1000;
    this.camera.far = e * 50;
    this.camera.updateProjectionMatrix();
    this.controls.target.set(0, 0, 0);
    this.controls.update();
    this.fitted = true;
    this.requestRender();
  }

  /** The mean frames per second over the frames drawn since the last call, or null when there were too few. */
  takeFps(): number | null {
    return this.core.takeFps();
  }

  requestRender(): void {
    this.core.requestRender();
  }

  /** The renderer's report, for the view's caption and the checks. */
  info(): { webgl2: boolean; triangles: number } {
    return this.core.info();
  }

  dispose(): void {
    this.core.dispose(() => {
      this.controls.dispose();
      this.clearMarkers();
      if (this.flowTimer) clearInterval(this.flowTimer);
      for (const m of [...this.waterMeshes, ...this.arrowMeshes, ...(this.streakMesh ? [this.streakMesh] : [])]) { m.geometry.dispose(); m.material.dispose(); }
      this.natural?.dispose();
      for (const l of this.gisLines) { l.geometry.dispose(); (l.material as THREE.Material).dispose(); }
      this.disposeStreaks();
      this.disposeLinks();
      this.disposeShapeMeshes();
      for (const c of this.shapeSolids) { c?.marked?.dispose(); c?.fixed?.dispose(); }
      this.texture?.dispose();
      this.mixTexture?.dispose();
      if (this.mesh) {
        this.mesh.geometry.dispose();
        (this.mesh.material as THREE.Material).dispose();
      }
    });
  }
}

/** Whether the model's shape turns with the turtle's heading (the 2D view's rule). */
function shapeRotatable(defs: ShapeDef[] | null, i: number): boolean {
  return !!(defs?.[i] ?? defs?.[0])?.rotatable;
}
