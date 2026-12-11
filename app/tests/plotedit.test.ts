// The plot editor (plotedit.ts, plotui.tsx): NetLogo's pen colors and rules, the edits it sends to the host,
// that a command's compile error is placed in its field, and that every word the editor shows is in the catalogs.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

type Handler = (args: Record<string, any>) => unknown;
let handlers: Record<string, Handler> = {};
let calls: { cmd: string; args: Record<string, any> }[] = [];
const g = globalThis as any;
g.window = globalThis;
g.document = { title: "", documentElement: { style: {}, dataset: {} }, addEventListener() {}, createElement: () => ({ style: {}, setAttribute() {}, appendChild() {} }), head: { appendChild() {} }, body: { appendChild() {} } };
g.__TAURI_INTERNALS__ = {
  invoke: async (cmd: string, args: Record<string, any> = {}) => { calls.push({ cmd, args }); const h = handlers[cmd]; return h ? h(args) : null; },
  transformCallback: () => 1,
  metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
};

const P = await import("../src/interface/plotedit");
const S = await import("../src/state");
const O = await import("../src/interface/plotopen");
const en = JSON.parse(readFileSync("src/i18n/en.json", "utf8")) as Record<string, string>;

const pen = (display: string, color = -16777216) => ({ display, interval: 1, mode: 0, color, legend: true, setup: "", update: "" });
const plotView = (pens: ReturnType<typeof pen>[]) => ({
  id: 7, path: "m.nlogox", name: "m", code: "", info: "", compiled: true, errors: [], dirty: false,
  widgets: [{ index: 0, element: "plot", x: 0, y: 0, width: 200, height: 100, display: "trees", oldSize: false,
    data: { kind: "plot", xMin: 0, xMax: 10, yMin: 0, yMax: 10, autoPlotX: true, autoPlotY: true, legend: false, setup: "", update: "", pens } }],
});
const edit = (widgets: unknown) => ({ widgets, dirty: true, globalsChanged: false, canUndo: true, canRedo: false, code: "", info: "" });

test("a color is written the way NetLogo stores it", () => {
  assert.equal(P.argbToHex(-2674135), "#d73229");
  assert.equal(P.hexToArgb("#d73229"), -2674135);
  assert.equal(P.hexToArgb("#000000"), -16777216);
  assert.equal(P.hexToArgb("#ffffff"), -1);
  assert.equal(P.hexToArgb("red"), null);
  for (const c of P.PEN_COLORS) assert.equal(P.hexToArgb(P.argbToHex(c.argb)), c.argb, c.name);
  assert.equal(P.colorName(-13345367), "blue");
  assert.equal(P.colorName(-12345), null);
});

test("new pens get a free name and the next hue", () => {
  assert.equal(P.nextPenName(["default"]), "pen-2");
  assert.equal(P.nextPenName(["default", "PEN-2"]), "pen-3");
  assert.equal(P.nextPenColor([]), -2674135);
  const used = [-2674135, -955883];
  assert.ok(!used.includes(P.nextPenColor(used)));
  assert.ok(P.PEN_COLORS.some((c) => c.argb === P.nextPenColor(P.PEN_COLORS.map((c) => c.argb))));
});

test("names, intervals and ranges are checked as NetLogo needs", () => {
  assert.equal(P.penNameProblem("", []), "empty");
  assert.equal(P.penNameProblem("Rate", ["rate"]), "taken");
  assert.equal(P.penNameProblem("rate", ["births"]), null);
  assert.equal(P.intervalProblem("0"), "positive");
  assert.equal(P.intervalProblem("x"), "number");
  assert.equal(P.intervalProblem("0.5"), null);
  assert.equal(P.rangeProblem("0", "10"), null);
  assert.equal(P.rangeProblem("10", "10"), "order");
  assert.equal(P.rangeProblem("", "10"), "number");
  assert.equal(P.asDouble(10), "10.0");
  assert.equal(P.asDouble(0.5), "0.5");
});

test("adding a pen sends a free name and color; the pen's own edits name the pen", async () => {
  calls = [];
  handlers = { model_edit_widget: () => edit(plotView([pen("default"), pen("pen-2", -2674135)]).widgets) };
  S.model.value = plotView([pen("default")]) as any;
  const n = await P.addPen(0);
  assert.equal(n, 1);
  assert.deepEqual(calls.find((c) => c.cmd === "model_edit_widget")!.args.op, { op: "penAdd", index: 0, name: "pen-2", color: -2674135 });
  assert.equal(calls.find((c) => c.cmd === "model_edit_widget")!.args.id, 7);
  await P.setPenAttr(0, 1, "mode", "1");
  await P.setCommands(0, "pen.1/update", "plot count turtles");
  await P.removePen(0, 1);
  assert.deepEqual(calls.filter((c) => c.cmd === "model_edit_widget").slice(1).map((c) => c.args.op), [
    { op: "penAttr", index: 0, pen: 1, name: "mode", value: "1" },
    { op: "part", index: 0, part: "pen.1/update", text: "plot count turtles" },
    { op: "penDelete", index: 0, pen: 1 },
  ]);
});

test("a refused edit is not counted as made", async () => {
  handlers = { model_edit_widget: () => { throw new Error("pen display: the plot already has a pen named \"a\""); } };
  S.model.value = plotView([pen("a")]) as any;
  assert.equal(await P.addPen(0), null);
});

test("commands are compiled by the host, and an empty field is not sent", async () => {
  calls = [];
  handlers = { model_check_snippet: (a) => ({ ok: false, message: `Nothing named ${a.source}`, start: 5, end: 8, inModel: false }) };
  S.model.value = plotView([]) as any;
  assert.equal((await P.checkCommands("   ")).ok, true);
  assert.equal(calls.length, 0);
  const r = await P.checkCommands("plot foo");
  assert.deepEqual([r.ok, r.start, r.end], [false, 5, 8]);
  assert.deepEqual(calls[0], { cmd: "model_check_snippet", args: { id: 7, source: "plot foo" } });
});

test("the editor opens and closes by the plot's index", () => {
  O.openPlotEditor(3);
  assert.equal(O.plotEditorFor.value, 3);
  O.closePlotEditor();
  assert.equal(O.plotEditorFor.value, null);
  S.model.value = plotView([]) as any;
  assert.ok(P.plotAt(0));
  assert.equal(P.plotAt(1), null);
  assert.equal(P.plotAt(null), null);
});

test("every word the editor shows is in the English catalog, and the screen is labelled for keyboard and screen reader users", () => {
  const ui = readFileSync("src/interface/plotui.tsx", "utf8");
  for (const m of ui.matchAll(/\$t\(\s*"(plotedit\.[a-z_]+)"/g)) assert.ok(m[1] in en, m[1]);
  for (const k of ["mode_line", "mode_bar", "mode_point", "edit_plot", "pens_summary"]) assert.ok(`plotedit.${k}` in en, k);
  // A dialog with a name, closed by Escape, Tab kept inside it, focus returned to what opened it.
  assert.match(ui, /role="dialog" aria-modal="true" aria-labelledby="plotedit-title"/);
  assert.match(ui, /e\.key === "Escape"/);
  assert.match(ui, /e\.key !== "Tab"/);
  assert.match(ui, /opener\.current as HTMLElement/);
  // Every control has a label: text fields by <label for>, pen controls by aria-label, errors announced.
  assert.match(ui, /<label for=\{id\}>/);
  assert.equal((ui.match(/aria-label=\{\$t\("plotedit\./g) ?? []).length >= 8, true);
  assert.match(ui, /role="alert"/);
  assert.match(ui, /aria-invalid/);
  // No literal English in the markup: text between tags is a {$t(...)} or an expression.
  const bare = [...ui.matchAll(/>([A-Za-z][^<>{}]{2,})</g)].map((m) => m[1]);
  assert.deepEqual(bare, []);
});

test("the plot's property sheet and menu open the editor", () => {
  const ed = readFileSync("src/interface/editor.tsx", "utf8");
  assert.match(ed, /openPlotEditor\(w\.index\)/);
  assert.match(ed, /onDblClick=\{\(\) => \{ if \(w\.data\.kind === "plot"\)/);
  assert.match(ed, /op: "penAttr"/);
});
