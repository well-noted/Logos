# Simulated annealing calibration

The calibration engine includes a seeded simulated-annealing method for bounded parameter
searches. It proposes one random-walk point per iteration, clamps every coordinate to its
parameter range, and sometimes accepts a worse fit while the temperature is high.

```json
{
  "kind": "simulated-annealing",
  "iterations": 200,
  "initial_temperature": 1.0,
  "cooling_rate": 0.98,
  "step_size": 0.2
}
```

The calibration seed controls the proposal and acceptance draws, so repeating a calibration
with the same seed is deterministic.

A proposed point that is no worse than the current one is always accepted. A worse one is
accepted with probability `exp(-delta / T)`, where `delta` is the increase in the calibration
distance and `T` the current temperature. The temperature is on the scale of that distance,
so `initial_temperature` means different things for differently scaled targets. It starts at
`initial_temperature` and is multiplied by `cooling_rate` (from 0 up to, not including, 1)
after every observation (Kirkpatrick, Gelatt, and Vecchi 1983; Metropolis et al. 1953).

`step_size` is the standard deviation of each coordinate's Gaussian step as a fraction of
that parameter's range. A step that leaves the range is clamped to the nearest bound, so
some probability collects on the bounds. A distance that comes back as NaN counts as
infinitely bad.
