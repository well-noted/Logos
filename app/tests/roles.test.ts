// Roles chosen at setup: what each role, and each combination, shows; and the
// instructor mode carried over.
import { test } from "node:test";
import assert from "node:assert/strict";
import { assignmentsFirst, inMenus, plainWords, roleNames, rolesChosen, rolesOf, rolesPatch, suits } from "../src/roles/roles";

test("roles read from the settings, with instructor mode carried over", () => {
  assert.deepEqual(rolesOf({ roles: ["researcher", "student", "wizard"] }), ["student", "researcher"]);
  // Instructor mode on is an instructor who saw every research tool.
  assert.deepEqual(rolesOf({ instructorMode: true }), ["instructor", "researcher"]);
  assert.deepEqual(rolesOf({ instructorMode: false }), []);
  assert.deepEqual(rolesOf({}), []);
  // Once chosen, roles win over instructor mode.
  assert.deepEqual(rolesOf({ roles: ["student"], instructorMode: true }), ["student"]);
  assert.equal(rolesChosen({ instructorMode: true }), false);
  assert.equal(rolesChosen({ roles: [] }), false);
  assert.equal(rolesChosen({ roles: ["student"] }), true);
  // Saving keeps instructor mode in step, for an older Logos on the same settings.
  assert.deepEqual(rolesPatch(["researcher", "instructor"]), { roles: ["instructor", "researcher"], instructorMode: true, instructorAsked: true });
  assert.deepEqual(rolesPatch(["student"]).instructorMode, false);
});

test("what each role shows in the menus, and what goes to More tools", () => {
  const research = (r: Parameters<typeof inMenus>[1]) => inMenus("research", r);
  const teaching = (r: Parameters<typeof inMenus>[1]) => inMenus("teaching", r);
  // No roles chosen: the default.
  assert.equal(research([]), true);
  assert.equal(teaching([]), false);
  assert.equal(research(["student"]), false);
  assert.equal(teaching(["student"]), false);
  assert.equal(research(["instructor"]), false);
  assert.equal(teaching(["instructor"]), true);
  assert.equal(research(["researcher"]), true);
  assert.equal(teaching(["researcher"]), false);
  // Several roles: the union.
  assert.equal(research(["student", "researcher"]), true);
  assert.equal(teaching(["student", "instructor"]), true);
  assert.equal(plainWords(["student"]), true);
  assert.equal(plainWords(["student", "instructor"]), true);
  assert.equal(plainWords(["student", "researcher"]), false);
  assert.equal(plainWords([]), false);
  assert.equal(assignmentsFirst(["student", "researcher"]), true);
  assert.equal(assignmentsFirst(["instructor"]), false);
});

test("which walkthroughs suit which roles", () => {
  assert.equal(suits([], ["student"]), true);
  assert.equal(suits(["instructor"], ["student"]), false);
  assert.equal(suits(["instructor"], ["student", "instructor"]), true);
  assert.equal(suits(["instructor"], []), true);
  assert.equal(roleNames(["student", "instructor", "researcher"]), "Student, Instructor and Researcher");
  assert.equal(roleNames([]), "None chosen");
});
