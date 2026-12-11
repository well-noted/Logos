// What every three.js view of the app shares: the renderer in its host element, the scene and the camera, drawing on the next
// animation frame, following the host's size, the frame rate seen while the camera moves, and letting everything go. The views
// (the network's floors, the points, the landscape) draw their own contents on top and keep their own cameras' controls.
// three.js comes from the app's own bundle, never a CDN; the files that import this one are loaded on first use.

import * as THREE from "three";

/** Whether this WebView can draw at all (WebGL2 is what three.js needs). */
export function webgl2Supported(): boolean {
  try {
    return !!document.createElement("canvas").getContext("webgl2");
  } catch {
    return false;
  }
}

export interface CoreOptions {
  /** The camera's field of view in degrees, and its near and far planes. */
  fov: number;
  near: number;
  far: number;
  /** The view takes every touch itself (no scrolling or zooming of the page under a finger). */
  touchNone?: boolean;
  /** Keep the time between frames, for `takeFps`. */
  timing?: boolean;
}

export class SceneCore {
  readonly renderer: THREE.WebGLRenderer;
  readonly scene = new THREE.Scene();
  readonly camera: THREE.PerspectiveCamera;
  /** Called after each frame is drawn (the panel moves its labels then). */
  onDraw: (() => void) | null = null;
  /** Called just before each frame is drawn. */
  beforeDraw: (() => void) | null = null;
  disposed = false;
  private ro: ResizeObserver | null = null;
  private pending = false;
  private frameMs: number[] = [];
  private last = 0;

  constructor(private host: HTMLElement, private opts: CoreOptions) {
    this.camera = new THREE.PerspectiveCamera(opts.fov, 1, opts.near, opts.far);
    this.renderer = new THREE.WebGLRenderer({ antialias: true });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    host.appendChild(this.renderer.domElement);
    this.renderer.domElement.style.display = "block";
    if (opts.touchNone) this.renderer.domElement.style.touchAction = "none";
  }

  /** Follows the host's size from now on, and draws once. */
  start(): void {
    this.ro = new ResizeObserver(() => this.resize());
    this.ro.observe(this.host);
    this.resize();
  }

  resize(): void {
    const w = Math.max(1, this.host.clientWidth), h = Math.max(1, this.host.clientHeight);
    this.renderer.setSize(w, h, false);
    this.renderer.domElement.style.width = "100%";
    this.renderer.domElement.style.height = "100%";
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    this.requestRender();
  }

  requestRender(): void {
    if (this.pending || this.disposed) return;
    this.pending = true;
    requestAnimationFrame(() => {
      this.pending = false;
      if (this.disposed) return;
      this.beforeDraw?.();
      const t = performance.now();
      this.renderer.render(this.scene, this.camera);
      if (this.opts.timing) {
        // Only a frame that follows another closely says how fast the view draws while it is moving.
        if (this.last && t - this.last < 250) this.frameMs.push(t - this.last);
        this.last = t;
      }
      this.onDraw?.();
    });
  }

  /** The mean frames per second over the frames drawn since the last call, or null when there were too few. */
  takeFps(): number | null {
    const f = this.frameMs;
    this.frameMs = [];
    if (f.length < 10) return null;
    return 1000 / (f.reduce((a, b) => a + b, 0) / f.length);
  }

  /** The renderer's report, for the view's caption and the checks. */
  info(): { webgl2: boolean; triangles: number } {
    return { webgl2: this.renderer.capabilities.isWebGL2, triangles: this.renderer.info.render.triangles };
  }

  /** Stops drawing, lets `release` free what the view made, then the renderer, and takes the canvas out of the page. */
  dispose(release: () => void): void {
    this.disposed = true;
    this.ro?.disconnect();
    release();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }
}
