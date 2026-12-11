// Learn ABM: a course for the Student role, a unit at a time (docs/learn-abm.md). Each unit is a
// built-in walkthrough (src/tours/learn-abm-N.lgw) whose last chapter is its assignment: tasks the
// card checks live, and written answers the learner checks against a model answer. All units are
// open from the start. Kept apart from the components so the tests can run it.

import pigsStarter from "../../../examples/learn-abm/unit-1/three-little-pigs-starter.nlogox";
import neighborsStarter from "../../../examples/learn-abm/unit-2/neighbors-starter.nlogox";
import footpathsStarter from "../../../examples/learn-abm/unit-3/footpaths-starter.nlogox";
import giveAndTakeStarter from "../../../examples/learn-abm/unit-4/give-and-take-starter.nlogox";
import shiftingFieldsStarter from "../../../examples/learn-abm/unit-5/shifting-fields-starter.nlogox";
import rewireStarter from "../../../examples/learn-abm/unit-6/rewire-and-spread-starter.nlogox";

export interface Unit {
  /** The built-in walkthrough's id (tourengine's BUILT_IN_TOURS). */
  tour: string;
  title: string;
  /** About how long it takes, as words. */
  time: string;
  /** What it is about, one line. */
  about: string;
}

/** The units in order. A unit whose walkthrough isn't built yet has no entry in BUILT_IN_TOURS and is
 * listed as coming. */
export const UNITS: Unit[] = [
  { tour: "learn-abm-0", title: "Unit 0. Meet Logos", time: "about 45 minutes", about: "The interface, buttons, sliders, plots, agents and code, on a model that is already built." },
  { tour: "learn-abm-1", title: "Unit 1. Your first model", time: "about 3 hours", about: "Build the three little pigs from an empty model, one checkpoint at a time." },
  { tour: "learn-abm-2", title: "Unit 2. Schelling segregation", time: "about 4 hours", about: "Experiment with a model, then read its code and change it." },
  { tour: "learn-abm-3", title: "Unit 3. Simple rules, large patterns", time: "about 4 hours", about: "How footpaths form, and what shapes them." },
  { tour: "learn-abm-4", title: "Unit 4. Randomness and sensitivity", time: "about 6 hours", about: "How many runs are enough, and which settings matter." },
  { tour: "learn-abm-5", title: "Unit 5. People and landscape", time: "about 5 hours", about: "Households, fields and adaptation." },
  { tour: "learn-abm-6", title: "Unit 6. Networks and rewiring", time: "about 6 hours", about: "How the shape of a network changes what spreads." },
];

/** A starter model bundled with the app: opened as a copy in the learner's own folder. */
export interface Starter { file: string; folder: string; text: string }

export const STARTERS: Record<string, Starter> = {
  "three-little-pigs": { file: "three-little-pigs-starter.nlogox", folder: "Learn ABM/Unit 1", text: pigsStarter },
  "neighbors": { file: "neighbors-starter.nlogox", folder: "Learn ABM/Unit 2", text: neighborsStarter },
  "footpaths": { file: "footpaths-starter.nlogox", folder: "Learn ABM/Unit 3", text: footpathsStarter },
  "give-and-take": { file: "give-and-take-starter.nlogox", folder: "Learn ABM/Unit 4", text: giveAndTakeStarter },
  "shifting-fields": { file: "shifting-fields-starter.nlogox", folder: "Learn ABM/Unit 5", text: shiftingFieldsStarter },
  "rewire-and-spread": { file: "rewire-and-spread-starter.nlogox", folder: "Learn ABM/Unit 6", text: rewireStarter },
};

/** Where a starter's copy goes, inside the learner's Documents folder. */
export function starterPath(documents: string, s: Starter): string {
  return `${documents.replace(/[\\/]+$/, "")}/${s.folder}/${s.file}`;
}
