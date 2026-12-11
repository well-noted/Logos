// Loads the optional MapLibre package from its install folder (maplibre_pkg.rs): the files are read by
// the host and turned into blob URLs, so no file URL or network address is ever fetched. The engine is one
// self-contained module, and its worker is handed over with `setWorkerUrl`. The app's content-security
// policy allows blob scripts and workers for this (src-tauri / tauri.conf.json).

import { invoke } from "@tauri-apps/api/core";

/** The few MapLibre calls the map view makes (the package ships its own, larger, type declarations that are not installed). */
export interface MapLibreMap {
  on(type: string, listener: (e?: unknown) => void): void;
  once(type: string, listener: (e?: unknown) => void): void;
  addSource(id: string, source: unknown): void;
  addLayer(layer: unknown, before?: string): void;
  getLayer(id: string): unknown;
  getSource(id: string): ({ setData?(data: unknown): void } | undefined);
  removeLayer(id: string): void;
  removeSource(id: string): void;
  setPaintProperty(layer: string, name: string, value: unknown): void;
  setLayoutProperty(layer: string, name: string, value: unknown): void;
  fitBounds(bounds: [[number, number], [number, number]], options?: { padding?: number; duration?: number }): void;
  unproject(point: [number, number]): { lng: number; lat: number };
  getZoom(): number;
  project(lngLat: [number, number]): { x: number; y: number };
  getMinZoom(): number;
  getMaxZoom(): number;
  scrollZoom: { enable(): void; disable(): void };
  easeTo(options: { zoom?: number; around?: { lng: number; lat: number }; duration?: number; easing?: (t: number) => number }): void;
  getCanvas(): HTMLCanvasElement;
  dragPan: { enable(): void; disable(): void };
  off(type: string, listener: (e?: unknown) => void): void;
  resize(): void;
  remove(): void;
}
export interface MapLibreModule {
  Map: new (options: { container: HTMLElement; style: unknown; attributionControl?: boolean; renderWorldCopies?: boolean; center?: [number, number]; zoom?: number }) => MapLibreMap;
  addProtocol(scheme: string, load: (params: { url: string }, abort: AbortController) => Promise<{ data: ArrayBuffer | Uint8Array }>): void;
  removeProtocol(scheme: string): void;
  setWorkerUrl(url: string): void;
}

let loaded: Promise<MapLibreModule> | null = null;
let urls: string[] = [];

async function file(path: string): Promise<Uint8Array> {
  return new Uint8Array(await invoke<ArrayBuffer>("maplibre_file", { path }));
}

/** Loads MapLibre once; a failure is not remembered, so installing it and trying again works. */
export function loadMapLibre(): Promise<MapLibreModule> {
  if (!loaded) {
    loaded = (async () => {
      const [engine, worker, css] = await Promise.all([file("maplibre-gl.mjs"), file("maplibre-gl-worker.mjs"), file("maplibre-gl.css")]);
      const blob = (data: Uint8Array, type: string) => { const u = URL.createObjectURL(new Blob([data as BlobPart], { type })); urls.push(u); return u; };
      if (!document.getElementById("maplibre-css")) {
        const style = document.createElement("style");
        style.id = "maplibre-css";
        style.textContent = new TextDecoder().decode(css);
        document.head.appendChild(style);
      }
      const mod = (await import(/* @vite-ignore */ blob(engine, "text/javascript"))) as MapLibreModule;
      mod.setWorkerUrl(blob(worker, "text/javascript"));
      return mod;
    })().catch((e) => { loaded = null; throw e; });
  }
  return loaded;
}

/** Forgets the loaded engine (after Remove), so a reinstall loads fresh. */
export function forgetMapLibre(): void {
  loaded = null;
  for (const u of urls) URL.revokeObjectURL(u);
  urls = [];
  document.getElementById("maplibre-css")?.remove();
}
