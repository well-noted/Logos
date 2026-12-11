// A model exported as a web page runs the app's own Interface and Info tabs. They call the app's
// host (Tauri) for everything; in a page this stand-in answers instead: the model's calls go to
// the engine the page carries (engine.ts), dialogs to the browser's, links to a new tab, and
// what a page has no use for (editing, files, the assistant) is refused, which those tabs
// already handle. Imported first, before any module that reaches the host when it loads.

type Args = Record<string, unknown>;
type Handler = (args: Args) => unknown;

const handlers = new Map<string, Handler>();

/** Answers the host call `cmd` in the page. */
export function handle(cmd: string, f: Handler) {
  handlers.set(cmd, f);
}

/** A refusal shaped as the app's errors are ({ message }). */
export function refusal(message: string) {
  return { message };
}

let nextId = 1;
const callbacks = new Map<number, (payload: unknown) => void>();

async function invoke(cmd: string, args: Args = {}): Promise<unknown> {
  if (cmd === "plugin:event|listen") return nextId++;
  if (cmd.startsWith("plugin:event|")) return null;
  if (cmd === "plugin:opener|open_url") {
    const url = String(args.url ?? "");
    if (/^https?:\/\//i.test(url)) window.open(url, "_blank", "noopener");
    return null;
  }
  if (cmd === "plugin:dialog|message") {
    window.alert(String(args.message ?? ""));
    return null;
  }
  if (cmd === "plugin:dialog|ask" || cmd === "plugin:dialog|confirm") {
    return window.confirm(String(args.message ?? ""));
  }
  const h = handlers.get(cmd);
  if (h) return h(args);
  throw refusal(`${cmd.replace(/_/g, " ")} is not available in a web page`);
}

(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
  invoke,
  transformCallback: (cb: (payload: unknown) => void) => {
    const id = nextId++;
    callbacks.set(id, cb);
    return id;
  },
  unregisterCallback: (id: number) => callbacks.delete(id),
  convertFileSrc: (p: string) => p,
  metadata: {
    currentWindow: { label: "main" },
    currentWebview: { label: "main", windowLabel: "main" },
    windows: [{ label: "main" }],
    webviews: [{ label: "main", windowLabel: "main" }],
  },
};
(window as unknown as Record<string, unknown>).__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
