// The engine shown with the open model and its label, and the offer of NetLogo after a
// native run stopped where NetLogo would not.
import { test } from "node:test";
import assert from "node:assert/strict";
import type { EngineStatus } from "../src/ipc";
import { engineIndicator, offerText, runsOnText, type EngineLabel } from "../src/engine/enginelabel";

const hello = (netlogoVersion: string | null) => ({
  netlogoVersion, javaVersion: "", javaVendor: "", bridgeVersion: "", extensionsDirs: [],
});
const native: EngineStatus = { state: "ready", installs: [], version: "7.0.4", hello: hello(null) };
const onNetLogo: EngineStatus = { state: "ready", installs: [], version: "7.0.4", hello: hello("NetLogo 7.0.4") };
const supported: EngineLabel = { label: "supported", reason: "the native engine has every primitive it uses", missing: [] };
const verified: EngineLabel = { label: "verified", reason: "a conformance model", missing: [] };
const only: EngineLabel = { label: "netlogo-only", reason: "uses `tie`, which the native engine lacks", missing: ["tie"] };

test("the status bar names the open model's engine and, on the native engine, its label", () => {
  assert.deepEqual(engineIndicator(native, "native", supported), {
    text: "Native engine · Supported", title: "Supported: the native engine has every primitive it uses.",
  });
  assert.equal(engineIndicator(native, "native", verified).text, "Native engine · Verified");
  // A model the native setting sent to NetLogo says why.
  assert.equal(engineIndicator(native, "netlogo", only).text, "NetLogo 7.0.4 · NetLogo only");
  // On NetLogo, a model the native engine could run needs no label.
  assert.deepEqual(engineIndicator(onNetLogo, "netlogo", supported), { text: "NetLogo 7.0.4" });
  assert.equal(engineIndicator(native, "native", null).text, "Native engine");
});

test("with no model open, the status bar names the engine that started, or its state", () => {
  assert.equal(engineIndicator(native).text, "Native engine");
  assert.equal(engineIndicator(onNetLogo).text, "NetLogo 7.0.4");
  assert.equal(engineIndicator({ state: "starting", installs: [] }).text, "Starting NetLogo");
});

test("the run page names the engine with the model's label", () => {
  assert.equal(runsOnText("native", null, supported),
    "Runs on the Logos native engine (Supported: the native engine has every primitive it uses).");
  assert.equal(runsOnText("native", null, null), "Runs on the Logos native engine.");
  assert.equal(runsOnText("netlogo", "the native engine doesn't support tie yet", only),
    "Runs on NetLogo instead of the Logos native engine: the native engine doesn't support tie yet.");
  assert.equal(runsOnText("netlogo", null, supported), "Runs on NetLogo.");
});

test("a native run that stopped offers NetLogo when it was found, and says it is needed when not", () => {
  const reason = "TIE is not supported by the native engine yet";
  const found = offerText({ reason, netlogo: true }, "model");
  assert.ok(found.canReopen);
  assert.match(found.text, /^The native engine stopped: TIE is not supported by the native engine yet\. NetLogo would go on here\./);
  assert.match(found.text, /unsaved edits are kept/);
  const missing = offerText({ reason: `${reason}.`, netlogo: false }, "experiment");
  assert.ok(!missing.canReopen);
  assert.match(missing.text, /native engine yet\. NetLogo would go on here\. NetLogo 7\.0\.4 is needed to run this experiment, and it wasn't found/);
  assert.match(offerText({ reason, netlogo: true }, "experiment").text, /run on NetLogo instead, into a new results folder/);
});
