// PDFs in the assistant's chat: the app-wide setting, the
// per-endpoint switch and the choice on a PDF's chip.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  isOpenAiOwn, needsPdfSwitch, overNativeLimit, PDF_COST_NOTE, PDF_MODES, PDF_NATIVE_BYTES, PDF_NATIVE_PAGES,
  PDF_SETTING_KEY, pdfMode, pdfRoute, pdfTextIds, takesPdfs,
} from "../src/assistant/pdfsetting";

const small = { bytes: 1 << 20, pages: 10 };

test("the setting starts as native and reads only the three choices", () => {
  assert.equal(pdfMode(undefined), "native");
  assert.equal(pdfMode(null), "native");
  assert.equal(pdfMode("native"), "native");
  assert.equal(pdfMode("text"), "text");
  assert.equal(pdfMode("ask"), "ask");
  // A choice a later version adds, or a wrong type, is the default.
  assert.equal(pdfMode("something-later"), "native");
  assert.equal(pdfMode(true), "native");
  assert.equal(PDF_SETTING_KEY, "assistantPdfs");
  assert.deepEqual(PDF_MODES.map((m) => m.label), ["Native where possible", "Always as text", "Ask per PDF"]);
  assert.deepEqual(PDF_MODES.map((m) => m.value), ["native", "text", "ask"]);
});

test("the setting warns that text can lose figures and layout", () => {
  assert.match(PDF_COST_NOTE, /less/);
  assert.match(PDF_COST_NOTE, /figures/);
  assert.match(PDF_COST_NOTE, /layout/);
  assert.match(PDF_COST_NOTE, /information/);
});

test("OpenAI's own endpoint is the default one, with or without /v1 and a slash", () => {
  for (const e of [undefined, null, "", "  ", "https://api.openai.com", "https://api.openai.com/", "https://api.openai.com/v1", "HTTPS://API.OPENAI.COM/v1/"]) {
    assert.equal(isOpenAiOwn(e), true, String(e));
  }
  for (const e of ["http://localhost:1234/v1", "https://proxy.example.com", "https://api.openai.com.example.com", "http://127.0.0.1:11434"]) {
    assert.equal(isOpenAiOwn(e), false, e);
  }
});

test("which providers take PDFs as themselves (C-10)", () => {
  assert.equal(takesPdfs("anthropic"), true);
  assert.equal(takesPdfs("anthropic", { endpoint: "https://proxy.example.com" }), true);
  assert.equal(takesPdfs("openai"), true);
  assert.equal(takesPdfs("openai", { endpoint: "https://api.openai.com/v1" }), true);
  // Another endpoint with OpenAI's API gets text until its switch is on.
  assert.equal(takesPdfs("openai", { endpoint: "http://localhost:1234/v1" }), false);
  assert.equal(takesPdfs("openai", { endpoint: "http://localhost:1234/v1", takesPdfs: false }), false);
  assert.equal(takesPdfs("openai", { endpoint: "http://localhost:1234/v1", takesPdfs: null }), false);
  assert.equal(takesPdfs("openai", { endpoint: "http://localhost:1234/v1", takesPdfs: true }), true);
  // Ollama is text whatever its entry says.
  assert.equal(takesPdfs("ollama", { takesPdfs: true }), false);
});

test("the switch shows only for an OpenAI-style endpoint that is not OpenAI's", () => {
  assert.equal(needsPdfSwitch("openai", "http://localhost:1234/v1"), true);
  assert.equal(needsPdfSwitch("openai", "https://proxy.example.com"), true);
  assert.equal(needsPdfSwitch("openai", ""), false);
  assert.equal(needsPdfSwitch("openai", null), false);
  assert.equal(needsPdfSwitch("openai", "https://api.openai.com/v1"), false);
  assert.equal(needsPdfSwitch("anthropic", "https://proxy.example.com"), false);
  assert.equal(needsPdfSwitch("ollama", "http://localhost:11434"), false);
});

test("the native limits are 20 MB and 100 pages", () => {
  assert.equal(overNativeLimit(small), null);
  assert.equal(overNativeLimit({ bytes: PDF_NATIVE_BYTES, pages: PDF_NATIVE_PAGES }), null);
  assert.match(overNativeLimit({ bytes: PDF_NATIVE_BYTES + 1, pages: 3 }) ?? "", /20 MB/);
  assert.match(overNativeLimit({ bytes: 5, pages: PDF_NATIVE_PAGES + 1 }) ?? "", /100 pages/);
  assert.equal(overNativeLimit({ bytes: 5 }), null);
});

test("the chip: native where possible sends the PDF with nothing to choose", () => {
  assert.deepEqual(pdfRoute("native", "anthropic", undefined, small), { route: "native" });
  assert.deepEqual(pdfRoute("native", "openai", { endpoint: "https://api.openai.com" }, small), { route: "native" });
  assert.deepEqual(pdfRoute("native", "openai", { endpoint: "http://localhost:1234/v1", takesPdfs: true }, small), { route: "native" });
});

test("the chip: always as text sends text and says why", () => {
  const r = pdfRoute("text", "anthropic", undefined, small);
  assert.equal(r.route, "text");
  assert.match(r.route === "text" ? r.why : "", /Always as text/);
});

test("the chip: ask per PDF lets the user choose where the PDF can go as itself", () => {
  assert.deepEqual(pdfRoute("ask", "anthropic", undefined, small), { route: "choose" });
  assert.deepEqual(pdfRoute("ask", "openai", undefined, small), { route: "choose" });
  assert.deepEqual(pdfRoute("ask", "openai", { endpoint: "http://localhost:1234/v1", takesPdfs: true }, small), { route: "choose" });
});

test("the chip: no choice where text is the only way, and it says why", () => {
  const why = (r: ReturnType<typeof pdfRoute>) => (r.route === "text" ? r.why : "");
  for (const mode of ["native", "ask"] as const) {
    assert.match(why(pdfRoute(mode, "ollama", { kind: "ollama" }, small)), /Ollama takes PDFs as text/);
    assert.match(why(pdfRoute(mode, "openai", { endpoint: "http://localhost:1234/v1" }, small)), /not set to take PDFs/);
    assert.match(why(pdfRoute(mode, "anthropic", undefined, { bytes: PDF_NATIVE_BYTES + 1, pages: 2 })), /20 MB/);
    assert.match(why(pdfRoute(mode, "anthropic", undefined, { bytes: 1, pages: 101 })), /100 pages/);
  }
});

test("only a PDF whose chip says text, where the user can choose, is sent as text", () => {
  const pdf = (id: string, extra = {}) => ({ id, kind: "pdf", ...small, ...extra });
  const files = [pdf("a"), pdf("b"), { id: "c", kind: "text", bytes: 5 }, pdf("d", { bytes: PDF_NATIVE_BYTES + 1 })];
  const chosen = new Set(["a", "c", "d"]);
  // Ask: a is text by choice; c is not a PDF; d is text anyway (the backend sends it so).
  assert.deepEqual(pdfTextIds("ask", "anthropic", undefined, files, chosen), ["a"]);
  // The default is native: with nothing chosen, nothing is sent as text.
  assert.deepEqual(pdfTextIds("ask", "anthropic", undefined, files, new Set()), []);
  // The choice counts only under "Ask per PDF".
  assert.deepEqual(pdfTextIds("native", "anthropic", undefined, files, chosen), []);
  assert.deepEqual(pdfTextIds("text", "anthropic", undefined, files, chosen), []);
  // And where the provider takes only text, there is nothing to choose.
  assert.deepEqual(pdfTextIds("ask", "ollama", undefined, files, chosen), []);
});
