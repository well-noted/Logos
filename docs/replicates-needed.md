# Choosing a replicate count from CV

The `replicates_needed_cv` notebook analysis computes each metric's coefficient of
variation (CV) after every replicate. CV is the sample standard deviation divided
by the absolute sample mean.

The report marks the first `n` for which the next `k` CV values remain within the
stability tolerance `E` of CV at `n`. The default is `E = 0.01` and `k = 3`.
Set `stability_threshold` and `stability_steps` in the analysis bindings when a
different rule is appropriate:

```toml
[analysis.items.bindings]
stability_threshold = "0.02"
stability_steps = "5"
```

For example, if the CV sequence at `n = 4` remains within `0.01` for the next
three replicates, the report says it settles from `n = 4`. Outputs with fewer
than three runs, all-zero values, or a zero mean are reported separately because
their CV is not readable.

The comparison is strict: `n` settles when `|CV(m) - CV(n)| < E` for each of the
next `k` runs, so a difference of exactly `E` does not count. The last testable
`n` is `N - k`; if no `n` up to it settles, the report says "not yet".

The rule looks only `k` runs ahead and does not check later drift. The "within
tolerance of final" column checks the rest of the series against the CV of all `N` runs.
A `stability_steps` that is zero, negative or not a number falls back to 3.

Worked by hand: for the series 10, 12, 11, 11, 11, 11 the CV is 0.12856,
0.09091, 0.07423, 0.06428, and 0.05750 from `n = 2`. With `E = 0.02` and `k = 2`
the CV settles from `n = 4`.
