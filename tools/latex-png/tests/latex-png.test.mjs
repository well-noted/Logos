import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";
import { altEscape, infoLine, renderPng, typeset } from "../render.mjs";

const PNG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
const cli = fileURLToPath(new URL("../latex-png.mjs", import.meta.url));
const PINK = String.raw`S(f) \propto 1/f^{\alpha}`;

test("a PNG for an equation: a real picture of a sensible size", async () => {
  const r = await renderPng(PINK);
  assert.deepEqual(r.png.subarray(0, 8), PNG);
  assert.ok(r.width > 60 && r.width < 400 && r.height > 15 && r.height < 80, `${r.width}x${r.height}`);
});

test("a transparent PNG has a clear corner; the default has a white one", async () => {
  const { createCanvas, loadImage } = await import("@napi-rs/canvas");
  const corner = async (opts) => {
    const img = await loadImage((await renderPng("x^2", opts)).png);
    const c = createCanvas(img.width, img.height);
    const g = c.getContext("2d");
    g.drawImage(img, 0, 0);
    return [...g.getImageData(0, 0, 1, 1).data];
  };
  assert.deepEqual(await corner({}), [255, 255, 255, 255]);
  assert.equal((await corner({ background: "transparent" }))[3], 0);
});

test("display style is no shorter than inline for a fraction, and a scale multiplies the pixels", async () => {
  const inline = typeset(String.raw`\frac{a}{b}`), display = typeset(String.raw`\frac{a}{b}`, { display: true });
  assert.ok(display.heightEx >= inline.heightEx);
  const one = await renderPng("x^2"), two = await renderPng("x^2", { scale: 2 });
  assert.ok(Math.abs(two.width - 2 * one.width) <= 2);
});

test("LaTeX MathJax can't typeset is an error, not a picture", async () => {
  await assert.rejects(() => renderPng(String.raw`\frac{a`));
  await assert.rejects(() => renderPng(String.raw`\nosuchmacro{x}`));
  await assert.rejects(() => renderPng(String.raw`\bad{`));
});

test("alt text keeps the LaTeX readable: only brackets and backslashes before punctuation are escaped", () => {
  assert.equal(altEscape(PINK), PINK);
  assert.equal(altEscape(String.raw`\{a\}`), String.raw`\\{a\\}`);
  assert.equal(altEscape(String.raw`a \\ b`), String.raw`a \\\ b`);
  assert.equal(altEscape("x_{[1]}"), String.raw`x_{\[1\]}`);
  assert.equal(altEscape("a\n  b"), "a b");
});

test("the Info line is Markdown, or an img tag with the natural width for a scaled picture", () => {
  assert.equal(infoLine("a^2", "file:info/e.png"), "![latex: a^2](file:info/e.png)");
  assert.equal(infoLine("a<b", "file:info/e.png", { width: 200, scale: 2 }), '<img src="file:info/e.png" alt="latex: a&lt;b" width="100">');
});

test("the command line writes the PNG into the model's info folder and prints the line", () => {
  const dir = mkdtempSync(join(tmpdir(), "latexpng-"));
  const r = spawnSync(process.execPath, [cli, PINK, "--model", dir, "--name", "eq-pink-1"], { encoding: "utf8" });
  assert.equal(r.status, 0, r.stderr);
  assert.equal(r.stdout.trim(), `![latex: ${PINK}](file:info/eq-pink-1.png)`);
  assert.deepEqual(readFileSync(join(dir, "info", "eq-pink-1.png")).subarray(0, 8), PNG);
  const bad = spawnSync(process.execPath, [cli, String.raw`\frac{a`, "--model", dir], { encoding: "utf8" });
  assert.equal(bad.status, 1);
  assert.match(bad.stderr, /latex-png:/);
});

test("a --file of equations writes one picture and one line each", () => {
  const dir = mkdtempSync(join(tmpdir(), "latexpng-"));
  const list = join(dir, "eqs.txt");
  writeFileSync(list, String.raw`# the rule
eq-a: a^2 + b^2 = c^2

eq-b: \sum_{i=1}^{n} i
`);
  const r = spawnSync(process.execPath, [cli, "--file", list, "--model", dir], { encoding: "utf8" });
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(r.stdout.trim().split("\n"), ["![latex: a^2 + b^2 = c^2](file:info/eq-a.png)", String.raw`![latex: \sum_{i=1}^{n} i](file:info/eq-b.png)`]);
});
