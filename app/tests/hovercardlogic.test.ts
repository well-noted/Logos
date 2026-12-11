import { test } from "node:test";
import assert from "node:assert/strict";
import { CardController, GONE_MS, HIDE_MS, REST_MS, agentKey, type CardState, type Timers } from "../src/view2d/hovercardlogic";
import { AgentGone, type AgentRef, type CardData } from "../src/view2d/hover";

/** Timers the test moves by hand. */
function clock() {
  let now = 0, next = 1;
  const due = new Map<number, { at: number; f: () => void }>();
  const timers: Timers = {
    set: (f, ms) => { const id = next++; due.set(id, { at: now + ms, f }); return id; },
    clear: (t) => { due.delete(t as number); },
  };
  const tick = (ms: number) => {
    const end = now + ms;
    for (;;) {
      const first = [...due.entries()].filter(([, v]) => v.at <= end).sort((a, b) => a[1].at - b[1].at)[0];
      if (!first) break;
      due.delete(first[0]);
      now = first[1].at;
      first[1].f();
    }
    now = end;
  };
  return { timers, tick };
}

const card = (title: string): CardData => ({ title, ticks: 5, lines: [{ label: "Wealth", text: "1", note: null, error: null, varies: false }] });
const T = (who: number): AgentRef => ({ kind: "turtle", who });
const flush = () => new Promise((r) => setImmediate(r));

function setup(read: (a: AgentRef) => Promise<CardData | null>) {
  const k = clock(), seen: (CardState | null)[] = [];
  const c = new CardController({ read, changed: (s) => seen.push(s) }, k.timers);
  return { c, k, seen };
}

test("the card shows only after the pointer has rested, and no sooner", async () => {
  let reads = 0;
  const { c, k } = setup(async (a) => { reads++; return card(agentKey(a)); });
  c.over(T(1));
  k.tick(REST_MS - 1);
  assert.equal(reads, 0);
  k.tick(1);
  await flush();
  assert.equal(reads, 1);
  assert.equal(c.state?.card?.title, "t1");
});

test("passing over an agent without resting asks nothing", async () => {
  let reads = 0;
  const { c, k } = setup(async () => { reads++; return card("x"); });
  c.over(T(1));
  k.tick(50);
  c.over(null);
  k.tick(1000);
  await flush();
  assert.equal(reads, 0);
  assert.equal(c.state, null);
});

test("the card stays a moment after the pointer leaves, and stays if it comes back", async () => {
  const { c, k } = setup(async (a) => card(agentKey(a)));
  c.over(T(1)); k.tick(REST_MS); await flush();
  c.over(null);
  k.tick(HIDE_MS - 1);
  assert.ok(c.state);
  c.over(T(1));
  k.tick(1000);
  assert.ok(c.state);
  c.over(null);
  k.tick(HIDE_MS);
  assert.equal(c.state, null);
});

test("moving to a nearby agent swaps the card without hiding it between", async () => {
  const { c, k, seen } = setup(async (a) => card(agentKey(a)));
  c.over(T(1)); k.tick(REST_MS); await flush();
  c.over(null); k.tick(50);
  c.over(T(2)); k.tick(REST_MS); await flush();
  assert.equal(c.state?.card?.title, "t2");
  assert.ok(!seen.slice(1).includes(null), "never cleared in between");
});

test("a later card beats an earlier, slower one", async () => {
  const waits = new Map<number, () => void>();
  const { c } = setup((a) => new Promise((res) => waits.set((a as { who: number }).who, () => res(card(agentKey(a))))));
  void c.show(T(1));
  void c.show(T(2));
  waits.get(2)!(); await flush();
  waits.get(1)!(); await flush();
  assert.equal(c.state?.card?.title, "t2");
});

test("an agent that died says so and the card fades after two seconds", async () => {
  let dead = false;
  const { c, k } = setup(async (a) => { if (dead) throw new AgentGone(); return card(agentKey(a)); });
  await c.show(T(5));
  dead = true;
  c.refresh(); await flush();
  assert.equal(c.state?.gone, "t5");
  k.tick(GONE_MS - 1);
  assert.ok(c.state);
  k.tick(1);
  assert.equal(c.state, null);
});

test("an agent with no row gets no card, and a tap elsewhere clears the open one", async () => {
  const { c } = setup(async (a) => ((a as { who: number }).who === 1 ? card("t1") : null));
  await c.show(T(1));
  assert.ok(c.state);
  await c.show(T(2));
  assert.equal(c.state, null);
  await c.show(T(1));
  c.clear();
  assert.equal(c.state, null);
});

test("a refresh asks again for the open card only", async () => {
  let reads = 0;
  const { c } = setup(async (a) => { reads++; return card(agentKey(a)); });
  c.refresh(); await flush();
  assert.equal(reads, 0);
  await c.show(T(1));
  c.refresh(); await flush();
  assert.equal(reads, 2);
});
