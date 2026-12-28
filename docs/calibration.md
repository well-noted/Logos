# Calibration methods

Logos calibrates model parameters by repeatedly returning a batch of parameter sets to run and
then accepting the resulting metric values. Every method uses the calibration `seed`; with the
same specification and observations, it returns the same batches and result.

## Differential evolution

**DE/rand/1/bin** (Storn and Price, 1997) is useful for a continuous, bounded parameter space.
It starts with a population, then for each member constructs a mutant
`x1 + F * (x2 - x3)` from three other distinct members. Binomial crossover with rate `CR`
combines that mutant with the target member; the trial replaces the target when its calibration
distance is no worse. Values outside their parameter bounds are clipped.

The method needs `population`, `f` (`F`), `cr` (`CR`), and `generations`, in addition to the
specification's `seed`. For example:

```json
{
  "kind": "differential-evolution",
  "population": 40,
  "f": 0.8,
  "cr": 0.9,
  "generations": 60
}
```

`population` must be at least 4, `f` must be between 0 and 2, and `cr` must be between 0 and 1.
`generations` counts the starting population, so there are `generations - 1` rounds of
mutation and the budget is `population * generations` runs (as for NSGA-II). The method is
sequential and deterministic: parameter sets are generated in a fixed order and each result is
paired with its parent by the trial itself, so a batch returned in another order, or cut short,
does not change the outcome or shrink the population. A trial with a NaN distance never replaces
a member, and a finite trial replaces a member whose distance is NaN. The first batch must
have at least four points.

Reference: Storn, R. and Price, K. (1997), “Differential Evolution – A Simple and Efficient
Heuristic for Global Optimization over Continuous Spaces,” *Journal of Global Optimization*,
11, 341–359.

## Methods

`method.kind` is one of `abc-smc`, `nsga2`, `gp-ei`, `simulated-annealing`,
`differential-evolution`, `hybrid-evolutionary` ([IPOP-CMA-ES with a local search
polish](hybrid-evolutionary-calibration.md)), and `morris-fit` ([Morris screening, then a
fit](morris-to-fit.md)), plus the two read-only methods `sample` and `profile`. The calibrate
capability and the app's calibration screen offer all of the first seven. Their settings are on
this page and on [simulated annealing](simulated-annealing.md). Simulated annealing makes one
run per wave, so its runs go one after another; the population methods run a wave's settings
together.

## Replicates

A spec can carry `replication` (see [common random numbers](common-random-numbers.md) and
[adaptive replication](adaptive-replication.md)): the calibration then runs each setting's
replicates itself with seeds it chooses, optionally adding more where the fit is uncertain. In
the app, the "Replicates" field of the calibration screen sets it; 0 leaves the experiment's own
repetitions.
