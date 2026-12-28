# Morris sensitivity

The Python client can analyze a Morris design with
`logos_client.analyze_morris(design, results, metric)`. It returns one value per
design variable:

- `mu`: the signed mean elementary effect;
- `mu_star`: the mean absolute elementary effect, which ranks overall influence;
- `sigma`: the sample standard deviation of the elementary effects, which shows
  nonlinearity or interactions.

The design table is a list of consecutive trajectories of `k + 1` rows for `k` variables, and the
step size is `delta = p / (2 (p - 1))` for `p` levels (Morris 1991; the absolute mean is from
Campolongo, Cariboni, and Saltelli 2007). `sigma` uses the sample denominator (`ddof = 1`). With
a single trajectory there is one effect per variable and no spread: the built-in calculation
reports `0.0` and SALib, when it is installed and used, reports NaN.

The second argument can be `None` when the third is the list of output values, one per design row:

```python
res = analyze_morris(design, None, [f(row) for row in design["table"]])
```

For example, a two-variable design with `y = 3*x1 - 2*x2 + 5*x1*x2` on the two trajectories in
`python/tests/test_analysis.py` has `mu` values `23/6` and `1/2`, `mu_star` values `23/6` and `5/6`
(`mu` and `mu_star` differ for `x2`, whose effects have both signs) and `sigma` values
`5/(3*sqrt(2))`. When `repetitions` is greater than 1, replicate runs of each design row are
averaged before the indices are calculated (`salib_inputs`).
