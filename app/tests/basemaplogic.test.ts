// The optional world basemaps: Settings text, which one the map starts with, credits, and the vector style.
import { test } from "node:test";
import assert from "node:assert/strict";
import { OSM_SOURCE_LAYERS, attributionFor, defaultBasemap, osmLayers, packageOffer, tileKind, type BasemapPackage } from "../src/map/basemaplogic";

const pack = (over: Partial<BasemapPackage>): BasemapPackage => ({
  id: "relief", name: "World relief (Natural Earth)", url: "https://github.com/well-noted/logos-maps/releases/download/x/y.pmtiles", size: 4398081,
  sha256: "ab", license: "Public domain", attribution: "Made with Natural Earth", kind: "raster", maxZoom: 5, source: "Natural Earth II", installed: false, ...over,
});
const osm = pack({ id: "osm", name: "World map (OpenStreetMap)", attribution: "© OpenStreetMap contributors", kind: "vector", maxZoom: 6, size: 45126738, license: "ODbL 1.0 (OpenStreetMap data)" });

test("the offer names what is downloaded, from where, its license and the credit the map will show", () => {
  const t = packageOffer(osm);
  for (const w of ["Vector", "zoom 6", "43.0 MB", "ODbL", "github.com", "SHA-256", "© OpenStreetMap contributors"]) assert.ok(t.includes(w), w);
  assert.ok(packageOffer(pack({})).includes("Raster"));
});

test("the map starts with the remembered basemap if it is installed, else the relief, else the street map, else none", () => {
  const both = [pack({ installed: true }), { ...osm, installed: true }];
  assert.equal(defaultBasemap(both, "osm"), "osm");
  assert.equal(defaultBasemap(both, null), "relief");
  assert.equal(defaultBasemap([pack({}), { ...osm, installed: true }], "relief"), "osm"); // the remembered one is not installed
  assert.equal(defaultBasemap([pack({}), osm], null), null);
  assert.equal(defaultBasemap([], "osm"), null);
});

test("a package's credit is shown whenever it is the basemap; a picked file or none shows no credit", () => {
  const list = [pack({}), osm];
  assert.equal(attributionFor(list, "osm"), "© OpenStreetMap contributors");
  assert.equal(attributionFor(list, "relief"), "Made with Natural Earth");
  assert.equal(attributionFor(list, null), null);
  assert.equal(attributionFor(list, "nope"), null);
});

test("tile types map to what the map draws", () => {
  assert.equal(tileKind(1), "vector");
  for (const t of [2, 3, 4]) assert.equal(tileKind(t), "raster");
  assert.equal(tileKind(0), null);
  assert.equal(tileKind(5), null); // avif is not drawn
});

test("the vector style reads each Protomaps layer once, with fills and lines only (no glyphs, no sprites)", () => {
  const layers = osmLayers("basemap");
  assert.deepEqual(layers.map((l) => l["source-layer"]), OSM_SOURCE_LAYERS);
  assert.ok(layers.every((l) => l.type === "fill" || l.type === "line"));
  assert.ok(layers.every((l) => l.source === "basemap" && typeof l.id === "string" && String(l.id).startsWith("osm-")));
  assert.equal(new Set(layers.map((l) => l.id)).size, layers.length);
  assert.ok(!JSON.stringify(layers).includes("text-field"));
  assert.ok(!JSON.stringify(layers).includes("icon-image"));
});
