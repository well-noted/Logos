# Radiocarbon sum calibration

`logos_experiment::archaeology::sum_calibration` calibrates radiocarbon dates on a calibration
curve and adds up their probabilities, the summed probability distribution (SPD) used as a
proxy for human activity through time (Rick 1987, *American Antiquity* 52(1): 55-73; Williams
2012, *Journal of Archaeological Science* 39(3): 578-589).

A date `t +- s` BP is compared with the curve `mu(theta) +- sigma_c(theta)` at each calendar year
`theta`: the probability of `theta` is proportional to
`exp(-(t - mu)^2 / (2 (s^2 + sigma_c^2))) / sqrt(s^2 + sigma_c^2)`, the two uncertainties adding in
quadrature (Stuiver and Reimer 1993, *Radiocarbon* 35(1): 215-230; Bronk Ramsey 2009, "Bayesian
analysis of radiocarbon dates", *Radiocarbon* 51(1): 337-360). The probabilities are scaled to
integrate to 1 over the years given, so each date adds one unit to the sum; with `normalize`
the sum is divided by the number of dates.

**The curve is data you supply.** Logos does not ship IntCal20 (Reimer et al. 2020, *Radiocarbon*
62(4)), SHCal20, or Marine20. Give the curve as rows, or the file of one: the `.14c` files of the
IntCal series (header lines start with `#`; the columns are cal BP, 14C BP, and sigma, in any
spacing or commas) or any table of those three columns. Between its rows the curve is read by
linear interpolation, and a calendar year outside the curve has probability 0.

```powershell
logos analyze sum_calibration --json '{"dates": [[4000, 30], [4100, 40]], "curve_file": "intcal20.14c", "from": 4000, "to": 5000}'
```

The capability is `analysis.sum_calibration` (in Python `client.analysis_sum_calibration(...)`).
`dates` are `[age BP, error]`; `from`, `to` and `step` (default 1) are calendar years BP;
`ranges: 0.954` also gives each date's shortest range or ranges holding that probability (a
highest-density region). It returns `years` and `sum`, and the ranges if asked. A date with no
probability on the curve between `from` and `to`, an error of 0 or less, or a grid that is
backwards is an error that says which date.

The calculation uses fdlibm's exponential (the engine's own) and nothing random, so the same
curve and dates give the same bits on every platform. A calibration on a curve that is the
identity gives the date's own normal distribution, which the unit tests check (mean, standard
deviation, and peak height); so does a curve that holds one radiocarbon age over a stretch of
years (the date's probability is then equal over that stretch).

A summed distribution is not a model of activity: dates are not corrected for sampling, and a
steep part of the curve produces peaks that are not in the activity (Williams 2012). The sum is
for comparing a model's simulated dates with observed ones, which is its use in a calibration.
