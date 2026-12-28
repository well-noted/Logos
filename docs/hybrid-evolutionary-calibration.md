# Hybrid evolutionary calibration

The `hybrid-evolutionary` calibration method searches for the parameter values that best match
the observed values in two stages: a covariance matrix adaptation evolution strategy with
restarts at increasing population size (IPOP-CMA-ES) finds the basin of the best fit, and a
local search then polishes the best setting it found, with Nelder-Mead, Solis-Wets, or both.

```json
{
  "kind": "hybrid-evolutionary",
  "generations": 60,
  "restarts": 2,
  "population": 12,
  "sigma": 0.3,
  "local_search": "nelder-mead",
  "polish_waves": 40
}
```

Only `generations` is needed. The others are: `restarts` (default 0), `population` (default
`4 + floor(3 ln n)` for `n` parameters), `sigma` (default 0.3), `local_search` (`none`,
`nelder-mead` (the default), `solis-wets`, or `both`), and `polish_waves` (default 40).

## What it does

**Evolution strategy.** Each wave runs one generation of `population` settings, drawn from a
normal distribution around a mean, `N(m, sigma^2 C)`. The best half, weighted by rank, move the
mean; the covariance `C` and the step size `sigma` adapt to the steps that worked (Hansen and
Ostermeier 2001). The settings are the parameters scaled to the unit cube, so `sigma` is a
fraction of each parameter's range, and a setting that falls outside the range is moved to its
nearest edge before it is run. The constants are those of Hansen (2016, arXiv:1604.00772).

**Restarts.** A run of the strategy ends when its step size has shrunk to nothing (below 1e-8 of
the range), its axes are too unequal (condition number above 1e14), its best values have stopped
changing over `10 + ceil(30 n / population)` generations, or it has had `100 + 150 (n + 3)^2 /
sqrt(population)` generations. If restarts are left, it starts again from a random point with
twice the population (Auger and Hansen 2005): a larger population smooths over a fit with many
local minima, which is why the restarts double it. The restart count and why each run ended are
kept with the calibration.

**Polish.** When the generations are used up, or the last run has ended with no restarts left,
the local search starts from the best setting over the whole calibration. Nelder-Mead (Nelder
and Mead 1965; in the form of Lagarias et al. 1998) runs a simplex of `n + 1` settings in the unit
cube, starting with steps of 0.05 of each range, and takes one wave for each reflection,
expansion or contraction (`n` settings for a shrink). Solis-Wets (1981) takes one setting a wave:
the best setting plus a random step drawn around a bias that learns from the steps that worked,
the opposite step if that fails, with the step size doubled after five successes in a row and
halved after three failures. `both` gives Nelder-Mead the first half of `polish_waves` and
Solis-Wets, from Nelder-Mead's best setting, the rest. The polish stops early when the simplex
or the step size has shrunk to nothing, and the calibration then finishes early.

Because each wave of the polish is one or a few settings, the polish waves run one after another;
the evolution strategy's waves run a generation at a time.

## Same seed, same result

The calibration's `seed` fixes every random draw (SplitMix64, as everywhere in calibration), the
logarithms, exponentials, and cosines are fdlibm's (the engine's own, not the platform's), the
eigen-decomposition of `C` is a Jacobi iteration with a fixed order of rotations, and nothing
depends on a hash order or a thread, so a calibration gives the same settings on every platform
for the same results. A calibration saved between waves and continued gives the same settings
as one that was not stopped. Which settings it asks for depends on the distances it was given,
so a stochastic model gives the same calibration when its runs have the same seeds (see
[common random numbers](common-random-numbers.md)).

Parameters whose range is a single value (the ones [Morris screening](morris-to-fit.md) held)
stay at that value, and the search runs over the others.

## Checks

The unit tests minimize the sphere, Rosenbrock's valley (4 parameters), and the Rastrigin function
(4 parameters, a population of 200) with the strategy; Rosenbrock and the sphere with
Nelder-Mead and Solis-Wets; and run the whole hybrid, with restarts, on Rosenbrock. An end-to-end
test calibrates a small model through `experiment.calibrate`.

## References

- Hansen, N. and Ostermeier, A. (2001), "Completely derandomized self-adaptation in evolution
  strategies", *Evolutionary Computation* 9(2): 159-195.
- Hansen, N. (2016), "The CMA evolution strategy: a tutorial", arXiv:1604.00772.
- Auger, A. and Hansen, N. (2005), "A restart CMA evolution strategy with increasing population
  size", *Proceedings of the IEEE Congress on Evolutionary Computation*: 1769-1776.
- Nelder, J. A. and Mead, R. (1965), "A simplex method for function minimization", *The
  Computer Journal* 7(4): 308-313.
- Lagarias, J. C., Reeds, J. A., Wright, M. H., and Wright, P. E. (1998), "Convergence properties
  of the Nelder-Mead simplex method in low dimensions", *SIAM Journal on Optimization* 9(1):
  112-147.
- Solis, F. J. and Wets, R. J.-B. (1981), "Minimization by random search techniques",
  *Mathematics of Operations Research* 6(1): 19-30.
