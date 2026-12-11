// The window's view settings: text size steps,
// panels remembered per kind of document, and the list of keyboard shortcuts.
import { test } from "node:test";
import assert from "node:assert/strict";
import { ZOOM_STEPS, stepZoom, zoomLabel, zoomOf } from "../src/shell/zoom";
import { closeBottoms, panelStep, readMemory, type Panels } from "../src/shell/layout";
import { shortcutGroups } from "../src/settings/shortcuts";

test("text size steps up and down and stops at either end", () => {
  assert.equal(zoomOf(undefined), 1);
  assert.equal(zoomOf("big"), 1);
  assert.equal(zoomOf(9), 2);
  assert.equal(stepZoom(1, 1), 1.1);
  assert.equal(stepZoom(1.1, -1), 1);
  assert.equal(stepZoom(2, 1), 2);
  assert.equal(stepZoom(0.8, -1), 0.8);
  // A size between steps goes to the neighboring step.
  assert.equal(stepZoom(1.2, 1), 1.25);
  assert.equal(stepZoom(1.2, -1), 1.1);
  assert.deepEqual(ZOOM_STEPS.map(zoomLabel).slice(0, 3), ["80%", "90%", "100%"]);
});

const modelPanels: Panels = { side: "experiments", bottom: true, right: false, chat: true };
const bare: Panels = { side: null, bottom: false, right: false, chat: false };

test("panels closed for notebooks come back closed for notebooks only", () => {
  // The model opens: its panels are remembered.
  let r = panelStep({}, null, "model", modelPanels);
  assert.equal(r.show, null);
  let memory = r.memory;
  // A notebook opens, nothing remembered for notebooks: the panels stay as they are.
  r = panelStep(memory, "model", "notebook", modelPanels);
  assert.equal(r.show, null);
  memory = r.memory;
  // The user closes the bottom panel, the chat and the side panel.
  r = panelStep(memory, "notebook", "notebook", bare);
  memory = r.memory;
  assert.deepEqual(memory.notebook, bare);
  assert.deepEqual(memory.model, modelPanels);
  // Back to the model: its panels come back.
  r = panelStep(memory, "notebook", "model", bare);
  assert.deepEqual(r.show, modelPanels);
  // Showing them runs the step again; nothing more to do.
  r = panelStep(r.memory, "model", "model", modelPanels);
  assert.equal(r.show, null);
  assert.equal(r.memory, memory, "unchanged, so nothing is saved");
  // To a notebook again: closed.
  assert.deepEqual(panelStep(memory, "model", "notebook", modelPanels).show, bare);
  // No document (the launcher): nothing changes.
  assert.deepEqual(panelStep(memory, "model", null, modelPanels), { memory, show: null });
});

test("panel memory read from the settings drops what it can't read", () => {
  assert.deepEqual(readMemory(undefined), {});
  assert.deepEqual(readMemory({ notebook: bare, model: { side: 3, bottom: true, right: false, chat: false }, x: "y" }), { notebook: bare });
});

test("shortcuts are grouped by menu with both keys of a command listed twice", () => {
  const groups = shortcutGroups([
    { title: "Redo", menu: "Edit", key: "Ctrl+Y" },
    { title: "Save", menu: "File", key: "Ctrl+S" },
    { title: "Redo", menu: "Edit", key: "Ctrl+Shift+Z" },
    { title: "Larger text", menu: "View", key: "Ctrl+=", keys: ["Ctrl++"] },
    { title: "About", menu: "Help" },
  ]);
  assert.deepEqual(groups.slice(0, 3).map((g) => g.title), ["File menu", "Edit menu", "View menu"]);
  assert.deepEqual(groups[1].rows, [{ action: "Redo", keys: ["Ctrl+Y", "Ctrl+Shift+Z"] }]);
  assert.deepEqual(groups[2].rows[0].keys, ["Ctrl+=", "Ctrl++"]);
  assert.ok(groups.some((g) => g.title === "Notebook"));
  assert.ok(!groups.some((g) => g.title === "Help menu"), "a menu with no keys is left out");
});

test("once, the bottom panel is closed in every remembered layout", () => {
  const memory = {
    model: { side: "model", bottom: true, right: false, chat: true },
    notebook: { side: null, bottom: false, right: false, chat: false },
  };
  assert.deepEqual(closeBottoms(memory), {
    model: { side: "model", bottom: false, right: false, chat: true },
    notebook: { side: null, bottom: false, right: false, chat: false },
  });
  assert.deepEqual(closeBottoms({}), {});
});
