// The Code tab's language server client. The server runs inside the host; this
// sends its messages through a Tauri command and receives the replies as events. The host
// turns the model's code into the whole .nlogox file and back (crates/logos-app/src/lsp.rs).

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { LSPClient, languageServerExtensions, type Transport } from "@codemirror/lsp-client";
import { model, problems, type Problem } from "../state";
import { procedureOnlyText } from "./procedurelocation";

const handlers = new Set<(value: string) => void>();
let listening = false;

const transport: Transport = {
  send(message: string) {
    invoke("lsp_send", { message }).catch(() => {});
  },
  subscribe(handler) { handlers.add(handler); },
  unsubscribe(handler) { handlers.delete(handler); },
};

let client: LSPClient | null = null;

/** Diagnostics of each document the server checks: the model's code and its include files. */
const byUri = new Map<string, Problem[]>();

/** The procedure a code diagnostic is in, beside its line (not for include files: their text is not here). */
function inProc(file: string, line1: number): string {
  const t = file ? "" : procedureOnlyText(model.value?.code ?? "", line1);
  return t ? `  [${t}]` : "";
}

/** Diagnostics for the code, kept for the Problems panel. */
function onDiagnostics(params: { uri: string; diagnostics: { message: string; range: { start: { line: number } } ; severity?: number }[] }) {
  // An include file's diagnostics name the file; the model's code is the editor's.
  const file = params.uri.includes("#") ? "" : decodeURIComponent(params.uri.split("/").pop() ?? "");
  // Severity 2 is the protocol's Warning: code that runs but is likely a mistake.
  byUri.set(params.uri, params.diagnostics.map((d) => ({
    text: `${d.severity === 2 ? "Warning: " : ""}${d.message} (${file ? `${file} ` : ""}line ${d.range.start.line + 1})${inProc(file, d.range.start.line + 1)}`,
    source: "NetLogo",
  })));
  const fromCode = [...byUri.values()].flat();
  problems.value = [...problems.value.filter((p) => p.source !== "NetLogo"), ...fromCode];
}

export function lspClient(): LSPClient {
  if (!listening) {
    listening = true;
    listen<string>("lsp", (e) => { for (const h of handlers) h(e.payload); });
  }
  if (!client) {
    client = new LSPClient({
      timeout: 10000,
      extensions: languageServerExtensions(),
      notificationHandlers: {
        "textDocument/publishDiagnostics": (_c, params) => { onDiagnostics(params); return false; },
      },
    }).connect(transport);
  }
  return client;
}
