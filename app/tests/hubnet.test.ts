// The HubNet panel's words: the status bar item shown while a server runs, the server's
// lines, and the question before a client is kicked.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { hubnetSummary, kickQuestion, KICKED, serverLines, type HubNetServer } from "../src/engine/hubnetlogic";

const running = (clients: string[]): HubNetServer => ({ port: 9173, server: "LAB-PC", clients });

test("the status bar shows HubNet only while a server runs", () => {
  assert.equal(hubnetSummary(null), null);
  assert.equal(hubnetSummary(undefined), null);
  // Before hubnet-reset, or once the server stopped.
  assert.equal(hubnetSummary({ port: null, server: null, clients: [] }), null);
  assert.equal(hubnetSummary(running([]))?.text, "HubNet · port 9173 · no clients");
  assert.equal(hubnetSummary(running(["ann"]))?.text, "HubNet · port 9173 · 1 client");
  assert.equal(hubnetSummary(running(["ann", "bob"]))?.text, "HubNet · port 9173 · 2 clients");
});

test("the panel names the server and its port", () => {
  assert.deepEqual(serverLines({ port: 9174, server: "LAB-PC", clients: [] }), [
    { label: "Server name", value: "LAB-PC" },
    { label: "Port", value: "9174" },
  ]);
});

test("a kick asks first and says what the client sees", () => {
  const q = kickQuestion("ann");
  assert.equal(q.title, "Kick ann?");
  assert.equal(q.okLabel, "Kick");
  assert.ok(q.message.includes(KICKED), q.message);
  assert.ok(q.message.includes("exit message"), q.message);
});

test("the status bar lets its panels rise above it", () => {
  // With overflow hidden on the status bar, the HubNet panel (and the connected clients' list)
  // opened above it would be cut off; clip keeps a long bar from widening the window.
  const css = readFileSync("src/styles.css", "utf8");
  const rule = /^\.statusbar \{([^}]*)\}/m.exec(css)?.[1] ?? "";
  assert.match(rule, /overflow-x: clip;/);
  assert.match(rule, /overflow-y: visible;/);
  assert.doesNotMatch(rule, /overflow: hidden/);
});
