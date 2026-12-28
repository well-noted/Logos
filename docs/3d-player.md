# The 3D tab's player bar, Compare, Keep this run, and Kept runs

The 3D tab runs the model itself, compares two runs side by side, keeps a run with the model, and lists the kept runs
in one place. It is direction B of the 3D controls design: a player bar, with a side-by-side compare. The Legend and
labels panel is described on the landscape view page. None of this changes a model's
numbers. The tab reads the model and never asks it to do anything that the Interface tab would not.

## The player bar

The bar sits over the foot of the picture, in map view and in tilt view alike. It holds:

- **setup** ("new run"), the model's own setup button;
- a green **go** that turns into **Pause** while the model runs;
- **go once** ("1 month");
- a timeline of the run, with the year marks under it;
- **Speed**;
- **Compare**.

The buttons are the model's own Interface buttons, under the names the Interface shows. They are found in the model's
widgets (`landscapeplayer.ts`, `runButtons`):

- setup is the first plain observer button whose commands begin with `setup`;
- go is the first observer forever button;
- go once is a plain observer button with go's very commands. Without one, go once is the host's step, which runs go's
  commands once.

Forever buttons for turtles, patches, or links run only on the Interface tab, so the bar does not show them.

There is one run, shared with the Interface tab and the flowchart. The bar keeps no run state of its own. It reads the
shared signals (`running`, `ticks`, `speed`, `runEnd`) and presses through the same calls as the Interface and the
flowchart's run bar: `pressButton`, `stepModel`, `stopModel`, and `setSpeed` in `state.ts`. Pausing in one place pauses
it everywhere, and the same seed gives the same numbers whichever tab started the run.

- **The state line** says *Not set up yet*, *Ready: press go*, *Running*, *Paused*, or *Finished*. A run is finished
  when the model itself stopped (the host's reason `stopped`). The line also gives the step shown: "Showing April
  1935, month 64 of 120". When the dot is dragged back, it adds "the run reached December 1939", a **Back to newest**
  link, and *Drag the dot to look back*.
- **The time words** come from the title's settings as they were at that step: a model that shows a month and a year
  with `view3d-show` reads "April 1935", and any other model reads "step 64".
- **The run's length** comes from the reference run's `steps:N`, when the model has one. Otherwise the timeline grows
  with the run.
- **Before setup**, a card in the middle of the picture says so and points at the bar.
- **At the end of a run**, a card says: "The run finished at December 1939. It stays on screen until you press setup.
  To keep it with the model for later, press **Keep this run**."
- **The title's caption** moved into the title's *? more*, so that the bar has the foot of the picture to itself.

**Sampling.** Each tick read pauses the engine while it answers, so after a read that took *t* ms the tab waits 3*t*
(at most 2 s) before the next. The engine then spends at most about a quarter of its time on the 3D tab, and the
picture always shows the newest read. Nothing is read while the page is hidden. Reads under 4 ms (a small world) are
not held back (`sampleWait`).

**Within a tick.** The agent frames that the 2D view and the agent tools already get (at a
`display`, between iterations, and after a command, on either engine) carry the turtles, the links, and the patches' colors, so the
3D view draws each as it comes, without asking the model anything (`app/src/landscape/liveframes.ts`). They
come up to 10 times a second. After a drawing that took *t* ms the next waits 3*t*, as the reads do, and draws the newest
frame.

The timeline keeps **one picture a tick, the last one seen of it**. A frame within a tick shows live and takes the place
of that tick's earlier picture; it does not add a stop to the slider. Going back to an earlier tick holds that picture
still while newer frames arrive. A height or a color other than `pcolor` is read from the model within a tick at the pace
of *Sampling* above. After a button or a command that does not tick, the heights and the colors are read again.

**Links** lie over the ground between their turtles, in their own colors: a thin line, a ribbon when the link has a
thickness, an arrowhead when it is directed. They show and hide with the turtles. Curved and dashed link shapes are drawn
straight and whole, and link labels are not drawn.

**The patches' own colors.** `pcolor` in the Data look is drawn as the model painted it, number or RGB list, with no
legend. When the code names no height or color (`; @view3d height=... color=...`), the view picks them from the model's
patch variables, and passes over one that turns out to hold lists or no numbers at all. With none left the ground is flat
and shows `pcolor`.

**A model with no monitors** still streams its ticks while the 3D tab is open: the host observes `ticks` for it
(`model_watch_ticks`). This changes what is read, never what the model does.

**The seed.** Every setup, from any tab, is preceded by a `random-seed` that Logos draws, and the seed is remembered
(`runSeed`). That is what lets a run be kept exactly. A seed drawn this way is as random as NetLogo's own, and a model
whose setup sets its own seed still does, after this one.
The run strip has a **Seed** box. Empty, setup draws a seed as above. With a whole number in it (-2147483648 to 2147483647), setup sends that number in the same `random-seed` command instead, so the run is the one `random-seed N` typed in the model gives, and `runSeed` records it the same way.

## Dust in the air

The haze hint (`view3d-haze`) already washes the picture amber in a month with dust storms. The tab adds soft dust
clouds that drift over the land, one for each day of dust storm, up to 16. The days come from the shown setting whose
name has *dust* and *days* in it; without one, the haze's strength gives the count. The title gets a line in the
haze's own words, as in April 1935 of the Dust Bowl model's shipped recording (start number 1935): "Dust in the air this month: 14 days of dust storm". The clouds stand still for a reader who asks for
less motion.

## Compare side by side

**Compare** splits the picture: your run on the left, and another run on the right. The other run is the model
authors' run, or one kept with Keep this run (chosen in Kept runs). The two sides share one camera and one timeline,
so dragging, turning, tilting, or moving the dot moves both. The other run is read from its files; nothing is run
again.

- **The line above both sides** gives the month and the first of the model's counts on each side ("Farm families: 56
  in your run, 69 with conservation (13 more)"), plus **Gray out what is the same in both**. With it ticked, every
  patch whose color and tints are the same on both sides turns gray, so only the differences keep their colors.
- **A header over each side** names its run and gives its count and its title rule.
- **The key** becomes a strip across the top.
- **The other side follows your run's step**, when its recording keeps every step (`frames/`). A recording with only
  its end shows that end at every step, and its header says so.
- **setup while comparing asks first**: "Start a new run? setup replaces your run (it is not kept). The run you compare
  with is not changed." Afterward a line says that the other run always shows the same month as yours.

## Keep this run

**Keep this run**, on the card at the end of a run, keeps the run with the model:

1. The host makes the run again in the background, from the saved model, with the seed set before its setup, the
   settings the run had (its sliders, switches, choosers, and input boxes) and the same number of steps.
2. It compares the result's grids with the run on screen, bit for bit.
3. Only when they are the same is the run kept, in `runs/<name>/` beside the model. A kept run is therefore the same,
   byte for byte, as a fresh run of the same settings and seed.

If the two differ, nothing is kept and the card says why. That happens when a setting changed during the run or
another button was pressed. A model with unsaved changes is refused, since the run is made from the saved file.

The card then says that the run is kept with the model, and that it is still there the next time the model opens. It
also points to Kept runs. The kept run gets a small picture of the land as drawn at its end.

## Kept runs (the run library)

**Kept runs**, in the 3D toolbar (and Compare, when there are kept runs), opens a panel the size and look of Legend and
labels. It lists the runs kept by you, newest first, and the runs that come with the model.

Each run shows:

- a picture of the land at its end;
- its name, and when it was kept (or *Made by the model's authors*);
- how long it ran;
- its settings in plain words;
- under Details, its start number (the random seed).

Each run offers these actions:

- **Open** shows the run alone, as it was kept, with a timeline over its own steps. **Back to your run** returns.
- **Compare with** puts it beside your run.
- **Rename** (kept runs only) changes its name, and its folder's name with it.
- **Show in folder** opens the folder on disk.
- **Delete** (kept runs only) asks first: "This removes only this run, nothing else: the model and the other runs stay
  as they are. It cannot be undone." It removes exactly that run's folder.

A run whose stamp differs from the saved model's says that it was made with an earlier version of the model. It is
shown as it was kept, never silently as current. A kept run in that state also offers **Make it again**, in today's
version, with the same settings and seed.

A run kept by an older Logos, whose record of the model was made differently (an older stamp), says so: it is
shown as it was kept, and Logos does not claim to know whether the model has changed since.

## Where runs are kept

```
<model folder>/
  Dust-Bowl-real-place-native.nlogox
  reference/                   runs the model's authors made (named by its view3d-reference line)
    conservation/
      recording.json           format 1: label, model, model_sha256, set, settings, seed, steps, counts, grids, frames
      grids/*.asc              the end of the run
      frames/                  every step: <grid>.txt (one line per step), steps.json, turtles.json
  runs/                        runs kept with Keep this run
    my-run-nov-13-3-42-pm/
      run.toml                 name, created (UTC), kept_by, engine and version, model and model_sha256,
                               seed, steps, verified, [settings]
      recording.json, grids/, frames/   written by the same code as reference runs
      picture.png              the picture in Kept runs
```

- **The folder name** is made from the run's name. It uses lowercase a to z, 0 to 9, and dashes, at most 48
  characters. It is never one of the names Windows keeps for itself (con, nul, com1, and so on). A name that is taken
  gets `-2`, `-3`, and so on. The name as typed, accents and all, is kept in `run.toml`.
- **The stamp** (`model_sha256`, `"stamp": 2` in `recording.json` and `stamp = 2` in `run.toml`) covers what can
  change a run's results, and nothing else (`crates/logos-landscape-record/src/stamp.rs`). It is SHA-256 of one text
  made from:
  - the code (comments included, line endings as LF, without the `view3d` hint lines) and each included `.nls` file;
  - each widget's settings in file order: the view's size and wrapping, a button's commands, agent kind and forever,
    a slider's variable, range, step and value, a switch's, a chooser's choices and current one, an input box's, and
    a plot's code;
  - the SHA-256 of each data file the model reads (the `logos.toml` inputs, and files the code names by a quoted
    path).
  It leaves out the Info tab and each widget's position, size, label, and look, so editing the Legend and labels or the
  Info tab leaves the runs current. A recording with no `stamp` (or a lower one) reads as an older stamp, never as
  current and never as changed.
- **Packaging.** A published package carries `reference/` always, and offers each kept run with a tick
  box. Each run folder is listed as a `Dataset` in `ro-crate-metadata.json`, based on the model file and with its
  stamp. An assignment package can carry run folders too.

## The numbers do not change

- A Rust test runs a small model that draws random numbers for 100 ticks, from the same seed, twice: once reading every
  tick the way the 3D tab does (`patch_grid`, `agent_state`), and once without reading. Every patch variable, and the
  next ten random draws, must be identical. It does the same on the Dust Bowl for 24 months.
- A kept run, reopened, is checked to be byte-identical to a fresh recording of the same settings and seed.

## For walkthroughs

Every control a lesson points at has a `data-tour` anchor (listed in [walkthroughs.md](walkthroughs.md)). The bar, the
end card, the line above both sides, the open panels, and the title carry `data-tour-keep`, so the walkthrough card
never covers them. The top-right corner of the view is kept free for the card.
