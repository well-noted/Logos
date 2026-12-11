# Adaptive replication

`logos-experiment::replication::adaptive_replicates` runs a model once per seed and
stops when the 95% confidence interval for the mean is narrower than the requested
half-width. It always stops at the replicate cap, even when the target is not met.

```rust
let result = logos_experiment::replication::adaptive_replicates(0.1, 10, 100, |seed| {
    run_model_with_seed(seed)
})?;
```

The arguments are the target half-width, the minimum number of replicates, the cap, and
the closure. Seeds are `0, 1, 2, ...` in order. The target is tested only once the
minimum number of replicates has been run (between 2 and the cap; about ten is a sound
first sample, since an interval from two or three runs of an integer-valued output can
have zero width by chance), and the rule is a strict `<` on the half-width. A cap of
`usize::MAX` means no cap.

The closure supplies one finite numeric output for each seed. The returned outputs,
mean, final half-width, and whether the target was reached can be recorded with the
experiment results.

Critical values are the two-sided 95% Student t values of the NIST/SEMATECH e-Handbook of
Statistical Methods (section 1.3.6.7.2) up to 30 degrees of freedom, and the expansion of
Abramowitz and Stegun 26.7.5 above that (within 1e-4 of the exact quantile). If the
variance overflows because outputs are enormous, the call returns `NumericOverflow`.

## In a calibration

A calibration's `replication` can add replicates only where they are needed:

```json
{
  "replicates": 5,
  "adaptive": { "halfWidth": 0.05, "maxReplicates": 20 }
}
```

Every setting of a wave is first run `replicates` times. After each round the calibration takes the
distances of each setting's own runs (how far each run's metrics are from the observed values) and
the 95% interval of their mean, with the same t values as above. Each setting whose half-width
is not yet below `halfWidth`, and that has had fewer than `maxReplicates` runs scheduled, gets
`replicates` more (fewer at the cap), in a new round of the same wave; the replicate seeds carry
on, and are shared between settings as common random numbers are. A setting with fewer than two
finite distances stays as it is, because no interval can be told. The wave is recorded when no
setting is left to add to. Rounds are kept beside the wave's results folder as `wave-NN-r1`,
`wave-NN-r2` and so on. `maxReplicates` is what bounds the cost: at most settings times `maxReplicates` runs in each wave.

`halfWidth` is in the units of the distance, so it depends on how the targets are scaled (a
target's `scale`) and on the fit chosen. The first round must have at least two replicates, and
`maxReplicates` at least as many as the first round.
