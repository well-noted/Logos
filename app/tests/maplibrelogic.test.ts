// The Settings text for the optional MapLibre package.
import { test } from "node:test";
import assert from "node:assert/strict";
import { compareVersions, formatBytes, hostOf, installMapOffer, installedText, offerText, updateText, type MapPackage } from "../src/map/maplibrelogic";

const pkg = (over: Partial<MapPackage> = {}): MapPackage => ({
  installed: null, files: 0, bytes: 0, pinnedVersion: "6.17.0", size: 5075809, license: "BSD-3-Clause",
  url: "https://github.com/maplibre/maplibre-gl-js/releases/download/v6.17.0/dist.zip", sha256: "ab", sourcePage: "", dir: null, ...over,
});

test("sizes read for people", () => {
  assert.equal(formatBytes(5075809), "4.8 MB");
  assert.equal(formatBytes(2048), "2 KB");
  assert.equal(formatBytes(12), "12 bytes");
});

test("the offer names the version, license, size and where it comes from", () => {
  const t = offerText(pkg());
  for (const w of ["6.17.0", "BSD-3-Clause", "4.8 MB", "github.com", "SHA-256"]) assert.ok(t.includes(w), w);
  assert.equal(hostOf("not a url"), "not a url");
});

test("the status line says installed or not", () => {
  assert.match(installedText(pkg()), /Not installed/);
  assert.match(installedText(pkg({ installed: "6.17.0", files: 7, bytes: 3 * 1024 * 1024 })), /MapLibre 6\.17\.0, 7 files, 3\.0 MB/);
});

test("versions compare by number, not text", () => {
  assert.ok(compareVersions("6.17.0", "6.9.0") > 0);
  assert.ok(compareVersions("6.17", "6.17.0") === 0);
  assert.ok(compareVersions("5.99.9", "6.0.0") < 0);
});

test("checking for updates tells a newer release from the pinned one", () => {
  assert.match(updateText(pkg(), "6.18.0"), /6\.18\.0 is out.*tested with 6\.17\.0/);
  assert.match(updateText(pkg({ installed: "6.17.0" }), "6.17.0"), /newest release/);
  assert.match(updateText(pkg({ installed: "6.16.0" }), "6.17.0"), /Install again/);
});

test("the New place page offers the whole map, MapLibre and the backgrounds not installed, with one total", () => {
  const MB = 1024 * 1024;
  const o = installMapOffer(pkg(), [{ installed: false, size: 4.2 * MB }, { installed: false, size: 45 * MB }]);
  assert.equal(o.label, "Install the map (about 54 MB)");
  assert.match(o.note, /about 54 MB in all/);
  assert.equal(installMapOffer(pkg({ installed: "6.17.0" }), [{ installed: true, size: 4 * MB }, { installed: false, size: 45 * MB }]).label, "Install the map (about 45 MB)");
});
