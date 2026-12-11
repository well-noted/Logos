// What a classroom document keeps while it is closed and opened again: the text being typed and which parts are open.

import { useState } from "preact/hooks";

/** What a page has typed and not saved yet, by key, kept when its tab is switched away and back:
 * a tab's page is made again when it comes back, and its own state would start afresh. */
export const kept = new Map<string, unknown>();

/** `useState` whose value is kept under `key` while Logos runs (see `kept`). */
export function useKept<T>(key: string, init: T | (() => T)): [T, (next: T | ((cur: T) => T)) => void] {
  const [value, setValue] = useState<T>(() => (kept.has(key) ? kept.get(key) as T : typeof init === "function" ? (init as () => T)() : init));
  const set = (next: T | ((cur: T) => T)) => setValue((cur) => {
    const v = typeof next === "function" ? (next as (cur: T) => T)(cur) : next;
    kept.set(key, v);
    return v;
  });
  return [value, set];
}

/** Forgets what was kept under keys starting `prefix` (a form saved or given up). */
export function forgetKept(prefix: string) {
  for (const k of [...kept.keys()]) if (k.startsWith(prefix)) kept.delete(k);
}
