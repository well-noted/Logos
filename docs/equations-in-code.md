# Equations in a model's code

The Module Library's equation pages end with "Use in my code...": it puts the equation in the model's
own code, the only way NetLogo can reach it (NetLogo 7.0.4 has no landscape extension, so the
`landscape:*` primitives are never what is inserted). The code is `crates/logos-capabilities/src/equation.rs`,
the capabilities `equation.list`, `equation.read`, `equation.preview` and `equation.apply`, and the
app commands `equation_catalog`, `equation_state`, `equation_preview` and `equation_apply`
(`crates/logos-app/src/equation.rs`).

## Kinds

Each equation has a `kind`. `patch-layer`: the landscape equations below, which read patch
variables and write one through an `update-<result>` procedure. `reporter`: a library reporter
(numbers, a list, or an agentset in; a number or a list out) in `equations/nls/eq-<subject>.nls`;
applying copies the file and adds the include, and the model calls the reporter where it needs the
number (`callTemplate`). `page-only`: the page shows code to copy and Apply refuses. The catalog
also gives each equation a `subject`, `subjects`, `topic`, `status` (`checked`, `draft` or
`from-showcase`), `evidence` and `source`. The reporter and page-only entries are data in
`equations/catalog.jsonl`; the host API's shapes are in `protocol/API.md`.

## What applying a landscape equation does (one undo step)

1. Adds the library file's name to the model's `__includes`, `terrain.nls` first and then
   `equations.nls` (or `wind-erosion.nls` alone), and copies the file beside the model, unchanged
   (the file stays after an undo, as `ecology.nls` does).
2. Declares the result's patch variable in `patches-own` (unless the model has it).
3. Appends one procedure, `update-<result>`, written in `corpus/landscape/equations/update-procedures.nls`
   (the wind step in `update-wind-erosion.nls`), with the model's own names for the inputs and the result.
4. Optionally calls the procedure at the end of `setup`, before `reset-ticks`, with the arguments the
   user gave (an equation with an argument that has no convention, such as `cell-size`, refuses a call
   without it).

## The eight equations

| Id | Procedure | Reads | Writes | Library file(s) |
|---|---|---|---|---|
| slope | `update-slope [ cell-size ]` | elevation | slope | terrain.nls |
| hillshade | `update-hillshade [ cell-size azimuth altitude ]` | elevation | relief | terrain.nls |
| flow-accumulation | `update-flow-accumulation [ cell-size ]` | elevation | flow-accumulation | terrain.nls |
| cost-distance | `update-cost-distance [ cell-size start-patches ]` | cost-per-meter | travel-cost | terrain.nls |
| wetness-index | `update-wetness-index [ cell-size ]` | flow-accumulation, slope | wetness-index | terrain.nls, equations.nls |
| hillslope-diffusion | `update-hillslope-diffusion [ cell-size kappa dt ]` | elevation | elevation-change | terrain.nls, equations.nls |
| walking-time | `update-walking-time [ cell-size start-patches ]` | elevation | walking-seconds | terrain.nls, equations.nls |
| wind-erosion | `update-wind-erosion [ cell-size wind-from share ]` | wind-product | soil-loss | wind-erosion.nls |

Not yet, with the reason in `equation.list`: stream power, USPED, viewshed, and the other flow
accumulation methods.

The wind step's template differs from the other seven: one call runs
the library's sweep for one heading and the share of the period's wind from it, and adds each patch's
net loss (loss minus what was laid down on it, kg per square meter) to `soil-loss`; the model sets
`soil-loss` to 0 at the start of a period and calls it for each heading, after filling `wind-product`
(RWEQ's x, from `landscape-wind-product`).

## Checks and refusals

- Apply stops, with nothing written, when a different file of the same name is already beside the
  model; when a name the library files define (a procedure or a global) is also the model's; when a
  local variable of the copied library has the name of one of the model's (the library is copied
  unchanged, so the model gives way); when an input is not a patch variable of the model; when the
  result's name is a global, a breed, or an Interface variable; when the procedure name is taken (the
  equation is already in the code); when `equations.nls` is included before `terrain.nls`; or when a
  setup call is asked for in a model without `setup`.
- Locals of the inserted procedure that clash with the model's names are renamed (`name-arg`) and the
  preview says so.

## Same numbers

Both engines run the same plain NetLogo. `crates/logos-capabilities/tests/equation.rs` applies all
eight on a fixture model and runs the inserted procedures on the native engine against the numbers
recorded from NetLogo 7.0.4 (`corpus/landscape/equations/equations-nls-netlogo.txt`, bit for bit); its
ignored test runs them in NetLogo and in the native engine and compares every number, the wind step
too. Against the `landscape:*` primitives the plain slope differs by up to 3e-14 degrees (NetLogo's
`atan`), the wind step by 1e-9, the rest not at all (`landscape/primitives.toml`, `level-2`).

## Reporter equations

Applying a reporter copies its library file (and any `requiresFiles`) beside the model and adds the
include, as one undo step; nothing else in the code changes. Applying it again changes nothing and
says it is already in the code. It stops, with nothing written, when a different file of that name is
beside the model; when the model's code, or any `.nls` it includes from beside it (such as the
behavior library's `behavior.nls`), already defines a name the library file defines; when one of the
file's inputs or locals has the name of a model global (NetLogo refuses that, and the file is copied
unchanged, so library reporters use inputs such as `n-now` or `selection-beta` that models are
unlikely to use as globals); or when inputs, a result, a procedure name, or a call in setup are asked
for (a reporter has none).

Each reporter is checked against NetLogo 7.0.4 to the bit. `equations/cases/<id>.txt` lists argument
vectors (NetLogo literals, edge values included); `python tools/equations/golden.py <id>` runs them
headless in NetLogo 7.0.4 through a stub model that includes the library file and writes
`equations/golden/<id>.txt` (the bits of each result, or `error`); and
`crates/logos-capabilities/tests/equation_reporters.rs` runs every golden file on the native engine
and prints one PASS or FAIL line per equation. A new reporter needs a catalog entry, its code in a
library file (a new file also needs one line in `REPORTER_LIBRARY`), a cases file, and a golden file;
no new test.

The golden file goes through NetLogo's printed numbers, which come back to the same double (a whole
number in a long's range is printed as its digits, any other double with Java's Double.toString);
the script checks this on every run with numbers a rounding printer would change, and stops if one
does not. A reporter that draws random numbers must say `usesRandom` (a unit test finds the random
primitives, `ask` and `of` included, in the reporter and the procedures it calls); both engines then
run each case after `random-seed 42`. Only a NetLogo runtime error matches a golden `error`; a
compile or bridge error fails the case. Known gap: the sign of a zero is not compared, because
NetLogo prints -0 as 0 and has no primitive that shows it.
