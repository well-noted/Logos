// The 2D view's mouse: where the pointer is in world coordinates, the order changes reach the engine in, a left press going to the model
// while the right button opens the view's menu (not the inspector), the menu's items, and the setting for clicks in recordings.
// Against a stand-in for the Tauri host and a stand-in canvas.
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

const V = await import("../src/view2d/viewmouse");
const B = await import("../src/view2d/viewmousebind");
const S = await import("../src/state");
const M = await import("../src/shell/menu");
const F = await import("../src/view2d/frames");
const I = await import("../src/ipc");

const world = { minPxcor: -16, maxPxcor: 16, minPycor: -16, maxPycor: 16 };
const box = { left: 10, top: 0, w: 330, h: 330 };

test("a point over the picture is in world coordinates; its edges stay inside the world", () => {
  assert.deepEqual(V.worldPoint(box, world, 10, 330), { inside: true, x: -16.5, y: -16.5 });
  const mid = V.worldPoint(box, world, 175, 165);
  assert.equal(mid.inside, true);
  assert.equal(mid.x, 0);
  assert.equal(mid.y, 0);
  // The right and top edges would round to a patch outside the world: they count as outside, as do the bars beside the picture.
  assert.equal(V.worldPoint(box, world, 340, 100).inside, false);
  assert.equal(V.worldPoint(box, world, 100, 0).inside, false);
  assert.equal(V.worldPoint(box, world, 5, 100).inside, false);
  const p = V.picturePoint(box, world, 0, 0);
  assert.deepEqual(p, { left: 175, top: 165 });
});

test("the sender keeps presses and releases in order and sends only the latest move between them", async () => {
  const sent: string[] = [];
  let release!: () => void;
  const gate = new Promise<void>((r) => { release = r; });
  const s = new V.MouseSender(async (m) => { sent.push(`${m.down ? "down" : "up"} ${m.x}`); if (sent.length === 1) await gate; });
  s.push({ inside: true, down: false, x: 1, y: 0 });
  s.push({ inside: true, down: false, x: 2, y: 0 });
  s.push({ inside: true, down: true, x: 3, y: 0 });
  s.push({ inside: true, down: false, x: 3, y: 0 });
  s.push({ inside: true, down: false, x: 4, y: 0 });
  s.push({ inside: true, down: false, x: 5, y: 0 });
  release();
  await s.idle();
  assert.deepEqual(sent, ["up 1", "up 2", "down 3", "up 5"]);
});

test("the view's menu: the widget's items, inspect globals, the patch, a submenu per turtle", () => {
  const did: string[] = [];
  const act = {
    edit: () => did.push("edit"), select: () => did.push("select"), switchTo3d: () => did.push("3d"),
    inspectGlobals: () => did.push("globals"), inspectPatch: (x: number, y: number) => did.push(`patch ${x} ${y}`),
    inspectTurtle: (who: number) => did.push(`turtle ${who}`),
  };
  const items = V.viewMenu(act, { x: 3, y: -2 }, [{ who: 13, name: "house 13" }]);
  const labels = items.map((i) => (i === "separator" ? "-" : i.label));
  assert.deepEqual(labels, ["Edit...", "Select", "-", "Switch to 3D View", "-", "inspect globals", "inspect patch 3 -2", "house 13"]);
  const house = items.at(-1) as { label: string; items: { label: string; run: () => void }[] };
  assert.equal(house.items[0].label, "inspect house 13");
  house.items[0].run();
  (items[6] as { run: () => void }).run();
  (items[5] as { run: () => void }).run();
  assert.deepEqual(did, ["turtle 13", "patch 3 -2", "globals"]);
  assert.equal(V.turtleName("(house 13)", 13), "house 13");
  assert.equal(V.turtleName("nobody", 13), "turtle 13");
});

test("the turtles under a point, nearest first", () => {
  const a = { n: 3, who: [4, 7, 9], xcor: [0, 0.3, 5], ycor: [0, 0, 5], size: [1, 2, 1], hidden: [0, 0, 0] };
  assert.deepEqual(V.turtlesUnder(a, 0.2, 0), [7, 4]);
  assert.deepEqual(V.turtlesUnder(a, 1.2, 0), [7]);
  assert.deepEqual(V.turtlesUnder({ ...a, hidden: [1, 1, 0] }, 0.2, 0), []);
});

/** A stand-in canvas of 330 by 330 pixels showing a 33 by 33 world. */
function canvas() {
  const on: Record<string, ((e: any) => void)[]> = {};
  return {
    on,
    width: 330, height: 330, clientWidth: 330, clientHeight: 330, offsetLeft: 0, offsetTop: 0,
    getBoundingClientRect: () => ({ left: 0, top: 0, width: 330, height: 330 }),
    setPointerCapture() {}, hasPointerCapture: () => true,
    addEventListener(name: string, f: (e: any) => void) { (on[name] ??= []).push(f); },
    removeEventListener(name: string, f: (e: any) => void) { on[name] = (on[name] ?? []).filter((x) => x !== f); },
    fire(name: string, e: Record<string, any>) {
      let prevented = false;
      const ev = { preventDefault: () => { prevented = true; }, stopPropagation() {}, pointerType: "mouse", pointerId: 1, ...e };
      for (const f of on[name] ?? []) f(ev);
      return prevented;
    },
  };
}

const wait = () => new Promise((r) => setTimeout(r, 5));

test("a left press and release go to the model; the right button opens the view's menu and inspects nothing", async () => {
  calls = [];
  handlers = { model_observe: () => ({ ticks: 0, values: [{ text: "(house 13)", ok: true }] }) };
  S.model.value = { id: 5, path: "x.nlogox", name: "x", widgets: [], code: "", info: "", compiled: true, errors: [], dirty: false } as any;
  S.inspected.value = null;
  F.frames.agents = { n: 1, who: [13], xcor: [0], ycor: [0], size: [1], hidden: [0], breed: [1] } as any;
  const c = canvas();
  const unbind = B.bindViewMouse(c as any, () => ({ ...world, index: 0 }), () => null);
  c.fire("pointerdown", { button: 0, clientX: 165, clientY: 165 });
  c.fire("pointerup", { button: 0, clientX: 165, clientY: 165 });
  await wait();
  const mice = calls.filter((x) => x.cmd === "model_mouse").map((x) => x.args);
  assert.deepEqual(mice.map((m) => [m.inside, m.down]), [[true, true], [true, false]]);
  assert.equal(mice[0].x, 0);
  assert.equal(S.inspected.value, null, "a left click no longer inspects");
  calls = [];
  const prevented = c.fire("contextmenu", { button: 2, clientX: 165, clientY: 165 });
  await wait();
  assert.equal(prevented, true);
  assert.equal(calls.filter((x) => x.cmd === "model_mouse").length, 0, "the right button is not a click for the model");
  const shown = M.menuShown();
  assert.equal(shown?.label, "View menu");
  const labels = shown!.items.map((i) => (i === "separator" ? "-" : i.label));
  assert.deepEqual(labels.slice(-3), ["inspect globals", "inspect patch 0 0", "house 13"]);
  assert.equal(S.inspected.value, null);
  const house = shown!.items.at(-1) as { items: { run: () => void }[] };
  house.items[0].run();
  assert.deepEqual(S.inspected.value, { kind: "turtle", who: 13 });
  unbind();
});

test("the arrow keys' patch: Space clicks it for the model", async () => {
  // The last test's view said the pointer left when it was unbound.
  await wait();
  calls = [];
  const c = canvas();
  const unbind = B.bindViewMouse(c as any, () => ({ ...world, index: 0 }), () => ({ x: 4, y: -3 }));
  c.fire("keydown", { key: " " });
  c.fire("keyup", { key: " " });
  await wait();
  const mice = calls.filter((x) => x.cmd === "model_mouse").map((x) => [x.args.down, x.args.x, x.args.y]);
  assert.deepEqual(mice, [[true, 4, -3], [false, 4, -3]]);
  unbind();
});

test("clicks in recordings: invisible unless the setting asks for a pulse, and the Record call says which", async () => {
  assert.equal(V.recordClicks(undefined), "invisible");
  assert.equal(V.recordClicks("pulse"), "pulse");
  assert.equal(V.recordClicks("something"), "invisible");
  calls = [];
  await I.ipc.recordStart(1, "run.gif", null);
  await I.ipc.recordStart(1, "run.gif", 5, "pulse");
  assert.deepEqual(calls.filter((c) => c.cmd === "model_record_start").map((c) => c.args.clicks), ["invisible", "pulse"]);
});
