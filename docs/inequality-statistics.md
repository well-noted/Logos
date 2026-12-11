# Inequality statistics

`logos_experiment::inequality` provides the Gini coefficient, Lorenz curve
points, and a seeded percentile bootstrap confidence interval.

```rust
use logos_experiment::inequality::percentile_bootstrap;

fn main() -> Result<(), String> {
    let result = percentile_bootstrap(&[1.0, 2.0, 3.0, 4.0], 10_000, 0.95, 42)?;
    assert_eq!(result.estimate, 0.25);
    Ok(())
}
```

Inputs must be finite and non-negative. A population with equal values has a
Gini coefficient of zero; a population in which one of `n` people has all the
value has `(n - 1) / n`.

This is the uncorrected (population) Gini coefficient. Confidence intervals use
the percentile method with linear interpolation on position `(N - 1) p`
(Hyndman and Fan 1996, type 7).
