// A stand-in for the Tauri host, so the assistant's chat panel and the data grant editor can be
// looked at in a browser. It answers the commands those screens call: a fake
// provider that says what it received and reads data when asked, attachments kept in memory, and
// a project whose data access starts empty. It reads no files and reaches no provider; the Rust
// side of each command is tested in crates/logos-app and crates/logos-capabilities. A message
// with "stream" in it gets a reply that arrives in pieces through `assistant-live` events, as the
// app streams a provider's reply, and Stop ends it. A PDF attached with "big" in its
// name is 25 MB and 140 pages, over the native limits; the PDFs a message sends as text by the chip's
// choice (`pdfText`) are named in a note, as the app does.
//
// `?data=arrived` opens a project that came with grants and a Python interpreter in its
// logos.toml, none confirmed on this computer; `?data=changed`, one whose confirmed grant gained
// a second grant and subfolders outside the app; `?data=none`, a folder with no logos.toml, which
// the first grant makes a project.
//
// `?data=localonly` sets the project to local only with the fake provider elsewhere: a message
// with "run" in it has the assistant call workspace.command, whose result waits on a Send or
// Withhold card in the chat before the turn goes on, as the app asks.

type Args = Record<string, any>;

interface Attachment {
  id: string; name: string; kind: string; bytes: number; detail: string; notes: string[];
  file?: string | null; mime?: string | null; textBytes?: number; preview?: string | null; pages?: number | null;
}

const chat = {
  id: "20261027-120000-0001", title: "", created: "", updated: "", project: "C:/demo",
  mode: "ask-before-every-change", runFreely: false, provider: "openai", model: "fake-model",
  items: [] as any[], chart: false,
};
const pending = new Map<string, Attachment>();
const images = new Map<string, string>();
type Grant = { path: string; subfolders: boolean };
type HeldGrant = Grant & { why: "new" | "subfolders" | "moved" };
type Held = { grants: HeldGrant[]; interpreter: string | null; localOnlyOff: boolean; hardLinksOn: boolean; exclusionsRemoved: string[]; first: boolean };
const scenario = new URLSearchParams(location.search).get("data");
let access = { dir: "C:/demo", hasProject: scenario !== "none", grants: [] as Grant[], exclude: [] as string[], localOnly: scenario === "localonly", interpreter: null as string | null };
let held: Held | null = null;
if (scenario === "arrived") {
  access.grants = [{ path: "data", subfolders: true }, { path: "C:/Users/someone", subfolders: true }];
  access.interpreter = "C:/tools/python.exe";
  held = { grants: access.grants.map((g) => ({ ...g, why: "new" })), interpreter: access.interpreter, localOnlyOff: false, hardLinksOn: false, exclusionsRemoved: [], first: true };
} else if (scenario === "changed") {
  access.grants = [{ path: "data", subfolders: true }, { path: "C:/Users/someone/Documents", subfolders: false }, { path: "results", subfolders: false }];
  held = {
    grants: [{ path: "data", subfolders: true, why: "subfolders" }, { path: "C:/Users/someone/Documents", subfolders: false, why: "new" }, { path: "results", subfolders: false, why: "moved" }],
    interpreter: null, localOnlyOff: true, hardLinksOn: false, exclusionsRemoved: ["*.bak"], first: false,
  };
}
let asked = 1;
let n = 0;

const KINDS: Record<string, string> = {
  txt: "text", md: "text", json: "text", csv: "table", tsv: "table", parquet: "table", xlsx: "spreadsheet",
  ods: "spreadsheet", pdf: "pdf", docx: "document", rtf: "document", png: "image", jpg: "image", jpeg: "image",
  gif: "image", webp: "image", geojson: "geo", shp: "geo",
};

function attach(a: Args): Attachment {
  const name: string = a.name ?? String(a.path ?? "file").split(/[\\/]/).pop();
  const ext = name.includes(".") ? name.split(".").pop()!.toLowerCase() : "";
  const kind = KINDS[ext];
  if (!kind) {
    throw { message: `${name}: Logos doesn't read .${ext} files; ${ext === "pptx" ? "export it as PDF" : "export it as CSV, PDF or plain text"}.` };
  }
  const big = kind === "pdf" && /big/i.test(name);
  const bytes = big ? 25 * 1024 * 1024 : a.data ? atob(a.data).length : a.text ? new TextEncoder().encode(a.text).length : 48_213;
  const id = `a${++n}`;
  const mime = kind === "image" ? `image/${ext === "jpg" ? "jpeg" : ext}` : kind === "pdf" ? "application/pdf" : null;
  const preview = kind === "image" && a.data ? `data:${mime};base64,${a.data}` : null;
  if (preview) images.set(`${id}.${ext}`, preview);
  const detail = kind === "image" ? "PNG image" : kind === "table" ? "CSV table, 3 rows" : kind === "pdf" ? `PDF, ${big ? 140 : 12} pages` : "UTF-8 text";
  const att: Attachment = {
    id, name, kind, bytes, detail, notes: kind === "text" ? ["decoded as UTF-8"] : [],
    file: mime ? `${id}.${ext}` : null, mime, textBytes: kind === "image" ? 0 : Math.min(bytes, 200_000), preview,
    pages: kind === "pdf" ? (big ? 140 : 12) : null,
  };
  pending.set(id, att);
  return att;
}

// Tauri events: listeners by event name, and the callbacks `transformCallback` registered.
const callbacks = new Map<number, (e: unknown) => void>();
const listeners = new Map<string, number[]>();
let callbackId = 0;
function emit(event: string, payload: unknown) {
  for (const id of listeners.get(event) ?? []) callbacks.get(id)?.({ event, id, payload });
}

let stopped = false;
const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** A two-step turn whose replies arrive word by word: a step that reads the model, then a long
 * answer. Stop keeps what came and ends the turn with the app's note. */
async function streamTurn(text: string) {
  stopped = false;
  chat.items.push({ role: "user", text, tools: [] });
  const live = (p: object) => emit("assistant-live", { model: 1, session: chat.id, ...p });
  const say = async (words: string) => {
    let shown = "";
    for (const w of words.split(/(?<= )/)) {
      if (stopped) break;
      shown += w;
      live({ text: w, replace: false });
      await pause(45);
    }
    return shown;
  };
  const step1 = { role: "assistant", text: await say("I'll read the model's code first."), tools: [] as unknown[] };
  if (!stopped) {
    step1.tools.push({ capability: "model.read", summary: "Read Fishery.nlogox (120 lines)", categories: ["read"], ok: true, resultText: "{}", change: null, missingSecrets: [] });
    await pause(400);
  }
  chat.items.push(step1);
  live({ item: step1 });
  if (stopped) {
    const note = { role: "note", text: "You stopped the reply, so the turn ended there and any changes it was making were not run. Send a message to go on.", tools: [] };
    chat.items.push(note);
    live({ item: note });
    return structuredClone(chat);
  }
  const answer = "The model has two breeds, boats and fish. Each tick the fish breed in proportion to the stock and the boats each take a catch that grows with their effort, so the stock falls when the fleet is large. ".repeat(4)
    + "\n\n```\nto go\n  ask fish [ reproduce ]\n  ask boats [ fish-here ]\n  tick\nend\n```\nThat is the whole loop.";
  const step2 = { role: "assistant", text: await say(answer), tools: [] };
  chat.items.push(step2);
  live({ item: step2 });
  if (stopped) {
    const note = { role: "note", text: "You stopped the reply, so the turn ended there and any changes it was making were not run. Send a message to go on.", tools: [] };
    chat.items.push(note);
    live({ item: note });
  }
  return structuredClone(chat);
}

/** The run-result question's answers, by card id. */
const answers = new Map<number, (send: boolean) => void>();
let cardId = 0;

/** A turn under local-only with the provider elsewhere: workspace.command's result waits for
 * the user's Send or Withhold on a card showing exactly what would go. */
async function runTurn(text: string) {
  chat.items.push({ role: "user", text, tools: [] });
  const result = JSON.stringify({ output: "pay,13300\nrent,2100\n", value: "\"file-read-line gave 3 lines\"" });
  const id = ++cardId;
  const sent = await new Promise<boolean>((resolve) => {
    answers.set(id, resolve);
    emit("approval-request", {
      id, kind: "result", actor: "assistant", session: 3, project: "C:/demo", capability: "workspace.command",
      categories: [], summary: "Send the result of Ran `show file-read-line` to OpenAI fake-model?", change: null,
      canAllowInAdvance: false, result,
    });
  });
  emit("approval-done", { id });
  const step = {
    role: "assistant", text: "I'll run a command to look at the file.",
    tools: [{
      capability: "workspace.command", categories: ["run"], ok: true, resultText: result, change: null, missingSecrets: [],
      summary: sent ? "Ran `show file-read-line`" : "Ran `show file-read-line` (result not sent to OpenAI fake-model: local-only)",
    }],
  };
  chat.items.push(step);
  chat.items.push({
    role: "assistant", tools: [],
    text: sent ? "The file lists pay (13300) and rent (2100)." : "The result was withheld (local-only), so I can't say what the command printed.",
  });
  return structuredClone(chat);
}

function send(a: Args) {
  if (/\bstream\b/i.test(a.text ?? "")) return streamTurn(a.text);
  if (access.localOnly && /\brun\b/i.test(a.text ?? "")) return runTurn(a.text);
  const files = (a.attachments ?? []).map((id: string) => pending.get(id)).filter(Boolean) as Attachment[];
  for (const f of files) pending.delete(f.id);
  const text: string = a.text ?? "";
  if (!chat.title) chat.title = (text || files.map((f) => f.name).join(", ")).slice(0, 60);
  chat.items.push({ role: "user", text, tools: [], attachments: files.map(({ preview: _p, textBytes: _t, ...rest }) => rest) });
  const asText = files.filter((f) => (a.pdfText ?? []).includes(f.id));
  if (asText.length) {
    chat.items.push({
      role: "note", tools: [],
      text: `Sent as text, not as PDFs: ${asText.map((f) => `${f.name} (you chose text for it)`).join("; ")}. The text keeps the words and the page numbers but can lose figures, images and layout, which may carry information the model then won't see.`,
    });
  }
  if (/\bread\b/i.test(text)) {
    const granted = access.grants.length > 0 && !held?.first;
    chat.items.push({
      role: "assistant", text: "",
      tools: [granted ? {
        capability: "data.read", summary: "Read data/counts.csv (CSV table, 3 rows), rows 1 to 200", categories: ["read"], ok: true,
        resultText: "{\"path\":\"data/counts.csv\"}", change: null, missingSecrets: [],
      } : {
        capability: "data.read",
        summary: "`data/counts.csv` is outside the granted data: no data locations are granted for this project. Granting the folder `data` (or the file) would allow it; the user can add a grant from the chat's Data control or the Project page. The assistant can't grant access itself."
          + (held ? " This project's logos.toml also grants `data`, `C:/Users/someone`, and names the Python interpreter `C:/tools/python.exe`, which the user hasn't confirmed on this computer; changes made outside the app wait for the user's confirmation in the chat's Data control or on the Project page, and until then only what the user confirmed applies." : ""),
        categories: ["read"], ok: false, resultText: "", change: null, missingSecrets: [],
      }],
    });
    chat.items.push({ role: "assistant", text: granted ? "The table has 3 sites; north has the most nests (12)." : "I can't read it: no data is granted.", tools: [] });
  } else {
    const what = files.length ? `I received ${files.map((f) => `${f.name} (${f.kind})`).join(", ")}.` : "I received no files.";
    chat.items.push({ role: "assistant", text: `${what}${text ? ` You wrote: "${text}"` : ""}`, tools: [] });
  }
  return structuredClone(chat);
}

function view() {
  return {
    ...access,
    defaultExclusions: [".git folders", "files named secrets*", "*.key files", ".env* files", "files marked secret = true in logos.toml", "files over 25 MB (listed, not read)"],
    held: structuredClone(held),
    asked: `fingerprint-${asked}`,
  };
}

const handlers: Record<string, (a: Args) => unknown> = {
  assistant_state: () => structuredClone(chat),
  assistant_sessions: () => (chat.items.length ? [{ id: chat.id, title: chat.title, updated: "", turns: 1 }] : []),
  assistant_new_session: () => structuredClone(chat),
  assistant_set_options: () => structuredClone(chat),
  assistant_attach: attach,
  assistant_detach: (a) => { pending.delete(a.attachment); return null; },
  assistant_attachment_preview: (a) => images.get(a.file) ?? null,
  assistant_send_files: send,
  assistant_stop: () => { stopped = true; return true; },
  "plugin:event|listen": (a) => {
    listeners.set(a.event, [...(listeners.get(a.event) ?? []), a.handler]);
    return a.handler;
  },
  "plugin:event|unlisten": (a) => {
    listeners.set(a.event, (listeners.get(a.event) ?? []).filter((id) => id !== a.eventId));
    return null;
  },
  data_access: view,
  data_access_set: (a) => {
    // The first grant writes logos.toml; a change made here is the user's, so only a
    // held interpreter still waits.
    access = { ...access, hasProject: true, grants: (a.grants as Grant[]).map((g) => ({ ...g, path: g.path.replace(/^C:[\\/]demo[\\/]?/, "") || "." })), exclude: a.exclude, localOnly: a.localOnly };
    held = held?.interpreter ? { grants: [], interpreter: held.interpreter, localOnlyOff: false, hardLinksOn: false, exclusionsRemoved: [], first: false } : null;
    asked++;
    return view();
  },
  data_access_allow: (a) => {
    if (a.asked !== `fingerprint-${asked}`) throw { message: "logos.toml changed again since it was shown; look at what it asks for now." };
    held = null;
    asked++;
    return view();
  },
  flow_proposals: () => null,
  approvals_pending: () => [],
  api_clients: () => [],
  approval_answer: (a) => {
    const done = answers.get(a.id);
    if (!done) throw { message: "That request has already ended." };
    answers.delete(a.id);
    done(a.answer === "approve");
    return null;
  },
  // The Info tab asks the host for images beside the model; there are none here.
  info_media: () => { throw { message: "not in this harness" }; },
  model_set_info: () => ({ dirty: true, canUndo: true, canRedo: false }),
  // The AI settings' provider list.
  provider_kinds: () => [
    { kind: "anthropic", label: "Anthropic", decision: false, defaultKeyName: "ANTHROPIC_API_KEY", needsEndpoint: false },
    { kind: "openai", label: "OpenAI or a compatible endpoint", decision: false, defaultKeyName: "OPENAI_API_KEY", needsEndpoint: false },
    { kind: "ollama", label: "Ollama", decision: false, defaultKeyName: null, needsEndpoint: true },
  ],
  provider_keys: (a) => ({ needsPassphrase: false, keys: (a.names as string[]).map((name) => ({ name, masked: null })) }),
  settings_set: () => null,
  // Local agents in Settings; the key is made up here, never a real one.
  local_agents: () => structuredClone(agents),
  local_agent_add: (a) => {
    const id = `agent${++n}`;
    agents.push({ id, name: a.name, madeMs: Date.now(), connected: false });
    return { id, name: a.name, key: `logos-local-${"0f".repeat(32)}` };
  },
  local_agent_remove: (a) => { agents = agents.filter((x) => x.id !== a.id); return null; },
};
let agents = [{ id: "agent0", name: "Continue with Ollama", madeMs: Date.UTC(2026, 9, 28), connected: true }];

(window as any).__TAURI_INTERNALS__ = {
  invoke: async (cmd: string, args: Args) => {
    const h = handlers[cmd];
    if (!h) return null;
    return h(args ?? {});
  },
  transformCallback: (f: (e: unknown) => void) => {
    callbacks.set(++callbackId, f);
    return callbackId;
  },
};
(window as any).__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
