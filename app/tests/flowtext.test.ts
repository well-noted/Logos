// Text on a concept chart: how a note's text is laid
// out, boxed or plain, wrapped and turned; the format shortcuts; scaling from a handle; and the
// style as the file keeps it.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  BOX_HEIGHT, BOX_WIDTH, DEFAULT_SIZE, MAX_SIZE, MIN_SIZE, PLAIN_PAD, allOn, charStyles, cornerScale, cssFont, layoutNote, nudgeSize, patchOf,
  barPatched, barTop, resizedBy, roughMeasure, runsOf, scaled, styleForKey, styleRange, tidy, turn, wholeStyle, wrapLines,
} from "../src/flow/text";

const m = roughMeasure;
/** Each character is 10 pixels wide, to make widths easy to read. */
const tens = (t: string) => t.length * 10;

test("a note without a style is drawn as notes were: a box as big as other blocks, italic and centered", () => {
  const l = layoutNote("Ask about quotas", undefined, m);
  assert.equal(l.w, BOX_WIDTH);
  assert.equal(l.h, BOX_HEIGHT);
  assert.deepEqual(l.lines, ["Ask about quotas"]);
  assert.equal(l.anchor, "middle");
  assert.equal(l.x, BOX_WIDTH / 2);
  assert.equal(l.size, DEFAULT_SIZE);
  // Twelve-pixel text has fourteen-pixel lines.
  assert.equal(l.lineHeight, 14);
  assert.match(cssFont(undefined), /^italic 400 12px "IBM Plex Sans"/);
  // A long note wraps and grows instead of being cut off after three lines.
  const long = layoutNote("word ".repeat(40).trim(), {}, m);
  assert.ok(long.lines.length > 3);
  assert.ok(long.h > BOX_HEIGHT);
  assert.equal(long.lines.join(" "), "word ".repeat(40).trim());
});

test("plain text is as wide as its longest line, keeps its own line breaks and isn't italic", () => {
  const l = layoutNote("Harvest\nEach year", { plain: true, size: 20 }, tens);
  assert.deepEqual(l.lines, ["Harvest", "Each year"]);
  assert.equal(l.tw, 90 + 2 * PLAIN_PAD);
  assert.equal(l.th, 2 * 24 + 2 * PLAIN_PAD);
  assert.deepEqual([l.w, l.h], [l.tw, l.th]);
  assert.match(l.font, /^400 20px/);
  // Baselines go down a line at a time.
  assert.equal(l.baselines[1] - l.baselines[0], 24);
});

test("lines wrap at the width, at spaces, and inside a word longer than a line", () => {
  assert.deepEqual(wrapLines("one two three", "", 75, tens), ["one two", "three"]);
  assert.deepEqual(wrapLines("abcdefghij", "", 40, tens), ["abcd", "efgh", "ij"]);
  assert.deepEqual(wrapLines("a\n\nb", "", 100, tens), ["a", "", "b"]);
  assert.deepEqual(wrapLines("no wrap at all", "", null, tens), ["no wrap at all"]);
  const l = layoutNote("one two three", { plain: true, width: 75 + 2 * PLAIN_PAD }, tens);
  assert.deepEqual(l.lines, ["one two", "three"]);
  assert.equal(l.tw, 75 + 2 * PLAIN_PAD);
});

test("alignment sets where each line is anchored", () => {
  const left = layoutNote("a", { plain: true, align: "left", width: 100 }, tens);
  assert.deepEqual([left.anchor, left.x], ["start", PLAIN_PAD]);
  const right = layoutNote("a", { plain: true, align: "right", width: 100 }, tens);
  assert.deepEqual([right.anchor, right.x], ["end", 100 - PLAIN_PAD]);
});

test("vertical text turns its block, reading up or down", () => {
  const across = layoutNote("Section A", { plain: true, size: 30 }, tens);
  const up = layoutNote("Section A", { plain: true, size: 30, vertical: "up" }, tens);
  assert.deepEqual([up.w, up.h], [across.h, across.w]);
  assert.equal(turn("up", up.w, up.h), `translate(0 ${up.h}) rotate(-90)`);
  assert.equal(turn("down", up.w, up.h), `translate(${up.w} 0) rotate(90)`);
  assert.equal(turn(null, 1, 1), undefined);
});

test("format shortcuts toggle bold, italic and underline and step the size", () => {
  const key = (k: string, extra: Partial<{ shiftKey: boolean; altKey: boolean; ctrlKey: boolean }> = {}) =>
    ({ key: k, ctrlKey: true, metaKey: false, altKey: false, shiftKey: false, ...extra });
  assert.deepEqual(styleForKey(key("b"), {}), { bold: true });
  assert.deepEqual(styleForKey(key("B"), { bold: true }), { bold: false });
  // A boxed note is italic until Ctrl+I says otherwise; plain text isn't.
  assert.deepEqual(styleForKey(key("i"), {}), { italic: false });
  assert.deepEqual(styleForKey(key("i"), { plain: true }), { plain: true, italic: true });
  assert.deepEqual(styleForKey(key("u"), {}), { underline: true });
  assert.equal(styleForKey(key("]"), { size: 20 })?.size, 22);
  assert.equal(styleForKey(key("="), { size: 20 })?.size, 22);
  assert.equal(styleForKey(key("["), { size: 20 })?.size, 18);
  assert.equal(styleForKey(key("-"), {})?.size, 11);
  assert.equal(styleForKey(key(">", { shiftKey: true }), { size: 100 })?.size, 110);
  // Without Ctrl, with Alt, or another key: no change.
  assert.equal(styleForKey(key("b", { ctrlKey: false }), {}), null);
  assert.equal(styleForKey(key("b", { altKey: true }), {}), null);
  assert.equal(styleForKey(key("k"), {}), null);
  // On macOS it is Cmd.
  assert.deepEqual(styleForKey({ key: "b", ctrlKey: false, metaKey: true, altKey: false, shiftKey: false }, {}, true), { bold: true });
});

test("sizes step by about a tenth and stay in range", () => {
  assert.equal(nudgeSize(12, true), 13);
  assert.equal(nudgeSize(4, false), MIN_SIZE);
  assert.equal(nudgeSize(MAX_SIZE, true), MAX_SIZE);
  assert.equal(nudgeSize(200, false), 180);
});

test("a corner drag scales the text and its box together", () => {
  // Dragged along the diagonal to twice the size.
  assert.equal(cornerScale(100, 50, 100, 50), 2);
  assert.equal(cornerScale(100, 50, 0, 0), 1);
  assert.ok(cornerScale(100, 50, -500, -500) > 0);
  // Plain text without a width grows with its text; a box's width grows with it.
  assert.deepEqual(scaled({ plain: true, size: 20 }, 2, 120), { plain: true, size: 40, width: null });
  assert.deepEqual(scaled({ size: 12 }, 2, 180), { size: 24, width: 360 });
  assert.deepEqual(scaled({ plain: true, size: 10, width: 100 }, 1.5, 100), { plain: true, size: 15, width: 150 });
  assert.equal(scaled({ size: 300 }, 4, 180).size, MAX_SIZE);
});

test("a style keeps only what differs from the defaults, as the file does", () => {
  assert.deepEqual(tidy({ plain: false, size: 12, font: "sans", bold: false, italic: true, align: "center", color: null, vertical: null, width: null }), {});
  assert.deepEqual(tidy({ plain: true, italic: false }), { plain: true });
  assert.deepEqual(tidy({ plain: true, italic: true, size: 30, font: "serif", align: "left", vertical: "down", color: "#1565c0", width: 200 }),
    { plain: true, italic: true, size: 30, font: "serif", align: "left", vertical: "down", color: "#1565c0", width: 200 });
});

// Styles on part of a note.
test("runs give some words styles of their own, and fall back to the note's when they don't fit", () => {
  const s = { plain: true, runs: [{ text: "Plow " }, { text: "more", bold: true }, { text: " now" }] };
  const cs = charStyles("Plow more now", s);
  assert.equal(cs.length, 13);
  assert.equal(cs[5].bold, true);
  assert.equal(cs[0].bold, undefined);
  // Runs that aren't the text are left out.
  assert.ok(charStyles("Plow less", s).every((c) => Object.keys(c).length === 0));
  // Back to runs: neighbors joined, and what equals the note's left out.
  assert.deepEqual(runsOf("Plow more now", cs, s), [{ text: "Plow " }, { text: "more", bold: true }, { text: " now" }]);
  assert.deepEqual(runsOf("Plow more now", charStyles("Plow more now", {}), {}), []);
  // A boxed note is italic, so an italic word there has nothing of its own.
  assert.deepEqual(runsOf("ab", [{ italic: true }, {}], {}), []);
  assert.deepEqual(runsOf("ab", [{ italic: false }, {}], {}), [{ text: "a", italic: false }, { text: "b" }]);
});

test("styling a range, and whether it is all bold", () => {
  const text = "Plow more now", s = {};
  let cs = charStyles(text, s);
  cs = styleRange(cs, 5, 9, "bold", true);
  assert.equal(allOn(text, cs, s, 5, 9, "bold"), true);
  assert.equal(allOn(text, cs, s, 4, 9, "bold"), true, "a space doesn't count");
  assert.equal(allOn(text, cs, s, 0, 9, "bold"), false);
  cs = styleRange(cs, 10, 13, "color", "#c62828");
  assert.deepEqual(runsOf(text, cs, s), [{ text: "Plow " }, { text: "more", bold: true }, { text: " " }, { text: "now", color: "#c62828" }]);
});

test("a whole-note style takes the same style off its words", () => {
  const s = { runs: [{ text: "a", bold: true, color: "#c62828" }, { text: "b" }] };
  assert.deepEqual(wholeStyle(s, { bold: true }), { bold: true, runs: [{ text: "a", color: "#c62828" }, { text: "b" }] });
  assert.deepEqual(wholeStyle(s, { bold: true, color: null }), { bold: true, color: null });
  // Other styles leave the words alone.
  assert.deepEqual(wholeStyle(s, { align: "left" }).runs, s.runs);
  assert.deepEqual(patchOf({ bold: true, size: 12 }, { bold: false, size: 12, align: "left" }), { bold: false, align: "left" });
});

test("bigger words make their line taller, and the pieces of a line keep their looks", () => {
  const s = { plain: true, runs: [{ text: "small " }, { text: "BIG", size: 30 }, { text: "\nnext" }] };
  const l = layoutNote("small BIG\nnext", s, tens);
  assert.deepEqual(l.lines, ["small BIG", "next"]);
  assert.equal(l.rows[0].height, 36);
  assert.equal(l.rows[1].height, 14);
  assert.deepEqual(l.rows[0].segs.map((g) => [g.text, g.look.size]), [["small ", 12], ["BIG", 30]]);
  assert.equal(l.th, 36 + 14 + 2 * PLAIN_PAD);
  // Wrapping measures each piece in its own look.
  const wide = (t: string, font: string) => t.length * (font.includes("700") ? 20 : 10);
  const bold = { plain: true, width: 100 + 2 * PLAIN_PAD, runs: [{ text: "aaaa " }, { text: "bbbb", bold: true }] };
  assert.deepEqual(layoutNote("aaaa bbbb", bold, wide).lines, ["aaaa", "bbbb"]);
});

test("the file keeps runs tidied, and a corner drag scales words with sizes of their own", () => {
  const s = { plain: true, bold: false, runs: [{ text: "a", bold: true, size: 20 }, { text: "b", bold: false }] };
  assert.deepEqual(tidy(s), { plain: true, runs: [{ text: "a", bold: true, size: 20 }, { text: "b" }] });
  assert.deepEqual(scaled({ plain: true, size: 10, runs: [{ text: "a", size: 20 }, { text: "b" }] }, 2, 50).runs, [{ text: "a", size: 40 }, { text: "b" }]);
});

test("the format bar goes above a note, or below when above is crowded or out of view, never over it", () => {
  const note = { x: 100, y: 200, w: 180, h: 60 }, bar = { w: 300, h: 34 };
  assert.equal(barTop(note, [], bar, 800), 200 - 34 - 8);
  // A block above the note: below, where nothing is.
  assert.equal(barTop(note, [{ x: 120, y: 150, w: 180, h: 40 }], bar, 800), 200 + 60 + 8);
  // Blocks above and below: above.
  assert.equal(barTop(note, [{ x: 120, y: 150, w: 180, h: 40 }, { x: 120, y: 270, w: 180, h: 40 }], bar, 800), 158);
  // Near the top of the canvas: below; below that fits nowhere else is still below.
  assert.equal(barTop({ ...note, y: 20 }, [], bar, 800), 88);
  // A block above but no room below: above.
  assert.equal(barTop({ ...note, y: 720 }, [{ x: 120, y: 660, w: 180, h: 40 }], bar, 800), 678);
});

test("a bigger size from the bar grows each note from its own size, and words with sizes of their own with it", () => {
  // Two notes picked, 16 and 32 pixels: the bar shows the first one's 16, and + makes it 18.
  const small = { size: 16 }, big = { size: 32, runs: [{ text: "Plow " }, { text: "more", size: 48 }] };
  assert.equal(barPatched(small, { size: 18 }, 16).size, 18);
  const b = barPatched(big, { size: 18 }, 16);
  assert.equal(b.size, 36);
  assert.equal(b.runs?.find((r) => r.text === "more")?.size, 54, "the word stays half again as big");
  // Other changes from the bar are unchanged.
  assert.equal(barPatched(big, { bold: true }, 16).size, 32);
  // A note too small for the step to show still grows a pixel.
  assert.equal(resizedBy({ size: 8 }, 1.05).size, 9);
});
