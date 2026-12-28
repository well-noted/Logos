# Theil index

`logos_experiment::inequality::theil_index` computes Theil's T index of non-negative values
(Theil 1967, *Economics and Information Theory*):

`T = (1/N) sum (x / mu) ln(x / mu)`

where `mu` is the mean, the logarithm is natural, and `0 ln 0 = 0`. It is zero when all values are
equal and `ln N` when one of `N` holds everything. A list whose mean is zero (or that is empty,
negative, or not finite) is an error.

`theil_decomposition(values, groups)` splits the index additively over groups, with `groups[i]`
the group of `values[i]` (Shorrocks 1980, *Econometrica* 48):

- between groups: `T_B = sum_g (Y_g / Y) ln(mu_g / mu)`;
- within groups: `T_W = sum_g (Y_g / Y) T_g = sum_i (x_i / Y) ln(x_i / mu_g)`;

and `T_B + T_W = T`. A group whose total is zero contributes nothing. For example, the values
`1, 3, 2, 6` in the groups `{1, 3}` and `{2, 6}` have `T = 0.187445`, `T_B = 0.056633` and
`T_W = 0.130812`.

```rust
use logos_experiment::inequality::{theil_decomposition, theil_index};

fn main() -> Result<(), String> {
    let whole = theil_index(&[1.0, 3.0, 2.0, 6.0])?;
    let (between, within) = theil_decomposition(&[1.0, 3.0, 2.0, 6.0], &[0, 0, 1, 1])?;
    assert!((between + within - whole).abs() < 1e-12);
    Ok(())
}
```

They are not NetLogo primitives.

## From the command line, notebooks and the assistant

The same function is the capability `analysis.inequality`, so the assistant, the local API, MCP
and notebooks (`client.analysis_inequality(...)` in Python) give the numbers this page describes, and
`logos analyze inequality` prints them as JSON:

```powershell
logos analyze inequality --json '{"values": [1, 3, 2, 6], "groups": [0, 0, 1, 1]}'
```

`values` are the non-negative numbers; `groups` is optional. The call returns `theil`, the
`gini` coefficient, the `lorenz` curve as `[population share, value share]` points and, with
groups, the `decomposition` into `between` and `within`. The example gives the numbers above.
Gini and Lorenz are `logos_experiment::inequality::{gini, lorenz}`.
