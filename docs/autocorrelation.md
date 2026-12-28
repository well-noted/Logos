# Autocorrelation and partial autocorrelation

The `autocorrelation_partial` notebook analysis computes a series' autocorrelation
(ACF) and partial autocorrelation (PACF) for lags 1 through a selected maximum lag.
The series is the mean metric value at each step across runs.

For example, choose `temperature` as the series metric and set `max_lag` to `12`.
The generated Python cell prints a table and draws stem plots. ACF uses the
centered series' dot product at each lag. PACF uses the Durbin-Levinson recursion,
which shows the correlation at a lag after the shorter-lag effects are removed.

With the series centered on its mean as `x`, the autocorrelation at lag `k` is
`r_k = sum_{t=k}^{n-1} x_t x_{t-k} / sum x_t^2` (the biased estimator, Box, Jenkins, and Reinsel,
section 2.1.4). The partial autocorrelation `phi_kk` is the Durbin-Levinson recursion
(Brockwell and Davis, section 2.5.3): `phi_kk = (r_k - sum_{j<k} phi_{k-1,j} r_{k-j}) / v_{k-1}`,
`phi_kj = phi_{k-1,j} - phi_kk phi_{k-1,k-j}` and `v_k = v_{k-1} (1 - phi_kk^2)`, with
`v_0 = 1`. These agree with R's `acf` and `pacf` and with statsmodels' `pacf(method="ldb")`;
they are not statsmodels' default `ywadjusted`.

Lag is counted in recorded samples, not ticks: a step with no value is dropped, so lags
straddle gaps. `max_lag` is capped at one less than the number of samples. The series is the
mean across runs and nothing is detrended. A series with no variance (or one value) gives NaN.
