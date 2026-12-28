# Ripley's K and L

`logos-geo` provides `ripley_k(points, window, radius)` and
`ripley_l(points, window, radius)` for a point pattern in a rectangular
observation window. `K` estimates the expected number of further points within
the radius, divided by point density; `L` is `sqrt(K / pi)`.

The estimator uses **translation edge correction**. For each ordered pair, its
weight is the rectangle's area divided by the area shared by the rectangle and
the same rectangle translated by the pair's displacement. This uses all pairs
and makes the weighted pair sum unbiased for `lambda^2 K` (Ohser and Stoyan 1981; Baddeley,
Rubak, and Turner 2015, section 7.4); the estimate of `K` itself is ratio-unbiased. A regular lattice is therefore not
expected to have `K = pi * r^2`; its result is the finite lattice's
edge-corrected neighbor count.

```rust
use logos_geo::{ripley_k, Envelope};

fn main() -> Result<(), logos_geo::Error> {
    let points = vec![(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
    let k = ripley_k(&points, Envelope::new(0.0, 2.0, 0.0, 2.0), 1.0)?;
    assert!(k > 0.0);
    Ok(())
}
```

The radius must be less than the shorter side of the window, where the translation weight is
defined, and is an error otherwise (spatstat's default largest radius is a quarter of the
shorter side). Two distinct points at the same location are counted as a pair at distance
zero. Points must be finite and inside the rectangle, and at least two are needed.

## From the command line, notebooks and the assistant

The same function is the capability `analysis.ripley`, so the assistant, the local API, MCP
and notebooks (`client.analysis_ripley(...)` in Python) give the numbers this page describes, and
`logos analyze ripley` prints them as JSON:

```powershell
logos analyze ripley --json '{"points": [[0,0],[1,0],[0,1],[1,1]], "window": {"min_x": 0, "max_x": 2, "min_y": 0, "max_y": 2}, "radii": [0.5, 1.0]}'
```

`points` are `[x, y]` pairs, `window` the rectangle, and `radii` the distances to estimate at.
The call returns a row of `radius`, `k`, and `l` for each radius. Every radius must meet the
rule above.
