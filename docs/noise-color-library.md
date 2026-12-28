# Noise-color library (detrended fluctuation analysis)

The noise-color library writes **detrended fluctuation analysis (DFA)** into a NetLogo model as
plain NetLogo 7.0.4 reporters, so a model can say whether a series of its own (a conversation's
turn lengths, a population's counts, a price) is white, pink (1/f), or red (Brownian) noise, and
whether the order of its values matters at all. It is offered to any model.

It is a library of the same family as the behavior library
(`crates/logos-capabilities/src/behavior.rs`) and the ecological process library
(`docs/ecology-process-library.md`), with one difference: it has **no settings file**. The method
is fixed, there is nothing for a model to choose, and so applying it writes one file and adds one
include.

## What it measures

DFA cuts the running total of a series into boxes of every size n, removes a straight line from
each box and measures what is left, F(n). The exponent alpha is the slope of ln F(n) against
ln n:

| Noise | alpha | What it means |
| --- | --- | --- |
| White | about 0.5 | No memory: each value is independent of the last |
| Pink (1/f) | about 1.0 | Correlations at every time scale |
| Red (Brownian) | about 1.5 | The running total of white noise |

A shuffled copy of a series keeps its values and destroys their order. `dfa-shuffle-score` says how
many standard deviations the series' alpha lies above the alphas of shuffled copies.

## Sources

- Peng, C.-K., Buldyrev, S. V., Havlin, S., Simons, M., Stanley, H. E., & Goldberger, A. L. (1994).
  Mosaic organization of DNA nucleotides. *Physical Review E*, 49(2), 1685-1689. (DFA.)
- Kantelhardt, J. W., Koscielny-Bunde, E., Rego, H. H. A., Havlin, S., & Bunde, A. (2001).
  Detecting long-range correlations with detrended fluctuation analysis. *Physica A*, 295(3-4),
  441-454. (How alpha relates to the spectrum.)
- Voss, R. F., & Clarke, J. (1975). '1/f noise' in music and speech. *Nature*, 258, 317-318.
- Gilden, D. L., Thornton, T., & Mallon, M. W. (1995). 1/f noise in human cognition. *Science*,
  267(5205), 1837-1839.
- Theiler, J., Eubank, S., Longtin, A., Galdrikian, B., & Farmer, J. D. (1992). Testing for
  nonlinearity in time series: the method of surrogate data. *Physica D*, 58, 77-94. (The
  shuffled-copy null.)
- Hosking, J. R. M. (1984). Modeling persistence in hydrological time series using fractional
  differencing. *Water Resources Research*, 20(12), 1898-1908. (`dfa-fgn`.)

## Where it lives

- `crates/logos-capabilities/src/noise_color.rs`: the catalog, the include and file writer, and
  the capabilities `noise_color.list`, `noise_color.read` and `noise_color.apply`.
- `crates/logos-capabilities/src/noise_color.nls`: the NetLogo code, which is the file written to
  a model. Its header states the method step by step, including the order of every sum.
- In a model's folder, next to the model: `noise-color.nls`, and `__includes [ "noise-color.nls" ]`
  in the model's code. Nothing else is added: no variables, sliders or breeds. The file's locals
  that clash with the model's own names are renamed when it is written, as the other libraries'
  are.

## The method, fixed

1. The mean m of the series x(1..N), by an in-order running total.
2. The profile Y(i), the running total of x(i) - m.
3. Box sizes: the quarter-octave integers 4, 5, 6, 7, 8, 10, 12, 14, 16, ... kept while at most
   N / 4 (21 sizes for N = 512).
4. For each size n, floor(N / n) boxes from the start, then the same number from the end.
5. In each box a least-squares line on the local index; the box variance is the mean squared
   residual.
6. F(n) = the square root of the mean of the box variances.
7. alpha = the least-squares slope of ln F(n) on ln n, one weight per box size.

Every sum is one running total in a stated order (never `sum`, `mean`, or `variance`), so the order
of floating-point additions is part of the method, and the only functions are `sqrt` and `ln`. The
same series gives the same numbers in the native engine and in NetLogo 7.0.4.

## Reporters

| Reporter | Returns |
| --- | --- |
| `dfa-box-sizes n-len` | the box sizes for a series of that length |
| `dfa-fluctuations series` | a list of `[n F(n)]` pairs |
| `dfa-fit pairs lo hi` | the slope of ln F on ln n over sizes lo to hi |
| `dfa-alpha series` | alpha over every box size |
| `dfa-summary series` | alpha, alpha-short (sizes 4 to 16), and alpha-long (16 to N / 4) |
| `dfa-shuffle-alphas series k seed` | the alphas of k shuffled copies |
| `dfa-shuffle-score series k seed` | (alpha - mean of the shuffled alphas) / their standard deviation |
| `dfa-in-order-mean xs`, `dfa-in-order-sd xs` | the mean and the sample standard deviation, sums in order |
| `dfa-white-noise n-len`, `dfa-random-walk n-len` | test series of known color |
| `dfa-fgn n-len h` | fractional Gaussian noise with Hurst exponent h, exact (Hosking); DFA gives alpha = h |

## Random numbers

DFA itself draws none. `dfa-shuffle-alphas` and `dfa-shuffle-score` run inside
`with-local-randomness` after `random-seed seed`: the caller's generator is left exactly as it was,
and the shuffles depend on `seed` alone. The three test-series reporters draw from the caller's
generator, one `random-normal 0 1` per value, so `random-seed` before them fixes the series.

## Limits

- A series needs at least 16 values.
- A constant series has F(n) = 0 and no exponent; `dfa-fit` reports 0.
- DFA1 removes linear trends only. A strong slow trend raises alpha, so look at `alpha-short` and
  `alpha-long` as well.
- The Rust function `logos_experiment::dfa::dfa_alpha` (used for experiment metrics) uses base-10
  logarithms and its own box sizes. It is a different, documented variant; its numbers are not
  expected to equal the NetLogo reporters'.

## Checks

`crates/logos-capabilities/tests/noise_color.rs`: the catalog and file (every reporter exists, every
name starts `dfa-`, no variables or breeds); apply twice changes nothing; and, with NetLogo 7.0.4
(ignored by default, `--ignored --test-threads=1`): the file compiles in a host model, F(n) equals an
independent Rust version of the method exactly and alpha to 1e-12, white noise, a random walk and
fractional Gaussian noise give 0.5, 1.5, and h, the same seed gives the same numbers, and the shuffle
leaves the caller's generator alone.
