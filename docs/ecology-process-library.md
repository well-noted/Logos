# Ecological process library

A library of published ecological process models that Logos writes into a NetLogo model as
plain NetLogo 7.0.4 code, modeled on the behavioral paradigm library (`behavior.*`,
`crates/logos-capabilities/src/behavior.rs`). The behavior library gives agents published
decision rules; this one gives patches published physical and ecological processes. Each
process in a model is one **kind** with one or more of that kind's **models**:

- **Wind erosion**: the Wind Erosion Equation's first three steps with Chepil's monthly climatic
  factor, the Revised Wind Erosion Equation (RWEQ), and four saltation flux laws. The WEQ's
  field length and vegetation steps (E4, E5) have no published equations: Woodruff and Siddoway
  (1965) give them as charts, the computer solution (Skidmore, Fisher, and Woodruff 1970) solves
  E4 with a table read from the chart and E5 with a subroutine of its program (WEROS, ARS
  41-174) that isn't printed, and Skidmore (1983) gives E5 only as slide-rule scales. They are
  not modeled; reading them off the figures would give approximate values.
- The papers the equations were taken from: Chepil, Siddoway, and Armbrust (1962), Woodruff and Siddoway (1965), Woodruff and
  Armbrust (1968), Skidmore, Fisher, and Woodruff (1970), Skidmore (1983), and Fryrear, Chen and
  Lester (2001).
- **Soil quality**: Janssen's (2010) regrowth and depletion by use, in his three published cases.

Later kinds (water erosion, grazing, fire) would fit the same files, capabilities and contract.

The names it adds say what they are (as for the behavior library): a process's
carry the process's name (`wind-erosion-step`, `wind-erosion-soil-loss`), a model's parameters
the model's (`shao-lu-an`, `bagnold-c`), and a name the model already uses gets the first
process's name before it, or applying says which name to rename. Models made before this naming
include `logos-ecology.nls`, whose names start `logos-`, and keep them until Model > Agent
behavior... renames them (`behavior.rename`, for both libraries at once, with a
`<model>.renamed.json` map of old names to new). The worked example below was renamed so.

## Where it lives

- `crates/logos-capabilities/src/ecology.rs`: the catalog of kinds and models, the settings, the
  code generator, and the capabilities `ecology.list_models`, `ecology.read`, `ecology.apply` and
  `ecology.tournament`.
- In a model's folder, next to the model, as with the behavior library:
  - `ecology.toml`: the settings (below), which the user and the assistant edit;
  - `ecology.nls`: generated from the settings on every apply, not edited by hand.
- In the model: `__includes [ "ecology.nls" ]`, a patch variable per process in
  `patches-own`, a slider per model parameter, and a chooser of models for a process with more
  than one. `ecology.apply` adds what is missing and leaves the rest of the code alone. A slider
  it added before keeps its value when the settings' default changes.

## Settings: `ecology.toml`

```toml
[processes.wind-erosion]              # the process's name; it names the generated procedures
kind = "wind-erosion"                 # wind-erosion or soil-quality
model = "white-1979"                  # the model it runs
models = ["white-1979", "owen-1964", "chepil-1962"]   # optional: models compiled in, to switch
                                      # with the chooser wind-erosion-model or a tournament

[processes.wind-erosion.inputs]       # input = NetLogo patch reporter, in the input's units
wind-speed = "wind * mean normal-wind"
step-days = "30.4375"
vegetation-cover = "cover"
soil-moisture = "soil-moisture * 20"  # % by weight

[processes.wind-erosion.output]       # optional: what the result does to a host variable
variable = "topsoil"
scale = "1 / 260"                     # the variable's change per unit of the result, a patch
                                      # reporter; a loss is subtracted, a change added
min = 0.0                             # optional bounds
max = 1.0

[processes.wind-erosion.parameters]   # optional: slider defaults other than the sourced ones
wind-weibull-k = 2.2
```

An input left out of `inputs` runs on the placeholder the catalog lists, which is not a fact
about any place; `ecology.read` lists the inputs left on placeholders. An input name the kind
doesn't have, a model of another kind, or a process name that isn't a lower-case NetLogo name is
refused.

## The generated code's contract

For a process named `P` whose kind reports `Q` (`loss` for wind erosion, `change` for soil
quality):

| Name | Kind | What it is |
| --- | --- | --- |
| `P-step` | patch command | Works out this step's result with the chosen model, keeps it in `P-Q`, adds it to the running total, and applies `output` |
| `P-rate` | patch reporter | This step's result with the chosen model, without changing anything |
| `P-rate-<model>` | patch reporter | The same with one model, for each model compiled in |
| `P-Q` | patch variable | The last step's result |
| `P-mean-Q` | observer reporter | The mean of `P-Q` over patches |
| `P-cumulative-Q` | observer reporter | The results since setup, mean per patch (`clear-all` resets it) |
| `P-in-<input>` | patch reporter | Each input the models use, as the host maps it |
| `P-model` | chooser | The model in use, when more than one is compiled in |

The host calls `P-step` in patch context once a step, for example inside its own
`ask patches [ ... ]`, and only where the process applies. Wind erosion reports soil loss in
kg/m^2 over the step; soil quality reports the change in the resource, in the host's units.
Since every model of a kind reports the same quantity, models can be swapped without touching
the host's code. The step's length is an input (`step-days`), so the same code serves daily,
monthly and yearly steps.

Wind is the mean over the step. The flux laws are defined on instantaneous wind, so they average
their rate over a Weibull distribution of speeds with that mean: `wind-bins`
equal-probability bins with shape `wind-weibull-k`, scaled so the mean of their cubes is
the distribution's (`G(1 + 3/k) / G(1 + 1/k)^3` times the cube of the mean, with a Lanczos gamma
function in NetLogo). One bin is steady wind at the mean. RWEQ sums its weather factor over the
same bins. Chepil's factor was defined on mean wind and uses it.

## Models

| Kind | Id | Model | What it computes |
| --- | --- | --- | --- |
| wind-erosion | `chepil-1962` | C = 34.483 V^3 / (P-E)^2 (Chepil, Siddoway, and Armbrust 1962) in Woodruff and Armbrust's (1968) monthly form: the month's mean wind with the annual Thornthwaite P-E index | The WEQ's E3 = I x K' x C / 100 (Woodruff and Siddoway 1965) for a wide, unsheltered field, for the step's share of a year |
| wind-erosion | `rweq-1998` | Qmax = 109.8 (WF EF SCF K' COG), s = 150.71 (WF EF SCF K' COG)^-0.3711 (Fryrear and others 1998, as Fryrear, Chen, and Lester 2001 give it) | Mean loss over a field of length L, Qmax (1 - exp(-(L/s)^2)) / L, in periods of at most 15 days |
| wind-erosion | `bagnold-1941` | q = C (d/D)^1/2 (rho/g) u*^3 above u*t, C = 1.8 (Bagnold 1941) | Saltation flux |
| wind-erosion | `owen-1964` | q = (0.25 + w/(3 u*)) (rho/g) u*^3 (1 - u*t^2/u*^2) (Owen 1964) | Saltation flux |
| wind-erosion | `kawamura-1951` | q = C (rho/g) (u* - u*t)(u* + u*t)^2, C = 2.78 (Kawamura 1951) | Saltation flux |
| wind-erosion | `white-1979` | Kawamura's form with C = 2.61 (White 1979) | Saltation flux, as global dust models use it |
| soil-quality | `janssen-2010-reversible` | R grows g_r R (R/C)^gamma (1 - R/C) a year less eta x use (Janssen 2010, equation 4), gamma = 0, g_r = 0.05 | Change in R: always recovers |
| soil-quality | `janssen-2010-hysteresis` | The same, gamma = 1, g_r = 0.0844 (Janssen's default) | Change in R: depleted soil recovers slowly |
| soil-quality | `janssen-2010-irreversible` | The same, gamma = 2, g_r = 0.1188 | Change in R: depleted soil hardly recovers |

The flux laws share how they get u* and u*t, so that they differ only in the flux: u* from the
wind at 10 m by the log law with the input roughness length; u*t for dry, smooth soil from the
grain diameter (Shao and Lu 2000), raised by soil moisture above what the clay holds (Fecan,
Marticorena, and Bergametti 1999) and by roughness elements (Raupach, Gillette, and Leys 1993);
Owen's settling velocity from Ferguson and Church (2004). A flux q in kg/m/s becomes a field's
mean loss as q times the step's seconds over the field length, on the bare share of the ground
(1 - vegetation cover). This is the wind's transport capacity: supply limits (crusts, clods,
a thin layer of loose soil) are not modeled, so a host scales the loss to what its fields give
up, in its output mapping.

Chepil's factor and RWEQ estimate what a field loses, not what the wind could carry. Helpers
let a host map their inputs from what it has: `erosion-thornthwaite-pe` gives the annual
P-E index from twelve months' precipitation and temperature (115 (P / (T - 10))^(10/9) a month,
P in inches and T in degrees F); `erosion-weq-erodibility` gives the erodibility I from the
percent of dry soil fractions over 0.84 mm (Woodruff and Siddoway's Table 1);
`erosion-weq-ridge-factor` gives the ridge roughness factor K' from ridge height and
spacing in inches (Skidmore's 1983 Table 1, at the nearest listed spacing and whole inch of
height); and `erosion-weq-vegetative-cover` gives the WEQ's equivalent vegetative cover V
from flat small grain residue (Skidmore's 1983 equation 3), for when E5 is modeled. RWEQ's
weather factor takes winds above 5 m/s at 2 m (the 10 m wind brought down by the log law, since
the paper doesn't give its conversion) and the soil wetness from rain, rain days, temperature
and solar radiation; its soil factors come from texture; its roughness from ridges and clods;
its crop factor from flat residue, standing silhouette, and the vegetation cover taken as crop
canopy. Wind barriers, hills, and the decay of roughness and residue that RWEQ's management
files track are not modeled.

Janssen's step is a year and his capacity C was 100, so eta = 0.5 is in percent of the
capacity: depletion is eta x use x C / 100 a year, and other steps take their share of a year.

`ecology.list_models` returns, for every model, its reference, the inputs it reads, its
parameters as sliders with the source of each default and its range, and its assumptions in
words.

## Tournament

`ecology.tournament` compiles the chosen models into the process and writes a BehaviorSpace
experiment that runs each model once per replicate, sweeping `P-model` and
`ecology-replicate`. Its setup begins with `random-seed (1000 + ecology-replicate)`,
so every model's run k starts from the same seed (common random numbers), as the paradigm
tournament does. Its metrics start with `P-cumulative-Q` and `P-mean-Q` and keep any
the experiment already had. It adds the comparison and a line over time to the experiment's
analyses in `<model>.experiments.toml`. `ecology-replicate` is a global of its own, so a
model can include both libraries.

## What is tested

- Without NetLogo (`cargo test -p logos-capabilities`): the settings round-trip through TOML; the
  generated code parses with no errors for every model alone and all together; every `logos-`
  name it uses is declared; the output mapping subtracts a loss and adds a change within its
  bounds; unknown inputs, mixed kinds, and bad process names are refused; every model has a
  reference, assumptions, known inputs, and sourced parameters with defaults in range; applying
  adds the include, the patch variables, the sliders, and the chooser, and applying again changes
  nothing; the tournament writes an experiment of models x replicates with matched seeds and its
  analyses, and keeps the host's mapping (on a copy of AA4).
- In NetLogo 7.0.4 (`cargo test -p logos-capabilities --test ecology -- --ignored
  --test-threads=1`, which needs NetLogo and the bridge jar): a model built from the generated
  code compiles, and
  - each flux law gives its closed form at steady wind, to 1e-9;
  - Bagnold's flux and Chepil's factor rise exactly with the cube of wind speed; Kawamura's and
    White's go with it far above the threshold; nothing moves below the threshold;
  - the wind bins' mean cube is the Weibull distribution's for k = 1.5, 2, and 3, to 1e-6;
  - Chepil's loss matches its formula and falls with the square of P-E; Garden City (13.5 mph,
    P-E 29) comes out at 100% within 1%; the P-E helper matches Thornthwaite's sum and the
    erodibility helper matches Table 1 (25% over 0.84 mm is 86 t/ac/yr, the paper's example);
    K' scales the loss, and the ridge factor helper reads Skidmore's Table 1; the V helper
    matches Skidmore's equation and comes within 5% of Woodruff and Siddoway's chart readings
    (800 lb/acre of flat stubble is V = 2,500; 1,200 lb/acre is V = 4,500);
  - RWEQ matches its equations, written again in the test from the paper, to 1e-9; a 30-day
    step is two 15-day periods; nothing erodes below the threshold, under snow or on soil wetter
    than the period can dry; far past the critical field length the mean loss halves when the
    field doubles; the loss goes with U2 (U2 - Ut)^2; cover, flat residue and ridges reduce it;
  - cover halves the loss at 0.5; moisture below what clay holds changes nothing, above it
    gives Fecan's threshold, and enough of it stops erosion; roughness elements reduce it;
  - Janssen's three cases peak at a regrowth of 1.25 a year at C = 100, at a half, two thirds and
    three quarters of the capacity (his Figure 3); depleted soil regrows more slowly the larger
    gamma; use takes eta x use x C / 100;
  - a run takes topsoil as the output mapping says.

## Worked example: Dust Bowl

On a copy of a Dust Bowl homesteading model, outside the repository, through `logos serve` and the
Python client:

- `ecology.apply` added two processes. **wind-erosion** runs White (1979), with Owen, Bagnold,
  Kawamura, Chepil, and RWEQ compiled in. Its inputs are the model's own: the month's relative wind
  times Dodge City's mean wind (`wind * mean normal-wind`), the days in the month, `cover`, soil
  moisture taken as 0 to 20% by weight, the month's rain, and a mean temperature 7.5 C below the
  mean daily maximum. Clay 20%, grains 200 micrometres, roughness length 0.002 m, a 402 m field
  and an erodibility index of 48 are rough values for the area's silt loams. Its output takes
  topsoil, 1 being 0.2 m of soil at 1.3 t/m^3 (260 kg/m^2), from the share of the transport
  capacity the fields give up, 0.04, twice as much on abandoned fields (`untended-erosion`, as
  before). **soil-quality** runs Janssen's hysteresis case on topsoil with capacity 1 and no
  use, scaled by how far grass has grown back.
- The code: `erode-topsoil` is gone; `go` calls `wind-erosion-step`, at the month's steady mean
  wind (`wind-bins` 1). A dust storm day (`dust-storm`, whose number still follows the
  fit to Chepil and others' 1963 counts) is a day of the same process at twice the month's mean
  wind, about the 95th percentile of daily means under a Rayleigh distribution, and the soil it
  lifts goes into the model's dust clouds as before. `restore-topsoil` calls
  `soil-quality-step` on grass and retired land. The worn-soil amplifier of the old storm rule
  has no counterpart.
- The supply share 0.04 was chosen so that plowed land ends the 1930s with the topsoil the
  hand-written rules left it (10 seeds each): 0.49 against 0.50.
- Chepil's factor and RWEQ estimate a field's loss rather than what the wind could carry, so
  the output's scale applies the supply share to the flux laws only, by the model chooser:
  `(ifelse-value member? wind-erosion-model [ "chepil-1962" "rweq-1998" ] [ 1 ] [ 0.04 ])`.
  Chepil's annual P-E is the last twelve months' rain with each month's normal temperature, from
  `erosion-thornthwaite-pe`. RWEQ takes five rain days a month (none on a storm day), the
  area's solar radiation by month, a silt loam (20% sand, 60% silt, 20% clay, 2% organic matter,
  1% CaCO3) and clods of 0.6 cm on fields: rough values.

The tournament `ecology.tournament` saved in the copy (6 models x 5 matched seeds, January 1930
to December 1939), with the hand-written rules for comparison (10 seeds), means at the end:

| Rules | Loss the model reports, kg/m^2 a patch | Plowed land's topsoil | Families left (of 25) | Last yield, bu/acre |
| --- | --- | --- | --- | --- |
| Hand-written (`erode-topsoil`, `dust-storm`) | | 0.50 | 2.3 | 6.5 |
| `white-1979` (x 0.04 to topsoil) | 1985 | 0.48 | 7.2 | 5.9 |
| `kawamura-1951` (x 0.04) | 2199 | 0.44 | 7.4 | 5.5 |
| `bagnold-1941` (x 0.04) | 1411 | 0.61 | 2.0 | 7.9 |
| `owen-1964` (x 0.04) | 538 | 0.84 | 2.0 | 11.3 |
| `chepil-1962` | 79 | 0.47 | 3.6 | 6.6 |
| `rweq-1998` | 29 | 0.78 | 1.2 | 11.0 |

With the same topsoil lost overall, White's law drives three times as many families out as the
hand-written rules: its losses come in dry, bare months, and on storm days, the threshold
sparing the rest. Owen's flux is about a quarter of White's here, since his coefficient,
0.25 + w/(3 u*), is well below White's 2.61. The WEQ's E3 with Chepil's monthly factor, unscaled,
takes about what the hand-written rules took (which were set by hand, partly from Chepil and
others' 1963 dust storm counts). RWEQ takes less than half as much: its crust, clod, and canopy factors
protect fields that the other models treat as bare and loose. The figures rest on the rough
soil values above and are not a calibration to the record.

What was checked in NetLogo 7.0.4: `model.diagnostics` through `logos serve` found no problems;
headless runs of 120 months of the copy before (10 seeds) and after (10 seeds) the change; the
tournament experiment as `ecology.tournament` saved it, run headless, and the same sweep with the
metrics above, which gave the same losses for the same seeds. What only the tests check: the
published relationships above, on a test model. What was not checked: the copy in the app, and
the WEQ's field length and vegetation steps, which are not built.
