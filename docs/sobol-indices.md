# Sobol sensitivity indices

`logos-experiment` can estimate first-order and total-order Sobol indices directly from a Rust
closure. The closure receives a parameter vector in `[0, 1)`:

```rust
use logos_experiment::design::sobol_indices;

fn main() {
    let indices = sobol_indices(1024, 2, |x| x[0] + 2.0 * x[1]).unwrap();
    assert_eq!(indices.first_order.len(), 2);
}
```

The implementation uses the deterministic, unscrambled Saltelli design and the estimators from
Saltelli et al. (2010). Scale unit coordinates inside the closure when a model parameter has a
different range.

With `A`, `B`, and `AB_i` (`A` with column `i` taken from `B`), the first-order index is
`V_i = (1/N) sum f(B) (f(AB_i) - f(A))` and the total-order index (Jansen) is
`V_Ti = (1/2N) sum (f(A) - f(AB_i))^2`, each divided by the variance of the outputs over `A`
and `B`. The outputs are standardized first and the variance divides by `2N`, as SALib does.

The closure runs `n * (d + 2)` times. The design is deterministic (an unscrambled Sobol
sequence), so there is no seed: the same `n` and `d` always give the same indices. `n` must be
at least 2 and `d` at least 1; a closure with no output variance, or one that returns a value
that is not finite, is an error.
