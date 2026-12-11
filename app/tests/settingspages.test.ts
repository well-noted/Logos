// Settings' pages, the search over its settings and where Settings opens.
import { test } from "node:test";
import assert from "node:assert/strict";
import { GROUPS, PAGES, SETTINGS, resolveTarget, searchSettings } from "../src/settings/settingspages";

test("every setting has a page, a unique id and plain wording", () => {
  const ids = new Set<string>();
  for (const s of SETTINGS) {
    assert.ok(PAGES.some((p) => p.id === s.page), s.id);
    assert.ok(!ids.has(s.id), `${s.id} twice`);
    ids.add(s.id);
    assert.ok(s.name && s.desc, s.id);
    // No internal codes (a letter, a hyphen and a number) in what people read.
    assert.doesNotMatch(`${s.name} ${s.desc}`, /\b[A-Z]-\d+\b/, s.id);
  }
  for (const p of PAGES) assert.ok(SETTINGS.some((s) => s.page === p.id), `${p.id} has no settings`);
  // Ids of settings and pages are one namespace, so `settingsOpen` can take either.
  for (const p of PAGES) assert.ok(!ids.has(p.id) || SETTINGS.find((s) => s.id === p.id)!.page === p.id, p.id);
  assert.deepEqual(GROUPS, ["Logos", "AI", "Connections"]);
});

test("the search reads names, descriptions and other words, every word at once", () => {
  assert.equal(searchSettings("dark")[0].id, "theme");
  assert.equal(searchSettings("Zoom")[0].id, "zoom");
  assert.equal(searchSettings("anthropic key")[0].id, "chat-models");
  assert.deepEqual(searchSettings("api key").map((s) => s.id).slice(0, 2).sort(), ["chat-models", "decision-apis"]);
  assert.ok(searchSettings("gpu").some((s) => s.id === "gpu"));
  assert.ok(searchSettings("machine code").some((s) => s.id === "jit"));
  assert.ok(searchSettings("phone").every((s) => s.page === "companion" || s.desc.toLowerCase().includes("phone")));
  // A setting with the words in its name comes before one with them only in its description.
  const text = searchSettings("text size").map((s) => s.id);
  assert.ok(text.indexOf("font-size") < text.indexOf("zoom"), text.join(" "));
  assert.deepEqual(searchSettings("font engine"), []);
  assert.deepEqual(searchSettings("   "), []);
  assert.equal(searchSettings("logos’s certificate")[0].id, "certificate");
  assert.equal(searchSettings("teacher")[0].id, "roles");
  assert.equal(searchSettings("assignment")[0].id, "roles");
});

test("Settings opens on a page, a setting's page, or the page last open", () => {
  assert.deepEqual(resolveTarget("providers", "appearance"), { page: "providers", setting: null });
  assert.deepEqual(resolveTarget("engine", "appearance"), { page: "running", setting: "engine" });
  assert.deepEqual(resolveTarget("companion", null), { page: "companion", setting: null });
  assert.deepEqual(resolveTarget(true, "flowchart"), { page: "flowchart", setting: null });
  assert.deepEqual(resolveTarget(true, "gone"), { page: "appearance", setting: null });
  // The Instructor mode link opens the roles.
  assert.deepEqual(resolveTarget("instructor-mode", null), { page: "teaching", setting: "roles" });
  assert.deepEqual(resolveTarget("no-such-thing", "ai"), { page: "ai", setting: null });
});
