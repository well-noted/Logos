// Flowcharts as one PDF, a page each (flowpdf.ts).
import { test } from "node:test";
import assert from "node:assert/strict";
import { inflateSync } from "node:zlib";
import { deflatedRgb, pdfBytes, pdfScale } from "../src/flow/pdf";

test("a PDF has a page for each chart, its size, with the chart's pixels", async () => {
  // A 2 by 1 picture: red, then blue; the alpha is left out.
  const data = await deflatedRgb(new Uint8Array([255, 0, 0, 255, 0, 0, 255, 255]));
  assert.deepEqual([...inflateSync(data)], [255, 0, 0, 0, 0, 255]);
  const pdf = pdfBytes([
    { width: 300, height: 150, image: { w: 2, h: 1, data } },
    { width: 120.5, height: 90, image: { w: 2, h: 1, data } },
  ], "Dust-Bowl flowcharts");
  const text = Buffer.from(pdf).toString("latin1");
  assert.match(text, /^%PDF-1\.4\n/);
  assert.match(text, /\/Type \/Pages \/Kids \[4 0 R 7 0 R\] \/Count 2/);
  assert.match(text, /\/MediaBox \[0 0 300 150\]/);
  assert.match(text, /\/MediaBox \[0 0 120\.5 90\]/);
  assert.match(text, /\/Title \(Dust-Bowl flowcharts\)/);
  assert.match(text, /\/Width 2 \/Height 1 \/ColorSpace \/DeviceRGB/);
  // Each entry of the cross-reference table points at its object.
  const xref = Number(/startxref\n(\d+)/.exec(text)![1]);
  const rows = text.slice(xref).split("\n").slice(3).filter((r) => / n $/.test(r));
  assert.equal(rows.length, 9);
  rows.forEach((r, i) => assert.equal(text.slice(Number(r.slice(0, 10))).split("\n")[0], `${i + 1} 0 obj`));
  assert.match(text, /%%EOF\n$/);
});

test("a title with other letters is kept, and a large chart is drawn smaller", () => {
  const text = Buffer.from(pdfBytes([], "Été")).toString("latin1");
  assert.match(text, /\/Title <FEFF00C9007400E9>/);
  assert.equal(pdfScale(1000, 800), 3);
  assert.ok(pdfScale(6000, 6000) * 6000 <= 8000);
});
