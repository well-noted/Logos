// The Files panel never waits for ever: a project that can't be read gives text and a way to try again.
import { test } from "node:test";
import assert from "node:assert/strict";

let fail = true;
const g = globalThis as any;
g.window = globalThis;
g.document = { title: "", documentElement: { style: {}, dataset: {} }, addEventListener() {}, createElement: () => ({ style: {}, setAttribute() {}, appendChild() {} }), head: { appendChild() {} }, body: { appendChild() {} } };
g.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string) => {
    if (cmd === "project_status") {
      if (fail) throw { message: "project.model: missing" };
      return { dir: "d", isProject: false, model: "m.nlogox", files: [], required: [], optional: [] };
    }
    return [];
  },
  transformCallback: () => 1,
  metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
};

const S = await import("../src/state");

test("a failing project_status leaves an error text, and a retry clears it", async () => {
  S.model.value = { id: 1, path: "m.nlogox", name: "m", widgets: [], code: "", info: "", compiled: true, errors: [], dirty: false } as any;
  await S.refreshProject();
  assert.equal(S.project.value, null);
  assert.match(S.projectError.value ?? "", /project\.model: missing/);
  fail = false;
  await S.refreshProject();
  assert.equal(S.projectError.value, null);
  assert.ok(S.project.value);
});
