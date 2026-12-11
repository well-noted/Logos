// Attachments in the assistant chat: the composer's checks before it sends.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  base64Of, baseName, inside, kindIcon, overLimit, pasteAsFile, sizeText, MESSAGE_BINARY_BYTES, type Pending,
} from "../src/assistant/attachments";

const file = (kind: string, bytes: number, textBytes = 0): Pending => ({
  id: "a", name: `f.${kind}`, kind, bytes, detail: "", notes: [], textBytes,
});

test("sizes read as the app writes them", () => {
  assert.equal(sizeText(512), "512 bytes");
  assert.equal(sizeText(3482), "3.4 KB");
  assert.equal(sizeText(25 * 1024 * 1024), "25.0 MB");
});

test("long pasted text becomes an attachment, short text stays in the message", () => {
  assert.equal(pasteAsFile("x".repeat(4000)), false);
  assert.equal(pasteAsFile("x".repeat(4001)), true);
});

test("a message over the limits says which limit and what to do", () => {
  assert.equal(overLimit([file("image", 1000), file("table", 50, 40)]), null);
  const big = overLimit([file("image", MESSAGE_BINARY_BYTES), file("pdf", 1)]);
  assert.match(big ?? "", /Images and PDFs in this message come to 30\.0 MB, over the 30\.0 MB limit/);
  // A large table's file size doesn't count; the text it sends does.
  assert.equal(overLimit([file("table", 80 * 1024 * 1024, 1000)]), null);
  assert.match(overLimit([file("text", 1, 300_000), file("text", 1, 200_000)]) ?? "", /text comes to 488\.3 KB/);
});

test("drop target, icons, names and base64", () => {
  const r = { left: 10, top: 10, right: 110, bottom: 60 };
  assert.equal(inside(r, 50, 30), true);
  assert.equal(inside(r, 5, 30), false);
  assert.equal(kindIcon("spreadsheet"), "results");
  assert.equal(kindIcon("pdf"), "file");
  assert.equal(baseName("C:\\data\\counts.csv"), "counts.csv");
  assert.equal(baseName("/home/u/map.png"), "map.png");
  assert.equal(base64Of(new TextEncoder().encode("hello")), "aGVsbG8=");
  const big = new Uint8Array(100_000).fill(65);
  assert.equal(base64Of(big), btoa("A".repeat(100_000)));
});
