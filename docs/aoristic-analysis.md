# Aoristic date-range overlap

`logos_experiment::aoristic::aoristic_sum` (Ratcliffe 2000; Crema 2012) estimates the distribution of sites
whose dates are ranges rather than exact dates. It assigns each site one unit
of probability uniformly across its date range, then adds the fraction that
overlaps each requested time bin.

```rust
use logos_experiment::aoristic::{DateRange, TimeBin, aoristic_sum};

fn main() {
    let sites = [
        DateRange { start: 0.0, end: 10.0 },
        DateRange { start: 2.0, end: 6.0 },
    ];
    let bins = [
        TimeBin { start: 0.0, end: 5.0 },
        TimeBin { start: 5.0, end: 10.0 },
    ];
    let sums = aoristic_sum(&sites, &bins).unwrap();
    assert_eq!(sums, vec![1.25, 0.75]);
}
```

Ranges use continuous, uniform probability. A site with an equal start and
end is treated as an exact date. Bounds must be finite; date ranges may be
zero-width, while bins must have positive width.

Bins are half-open, `[start, end)`; only the last bin's end is inclusive, for exact dates. Bins
must be sorted and must not overlap (gaps are allowed), or the function returns `None`.
Probability that lies outside every bin is discarded, so the total can be less than the
number of sites. A width too large to represent also gives `None`.

## From the command line, notebooks and the assistant

The same function is the capability `analysis.aoristic`, so the assistant, the local API, MCP
and notebooks (`client.analysis_aoristic(...)` in Python) give the numbers this page describes, and
`logos analyze aoristic` prints them as JSON:

```powershell
logos analyze aoristic --json '{"ranges": [[0, 10], [2, 6]], "bins": [[0, 5], [5, 10]]}'
```

`ranges` are each site's `[start, end]` and `bins` the time bins. The call returns `sums`, the
expected number of sites in each bin (`[1.25, 0.75]` for the example). Bins that overlap or
are out of order are refused.
