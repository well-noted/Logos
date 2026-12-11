import { test } from "node:test";
import assert from "node:assert/strict";
import { PICKER_UNDER, basemapBefore } from "../src/map/basemapload";

const mapWith = (...ids: string[]) => ({ getLayer: (id: string) => (ids.includes(id) ? { id } : undefined) });

test("the place picker's basemap goes under its grid, so the box and grid stay on top", () => {
  assert.equal(basemapBefore(mapWith("ground", "grid-line", "box-fill", "box-line"), PICKER_UNDER), "grid-line");
});

test("the Landscape map's basemap goes under its patches", () => {
  assert.equal(basemapBefore(mapWith("ground", "patches"), ["patches"]), "patches");
});

test("a map without those layers gets the basemap on top", () => {
  assert.equal(basemapBefore(mapWith("ground"), PICKER_UNDER), undefined);
});
