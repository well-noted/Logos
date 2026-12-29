// The update notice: when it shows, what its main button does, the download's percent, and the
// sentence for each way Logos was installed.
import { test } from "node:test";
import assert from "node:assert/strict";
import { howKey, mainAction, noticeShown, percent, type Offer } from "../src/update/updatelogic";

const offer = (installable: boolean, version = "0.1.4"): Offer => ({
  version, notes: "", date: null, page: `https://github.com/well-noted/Logos/releases/tag/v${version}`, installable,
});

test("the notice shows for a new version, not a skipped one or one put off this session", () => {
  assert.equal(noticeShown(null, undefined, null), false);
  assert.equal(noticeShown(offer(true), undefined, null), true);
  assert.equal(noticeShown(offer(true), "0.1.4", null), false);
  assert.equal(noticeShown(offer(true), undefined, "0.1.4"), false);
  // Skipping 0.1.4 does not hide 0.1.5.
  assert.equal(noticeShown(offer(true, "0.1.5"), "0.1.4", "0.1.4"), true);
});

test("only an installable offer installs; the rest open the release page", () => {
  assert.equal(mainAction(offer(true)), "install");
  assert.equal(mainAction(offer(false)), "page");
});

test("percent: whole, clamped, and unknown without a size", () => {
  assert.equal(percent(0, null), null);
  assert.equal(percent(5, 0), null);
  assert.equal(percent(1, 3), 33);
  assert.equal(percent(3, 3), 100);
  assert.equal(percent(9, 3), 100);
});

test("each packaging has its own sentence", () => {
  assert.equal(howKey("windowsInstaller"), "update.how_windows");
  assert.equal(howKey("linuxTarball"), "update.how_linux");
  assert.equal(howKey("macApp"), "update.how_mac");
  assert.equal(howKey("other"), "update.how_other");
  assert.equal(howKey(null), "update.how_other");
});
