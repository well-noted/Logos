// The Learn ABM cards on the launcher (docs/accessibility-cards.md): a unit's button is named by
// its title alone and described by its short text and its status, and the ids those attributes
// name exist. A button takes its name from its content, so without `aria-labelledby` a screen
// reader would read the description twice. This checks the source of the launcher, as the app has
// no DOM test environment; it fails if an attribute points at an id nothing defines.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const launcher = readFileSync(new URL("../src/firstrun/launcher.tsx", import.meta.url), "utf8");

/** The ids a template like `learn-unit-${i}-title` stands for, as a pattern with `${i}` kept. */
const defined = new Set([...launcher.matchAll(/\bid=(?:"([^"]+)"|\{`([^`]+)`\})/g)].map((m) => m[1] ?? m[2]));
const referenced = [...launcher.matchAll(/aria-(?:labelledby|describedby)=(?:"([^"]+)"|\{`([^`]+)`\})/g)]
  .flatMap((m) => (m[1] ?? m[2]).split(/\s+/));

test("every id the launcher's aria attributes name is defined in it", () => {
  assert.ok(referenced.length >= 4, `only ${referenced.length} references found`);
  for (const id of referenced) assert.ok(defined.has(id), `${id} is referenced but no element has it`);
});

test("a unit button is named by its title and described by its text and status", () => {
  assert.match(launcher, /aria-labelledby=\{`learn-unit-\$\{i\}-title`\}/);
  assert.match(launcher, /aria-describedby=\{`learn-unit-\$\{i\}-about learn-unit-\$\{i\}-status`\}/);
  assert.match(launcher, /<strong id=\{`learn-unit-\$\{i\}-title`\}>\{(u\.)?title\}<\/strong>/);
});

test("a unit with no time or progress shows no invented status", () => {
  assert.doesNotMatch(launcher, /Available"/);
});
