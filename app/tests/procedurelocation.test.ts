import { test } from "node:test";
import assert from "node:assert/strict";
import {
  procedureAt,
  procedureAtLine,
  lineOf,
  locationText,
  withLocation,
} from "../src/editor/procedurelocation";

const fmt = (k: string, p: Record<string, string | number>): string =>
  k === "problems.in_procedure" ? `in ${p.kind} ${p.name}, line ${p.line}` : `line ${p.line}`;

const at = (src: string, needle: string, from = 0) => {
  const i = src.indexOf(needle, from);
  assert.ok(i >= 0, `needle ${needle} not found`);
  return i;
};

test("basic to", () => {
  const src = "to go\n  fd 1\nend\n";
  const p = procedureAt(src, at(src, "fd"));
  assert.deepEqual(p, { kind: "to", name: "go", line: 2, startLine: 1 });
});

test("to-report with friction case, span on whole procedure", () => {
  const src =
    "globals [ x ]\n\nto-report decision-rule?\n  if x > 0 [ report 1 ]\nend\n";
  const span: [number, number] = [at(src, "to-report"), at(src, "end") + 3];
  assert.equal(locationText(src, span, fmt), "in to-report decision-rule?, line 3");
  assert.equal(
    withLocation("Reporter procedures must report a value", src, span, fmt),
    "Reporter procedures must report a value  [in to-report decision-rule?, line 3]",
  );
});

test("header areas are outside", () => {
  const src =
    "extensions [ table ]\n__includes [ \"a.nls\" ]\nglobals [ g ]\nbreed [ wolves wolf ]\n" +
    "directed-link-breed [ roads road ]\nto go\nend\n";
  assert.equal(procedureAt(src, at(src, "table")), null);
  assert.equal(procedureAt(src, at(src, "a.nls")), null);
  assert.equal(procedureAt(src, at(src, "roads")), null);
  assert.equal(locationText(src, [at(src, "g ]"), at(src, "g ]") + 1], fmt), "line 3");
});

test("to and end inside comments are ignored", () => {
  const src = "; to bar\nto foo\n  ; end here\n  fd 1\nend";
  assert.equal(procedureAt(src, 3), null);
  assert.equal(procedureAt(src, at(src, "fd"))?.name, "foo");
});

test("strings containing end and escaped quotes", () => {
  const src = 'to foo\n  show "end"\n  show "a \\" end ; x"\n  fd 1\nend';
  assert.equal(procedureAt(src, at(src, "fd"))?.name, "foo");
});

test("escaped backslash closes string", () => {
  const src = 'to foo\n  show "a\\\\"\nend\nfd';
  assert.equal(procedureAt(src, at(src, "show"))?.name, "foo");
  assert.equal(procedureAt(src, at(src, "fd")), null);
});

test("end1 / ends / end? are not end", () => {
  const src = "to foo\n  ask links [ show end1 show ends ]\n  let end? 1\n  fd 1\nend";
  assert.equal(procedureAt(src, at(src, "fd"))?.name, "foo");
});

test("case-insensitive keywords, name spelling kept", () => {
  const src = "TO-REPORT Foo-Bar\n  REPORT 1\nEND\nx";
  const p = procedureAt(src, at(src, "REPORT 1"));
  assert.equal(p?.kind, "to-report");
  assert.equal(p?.name, "Foo-Bar");
  assert.equal(procedureAt(src, at(src, "x")), null);
});

test("names with ? - > and args, comment right after name", () => {
  const src = "to go->x? [a b];c\n  fd a\nend";
  assert.equal(procedureAt(src, at(src, "fd"))?.name, "go->x?");
  assert.equal(procedureAt(src, at(src, "[a"))?.name, "go->x?");
});

test("two procedures and gap between", () => {
  const src = "to a\n  fd 1\nend\n\nto-report b\n  report 2\nend\n";
  assert.equal(procedureAt(src, at(src, "fd"))?.name, "a");
  assert.equal(procedureAt(src, at(src, "\n\n") + 1), null);
  const p = procedureAt(src, at(src, "report 2"));
  assert.deepEqual(p, { kind: "to-report", name: "b", line: 6, startLine: 5 });
});

test("boundaries", () => {
  const src = "  to a\nend  ";
  assert.equal(procedureAt(src, 0), null);
  assert.equal(procedureAt(src, at(src, "to"))?.name, "a");
  const e = at(src, "end");
  assert.equal(procedureAt(src, e + 2)?.name, "a");
  assert.equal(procedureAt(src, e + 3), null);
  assert.equal(procedureAt(src, -5), null);
  assert.equal(procedureAt(src, 1e9), null);
});

test("unterminated procedure extends to EOF", () => {
  const src = "to a\n  fd 1\n";
  assert.equal(procedureAt(src, src.length)?.name, "a");
});

test("implicit close on new to", () => {
  const src = "to a\n  fd 1\nto b\nend";
  assert.equal(procedureAt(src, at(src, "fd"))?.name, "a");
  assert.equal(procedureAt(src, at(src, "end"))?.name, "b");
});

test("to end does not close itself", () => {
  const src = "to end\n  fd 1\nend\nx";
  assert.equal(procedureAt(src, at(src, "fd"))?.name, "end");
  assert.equal(procedureAt(src, at(src, "x")), null);
});

test("nameless to", () => {
  assert.equal(procedureAt("to", 0)?.name, "");
  assert.equal(procedureAt("to [x]\nend", 4)?.name, "");
});

test("section marker stops scanning", () => {
  const src = "to a\n  fd 1\n@#$#@#$#@\nto b\nend";
  assert.equal(procedureAt(src, at(src, "fd"))?.name, "a");
  assert.equal(procedureAt(src, at(src, "to b")), null);
});

test("empty source", () => {
  assert.equal(procedureAt("", 0), null);
  assert.equal(lineOf("", 0), 1);
  assert.equal(procedureAtLine("", 1), null);
});

test("lineOf with LF, CRLF, CR", () => {
  assert.equal(lineOf("a\nb\nc", 4), 3);
  assert.equal(lineOf("a\r\nb\r\nc", 6), 3);
  assert.equal(lineOf("a\rb\rc", 4), 3);
  assert.equal(lineOf("a\r\nb", 2), 1);
});

test("non-BMP chars counted as UTF-16 units", () => {
  const src = 'to a\n  show "😀"\n  fd 1\nend';
  assert.equal(procedureAt(src, at(src, "fd"))?.line, 3);
});

test("procedureAtLine", () => {
  const src = "globals [ g ]\r\n\r\nto a\r\n\t  fd 1\r\n\r\nend\r\n\r\nto-report b\r\nend";
  assert.equal(procedureAtLine(src, 1), null);
  assert.equal(procedureAtLine(src, 2), null);
  assert.deepEqual(procedureAtLine(src, 4), { kind: "to", name: "a", line: 4, startLine: 3 });
  assert.equal(procedureAtLine(src, 5)?.name, "a");
  assert.equal(procedureAtLine(src, 7), null);
  assert.equal(procedureAtLine(src, 8)?.name, "b");
  assert.equal(procedureAtLine(src, 99), null);
  assert.equal(procedureAtLine(src, 0), null);
  assert.equal(procedureAtLine(src, 1.5), null);
});

test("no span leaves message unchanged", () => {
  assert.equal(locationText("to a\nend", undefined, fmt), "");
  assert.equal(withLocation("Boom", "to a\nend", undefined, fmt), "Boom");
  assert.equal(withLocation("Boom", "to a\nend"), "Boom");
});

test("procedureOnlyText names the procedure for a line, nothing outside", async () => {
  const { procedureOnlyText } = await import("../src/editor/procedurelocation");
  const f = (k: string, p: Record<string, string | number>) => k + ":" + p.kind + ":" + p.name;
  const src = "globals [ g ]\nto-report r\n  fd 1\nend\n";
  assert.equal(procedureOnlyText(src, 3, f as never), "problems.in_procedure_only:to-report:r");
  assert.equal(procedureOnlyText(src, 1, f as never), "");
});
