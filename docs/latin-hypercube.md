# Latin hypercube designs

Logos can generate a seeded Latin hypercube over the variable ranges in an experiment design.
Each variable's range is split into `N` equal strata and each stratum contains exactly one of
the `N` rows (McKay, Beckman, and Conover 1979).

Set `maximin_tries` to compare several seeded candidate designs and keep the one whose closest
pair of points is farthest apart:

```toml
[experiments.sweep.design]
method = "latin-hypercube"
samples = 30
seed = 2026
maximin_tries = 20
ranges = [
  { name = "growth-rate", min = 0.1, max = 0.9 },
  { name = "initial-population", min = 10.0, max = 100.0 },
]
```

The default is `maximin_tries = 1`, which generates the ordinary seeded Latin hypercube.

Distance is measured on the design scaled to the unit cube, before the variables are
stretched to their ranges, so units do not weight the criterion. The criterion is the maximin
distance of Johnson, Moore, and Ylvisaker (1990) applied to Latin hypercubes as by Morris and
Mitchell (1995). Candidate 0 is the ordinary seeded design, so `maximin_tries = 1` (or 0)
reproduces the designs earlier versions made for the same seed, and more candidates can only
raise the minimum distance. The cost grows as `maximin_tries` times `N` squared.
