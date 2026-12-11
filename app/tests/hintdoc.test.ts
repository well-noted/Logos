import { test } from "node:test";
import assert from "node:assert/strict";
import { classValues, emptyHintDoc, hintLines, parseHintDoc, parseHintDocWithIncludes, stripHints, writeHints } from "../src/view3d/hintdoc";
import { parsePublicMeta } from "../src/landscape/publicview";

const HINTS = [
  "; @logos:view3d height=elevation color=land-cover",
  "; @logos:view3d look=natural",
  '; @logos:view3d-class land-cover 0 "Open desert" ground',
  '; @logos:view3d-class land-cover 1 "Field, dry" #a36717',
  '; @logos:view3d-class land-cover 5 "Canal carrying water" water',
  "; @logos:view3d-water river=accum above=0.2 canal=canal order=canal-order flow=canal-flow names=canal-names",
  '; @logos:view3d-river "ifelse-value (member? self river) [ 1 ] [ 0 ]" west',
  '; @logos:view3d-label river "Salt River"',
  `; @logos:view3d-place 408475 3699946 "S'edav Va'aki (platform mound)" "A platform mound is a raised earthen platform."`,
  '; @logos:view3d-count "fields watered" "count patches with [land-cover = 3]" "count patches with [land-cover >= 1]"',
  '; @logos:view3d-about "Fields watered by canals. Water runs through them."',
  '; @logos:view3d-show river-flow "River flow" "8 is a usual year"',
  '; @logos:view3d-reference "A usual year" reference/usual-year river-flow seepage field-need',
  '; @logos:view3d-scenario river-flow <= 4 "A dry year"',
  '; @logos:view3d-scenario river-flow > 4 "A usual year"',
];

const CODE = ["extensions [ landscape ]", "", "; some ordinary comment", ...HINTS, "", "globals [ x ]", "to setup", "  clear-all", "end", ""].join("\n");

test("a document made from the lines gives lines that read back as the same document", () => {
  const d = parseHintDoc(CODE);
  assert.equal(d.leftover.length, 0);
  assert.equal(d.classes.length, 3);
  assert.equal(d.look, true);
  assert.deepEqual(d.riverWhere, { reporter: "ifelse-value (member? self river) [ 1 ] [ 0 ]", dir: "west" });
  const again = parseHintDoc(hintLines(d).join("\n"));
  assert.deepEqual(again, d);
  // And the view's own reader agrees with the panel's about what the lines say.
  const meta = parsePublicMeta(CODE, ["land-cover", "accum", "canal", "canal-order", "canal-flow"]);
  assert.equal(meta.classes.get("land-cover")?.length, 3);
  assert.equal(meta.places.length, 1);
  assert.equal(meta.scenarios.length, 2);
  assert.equal(meta.riverWhere, d.riverWhere!.reporter);
});

test("writing the hints back changes nothing but the hint lines", () => {
  const d = parseHintDoc(CODE);
  const same = writeHints(CODE, d);
  assert.equal(stripHints(same), stripHints(CODE), "every other line is exactly as it was");
  d.classes[1].label = "Field, no water";
  d.places.push({ x: 1, y: 2, label: "A new place", note: null });
  d.about = 'A "quoted" sentence.';
  const edited = writeHints(CODE, d);
  assert.equal(stripHints(edited), stripHints(CODE));
  assert.match(edited, /view3d-class land-cover 1 "Field, no water" #a36717/);
  assert.match(edited, /view3d-place 1 2 "A new place"/);
  assert.match(edited, /view3d-about "A 'quoted' sentence\."/, "a quote mark inside a phrase becomes an apostrophe");
  // The hints stay where the first one was.
  assert.ok(edited.indexOf("view3d height") > edited.indexOf("some ordinary comment"));
  assert.ok(edited.indexOf("view3d height") < edited.indexOf("globals [ x ]"));
  // Taking every hint away takes only those lines.
  const bare = writeHints(CODE, emptyHintDoc());
  assert.equal(bare, stripHints(CODE));
});

test("the file's line endings are kept, and a model with no hints gets them at the top, as comments only", () => {
  const crlf = CODE.replace(/\n/g, "\r\n");
  const d = parseHintDoc(crlf);
  assert.equal(d.leftover.length, 0);
  d.look = false;
  const out = writeHints(crlf, d);
  assert.equal(out.split("\n").every((l, i, a) => i === a.length - 1 || l.endsWith("\r")), true, "no bare line feed was introduced");
  assert.equal(stripHints(out), stripHints(crlf));
  const plain = "globals [ x ]\nto setup\n  clear-all\nend\n";
  const doc = emptyHintDoc();
  doc.look = true;
  doc.about = "A map.";
  const made = writeHints(plain, doc);
  assert.equal(stripHints(made), plain, "the model's own lines are exactly as they were");
  assert.ok(made.startsWith("; @view3d look=natural\n; @view3d-about \"A map.\"\n"));
  assert.equal(writeHints(plain, emptyHintDoc()), plain, "nothing to write, nothing changed");
  assert.equal(writeHints("", doc), "; @view3d look=natural\n; @view3d-about \"A map.\"\n");
});

test("a line the panel does not understand is kept as it is, and nothing else is lost", () => {
  const code = [
    '; @logos:view3d-class land-cover x "Not a number" ground',
    "; @logos:view3d-futuretag something new",
    '; @logos:view3d-count "bad" "ask patches [ die ]" "count patches"',
    '; @logos:view3d-class land-cover 2 "Fine" water',
    "to setup end",
  ].join("\n");
  const d = parseHintDoc(code);
  assert.equal(d.classes.length, 1);
  assert.equal(d.leftover.length, 3);
  const out = writeHints(code, d);
  for (const l of d.leftover) assert.ok(out.includes(l), l);
  assert.equal(stripHints(out), "to setup end");
  assert.equal(parseHintDoc(out).leftover.length, 3, "still there after a round trip");
});

test("a malformed or doubled water, river or about line is kept rather than merged", () => {
  const code = ["; @logos:view3d-water river=accum", "; @logos:view3d-water canal=canal", '; @logos:view3d-about "one"', '; @logos:view3d-about "two"'].join("\n");
  const d = parseHintDoc(code);
  assert.equal(d.water?.river, "accum");
  assert.equal(d.about, "one");
  assert.equal(d.leftover.length, 2);
});

test("the values a class variable takes become the panel's rows, or none when there are too many or they are not whole", () => {
  assert.deepEqual(classValues([3, 0, 3, 1, 5, 1]), [0, 1, 3, 5]);
  assert.equal(classValues([0.5, 1]), null, "not whole numbers");
  assert.equal(classValues(Array.from({ length: 100 }, (_, i) => i)), null, "too many to name one by one");
  assert.deepEqual(classValues([NaN, 2, 2]), [2], "no-data cells are left out");
});

test("quoted words, numbers and colors are written in the form the view reads", () => {
  const d = emptyHintDoc();
  d.classes.push({ variable: "cover", value: 2.5, label: "Half and half", style: "#aabbcc" });
  d.shows.push({ name: "river-flow", label: "River flow", note: null });
  d.scenarios.push({ name: "river-flow", op: "<=", value: 4, label: "A dry year" });
  const lines = hintLines(d);
  assert.deepEqual(lines, [
    '; @view3d-class cover 2.5 "Half and half" #aabbcc',
    '; @view3d-show river-flow "River flow"',
    '; @view3d-scenario river-flow <= 4 "A dry year"',
  ]);
  const meta = parsePublicMeta(lines.join("\n"), ["cover"]);
  assert.equal(meta.classes.get("cover")?.[0].label, "Half and half");
  assert.equal(meta.scenarios[0].label, "A dry year");
});

test("the tint, lines, haze and caption lines, and a first line with more than height and color, are understood and read back the same", () => {
  const code = [
    "; @logos:view3d look=natural edges=sharp relief=14 height=elevation color=land-kind",
    '; @logos:view3d-class land-kind 0 "Prairie" #5f8f3e',
    '; @logos:view3d-tint "min (list 1 (3 * (1 - min (list 1 topsoil))))" #f3f0e6 "Topsoil blown away"',
    '; @logos:view3d-lines section-id #3b4b5a "Section lines"',
    '; @logos:view3d-haze "min (list 1 (dust-days-this-month / 8))" #c49a5e "Dust in the air"',
    '; @logos:view3d-caption "The land is today\'s ground."',
    "to setup",
    "end",
  ].join("\n");
  const d = parseHintDoc(code);
  assert.equal(d.leftover.length, 0, "every line is understood");
  assert.equal(d.base.length, 1, "the first line is kept as it is");
  assert.equal(d.tints.length, 1);
  assert.deepEqual(d.lines, [{ variable: "section-id", color: "#3b4b5a", label: "Section lines" }]);
  assert.equal(d.haze?.label, "Dust in the air");
  assert.equal(d.caption, "The land is today's ground.");
  assert.deepEqual(parseHintDoc(hintLines(d).join("\n")), d);
  // A tint or haze that would change the model, or has no color, is kept rather than merged.
  const bad = parseHintDoc('; @logos:view3d-tint "ask patches [ die ]" #ffffff "No"\n; @logos:view3d-haze "1" red "No"\n; @logos:view3d-lines section-id');
  assert.equal(bad.leftover.length, 3);
  // Only the hint lines change when the document is written back.
  assert.equal(stripHints(writeHints(code, d)), stripHints(code));
});

test("a reference line with values, steps and a seed is understood and written back as it was", () => {
  const line = '; @view3d-reference "With soil conservation" reference/conservation soil-conservation?=true shelterbelts?=true steps:120 seed:1935';
  const d = parseHintDoc(line + "\nto go\nend");
  assert.equal(d.leftover.length, 0);
  assert.deepEqual(d.reference, { label: "With soil conservation", folder: "reference/conservation", scenario: "soil-conservation?=true", others: ["shelterbelts?=true", "steps:120", "seed:1935"] });
  assert.deepEqual(hintLines(d), [line]);
});

test("the world's extent, for a model that sets no GIS envelope, reads and writes back as it was", () => {
  const code = "; @view3d-extent 0 19312.128 0 19312.128\nto setup end\n";
  const d = parseHintDoc(code);
  assert.deepEqual(d.extent, [0, 19312.128, 0, 19312.128]);
  assert.deepEqual(d.leftover, []);
  assert.equal(writeHints(code, d), code);
  // A backwards or short one is kept as a line the panel does not understand.
  assert.deepEqual(parseHintDoc("; @logos:view3d-extent 5 1 0 3\n").leftover, ["; @logos:view3d-extent 5 1 0 3"]);
  assert.deepEqual(parsePublicMeta(code, []).extent, [0, 19312.128, 0, 19312.128]);
});

test("the neutral spelling is what is written; the older @logos:view3d spelling is read and replaced by it", () => {
  const legacy = '; @logos:view3d look=natural\n; @logos:view3d-class cover 1 "Field" water\n; @logos:view3d-about "A map."\nto setup end\n';
  const neutral = legacy.replace(/@logos:view3d/g, "@view3d");
  const a = parseHintDoc(legacy);
  const b = parseHintDoc(neutral);
  assert.deepEqual(a, b, "both spellings say the same");
  assert.equal(a.leftover.length, 0);
  assert.equal(writeHints(legacy, a), neutral, "saving replaces the older spelling");
  assert.equal(stripHints(legacy), "to setup end\n");
  assert.equal(stripHints(neutral), "to setup end\n");
  assert.equal(parsePublicMeta(legacy, ["cover"]).classes.get("cover")?.length, 1);
  assert.equal(parsePublicMeta(neutral, ["cover"]).classes.get("cover")?.length, 1);
});

// The same lines and answers the Rust reader is tested with (crates/logos-capabilities/src/view_hints.rs).
import { readFileSync } from "node:fs";
test("every network and floor line in the shared fixture reads as the fixture says", () => {
  const fixture = JSON.parse(readFileSync("tests/fixtures/view3d-network-lines.json", "utf8")) as { cases: { line: string; expect: Record<string, unknown> | null }[] };
  assert.ok(fixture.cases.length > 10);
  for (const c of fixture.cases) {
    const d = parseHintDoc(c.line);
    if (c.expect === null) {
      assert.equal(d.network, null, c.line);
      assert.equal(d.off, false, c.line);
      assert.equal(d.floors.length, 0, c.line);
      assert.equal(d.leftover.length, 1, c.line);
    } else {
      assert.equal(d.leftover.length, 0, c.line);
      const got = c.expect.kind === "off" ? { kind: d.off ? "off" : "no" } : c.expect.kind === "network" ? { kind: "network", ...d.network } : { kind: "floor", ...d.floors[0] };
      assert.deepEqual(got, c.expect, c.line);
    }
  }
});

test("network and floor lines round-trip, a second network is kept, and a floor for the same value replaces the first", () => {
  const code = ['; @view3d-network of=households floors=breed weight=pounds order=group top=60', '; @view3d-floor beluga-links "Beluga" #1b6fb0 marine', '; @view3d-floor beluga-links "Beluga whale" #1b6fb0 marine', "; @view3d-network floors=year", "to setup end", ""].join("\n");
  const d = parseHintDoc(code);
  assert.equal(d.network?.floors, "breed");
  assert.equal(d.floors.length, 1);
  assert.equal(d.floors[0].label, "Beluga whale");
  assert.deepEqual(d.leftover, ["; @view3d-network floors=year"]);
  const out = writeHints(code, d);
  assert.deepEqual(parseHintDoc(out), d);
  assert.equal(stripHints(out), stripHints(code));
  assert.ok(out.includes('; @view3d-floor beluga-links "Beluga whale" #1b6fb0 marine'));
});

test("off is read, written back, and a hint line of an included file is read beside the model's own", () => {
  const d = parseHintDoc("; @view3d off\nto setup end\n");
  assert.equal(d.off, true);
  assert.ok(writeHints("to setup end\n", d).startsWith("; @view3d off\n"));
  const inc = parseHintDocWithIncludes("to setup end\n", ["; @view3d off", "; @view3d-network floors=breed"]);
  assert.equal(inc.off, true);
  assert.equal(inc.network?.floors, "breed");
  assert.equal(parseHintDocWithIncludes("; @view3d-network of=a\n", ["; @view3d-network of=b"]).network?.of, "a");
});

test("every points, marker and measure line in the shared fixture reads as the fixture says", () => {
  const fixture = JSON.parse(readFileSync("tests/fixtures/view3d-points-lines.json", "utf8")) as { cases: { line: string; expect: Record<string, unknown> | null }[] };
  assert.ok(fixture.cases.length > 15);
  for (const c of fixture.cases) {
    const d = parseHintDoc(c.line);
    if (c.expect === null) {
      assert.equal(d.points, null, c.line);
      assert.equal(d.markers.length, 0, c.line);
      assert.equal(d.measure, null, c.line);
      assert.equal(d.leftover.length, 1, c.line);
    } else {
      assert.equal(d.leftover.length, 0, c.line);
      const got = c.expect.kind === "points" ? { kind: "points", ...d.points } : c.expect.kind === "marker" ? { kind: "marker", ...d.markers[0] } : { kind: "measure", ...d.measure };
      assert.deepEqual(got, c.expect, c.line);
    }
  }
});

test("points lines round-trip, a second points or measure line is kept, and a model can say off and points together", () => {
  const code = ["; @view3d off", "; @view3d-points x=a y=b group=g keep=20", '; @view3d-marker "topic" tx ty', '; @view3d-measure gap "gap (measured)"', "; @view3d-points x=c y=d", '; @view3d-measure other "second"', "to setup end", ""].join("\n");
  const d = parseHintDoc(code);
  assert.equal(d.off, true);
  assert.equal(d.points?.x, "a");
  assert.equal(d.markers.length, 1);
  assert.deepEqual(d.leftover, ["; @view3d-points x=c y=d", '; @view3d-measure other "second"']);
  const out = writeHints(code, d);
  assert.deepEqual(parseHintDoc(out), d);
  assert.equal(stripHints(out), stripHints(code));
});
