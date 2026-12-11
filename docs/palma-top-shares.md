# Palma ratio and top shares

The `palma_top_shares` notebook analysis uses the metric's final value from
each run as a distribution of income, wealth, or another non-negative
quantity. The population is therefore the runs, not the agents within a run;
the value at each run's last recorded step is used. It reports the shares held by the top 1%, top 10%, and bottom 40%,
along with the Palma ratio:

```text
Palma ratio = top 10% share / bottom 40% share
```

The population is sorted from poorest to richest. Logos builds the cumulative
population and cumulative value shares and linearly interpolates the Lorenz
curve at 0.40, 0.90, and 0.99. Thus a cut through an observation contributes
the corresponding fraction of that observation, rather than rounding a
percentile to a whole run (Palma 2011; Cobham and Sumner 2013). The metric must
contain at least two finite values and have a positive total, and a negative value
is an error rather than being dropped (net wealth can be negative; shares are
defined for non-negative quantities). With few observations the top 1% share is an
interpolated fraction of the largest value. The Palma ratio is NaN when the bottom
40% share is zero.
