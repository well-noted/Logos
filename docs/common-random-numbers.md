# Common random numbers

`logos-experiment::common_random_numbers` compares two parameter settings with common
random numbers: each setting is run with every seed in the same list. The report gives
the paired differences (`first - second`), their mean, sample standard deviation, and
a two-sided 95% t-interval for the mean difference.

```rust
use logos_experiment::common_random_numbers::run;

fn main() -> Result<(), logos_experiment::common_random_numbers::PairingError<()>> {
    let report = run(&10, &20, &[1, 2, 3], |setting, seed| {
        Ok::<_, ()>(*setting as f64 + seed as f64)
    })?;
    assert_eq!(report.differences, [-10.0, -10.0, -10.0]);
    Ok(())
}
```

The standard deviation uses the sample denominator (`n - 1`). The 95% critical values
come from the small tabulation in the NIST/SEMATECH e-Handbook of Statistical Methods,
[Critical Values of t](https://www.itl.nist.gov/div898/handbook/eda/section3/eda3672.htm).
A degrees of freedom between two rows takes the row below it, whose critical value is
larger, so the interval is never too narrow; above 120 the value for 120 (1.980) is
used. With a single pair there is no interval (`t_interval` and `t_quantile` are `None`),
and a difference too large to represent is an error.

## From the command line, notebooks and the assistant

The same function is the capability `analysis.paired_comparison`, so the assistant, the local API, MCP
and notebooks (`client.analysis_paired_comparison(...)` in Python) give the numbers this page describes, and
`logos analyze paired_comparison` prints them as JSON:

```powershell
logos analyze paired_comparison --json '{"seeds": [1, 2, 3], "first": [11, 12, 13], "second": [1, 2, 3]}'
```

`first` and `second` are the same output of the two settings, one for each seed, run with those
seeds (the `random-seed` variable of an experiment sets one). The call returns the
paired report: the paired `differences`, their `mean`, `standardDeviation`, and `tInterval`.

A calibration can use common random numbers for all its settings, with the `replication` of its
spec; see [Calibration](calibration.md).

## In a calibration

A calibration's spec can carry a `replication`, which makes the calibration run each setting
`replicates` times with seeds it chooses itself, and by default the same seeds for every
setting of a wave:

```json
{ "replicates": 5, "commonRandomNumbers": true }
```

Each replicate is a run that sets `random-seed`, so the experiment must run each design row once
(repetitions 1) and must not set `random-seed` itself; the calibration refuses to start
otherwise. The seed of replicate `r` is `1 + SplitMix64(SplitMix64(calibration seed XOR 0x5eedc0de) XOR r) mod (2^31 - 2)` (Steele, Lea, and Flood 2014), so with common random numbers
replicate 1 is the same random stream in every setting and wave, and the seeds follow from the
calibration's `seed` alone. With `commonRandomNumbers` false, the wave and the setting also go
into the seed, so every run has a seed of its own; a repeat of the calibration gives the same ones.
Comparing settings with the same seeds takes the seeds' luck out of the difference between
them, which is what the comparison above does for two settings.
