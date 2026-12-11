// The stand-in for the Tauri host that the dev harnesses share, typed once: a command's name and its arguments go in, its answer comes
// out. A harness writes handlers for the commands its page asks, with the argument types of the app's own code (the flow
// chart's edits, the equation's parameters), and installs them here; the page's `invoke` from `@tauri-apps/api/core` reaches them.

import type { Widget, WidgetData } from "../src/ipc";

export type Args = Record<string, unknown>;
export type Handler = (args: Args) => unknown;
export type Handlers = Record<string, Handler>;

/** What `@tauri-apps/api/core` finds on the window. */
export interface TauriInternals {
  invoke: (cmd: string, args?: Args, ...rest: unknown[]) => Promise<unknown>;
  transformCallback: () => number;
}

declare global {
  interface Window { __TAURI_INTERNALS__?: TauriInternals }
}

/** Installs a host that answers the commands in `handlers` and, for any other, `otherwise` (null when none is given). */
export function installHost(handlers: Handlers, otherwise: Handler = () => null): void {
  window.__TAURI_INTERNALS__ = {
    invoke: async (cmd, args) => (handlers[cmd] ?? otherwise)(args ?? {}),
    transformCallback: () => 0,
  };
}

/** The host a harness installed before, for one that adds to it. */
function installed(): TauriInternals {
  const t = window.__TAURI_INTERNALS__;
  if (!t) throw new Error("no fake host is installed yet");
  return t;
}

/** Answers `handlers` first and leaves every other command to the host installed before. A command named in the page's
 * `?nohost=` is left to that host, as the other fakes do, to try how the page copes when a command is missing. */
export function wrapHost(handlers: Handlers): void {
  const t = installed();
  const inner = t.invoke;
  const absent = new Set((new URLSearchParams(location.search).get("nohost") ?? "").split(",").filter(Boolean));
  t.invoke = async (cmd, args = {}, ...rest) => {
    const h = handlers[cmd];
    if (h && !absent.has(cmd)) return h(args);
    return inner(cmd, args, ...rest);
  };
}

/** The two commands the app asks of any model page and a harness has nothing to say about. */
export const quietHandlers: Handlers = {
  themes_list: () => [],
  model_infer_unbound: () => ({ parameters: [], commands: [], reporters: [], chart: [] }),
};

/** A widget of the demo model, placed where the harness wants it. */
export function widget(index: number, element: string, x: number, y: number, width: number, height: number, display: string | null, data: WidgetData): Widget {
  return { index, element, x, y, width, height, oldSize: false, display, data, problems: [] };
}
