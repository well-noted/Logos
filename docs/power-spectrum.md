# Power-spectrum slope

`logos_experiment::dfa::power_spectrum_slope` estimates noise color by fitting
the log-log slope of a time series' periodogram. White noise has a slope near
`0`, while brown noise (a random walk) has a slope near `-2`.

The frequency-bin range is explicit:

```rust
let result =
    logos_experiment::dfa::power_spectrum_slope(&measurements, 4, 128);
```

The result includes the fitted `slope` and the `(log10 frequency,
log10 power)` points used in the fit. Use it alongside DFA when checking
whether a model's measurements are stationary or integrated.

The periodogram is `I(f_k) = |sum_t x_t exp(-2 pi i k t / N)|^2 / N` after the mean is
removed (Priestley 1981, section 6.1). Frequencies are in cycles per sample, `k / N`, and the
bins `min_frequency` through `max_frequency` (at most `N / 2`) are fitted by least squares on
`log10` power against `log10` frequency. No window or taper is applied. A constant series, a bin
whose power is only rounding residue, or a non-finite value returns `None`. The transform is
a direct sum (`O(N K)` for `K` bins), not an FFT, so the full range on a long series is
quadratic.

## From the command line, notebooks and the assistant

The same function is the capability `analysis.power_spectrum`, so the assistant, the local API, MCP
and notebooks (`client.analysis_power_spectrum(...)` in Python) give the numbers this page describes, and
`logos analyze power_spectrum` prints them as JSON:

```powershell
logos analyze power_spectrum --json '{"series": [3, 1, 4, 1, 5, 9, 2, 6, 5, 3, 5, 8], "min_frequency": 1, "max_frequency": 5}'
```

`series` is the measurements and `min_frequency` and `max_frequency` the bins to fit. The call
returns `slope` and the fitted `points`.

The detrended fluctuation analysis beside it, `logos_experiment::dfa::dfa_alpha`, is the
capability `analysis.dfa` (`logos analyze dfa`), with `series`, `min_box`, `max_box` and
`n_boxes`; it returns the scaling exponent `alpha` and its `points`. Its exponent is about 0.5
for white noise, 1 for pink noise, and 1.5 for brown noise.
