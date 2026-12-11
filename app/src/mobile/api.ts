// Calls to the mobile companion's listener (crates/logos-app/src/companion.rs), over HTTPS on
// the same origin. The phone's token is kept in this origin's storage and sent as a bearer
// token; it never goes in an address.

import { signal } from "@preact/signals";

const KEY = "logos-companion-token";

function stored(): string | null {
  try { return localStorage.getItem(KEY); } catch { return null; }
}

export const token = signal<string | null>(stored());

export function setToken(t: string | null) {
  try {
    if (t) localStorage.setItem(KEY, t);
    else localStorage.removeItem(KEY);
  } catch { /* private browsing: the token lasts for this page only */ }
  token.value = t;
}

export class ApiError extends Error {
  constructor(message: string, readonly status: number) { super(message); }
}

function headers(): Record<string, string> {
  const h: Record<string, string> = { "Content-Type": "application/json" };
  if (token.value) h["Authorization"] = "Bearer " + token.value;
  return h;
}

export async function api<T>(method: "GET" | "POST", path: string, body?: unknown): Promise<T> {
  const r = await fetch(path, {
    method, headers: headers(), cache: "no-store",
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const data = await r.json().catch(() => ({}));
  if (!r.ok) {
    if (r.status === 401) setToken(null);
    throw new ApiError((data as { error?: string }).error || `Logos answered ${r.status}`, r.status);
  }
  return data as T;
}

export interface ViewFrame { ticks: number | null; width: number; height: number; jpeg: Blob }

/** Follows a model's live view at `fps` frames a second until the stream ends or `stop` is
 * called. Each message is its length (u32), then its kind (u8): a rendered frame (1) has
 * padding to 8, ticks (f64), width and height (u32) and a JPEG; an overlay sample (3) is as
 * the desktop's view stream has it, for `decode` in frames.ts. A length of zero says the stream
 * is still there (`view_message` in companion.rs). `onBytes` counts what came. */
export function watch(id: number, fps: number, onFrame: (f: ViewFrame) => void, onOverlays: (sample: ArrayBuffer) => void,
  onBytes: (n: number) => void, onEnd: (error: unknown) => void): () => void {
  const stop = new AbortController();
  (async () => {
    const r = await fetch(`/api/view?id=${id}&fps=${fps}`, { headers: headers(), cache: "no-store", signal: stop.signal });
    if (!r.ok || !r.body) {
      if (r.status === 401) setToken(null);
      const data = await r.json().catch(() => ({}));
      throw new ApiError((data as { error?: string }).error || `Logos answered ${r.status}`, r.status);
    }
    const reader = r.body.getReader();
    let buffer = new Uint8Array(0);
    for (;;) {
      const { value, done } = await reader.read();
      if (done) return;
      const joined = new Uint8Array(buffer.length + value.length);
      joined.set(buffer);
      joined.set(value, buffer.length);
      buffer = joined;
      while (buffer.length >= 4) {
        const dv = new DataView(buffer.buffer, buffer.byteOffset, buffer.byteLength);
        const n = dv.getUint32(0, true);
        if (buffer.length < 4 + n) break;
        onBytes(4 + n);
        const kind = n > 0 ? buffer[4] : 0;
        if (kind === 1 && n >= 24) {
          const t = dv.getFloat64(12, true);
          onFrame({
            ticks: Number.isNaN(t) ? null : t, width: dv.getUint32(20, true), height: dv.getUint32(24, true),
            jpeg: new Blob([buffer.slice(28, 4 + n)], { type: "image/jpeg" }),
          });
        } else if (kind === 3) {
          // A buffer of its own, so its columns start where the desktop's do.
          onOverlays(buffer.slice(4, 4 + n).buffer);
        }
        buffer = buffer.slice(4 + n);
      }
    }
  })().then(() => onEnd(null), (e) => { if (!stop.signal.aborted) onEnd(e); });
  return () => stop.abort();
}

/** Follows the app's events until the stream ends or `stop` is called; `onEnd` says why. */
export function follow(onEvent: (name: string, data: unknown) => void, onEnd: (error: unknown) => void): () => void {
  const stop = new AbortController();
  (async () => {
    const r = await fetch("/api/events", { headers: headers(), cache: "no-store", signal: stop.signal });
    if (!r.ok || !r.body) {
      if (r.status === 401) setToken(null);
      throw new ApiError(`Logos answered ${r.status}`, r.status);
    }
    const reader = r.body.getReader();
    const text = new TextDecoder();
    let buffer = "";
    for (;;) {
      const { value, done } = await reader.read();
      if (done) return;
      buffer += text.decode(value, { stream: true });
      let end: number;
      while ((end = buffer.indexOf("\n\n")) >= 0) {
        const block = buffer.slice(0, end);
        buffer = buffer.slice(end + 2);
        let name = "";
        let data = "";
        for (const line of block.split("\n")) {
          if (line.startsWith("event: ")) name = line.slice(7);
          else if (line.startsWith("data: ")) data += line.slice(6);
        }
        if (!name) continue;
        try { onEvent(name, JSON.parse(data)); } catch { /* a malformed event is skipped */ }
      }
    }
  })().then(() => onEnd(null), (e) => { if (!stop.signal.aborted) onEnd(e); });
  return () => stop.abort();
}
