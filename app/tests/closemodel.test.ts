// closeModel's three-way question (Save / Don't save / Cancel) and New model on a host that lacks `model_new`,
// against a stand-in for the Tauri host. state.ts is imported after the stand-in is in place.
import { test } from "node:test";
import assert from "node:assert/strict";

type Handler = (args: Record<string, any>) => unknown;
let handlers: Record<string, Handler> = {};
let calls: { cmd: string; args: Record<string, any> }[] = [];
const g = globalThis as any;
g.window = globalThis;
g.document = { title: "", documentElement: { style: {}, dataset: {} }, addEventListener() {}, createElement: () => ({ style: {}, setAttribute() {}, appendChild() {} }), head: { appendChild() {} }, body: { appendChild() {} } };
g.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string, args: Record<string, any> = {}) => {
    calls.push({ cmd, args });
    const h = handlers[cmd];
    return h ? h(args) : null;
  },
  transformCallback: () => 1,
  metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
};

const S = await import("../src/state");
const D = await import("../src/shell/dialog");
const I = await import("../src/ipc");

const view = (id: number, path: string, dirty = true) => ({
  id, path, name: path ? path.split(/[\\/]/).pop()!.replace(/\.[^.]+$/, "") : "Untitled",
  widgets: [], code: "", info: "", compiled: true, errors: [], dirty,
});

/** A dirty model open with `id` at `path`, and a fresh host. */
function setup(id: number, path: string, h: Record<string, Handler> = {}) {
  calls = [];
  handlers = { flow_charts: () => [], ...h };
  S.model.value = view(id, path) as any;
  S.dirty.value = true;
  S.saveFailure.value = null;
}

/** Waits for the question to come up. */
async function question() {
  for (let i = 0; i < 100; i++) {
    const q = D.questionUp();
    if (q) return q;
    await new Promise((r) => setTimeout(r, 0));
  }
  throw new Error("no question came up");
}

const closed = () => calls.filter((c) => c.cmd === "model_close").map((c) => c.args.id);

test("Save saves, then closes the model", async () => {
  setup(1, "C:/m/a.nlogox", { model_save: () => null });
  const done = S.closeModel("b");
  const q = await question();
  assert.equal(q.title, "Save changes first?");
  q.answer(true);
  assert.equal(await done, true);
  assert.ok(calls.some((c) => c.cmd === "model_save" && c.args.id === 1));
  assert.deepEqual(closed(), [1]);
  assert.equal(S.model.value, null);
});

test("Don't save closes without saving", async () => {
  setup(2, "C:/m/a.nlogox", { model_save: () => null });
  const done = S.closeModel();
  (await question()).answer(false, true);
  assert.equal(await done, true);
  assert.ok(!calls.some((c) => c.cmd === "model_save"));
  assert.deepEqual(closed(), [2]);
  assert.equal(S.model.value, null);
});

test("Cancel keeps the model open with its changes", async () => {
  setup(3, "C:/m/a.nlogox");
  const done = S.closeModel();
  (await question()).answer(false);
  assert.equal(await done, false);
  assert.deepEqual(closed(), []);
  assert.equal(S.model.value?.id, 3);
  assert.equal(S.dirty.value, true);
});

test("a failed Save keeps the model open, and its banner goes when it is closed after all", async () => {
  setup(4, "C:/m/a.nlogox", { model_save: () => { throw "cannot write C:/m/a.nlogox: Access is denied. (os error 5)"; } });
  const done = S.closeModel();
  (await question()).answer(true);
  assert.equal(await done, false);
  assert.deepEqual(closed(), []);
  assert.equal(S.model.value?.id, 4);
  assert.equal(S.saveFailure.value?.id, 4);
  // Closed with Don't save: the banner (whose Save As… would save the next model) goes with it.
  const again = S.closeModel();
  (await question()).answer(false, true);
  assert.equal(await again, true);
  assert.equal(S.saveFailure.value, null);
});

test("saving an untitled model on close closes the saved model's new id", async () => {
  setup(5, "", {
    "plugin:dialog|save": () => "C:/m/Untitled.nlogox",
    model_save_as: (a) => view(6, a.path, false),
  });
  const done = S.closeModel();
  (await question()).answer(true);
  assert.equal(await done, true);
  assert.ok(calls.some((c) => c.cmd === "model_save_as" && c.args.id === 5));
  assert.deepEqual(closed(), [6]);
  assert.equal(S.model.value, null);
});

test("a cancelled Save As on close keeps the model and says so without pointing at a message", async () => {
  setup(7, "", { "plugin:dialog|save": () => null });
  const done = S.closeModel();
  (await question()).answer(true);
  assert.equal(await done, false);
  assert.equal(S.model.value?.id, 7);
  assert.deepEqual(closed(), []);
});

test("New model on a host without model_new leaves the open model as it was and says so plainly", async () => {
  setup(8, "C:/m/a.nlogox", { model_new: () => { throw "Command model_new not found"; } });
  await S.newModel();
  assert.equal(S.model.value?.id, 8);
  assert.equal(S.dirty.value, true);
  assert.deepEqual(closed(), []);
  assert.equal(D.questionUp(), null, "no question about unsaved changes for a model that couldn't be made");
  assert.equal(S.toast.value, "This build of Logos doesn't have File › New model yet.");
  assert.equal(I.hostLacks("model_new"), true);
  // Known missing now: the host isn't asked again.
  calls = [];
  await S.newModel();
  assert.ok(!calls.some((c) => c.cmd === "model_new"));
  I.missingCommands.value = new Set();
});

test("New model: the open model closes only after the new one exists; Cancel closes the new one instead", async () => {
  setup(9, "C:/m/a.nlogox", { model_new: () => view(10, "") });
  const done = S.newModel();
  (await question()).answer(false);
  await done;
  assert.equal(S.model.value?.id, 9);
  assert.deepEqual(closed(), [10]);
  assert.equal(S.opening.value, null);
});

test("New model: Don't save replaces the open model with the new one", async () => {
  setup(11, "C:/m/a.nlogox", { model_new: () => view(12, "") });
  const done = S.newModel();
  (await question()).answer(false, true);
  await done;
  assert.equal(S.model.value?.id, 12);
  assert.deepEqual(closed(), [11]);
});

test("a second question replaces the first, which is answered Cancel", async () => {
  const first = D.confirmDialog({ title: "one", message: "" });
  const second = D.confirmDialog({ title: "two", message: "" });
  assert.deepEqual(await first, { ok: false, dontAsk: false });
  const q = D.questionUp();
  assert.equal(q?.title, "two");
  q!.answer(true);
  assert.equal((await second).ok, true);
});

test("a missing command is told from other errors", () => {
  assert.equal(I.missingCommand("Command model_new_from_place not found"), "model_new_from_place");
  assert.equal(I.missingCommand({ message: "command ecology_state not found" }), "ecology_state");
  assert.equal(I.missingCommand("cannot write x: Access is denied. (os error 5)"), null);
  assert.equal(I.userErrorText("Command ecology_catalog not found", "environmental modules"),
    "This build of Logos doesn't have environmental modules yet.");
  assert.equal(I.userErrorText("disk full", "environmental modules"), "disk full");
});
