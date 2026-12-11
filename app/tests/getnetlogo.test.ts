// The Get NetLogo 7.0.4 button's choices and words: when it shows, its states, progress, and
// what each kind of installer says to do next.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  acceptEvent, buttonText, doneText, getView, shouldRestartEngine, GET_NETLOGO_LICENSE_NOTE, percent, progressText, runText,
  type GetProgress, type NetLogoGetInfo, type NetLogoInstaller,
} from "../src/engine/getnetlogologic";

const msi: NetLogoInstaller = {
  fileName: "NetLogo-7.0.4-64.msi", size: 377_868_813, kind: "windowsMsi",
  url: "https://downloads.netlogo.org/7.0.4/NetLogo-7.0.4-64.msi", folder: null,
};
const info = (over: Partial<NetLogoGetInfo> = {}): NetLogoGetInfo => ({
  needed: true, version: "7.0.4", installer: msi, downloaded: null, downloading: false, ...over,
});
const prog = (over: Partial<GetProgress>): GetProgress => ({ job: 1, state: "downloading", done: 0, total: 1000, ...over });

test("the button shows only while 7.0.4 is not found and there is an installer for this computer", () => {
  assert.deepEqual(getView(null, null), { show: false });
  // After an install the lookup finds NetLogo: the button goes, whatever the download state was.
  assert.deepEqual(getView(info({ needed: false }), prog({ state: "done" })), { show: false });
  assert.deepEqual(getView(info({ installer: null }), null), { show: false });
  const v = getView(info(), null);
  assert.equal(v.show && v.state, "idle");
});

test("states follow the host's events, and a download or a kept file survives a page reload", () => {
  assert.equal((getView(info(), prog({ done: 10 })) as { state: string }).state, "downloading");
  assert.equal((getView(info({ downloading: true }), null) as { state: string }).state, "downloading");
  const done = getView(info({ downloaded: "C:\\x\\a.msi" }), null);
  assert.ok(done.show && done.state === "done" && done.path === "C:\\x\\a.msi");
  const failed = getView(info(), prog({ state: "failed", error: "Couldn't download NetLogo: offline" }));
  assert.ok(failed.show && failed.state === "failed" && /offline/.test(failed.error ?? ""));
  assert.equal((getView(info(), prog({ state: "cancelled" })) as { state: string }).state, "cancelled");
});

test("progress is whole percents, never past 100, with sizes in MB", () => {
  assert.equal(percent(null), 0);
  assert.equal(percent(prog({ total: 0, done: 5 })), 0);
  assert.equal(percent(prog({ done: 999 })), 99);
  assert.equal(percent(prog({ done: 5000 })), 100);
  assert.match(progressText(null, msi.size), /Starting the download \(360\.4 MB\)/);
  assert.equal(progressText(prog({ done: 524_288_00, total: 377_868_813 }), msi.size).includes("%"), true);
  assert.match(progressText(prog({ done: 188_934_407, total: 377_868_813 }), msi.size), /180\.2 MB of 360\.4 MB \(50%\)/);
});

test("the words name the version and size, and say what to do next on each system", () => {
  assert.equal(buttonText(msi, "7.0.4"), "Get NetLogo 7.0.4 (360.4 MB)");
  assert.equal(runText("windowsMsi"), "Run the installer");
  assert.equal(runText("macDmg"), "Run the installer");
  assert.equal(runText("linuxTgz"), "Open the folder");
  const w = doneText(msi, "C:\\Users\\a\\Downloads\\NetLogo-7.0.4-64.msi");
  assert.match(w, /Downloaded and checked/);
  assert.match(w, /run the installer yourself/);
  assert.match(w, /restart Logos or press Check again/);
  const l = doneText({ ...msi, kind: "linuxTgz" }, "/home/a/Downloads/NetLogo-7.0.4-64.tgz");
  assert.match(l, /tar -xzf "\/home\/a\/Downloads\/NetLogo-7.0.4-64.tgz" -C ~/);
  // With no path yet, the private folder is named.
  assert.match(doneText(msi, null), /a private folder in your temporary folder/);
});

test("coming back to the window restarts the engine only when NetLogo was newly found", () => {
  const missing = info();
  const found = info({ needed: false });
  assert.equal(shouldRestartEngine(missing, missing), false);
  assert.equal(shouldRestartEngine(missing, found), true);
  assert.equal(shouldRestartEngine(found, found), false);
  assert.equal(shouldRestartEngine(null, found), false);
  assert.equal(shouldRestartEngine(missing, null), false);
  assert.equal(runText("windowsMsi", true), "Checking the file…");
});

test("events of an older download are dropped, and the folder is named before and after", () => {
  assert.equal(acceptEvent(null, prog({ job: 3 })), true);
  assert.equal(acceptEvent(prog({ job: 0 }), prog({ job: 1 })), true);
  assert.equal(acceptEvent(prog({ job: 4 }), prog({ job: 4, state: "done" })), true);
  assert.equal(acceptEvent(prog({ job: 4 }), prog({ job: 3, state: "cancelled" })), false);
  assert.match(doneText({ ...msi, folder: null }, null), /a private folder in your temporary folder/);
  assert.match(doneText({ ...msi, folder: "C:\\tmp\\logos-netlogo-ab" }, null), /logos-netlogo-ab/);
  // After a file turned out changed the host clears it: with no progress left, the page is idle.
  const v = getView(info({ downloaded: null }), null);
  assert.ok(v.show && v.state === "idle");
});

test("the page says NetLogo is separate software under its own license", () => {
  assert.match(GET_NETLOGO_LICENSE_NOTE, /separate software with its own license \(GPL\)/);
  assert.match(GET_NETLOGO_LICENSE_NOTE, /doesn't include it/);
  assert.match(GET_NETLOGO_LICENSE_NOTE, /only when you press it/);
});
