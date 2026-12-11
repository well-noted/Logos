// The words of Export to NetLogo..., restoring an exported model, and Add continuous time.
import { test } from "node:test";
import assert from "node:assert/strict";
import { conflictText, exportedText, reportText, restoredText, restoreText, timeAddedText, type ExportPreview } from "../src/export/exportlogic";

const plain: ExportPreview = {
  summary: "The model uses no native-only features, so it is exported as it is and NetLogo runs all of it.",
  translated: [], carried: [], disabled: [], files: [], compile: "", compileErrors: [], suggested: "C:/m/m-netlogo.nlogox",
};

test("the report says what NetLogo will run, and lists nothing when there is nothing", () => {
  assert.equal(reportText(plain), plain.summary);
});

test("the report names translated, carried and disabled features, the files beside the model and the compile", () => {
  const p: ExportPreview = {
    ...plain, summary: "The model is exported with the files it needs.",
    translated: ["Continuous time runs through logos-time.nls."],
    carried: ["In the Logos block at the end of the code: m.flow.json."],
    disabled: ["The fetch extension: page held in comments."], files: ["logos-time.nls"],
    compile: "NetLogo 7.0.4 found errors", compileErrors: ["line 3: Nothing named X has been defined."],
  };
  const t = reportText(p);
  assert.match(t, /Translated into NetLogo code:\n• Continuous time/);
  assert.match(t, /Carried for Logos:\n• In the Logos block/);
  assert.match(t, /Disabled, because NetLogo cannot run it:\n• The fetch extension/);
  assert.match(t, /Saved beside the model: logos-time\.nls\./);
  assert.match(t, /NetLogo: NetLogo 7\.0\.4 found errors\n• line 3:/);
});

test("an exported model asks before its features are restored; a plain one asks nothing", () => {
  assert.equal(restoreText(null), null);
  assert.equal(restoreText({ features: [], notes: [], files: [] }), null);
  const q = restoreText({ features: ["diagram"], notes: ["m.flow.json: restored"], files: [{ name: "m.flow.json", state: "absent" }] })!;
  assert.match(q, /^This model was exported to NetLogo from Logos\. Restore its Logos features\?\n\n• m\.flow\.json: restored$/);
  assert.match(restoreText({ features: [], notes: ["fetch: the code the export disabled is back"], files: [] })!, /disabled\. Put it back\?/);
  assert.equal(restoredText([]), "Restored the Logos features");
  assert.equal(restoredText(["a", "b"]), "Restored the Logos features (2 files written)");
});

test("only files with other content are listed for replacing", () => {
  assert.equal(conflictText([{ path: "a", conflict: false }]), null);
  assert.match(conflictText([{ path: "a", conflict: false }, { path: "b", conflict: true }])!, /\nb$/);
});

test("the messages say what was written", () => {
  assert.equal(exportedText(["m.nlogox"]), "Exported m.nlogox");
  assert.equal(exportedText(["m.nlogox", "logos-time.nls"]), "Exported m.nlogox with 1 more file");
  assert.match(timeAddedText({ fileWritten: true, includeAdded: true }), /written and included/);
  assert.match(timeAddedText({ fileWritten: false, includeAdded: true }), /kept/);
  assert.match(timeAddedText({ fileWritten: false, includeAdded: false }), /already/);
});
