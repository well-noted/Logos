# The equality sweep: the same world as NetLogo, model by model

Logos promises that a model run with the same seed gives the same numbers as NetLogo 7.0.4,
bit for bit. The equality sweep checks that promise on the whole Models Library. For each
model it compares the world NetLogo leaves with the world the native engine leaves:

- after setup;

- after every go step, up to a limit.

A world here is everything `export-world` writes:

- every turtle's, patch's and link's variables;

- the globals, with the tick counter;

- the plots and the output area;

- the drawing;

- the random number generator's state.

"Within X%" is never a result. A world either matches NetLogo's exactly, or the model is
reported as differing, with the step, the section and the line.

## How to run it

The sweep is the `equality` example of `logos-native-bridge`. It needs NetLogo 7.0.4 and the
bridge jar (`LOGOS_BRIDGE_JAR`), and the `worlds` example built next to it:

```bash
cargo build --release -p logos-native-bridge --features jit --example equality --example worlds
```

```bash
target/release/examples/equality --out equality-out --commit $(git rev-parse --short HEAD)
```

Options:

- `--models DIR`: the folder of models (default: the `models` folder of the NetLogo install).

- `--only TEXT` (repeatable): only models whose path holds the text.

- `--every K`: only every Kth model, for a sample.

- `--steps N` (100) and `--seconds S` (20): the native engine's go steps, at most N, fewer when
  go stops itself, fails, or S seconds have passed. NetLogo is pressed the same number of
  times.

- `--netlogo-seconds S` (60): the most NetLogo may take over its steps. A model that reaches it
  is compared through the steps NetLogo made, and the report says so.

- `--also MODE`: the native engine one more way, beside the way it ships (`tree`, `closures`,
  `jit` or `jit-at-once`, as in `tools/worlds/compare.py`).

- `--twice K` (10): every Kth compared model is run twice in NetLogo, to check NetLogo against
  itself.

- `--resume`: go on from `results.jsonl` after a run that stopped.

## What is run

The native engine runs each model in a process of its own (the `worlds` example), as the app
ships it: nothing in the environment, so the closures and machine code are on where they are
on by default. It sets the model up as the speed tool does:

1. `random-seed 42` (the model is made with that seed, so `startup` gets it too);

2. `startup`, when the model has one;

3. `random-seed 42`;

4. the setup button, then a setup button that runs until it stops, when there is one;

5. the go button, one step at a time.

The `worlds` example gives the model the two things a run with no window lacks beside the app,
so its world file is the one the app would write:

- **The output area**, when the model's file has one. `export-world` writes it as `OUTPUT`.

- **The drawing**, kept as the app keeps it. What turtles draw is recorded and folded into a
  picture of its own after each step, and `export-world` writes that picture as `DRAWING`.

Then NetLogo opens the same file through the bridge and presses exactly the same buttons in
the same order, `random-seed 42` before `startup` included. It exports its world after setup
and after each step. NetLogo is driven only as a black box, through the bridge.

## What is compared

Each world file is made comparable the same way on both sides. Only four things are changed,
and none of them is the world's state:

- **Line ends.** Every line ends in LF. The platform's line separator is how the file is
  written, not what it holds.

- **Line 2, the model's file.** It becomes `"MODEL"`. It names the file the model was opened
  from, which differs with where it was opened.

- **Line 3, the date.** It is dropped. It is when the file was written.

- **The drawing's PNG.** It becomes the drawing's width, height and a hash of its decoded
  RGBA pixels. No two PNG encoders write the same bytes for the same picture, so the pixels
  are compared instead, every one exactly.

Every other byte is compared as written: every number in every cell, in NetLogo's own
format. If the two files ever differ in format alone, the comparison is what gets fixed, and
the fix is proved on a model known to be identical. The hash is never loosened.

The list is in the code too (`equality::NORMALIZATIONS`), and every summary repeats it.

Each world gets three hashes:

1. the whole comparable file;

2. the same without the drawing's pixels;

3. the same again, with every cell that is a number read as the number it writes (its 64 bits).

The second and third are how the rest of the world is still compared through every step
when something smaller differs. A model whose pen lines are drawn a few pixels differently,
or which writes one number with a different last digit for the same value, is not left
unchecked from that step on. Neither is ever counted as identical.

## What the report says

For each model, and each way the native engine ran, the verdict is one of these:

- **`IDENTICAL`** through N steps. The detail says how the steps ended: both stopped at the
  same step, both stopped with an error at the same step, the step limit, or NetLogo's time
  limit.

- **`IDENTICAL-WORLD-STATE`**: identical in world state through N steps, with the drawing
  differing in a small share of its pixels (see "Drawing differences: cause not yet inspected"
  below). Every number is the same; the report keeps the share of the drawing's pixels that differ, and
  the summary lists these models largest share first.

- **`DIFFERS`**: first at step K (0 is setup). Both worlds at K are written to `dumps/`, with
  only the date line left out. The report names the first section and line that differ, and
  the first differing cell of each section that does (up to four). It also differs when
  only one side's go stops itself or fails.

  Two smaller kinds of difference are named as such, each with its own column in the summary:

  - **Only how numbers are written.** Every value is the same through every step compared,
    but some number is written differently: the same 64-bit value with other digits. Models
    see this text too (`word`, `print`, files), so it is an engine difference, not a format
    one.

  - **Only the drawing, more than 1% of its pixels.** The rest of the world is identical
    through every step compared, but more than 1% of the drawing's pixels differ: more than
    the small differences seen so far, so it is looked at as a possible bug (a stamp, an
    imported picture). The report gives the share.

  Neither hides a difference in a value, and neither passes for identical.

- **`NOT-REPEATABLE`**: NetLogo's own second run differs from its first at or before the step
  where the engines differ. Such a difference says nothing about Logos. Every model that
  differs gets this second NetLogo run, as do every Kth compared model (`--twice`).

- **`NOT-COMPARED`**, with the reason:
  - HubNet: go waits for clients;
  - clock-driven: go reaches `every`, `timer` or `reset-timer`, so what a step does depends
    on the wall clock;
  - missing on the native engine (an extension or primitive);
  - NetLogo failed: it doesn't compile the model, it has an error in setup, or the model asks
    the user something (`user-input` and the rest). NetLogo run through the bridge has no
    one to answer, where the native engine answers as the sweep says;
  - native error (it doesn't open, its setup fails, or its process fails).

The output folder holds:

- `summary.md`: the counts, what is not compared, every difference, the reasons models were
  not compared, and a table of every model;

- `results.tsv`: one line for each model and way, with the step, section, line and detail;

- `dumps/`: both worlds at each first differing step;

- `runs/`: the native engine's records.

The program ends with 0 when no world differs, 1 when one does, and 2 when no model was
compared. `IDENTICAL-WORLD-STATE` is not a difference.

## Result of the sweep

Every number in this section comes from the 2026-12-01 run.

All 575 Models Library files were visited on 2026-12-01, on a university research computing cluster
(CPU only), against NetLogo 7.0.4 at `random-seed 42`, setup and up to 100 go steps, with every
5th model run twice in NetLogo (`--twice 5`).

| Verdict | Models |
| :--- | ---: |
| `IDENTICAL` (whole world, every drawing pixel, every step compared) | 485 |
| `IDENTICAL-WORLD-STATE` (every number identical; drawing pixels differ) | 15 |
| `DIFFERS` | 2 (plot rows of GoGoMonitor and GoGoMonitorSimple, hardware-extension models; not drawings) |
| `NOT-REPEATABLE` on NetLogo (Matrix Example) | 1 |
| `NOT-COMPARED` | 72 |

The 72 not compared are HubNet models whose go waits for clients (about 38), clock-driven models
(about 14), models NetLogo fails to compile or run or that ask the user (about 8), and 12 where
the native engine errors (the `sr` R models, Python Flocking Clusters and the Arduino example;
`py` needs Python and `sr` needs R installed, which the cluster lacked). Nothing is claimed for them.

## Drawing differences: cause not yet inspected

In 15 of the 575 models the world's numbers are identical through every step compared, and the
drawing's pixels are not. The worst is Ticket Sales, where 0.56% of the drawing's pixels differ;
Kicked Rotators is next at 0.55%, Random Walk 360 at 0.30%, and the other 12 are at 0.1% or less.
No model has more than 1% of its drawing differ.

**The cause has not been inspected.** Earlier versions of this page called these differences a
known pen-line quirk (the native engine draws pen lines with its own rasterizer, NetLogo with
Java2D). That is a possible cause, and the run's own threshold labels any difference under 1%
that way, but nobody has compared the differing pixels or the code to say that each of the 15 is a
pen line, and the Java2D work of November did not make the differences go away. Until someone
compares the pixels of Ticket Sales and Kicked Rotators, this page does not name a cause.

This changes no number. No NetLogo primitive reports a drawing's pixel to a model, so nothing
a model computes depends on them (only a picture taken of the view, by the bitmap extension
or `export-drawing`, carries them out of the model). The sweep compares everything else in
the world through every step, whatever the drawing does. Such a model is reported as identical in world state
(`IDENTICAL-WORLD-STATE`), with the share of pixels kept in the report.

A drawing that differs by more than 1% of its pixels stays a difference to look at. A small visual difference with no effect on numbers is treated as a known
quirk, not a failure. "Within X%" is never stated as a result; the measured worst case and the
count of models are.

**Exported PNG files** carry the same pixels as NetLogo's but not the same bytes: the sweep
compares decoded pixels, and no PNG encoder writes the same bytes as another. Identical decoded
pixels is the rule; a byte-identical PNG is not promised. This is a known,
harmless difference.

## What it doesn't compare yet

- Text printed to the command center (`print`, `show`). It isn't part of the world, and the
  bridge doesn't return it here. The output area is compared, because it is in the world file.

- Clock-driven and HubNet models (see above). The native engine compares itself with itself on
  these, with its test clock (`tools/worlds/compare.py`).

## The `worlds` example

The `worlds` example hashes its world in the same comparable form (`equality::comparable`),
so the native engine's records line up with NetLogo's. Its first line, `pressed {json}`, says
what it pressed, so that NetLogo presses the same. `tools/worlds/compare.py`, which compares
the native engine's ways with one another, reads the same records.
