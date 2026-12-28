# Resilience-indicators library (early-warning signals of tipping points)

The resilience-indicators library writes the **statistical early-warning signals** of critical
slowing down into a NetLogo model as plain NetLogo 7.0.4 reporters, so a model can ask of a series
of its own (a population count, a price, a patch cover, an epidemic curve), or of several series of
one system, whether the system is slowing down on the way to a tipping point: rising variance,
rising autocorrelation, spectral reddening, and the multivariate forms of these. It follows the
indicator set of the R package EWSmethods (O'Brien et al. 2022). It was built beside the
noise-color library, to which it is related: the density ratio is the spectral-reddening
measure, and noise color is the same idea read from a whole series.

It is a library of the same family as noise-color (`docs/noise-color-library.md`): **no settings
file**. The methods are fixed, the model passes its data in as arguments, and so applying it writes
one file and adds one include.

**Not built:** EWSNet (the Python deep-learning model with 220 MB of weights), the maximum-likelihood,
potential-analysis, and sensitivity methods of the R package, trait composites, and Gaussian-kernel
detrending or deseasoning. This library has the statistical signals only.

## Data

A series is a list of numbers in time order, equally spaced. A multivariate data set is a **list of
columns**: one list per variable (species, sites, sensors), all the same length. The library does not
detrend, deseason or interpolate; `ews-detrend-linear` removes a straight line, and anything else is
done before the call. A trend inflates variance and autocorrelation by itself.

Only the data before the transition belong in a test of whether a transition is coming (the paper
truncates its example at the inflection point).

## The univariate indicators

For one window of values x(1..n), with mean m and d(i) = x(i) - m, every sum an in-order running total:

| Name | Indicator | Formula |
| --- | --- | --- |
| `sd` | Standard deviation | sqrt(sum d^2 / (n - 1)) |
| `cv` | Coefficient of variation | sd / m (0 if m = 0) |
| `ar1` | Lag-1 autocorrelation | sum d(i) d(i+1) / sum d(i)^2 |
| `skew` | Skewness | (sum d^3 / n) / (sum d^2 / n)^1.5, signed |
| `skew-abs` | Absolute skewness | abs of `skew`; the R package's rolling skewness. Choose it or `skew` |
| `kurt` | Kurtosis | (sum d^4 / n) / (sum d^2 / n)^2, not excess (3 for a normal) |
| `rr` | Return rate | 1 / ar1 when ar1 > 0, else 0 |
| `dr` | Density ratio | ((1 + ar1) / (1 - ar1))^2: the fitted AR(1) spectrum at frequency 0 over its value at the highest frequency |

Near a transition `sd`, `cv`, `ar1`, `kurt`, and `dr` rise, `rr` falls, and `skew` grows in size.

## The two calculation modes

**Rolling window.** The window is round(n * pct / 100) values (halves round up), moved one value
at a time, giving n - w + 1 values of the indicator. The warning measure is **Kendall's tau-b** of those
values against time, found by counting every pair in order. A strong positive tau (for `rr`, negative)
points to a transition. `ews-rolling-values series name pct` gives the values, `ews-rolling-tau` the tau.

**Expanding window.** The window is x(1..t) for t = burn .. n, giving the indicator series v(t).
`ews-expanding-z` standardizes a series by the mean and SD (n - 1) of the values up to and including each
one (0 for the first). The **strength** of one or several indicators (`ews-expanding-strength series names burn`)
is: the standardized series of each indicator (times -1 for `rr`, which falls), summed entry by entry
into a composite, then standardized again. `ews-signals strength threshold tail` marks a **signal**
where the strength exceeds the threshold (tail `"one"`; the literature's default is 2) or its size
does (`"two"`). With the **consecutive rule**, `ews-warnings` counts a signal as a warning only if the
one before it was a signal too (two or more in a row, warnings from the second onward);
`ews-expanding-warnings` does all of it in one call. The i-th entry of an expanding list belongs to the
window ending at burn + i - 1 (0-based).

## The multivariate indicators

For p >= 2 variables and a window of more than p + 1 values (the paper's Table 3, plus one
explained-variance form):

| Name | Indicator | Formula |
| --- | --- | --- |
| `meanSD`, `maxSD` | Mean and maximum SD | of the p standard deviations |
| `meanAR`, `maxAR` | Mean and maximum AR1 | of the p lag-1 autocorrelations |
| `eigenCOV` | Dominant eigenvalue of the covariance matrix | largest eigenvalue of the correlation matrix S |
| `maxCOV` | Maximum covariance | largest off-diagonal element of S |
| `pcaSD`, `pcaAR` | First principal component SD and AR1 | of the first PC of the standardized columns |
| `pcaVAR` | First PC explained variance | largest eigenvalue / sum of eigenvalues of S |
| `eigenMAF` | Dominant MAF eigenvalue | - lambda / (sum of all eigenvalues), lambda the smallest eigenvalue of G a = lambda S a |
| `mafAR`, `mafSD` | MAF AR1 and SD | of the projection on that eigenvector a (unit length) |
| `mutINFO` | Mutual information | multi-information after equal-frequency binning into 5 bins |

S is the covariance matrix of the **standardized** columns (so, the correlation matrix) and G the
covariance matrix of their first differences. The maximum autocorrelation factor (MAF, Switzer and
Green 1984) is the direction a'x of highest lag-1 autocorrelation; the generalized problem is reduced
with the Cholesky factor of S and solved by the cyclic Jacobi method (rotations in the order p < q, at
most 60 sweeps, stopping when the squared off-diagonal sum is below 1e-28 of the squared diagonal sum).
`eigenMAF` is negative, rising toward 0 as the MAF becomes more autocorrelated. For `mutINFO` each
column is binned by the equal-frequency rule of the R package `infotheo` (`discEF`, version 1.2.0.1), the
one EWSmethods calls: sort the column; freq = n div 5 and md = n mod 5; the upper bin edges are the sorted
values at positions freq - 1, then freq more each time (one position later for the first md edges); the
last edge is the maximum + 0.01; a value goes to the first bin whose edge is at least the value. Equal
values therefore share a bin and the bins are not equal in size when n is not a multiple of 5 or values
repeat. The result is the sum of the columns' entropies minus the joint entropy, in nats. A window needs
at least 5 values (one per bin) and, like every multivariate indicator, more than variables + 1 values, so
EWSmethods' default burn-in of 5 cannot run with 4 variables. A constant column is allowed and adds nothing (to within rounding). Entropies are summed in a fixed order
(ascending counts), so windows whose bins are filled alike get exactly equal values, as in the R package, and
Kendall's tau over a series sees the same ties.
**Results of `mutINFO` differ from those of earlier Logos versions**, which binned by rank (ties split by
position).

Rolling windows and expanding strengths work as for the univariate indicators
(`ews-multi-rolling-values`, `ews-multi-rolling-tau`, `ews-multi-expanding-values`,
`ews-multi-expanding-strength`); there is no composite of several multivariate indicators (it is
unknown how combining them affects reliability). The multivariate strength is the series standardized
twice, the first entry of the second pass skipped.

A window in which a variable is constant stops with an error; exactly collinear variables make the
covariance matrix singular and may stop with an error or give meaningless values.

## Reporters

| Reporter | Returns |
| --- | --- |
| `ews-uni-metric name xs` | one indicator of one window |
| `ews-rolling-values xs name pct`, `ews-rolling-tau xs name pct` | the values per window; Kendall's tau of them |
| `ews-expanding-values xs name burn` | the values in windows ending at burn .. n |
| `ews-expanding-z vals`, `ews-composite lists` | the expanding standardization; the entry-by-entry sum |
| `ews-expanding-strength xs names burn` | the strength of the named indicators |
| `ews-signals strength threshold tail`, `ews-warnings signals consecutive?` | lists of 0 / 1 |
| `ews-expanding-warnings xs names burn threshold tail consecutive?` | the warnings, in one call |
| `ews-multi-metric name cols` | one multivariate indicator of one window |
| `ews-multi-rolling-values`, `ews-multi-rolling-tau`, `ews-multi-expanding-values`, `ews-multi-expanding-strength` | as above, for columns |
| `ews-maf-lambda cols` | the smallest eigenvalue lambda of G a = lambda S a |
| `ews-permutation-taus xs name pct k seed` | the rolling taus of k shuffled copies |
| `ews-permutation-score ...`, `ews-permutation-p ...` | (tau - mean of the shuffled taus) / their SD; (1 + number at least tau) / (k + 1) |
| `ews-detrend-linear xs` | the residuals of the least-squares line |
| `ews-mean`, `ews-sd`, `ews-ar1`, `ews-kendall-tau` | the building blocks |
| `ews-ar1-series n phi sigma`, `ews-drifting-ar1 n phi-start phi-end sigma` | test series (draw random numbers) |

Example, in a model that has applied the library: `ews-rolling-tau counts "ar1" 50` is the Kendall's
tau of the autocorrelation over rolling windows of half the series; `ews-expanding-warnings counts
(list "ar1" "sd") 50 2 "one" true` marks the points where the composite of autocorrelation and standard
deviation has stayed above 2 sigma for two steps.

## Random numbers

Every indicator is deterministic and draws none. The seeded permutation null (the paper's third way of
reading a signal: compare it with the signals of permuted copies) runs inside `with-local-randomness`
after `random-seed seed`: the caller's generator is left exactly as it was, and the shuffled copies
depend on `seed` alone. Only the two test-series reporters draw from the caller's generator, one
`random-normal 0 1` per value.

## Sources

- O'Brien, D. A., Deb, S., Sidheekh, S., Krishnan, N. C., Dutta, P. S., & Clements, C. F. (2022).
  EWSmethods: an R package to forecast tipping points at the community level using early warning
  signals and machine learning models. EcoEvoRxiv preprint, 10 November 2022. (The indicator list, rolling and
  expanding windows, the composite and the consecutive-signal rule.)
- Dakos, V., et al. (2012). Methods for detecting early warnings of critical transitions in time series
  illustrated using simulated ecological data. *PLoS ONE*, 7(7), e41010.
- Drake, J. M., & Griffen, B. D. (2010). Early warning signals of extinction in deteriorating
  environments. *Nature*, 467, 456-459. (The expanding window.)
- Weinans, E., Quax, R., van Nes, E. H., & van de Leemput, I. A. (2021). Evaluating the performance of
  multivariate indicators of resilience loss. *Scientific Reports*, 11, 9148.
- Scheffer, M., et al. (2009). Early-warning signals for critical transitions. *Nature*, 461, 53-59.
- Switzer, P., & Green, A. A. (1984). Min/max autocorrelation factors for multivariate spatial imagery.
  Technical Report 6, Department of Statistics, Stanford University.
- Kendall, M. G. (1945). The treatment of ties in ranking problems. *Biometrika*, 33(3), 239-251.
- Theiler, J., Eubank, S., Longtin, A., Galdrikian, B., & Farmer, J. D. (1992). Testing for
  nonlinearity in time series: the method of surrogate data. *Physica D*, 58, 77-94.

The paper's Tables 2 and 3 are cut off at the page edge in the PDF read for this build, and the primary
sources could not be fetched (the publishers' pages refused automated access). Several citations are
from memory (Drake and Griffen's pages, Switzer and Green's report number, Kendall's pages): check
them. Where the sources could not settle a formula, the library follows the behavior of the R package
(below), and says so.

## What is and is not validated

**Against the R package.** EWSmethods 1.3.4 (license: MIT, copyright "EWSmethods authors";
https://github.com/duncanobrien/EWSmethods) was installed in R 4.5.2 and run as a black box on its bundled
example `simTransComms` (the first community, before its tipping point at time 191: 191 values; species 3
for the univariate indicators, species 1 to 5 for the multivariate). Its R code is MIT licensed and was
read to see which formulas it uses; the NetLogo code here is written from those formulas, not copied.
The fixtures are in `crates/logos-capabilities/tests/ewsmethods_fixtures/` with the R script that makes
them (`ewsmethods_ref.R`); the data are the package's bundled example data. The test
`netlogo_agrees_with_the_r_package_on_simtranscomms` compares, in NetLogo 7.0.4:

- every window of the seven univariate indicators in rolling windows of 50 percent (96 windows), and the
  seven taus;
- the expanding strengths (burn-in 50, 142 points) of `ar1`, `sd`, `cv`, `skew`, `kurt`, and two composites
  (`sd + ar1`, `ar1 + cv + kurt + skew`), and the 2-sigma threshold crossings, to 1e-9;
- all twelve multivariate indicators, every rolling window, the tau, and the expanding strength (`mutINFO`
  to about 1e-14: the entropy terms are summed in a different order, so it is not bit-identical).

In all, 4302 numbers agree, the worst relative difference being 1.4e-12 (the R package computes its
expanding sums by another route, so the last digits differ), and all the 2-sigma threshold crossings agree.

**Differences found, kept on purpose:**

1. The R package's rolling skewness is the **absolute value** of the skewness (its expanding skewness is
   signed). Here `skew` is signed and `skew-abs` is the absolute value: the user chooses; the test compares absolute values. A rising signed skewness and a
   rising absolute one are different warnings.
2. Its expanding return rate z-scores the reciprocal of the z-scored AR1 (not a meaningful quantity); here the
   z-score is taken of 1 / ar1 and its sign reversed. Not compared.
3. Its density ratio in expanding windows is the same AR(1) form; only the rolling one was compared.
4. **Mutual information** earlier binned by rank and did not match the R package (up to 0.04 over the
   example's rolling windows). It now follows `infotheo`'s equal-frequency rule and agrees to about 1e-14 on
   784 windows of four data sets (random walk, ties, a regime shift, a constant segment), checked against
   `infotheo::multiinformation(infotheo::discretize(window, nbins = 5), method = "emp")`. Results differ
   from earlier Logos versions.

**Against an independent reference.** `tests/resilience_indicators_fixtures/resilience_ref.py` is a second
implementation in plain Python floats (same order of operations); 141 cases in `cases.tsv` (all the
indicators on three series, rolling values and taus, expanding values and strengths, signals, warnings,
the multivariate indicators on three data sets) are compared to NetLogo bit for bit, except `mutINFO` (the
logarithm), compared to 1e-12 (that Python reference uses the same binning rule). Run with `--check`, the same script compares its Python against numpy and
scipy (standard deviation, skewness, kurtosis, Kendall's tau, eigenvalues of the correlation matrix,
the generalized eigenproblem, entropies): worst relative difference 9e-15.

**By hand and by known behavior** (NetLogo tests): small series with values worked out on paper (a four-value
series for sd, ar1, skewness, kurtosis, and cv; the density ratio of 1 2 3 4 5 6 is 9; Kendall's tau of 1 2 3,
3 2 1, and a series with a tie; expanding z; the consecutive rule); white noise gives a Kendall's tau of the
autocorrelation averaging near 0 over 30 series; a series whose AR(1) coefficient rises from 0.05 to 0.95 gives
a positive tau of autocorrelation and variance in every one of five series; the permutation null reproduces from
its seed and leaves the caller's generator alone.

**Not validated:** the simulated 1_5_1 community of the paper's Figures 4 to 7 (the package's `simTransComms`
has other communities than the figure's; the first was used), mutual information as above, the other options of the R package, EWSNet, and the permutation null against anything outside this library.

## Limits

- A window needs at least 4 values; a multivariate window more than p + 1.
- Early-warning signals can fail to appear before a transition and appear without one. A warning is evidence,
  not a forecast; the paper says interpretation "requires nuance".
- Rolling-window taus are taus of heavily overlapping windows: they are not independent, so a tau is not
  a test. Use the permutation reporters, or the expanding strength with a threshold.
- No detrending beyond a straight line; the Gaussian-kernel detrending of the R package is not built.
- The multivariate indicators assume equal spacing and a window long enough for the covariance matrix.

## Where it lives

- `crates/logos-capabilities/src/resilience_indicators.rs`: the catalog, the include and file writer, and the
  capabilities `resilience_indicators.list`, `.read` and `.apply`.
- `crates/logos-capabilities/src/resilience_indicators.nls`: the NetLogo code written to a model; its header
  states every method and the order of every sum.
- In a model's folder: `resilience-indicators.nls` and `__includes [ "resilience-indicators.nls" ]` in the code.
  Nothing else is added (no variables, sliders, or breeds); locals that clash with the model's names are renamed
  when the file is written. All names start `ews-`.
- Tests: `crates/logos-capabilities/tests/resilience_indicators.rs` (the NetLogo ones are ignored by default:
  `cargo test -p logos-capabilities --test resilience_indicators -- --ignored --test-threads=1`, with
  `LOGOS_BRIDGE_JAR` and `LOGOS_NETLOGO_HOME`).
