// Which images and videos in a model's Info text may reach another computer when the Info tab
// shows them. One loads if it
// was in the model when it was opened, or the user typed or pasted it in the Info editor, or the
// user pressed "Load images" while it showed. Any other, such as one the assistant or another
// program wrote (model.set_info, an undo of the user's step, a reload from disk), is held: the
// Info tab shows a placeholder naming its host, and nothing is fetched until the user asks.
//
// The addresses allowed are kept per open model for this run of the app. The ones held are also
// kept in the webview's storage under the model's file, so one the assistant wrote and the user
// saved without looking is still held when the model is opened again (it would otherwise count
// as "in the model when it was opened"). A model that arrives from elsewhere with web images
// shows them, as NetLogo does.

import { remoteMedia } from "./markdown";

/** Where the held addresses are kept between runs: by model file. */
export interface HeldStore {
  get(path: string): string[];
  set(path: string, held: string[]): void;
}

const PREFIX = "logos.info.held:";

/** The webview's storage, or nothing where it is unavailable. */
export const webStore: HeldStore = {
  get(path) {
    try {
      const v = JSON.parse(localStorage.getItem(PREFIX + path) ?? "[]");
      return Array.isArray(v) ? v.filter((s): s is string => typeof s === "string") : [];
    } catch { return []; }
  },
  set(path, held) {
    try {
      if (held.length) localStorage.setItem(PREFIX + path, JSON.stringify(held));
      else localStorage.removeItem(PREFIX + path);
    } catch { /* no storage */ }
  },
};

interface Origin { path: string; allowed: Set<string>; held: string[] }

/** The open models' origins, by model id. */
export class InfoOrigins {
  private models = new Map<number, Origin>();
  constructor(private store: HeldStore = webStore) {}

  /** A model was opened: what its Info has may load, but for what was held when it was last
   * open here. A reload of a model already open keeps what it had. */
  opened(id: number, path: string, info: string) {
    const known = this.models.get(id);
    if (known) {
      known.path = path;
      this.seen(id, info);
      return;
    }
    const before = new Set(this.store.get(path));
    const o: Origin = { path, allowed: new Set(remoteMedia(info).filter((s) => !before.has(s))), held: [] };
    this.models.set(id, o);
    this.seen(id, info);
  }

  /** The user's own edit in the Info editor (typing, pasting): addresses it added may load. */
  typed(id: number, before: string, after: string) {
    const o = this.models.get(id);
    if (!o) return;
    const had = new Set(remoteMedia(before));
    for (const s of remoteMedia(after)) if (!had.has(s)) o.allowed.add(s);
    this.seen(id, after);
  }

  /** The Info text now, however it changed: any address not allowed is held, and kept as held
   * for the model's file. Returns the held addresses. */
  seen(id: number, info: string): string[] {
    const o = this.models.get(id);
    if (!o) return [];
    const held = remoteMedia(info).filter((s) => !o.allowed.has(s));
    if (held.join("\n") !== o.held.join("\n")) {
      o.held = held;
      this.store.set(o.path, held);
    }
    return held;
  }

  /** "Load images": everything the Info has now may load. */
  loadAll(id: number, info: string) {
    const o = this.models.get(id);
    if (!o) return;
    for (const s of remoteMedia(info)) o.allowed.add(s);
    this.seen(id, info);
  }

  /** Save As to another file: the held addresses go with the model to its new file and id. */
  moved(from: number, to: number, path: string) {
    const o = this.models.get(from);
    if (!o) return;
    this.models.delete(from);
    this.models.set(to, { path, allowed: o.allowed, held: o.held });
    this.store.set(path, o.held);
  }

  /** The model was closed. What is held stays in the store. */
  closed(id: number) {
    this.models.delete(id);
  }

  /** Whether an address may load in this model's Info tab. Unknown models load nothing. */
  allows(id: number, src: string): boolean {
    return this.models.get(id)?.allowed.has(src) ?? false;
  }
}

/** The app's one record. */
export const infoOrigins = new InfoOrigins();
