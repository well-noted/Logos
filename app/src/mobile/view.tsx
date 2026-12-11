// The model's view on a phone: the rendered frames the desktop's view shows, sent by
// the companion as JPEG at a rate the phone chooses, 5 a second unless changed, with the model's
// view overlays drawn over them by the desktop's own code (overlays.ts). Nothing is sent while
// the view is paused, the Interface isn't shown, or the page is hidden.

import { useEffect, useRef, useState } from "preact/hooks";
import { decode } from "../view2d/frames";
import { type OverlayFrame, type OverlaySource, bindOverlayCanvas } from "../map/overlays";
import { ApiError, watch } from "./api";
import { shown as model } from "./state";

const RATES = [1, 2, 5, 10, 15];
const RATE_KEY = "logos-companion-view-fps";
const ON_KEY = "logos-companion-view-on";

function load(key: string): string | null {
  try { return localStorage.getItem(key); } catch { return null; }
}
function save(key: string, value: string) {
  try { localStorage.setItem(key, value); } catch { /* private browsing: kept for this page only */ }
}

function visible() {
  return document.visibilityState === "visible";
}

/** The overlay samples of one live view, for `bindOverlayCanvas`. */
class Overlays implements OverlaySource {
  overlays: OverlayFrame | null = null;
  overlayVersion = 0;
  private listeners = new Set<() => void>();
  receive(sample: ArrayBuffer) {
    const o = decode(sample).overlays;
    if (!o) return;
    this.overlays = o.overlays.length || o.problems.length ? o : null;
    this.overlayVersion++;
    for (const l of this.listeners) l();
  }
  subscribe(l: () => void) {
    this.listeners.add(l);
    return () => { this.listeners.delete(l); };
  }
}

const running = () => model.value?.model.running ?? false;

export function LiveView({ id }: { id: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const overlayCanvas = useRef<HTMLCanvasElement>(null);
  const [overlays] = useState(() => new Overlays());
  const [notes, setNotes] = useState<string[]>([]);
  const [on, setOn] = useState(load(ON_KEY) !== "off");
  const [fps, setFps] = useState(() => {
    const n = Number(load(RATE_KEY));
    return RATES.includes(n) ? n : 5;
  });
  const [shown, setShown] = useState(visible());
  const [attempt, setAttempt] = useState(0);
  const [problem, setProblem] = useState<string | null>(null);
  const [waiting, setWaiting] = useState(true);
  const [rate, setRate] = useState<string>("");

  useEffect(() => {
    const changed = () => setShown(visible());
    document.addEventListener("visibilitychange", changed);
    return () => document.removeEventListener("visibilitychange", changed);
  }, []);

  // The overlays are drawn over the picture, at its size, moving while the model runs.
  useEffect(() => {
    const c = overlayCanvas.current;
    if (!on || !c) return;
    const unbind = bindOverlayCanvas(c, overlays,
      () => canvas.current && canvas.current.width > 0 ? { width: canvas.current.width, height: canvas.current.height } : null,
      running, (l) => model.subscribe(l));
    const off = overlays.subscribe(() => {
      const o = overlays.overlays;
      setNotes(o ? [
        ...o.overlays.flatMap((d) => d.error ? [`Overlay ${d.name} can't be drawn: ${d.error}`]
          : d.kind !== "vector" ? [`Overlay ${d.name}: ${d.kind} overlays aren't drawn yet.`] : []),
        ...o.problems.map((p) => `Code line ${p.line}: ${p.message}`),
      ] : []);
    });
    return () => { unbind(); off(); };
  }, [on, overlays]);

  useEffect(() => {
    if (!on || !shown) return;
    setProblem(null);
    setWaiting(true);
    let frames = 0, bytes = 0, since = performance.now();
    let drawing = false;
    let next: Blob | null = null;
    let retry = 0;
    const draw = async (jpeg: Blob) => {
      if (drawing) { next = jpeg; return; }
      drawing = true;
      try {
        for (let j: Blob | null = jpeg; j; j = next, next = null) {
          const picture = await createImageBitmap(j);
          const c = canvas.current;
          const ctx = c?.getContext("2d", { alpha: false });
          if (c && ctx) {
            if (c.width !== picture.width || c.height !== picture.height) {
              c.width = picture.width;
              c.height = picture.height;
            }
            ctx.drawImage(picture, 0, 0);
          }
          picture.close();
        }
      } catch { /* a frame that doesn't decode is skipped */ }
      drawing = false;
    };
    const timer = window.setInterval(() => {
      const s = (performance.now() - since) / 1000;
      setRate(frames ? `${Math.round(frames / s)} a second · ${Math.round(bytes / s / 1024)} kB/s` : "");
      frames = 0; bytes = 0; since = performance.now();
    }, 2000);
    const stop = watch(id, fps, (f) => {
      frames++;
      setWaiting(false);
      void draw(f.jpeg);
    }, (sample) => overlays.receive(sample), (n) => { bytes += n; }, (e) => {
      // Refused: say why and don't ask again. Lost: try again shortly.
      if (e instanceof ApiError && e.status >= 400 && e.status < 500) {
        setProblem(e.message);
        return;
      }
      retry = window.setTimeout(() => setAttempt((a) => a + 1), 2000);
    });
    return () => { stop(); window.clearInterval(timer); window.clearTimeout(retry); setRate(""); };
  }, [id, on, fps, shown, attempt]);

  const toggle = () => { save(ON_KEY, on ? "off" : "on"); setOn(!on); };
  const choose = (n: number) => { save(RATE_KEY, String(n)); setFps(n); };

  return (
    <section class="card live" aria-label="View">
      <div class="row">
        <span>View</span>
        <span class="muted small">{on ? rate : ""}</span>
      </div>
      {on && (
        <div class="screen">
          <div class="picture">
            <canvas ref={canvas} role="img" aria-label="The model's view" />
            <canvas ref={overlayCanvas} class="overlay" aria-hidden="true" />
          </div>
          {waiting && !problem && <span class="muted small waiting">Waiting for the view…</span>}
        </div>
      )}
      {on && notes.map((n) => <p key={n} class="muted small">{n}</p>)}
      {problem && <p class="err small" role="alert">{problem}</p>}
      <div class="row controls">
        <button class="small" aria-pressed={on} onClick={toggle}>{on ? "Pause view" : "Show view"}</button>
        <label class="small muted rate">
          Frames a second
          <select value={String(fps)} onChange={(e) => choose(Number((e.target as HTMLSelectElement).value))}>
            {RATES.map((n) => <option key={n} value={String(n)}>{n}</option>)}
          </select>
        </label>
      </div>
    </section>
  );
}
