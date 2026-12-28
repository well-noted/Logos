# Noise color and DFA

Detrended fluctuation analysis (DFA-1) estimates the scaling exponent `alpha`
of a time series. An exponent near 0.5 indicates white noise, 1.0 indicates
pink noise, and 1.5 indicates brown noise. The estimate is useful when a
series is nonstationary because DFA removes a linear trend independently in
each analysis window.

`logos_experiment::dfa::dfa_alpha(series, min_box, max_box, n_boxes)` returns
the exponent and the log-log points used for the fit. For example:

```rust
let result = logos_experiment::dfa::dfa_alpha(&measurements, 16, 512, 24);
```

This is intended for identifying pink noise in model time series, including
the use described by O'Nell, Sanchez, and Finn (2026, *Science Advances*).
