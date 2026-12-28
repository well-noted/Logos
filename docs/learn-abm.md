# Learn ABM

A course for the Student role: seven units, each a built-in walkthrough whose last chapter is its
assignment. Every unit is open from the start. This page says how the pieces fit in the app.

## Where it shows

- **Welcome page**, for the Student role: a "Learn agent-based modeling" card listing the units in
  order, each with its time, a progress mark (left at step N, done), and "coming" for a unit that is not built yet.
- **Help › Learn ABM**, Student role only. The units are not in the general walkthrough lists.

The list is `UNITS` in `app/src/learnabm.ts`; a unit's walkthrough is `app/src/tours/learn-abm/unit-N.lgw`,
bundled by `tourengine.tsx` (`LEARN_ABM_TOURS`).

## A unit

- **The walkthrough** teaches in checkpoints. Each checkpoint's `check:` lines read the open model live:
  its code (`code has ...`, `breeds`, `procedures`, `comments`), its ticks, a monitor's number.
- **The assignment** is the walkthrough's `# Assignment` chapter: tasks with checks, and written answers
  (`write:` with `model:`). A written answer is self-checked: the learner writes, then presses **Show a
  model answer** and compares. Nothing is marked or sent.
- **Starter models** (`open: starter <name>`) are bundled with the app (`STARTERS`). The first time, Logos
  copies one to `Documents/Learn ABM/Unit N/` and opens the copy; it never overwrites a copy that exists.
- **Code a step asks for** is a fenced block in the step text, shown with a Copy button.

## Units built

| Unit | Model | Files |
| --- | --- | --- |
| 0. Meet Logos | Wolf Sheep Predation (NetLogo's Models Library, CC BY-NC-SA, credited there) | `unit-0.lgw` |
| 1. Your first model | Three Little Pigs, original | `unit-1.lgw`, `examples/learn-abm/unit-1/` (finished model and starter) |
| 2. Schelling segregation | Neighbors, original (a Schelling model written for the course) | `unit-2.lgw`, `examples/learn-abm/unit-2/` |
| 3. Simple rules, large patterns | Footpaths, original | `unit-3.lgw`, `examples/learn-abm/unit-3/` |
| 4. Randomness and sensitivity | Give and Take (helpers and keepers), original | `unit-4.lgw`, `examples/learn-abm/unit-4/` (one program, so one file) |
| 5. People and landscape | Shifting Fields, original (Barton's Swidden Farming is credited as further reading) | `unit-5.lgw`, `examples/learn-abm/unit-5/` |
| 6. Networks and rewiring | Rewire and Spread, original | `unit-6.lgw`, `examples/learn-abm/unit-6/` |

Each model folder holds the **starter**
(what the unit opens; it runs, and the unit changes it, adds to it, or experiments on it) and the
**finished** model (what the unit's last coding step leaves; the tests use it to show every check can be
met). `examples/learn-abm/tests/` runs both in NetLogo 7.0.4 for the checks. Every starter is bundled with the app (`STARTERS`).

The numbers a unit quotes come from runs of its own models, with seeds 1 to N (a run's seed is set before
`setup`, as an experiment's `random-seed` row does). `examples/learn-abm/tests/test_models.py` re-checks
the ones that carry a claim; `app/tests/learnabm-units.test.ts` checks that every `check:` in a unit can be
met by the unit's models.

The units do not include: a check that runs the learner's own code headless with a fixed seed (a unit
that wants one, such as "no household that moved is unhappy where it landed", asks for a written check
instead and the finished model has the test), and `.lga` packages for the experiment parts of Units 2 to 4.
