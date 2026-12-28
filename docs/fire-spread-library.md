# Fire-spread library (FBP surface rates and minimum travel time)

The fire-spread library writes a deterministic model of how a surface fire spreads across real
terrain into a NetLogo model as plain NetLogo 7.0.4 code: the Canadian Forest Fire Behavior
Prediction (FBP) system's head, back, and flank rates, slope and wind combined, an elliptical fire
shape, and the fire's arrival time at every patch by minimum travel time on the grid. It is
a library of the same family as the noise-color library (`docs/noise-color-library.md`), the behavior
library, and the ecological process library (`docs/ecology-process-library.md`): one generated file
beside the model, one include, and names that say what they are (all start `fire-spread-`).

It is for teaching and research. It is **not** an operational fire model and must not be used for
forecasts, planning or decisions about real fires.

## Sources

- Forestry Canada Fire Danger Group (1992). *Development and structure of the Canadian Forest Fire
  Behavior Prediction System.* Information Report ST-X-3. (Fuel coefficients, p. 60.)
- Wotton, B. M., Alexander, M. E., & Taylor, S. W. (2009). *Updates and revisions to the 1992
  Canadian Forest Fire Behavior Prediction System.* Information Report GLC-X-10.
- Van Wagner, C. E. (1987). *Development and structure of the Canadian Forest Fire Weather Index
  System.* Forestry Technical Report 35. (The fine-fuel moisture function.)
- Finney, M. A. (2002). Fire growth using minimum travel time methods. *Canadian Journal of Forest
  Research*, 32(8), 1420-1424.
- Anderson, D. H., Catchpole, E. A., de Mestre, N. J., & Parkes, T. (1982). Modelling the spread of
  grass fires. *Journal of the Australian Mathematical Society, Series B*, 23, 451-466; Richards,
  G. D. (1990). An elliptical growth model of forest fire fronts and its numerical solution.
  *International Journal for Numerical Methods in Engineering*, 30(6), 1163-1179. (The ellipse.)
- Horn, B. K. P. (1981). Hill shading and the reflectance map. *Proceedings of the IEEE*, 69(1),
  14-47. (The slope.)

Only the government reports and papers that publish the equations were used. The `cffdrs` R package,
GRASS's `r.ros` and `r.spread`, and Prometheus (GPL or of unknown license) were not read.

## What the model gives it

Patch variables, set before `fire-spread-setup`:

| Variable | What |
| --- | --- |
| `fire-spread-elevation` | Ground height, m |
| `fire-spread-fuel` | An FBP fuel type as text: `C-1`, `C-2`, `C-3`, `C-4`, `C-5`, `C-7`, `D-1`, `S-1`, `S-2`, `S-3`, `O-1a`, `O-1b`, `M-1`, `M-2`; or `non-fuel` or `water`, which fire can neither enter nor cross. Any other text is an error |
| `fire-spread-conifer` | Percent conifer for `M-1` and `M-2` |

Commands:

| Command | What |
| --- | --- |
| `fire-spread-set-weather rows` | Rows of `[start ffmc bui u v]`: from `start` (minutes) the weather is constant. `ffmc` is the Fine Fuel Moisture Code, `bui` the Buildup Index, `u` and `v` the 10 m wind blowing toward the east and the north, km/h. The first row starts at 0 |
| `fire-spread-set-curing percent` | Degree of curing of grass (`O-1a`, `O-1b`), before setup; required if any patch is grass |
| `fire-spread-setup n-moves cell-size` | `n-moves` 8, 16 or 32; `cell-size` in m. Reads the fuels, works out the slope, clears the arrival times |
| `fire-spread-ignite patch start` | A fire at a patch that can burn, at a time in minutes |
| `fire-spread-run-until horizon` | Settles the patches reached before `horizon`; calling again continues where it stopped, and gives the same numbers as one call |
| `fire-spread-solve` | Settles every patch the fire can reach |

The world must not wrap (setup refuses a wrapping world), and a patch is a square of the given size.

## What it gives back

`fire-spread-arrival` (minutes from the run's start, -1 where not reached), `fire-spread-settled?` and
`fire-spread-source` (the ignition that reached it first) are patch variables. For one patch and one
weather row `s`, `fire-spread-rates-in s` fills its rates, and `fire-spread-head-rate`,
`fire-spread-back-rate` (m/min), `fire-spread-length-to-breadth`, `fire-spread-wind-speed` (km/h, wind
plus the slope's equivalent wind) and `fire-spread-rate-toward ux uy` (m/min toward a unit direction,
ux east, uy north) report them.

## The method

1. **Rate of spread, FBP surface fuels.** Fine-fuel moisture function from the FFMC, the wind function
   (an exponential below 40 km/h), the Initial Spread Index, `RSI = a (1 - exp(-b ISI))^c`, the
   buildup effect, and for mixedwood `M-1` and `M-2` the blend of `C-2` and `D-1` by percent
   conifer (ST-X-3 equations 27 and 28). Grass has its own length to breadth and the curing factor
   of GLC-X-10 (equations 35a and 35b).
2. **Slope.** Horn's weighted differences give the rise per meter to the east and north (`zx`, `zy`);
   a neighbor past the edge counts as the patch's own height. The slope's equivalent wind
   speed is added to the wind as a vector along the upslope direction, and the head direction is the
   net wind's.
3. **Ellipse.** The rate toward any unit direction is the distance from the ignition point (the
   ellipse's rear focus) to the ellipse, with the head rate ahead, the back rate behind and the
   length to breadth between. No trigonometry is used.
4. **Travel time.** The fire's arrival at a patch is the least time over paths of straight moves
   (8, 16, or 32 neighbors; Dijkstra's algorithm, ties by patch number). A move is cut where it
   crosses patch edges, and its time is the crossed patches' slowness (1 / rate toward the move's
   direction) weighted by the length in each, exactly. A move is allowed only if every patch it
   crosses can burn, so a fuel break one patch wide stops every move. A move under way when the
   weather changes finishes its remaining length at the new row's rate.

More moves lower the bias toward the grid's directions: on uniform ground with no wind the worst
direction is 8.24% too slow with 8 moves, 2.75% with 16, and 1.31% with 32. 16 is the usual choice.

## Determinism

The library draws no random numbers. Every power is `exp (y * ln x)` and the only functions are
`exp`, `ln` and `sqrt`; there is no `sin`, `cos`, `atan` or NetLogo `^`. The order of operations is
fixed. The same inputs give the same arrival times, bit for bit, in the native engine and in
NetLogo 7.0.4, which the fixtures below check.

## Where it lives

- `crates/logos-capabilities/src/fire_spread.rs`: the catalog, the generator of the three move
  tables (exact integer arithmetic for the patches a move crosses), and the capabilities
  `fire_spread.list`, `fire_spread.read` and `fire_spread.apply`.
- `crates/logos-capabilities/src/fire_spread.nls`: the NetLogo code; the move tables are added to
  it when it is written.
- In a model's folder, `fire-spread.nls` and `__includes [ "fire-spread.nls" ]`. The file declares
  its own `globals` and `patches-own`; the file's locals that clash with the model's names are
  renamed when it is written.

## Checks

`crates/logos-capabilities/tests/fire_spread.rs`, with the specification's fixtures in
`tests/fire_spread_fixtures/` (a 21 by 21 grid of 100 m patches, fuel C-7, FFMC 90, BUI 80, one
ignition at the center): S0 flat and calm, S1 flat with a 15 km/h wind, S2 a 30% slope, S3 slope and
wind, S4 a one-patch fuel break, S5 a wind that turns at minute 60; each with 8, 16, and 32 moves.
With NetLogo 7.0.4 (ignored by default; `--ignored --test-threads=1`):

- all 18 grids are reproduced bit for bit;
- stepping with `fire-spread-run-until` hour by hour gives the grid of one solve;
- the solve draws no random number;
- the 15 surface test cases of GLC-X-10's Tables 4 and 5 (WSV, BE, and the surface rate of spread,
  each to the printed digit) are reproduced for the fuel types the library has;
- unknown fuel, a bad move count, an ignition on non-fuel, and grass without a curing degree are errors.

The tests without NetLogo check the move tables (the neighborhoods' order and the crossing weights the
specification lists), the file's names, that there is no `^`, trigonometry, or random number in it, and
that applying it twice changes nothing.

## Not in this library

Crown fire, spotting, the FBP system's acceleration from a point ignition, fuel moisture by aspect,
suppression, fuel types C-6, M-3, and M-4, and Rothermel's model as a second rate model. Extension
primitives (`fire:` and `landscape:travel-time`) for a faster native version are not built.
