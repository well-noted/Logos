# Morris screening, then fit

The `morris-fit` calibration method first asks which parameters matter at all, then fits only
those. Fitting many parameters costs runs that a parameter the data cannot see wastes; screening
finds them with a small number of runs.

```json
{
  "kind": "morris-fit",
  "trajectories": 10,
  "levels": 4,
  "keep": 0.1,
  "then": {
    "kind": "differential-evolution",
    "population": 20, "f": 0.7, "cr": 0.9, "generations": 15
  }
}
```

`trajectories` is needed, with `then`. `levels` (default 4, even) and `keep` (default 0.1) have
defaults. `then` is the method that fits what is kept: `differential-evolution`,
`simulated-annealing`, or `hybrid-evolutionary`.

## What it does

**Screening, wave 1.** Morris's elementary-effects method (Morris 1991) runs `trajectories`
trajectories of `n + 1` settings in the unit cube of the parameters, each step changing one
parameter by `levels / (2 (levels - 1))` of its range (the trajectories of the experiment
design's Morris sampler, from the calibration's seed). The change in the distance between the
model and the observed values over one step, divided by the step (as a share of the range),
is one parameter's elementary effect. From a parameter's effects, `mu` is their mean, `mu*`
their mean absolute value (Campolongo, Cariboni and Saltelli 2007: how much the parameter
matters), and `sigma` their standard deviation (interactions or curvature). A step whose
distance is infinite is left out.

**Keeping.** A parameter is kept when its `mu*` is at least `keep` times the largest `mu*`.
If every effect is zero, or no screening run had a distance, all are kept. The parameters left
out are held at their values in the best screening run: their ranges become that single value
in the calibration's spec (the first ranges are saved in the screening report), so every
setting still has every parameter and the saved waves keep one shape. The shares of a mix are
always kept.

**Fitting, the next waves.** The calibration continues as `then` on the kept parameters. The
screening wave counts as the first wave, so a calibration of `then` with 15 waves has 16.
The screening's `mu`, `mu*`, `sigma`, what was kept and what each other parameter was fixed
at come with the calibration's result (`screening`).

The distance is the single output screened, so a parameter that matters only to a target the
distance weighs lightly is judged by that weight. To screen on one metric, screen with a
calibration whose only target is that metric.

## Limits

The elementary effects are of the distance at settings spread over the whole range, so a
parameter whose effect is only felt near the best fit can be screened out. A larger `keep`
drops more parameters and a smaller one fewer; 0.1 drops the parameters with less than a tenth
of the largest effect. `levels` of 4 (a step of 2/3 of the range) is Morris's usual choice.

## Reference

- Morris, M. D. (1991), "Factorial sampling plans for preliminary computational experiments",
  *Technometrics* 33(2): 161-174.
- Campolongo, F., Cariboni, J. and Saltelli, A. (2007), "An effective screening design for
  sensitivity analysis of large models", *Environmental Modelling and Software* 22(10):
  1509-1518.
