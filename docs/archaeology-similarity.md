# Archaeological assemblage similarity

`logos-experiment` provides the Brainerd-Robinson coefficient for comparing archaeological
assemblages by artifact type (Robinson 1951, "A Method for Chronologically Ordering
Archaeological Deposits", *American Antiquity* 16(4): 293-301; Brainerd 1951, "The Place of
Chronological Ordering in Archaeological Analysis", *American Antiquity* 16(4): 301-313).

The functions take one row of counts per assemblage, in the same artifact-type order. Each row
is converted to percentages before comparison:

```rust
use logos_experiment::archaeology::brainerd_robinson;

fn main() {
    let similarity = brainerd_robinson(&[60.0, 40.0], &[50.0, 50.0]);
    assert_eq!(similarity, 180.0);
}
```

The coefficient is `200 - sum(abs(A_i - B_i))`, where `A` and `B` are the percentage profiles.
Identical profiles score 200; profiles with no type in common score 0. For example `[1, 2, 7]`
(10, 20, 70 percent) and `[12, 6, 2]` (60, 30, 10 percent) score `200 - (50 + 10 + 60) = 80`.
`brainerd_robinson_matrix` applies the calculation to every pair of rows.

Counts must be finite and non-negative, and every row must have the same number of types; the
functions panic otherwise. An assemblage with no artifacts has no percentage profile
(`percentage_profile` returns `None`), so its coefficient is `NaN`, not a score: its row and
column of the matrix, including its diagonal entry, are `NaN`, and a seriation or clustering
that reads the matrix must leave that assemblage out.

`multiplex` has a Brainerd-Robinson matrix for percentage profiles with the Robinson
check and ordering (`brainerd_robinson_matrix`, `is_robinson`, `robinson_order`); it rejects
bad profiles with an error where this module panics and returns `NaN` for an empty row.

## Networks

`logos_experiment::archaeology::network::network(assemblages, threshold)` makes the network of
assemblages, as Peeples and Roberts (2013, "To binarize or not to binarize: relational data
and the construction of archaeological networks", *Journal of Archaeological Science* 40(7):
3001-3010) compare. Two assemblages are tied when their coefficient is at least `threshold`
(from 0 to 200), or, with no threshold, every pair with a coefficient is tied and the
coefficient is the tie's weight. A tie's weight is the coefficient over 200. Each assemblage has
its degree (its number of ties), its strength (the sum of its weights), and its connected
component, numbered from 0 in order of first appearance. An assemblage with no artifacts has no
ties. The capability is `analysis.brainerd_robinson_network`; `logos analyze brainerd_robinson_network` prints it, with `assemblages`, `names`, and `threshold`.

## From the command line, notebooks and the assistant

The same function is the capability `analysis.brainerd_robinson`, so the assistant, the local API, MCP
and notebooks (`client.analysis_brainerd_robinson(...)` in Python) give the numbers this page describes, and
`logos analyze brainerd_robinson` prints them as JSON:

```powershell
logos analyze brainerd_robinson --json '{"assemblages": [[10, 0], [0, 10], [5, 5]], "names": ["a", "b", "c"]}'
```

`assemblages` are rows of counts, one row for each assemblage and one column for each artifact
type, and `names` is optional. The call returns the `matrix` of coefficients (200 for identical
percentage profiles, 0 for none in common, `null` for an assemblage with no artifacts).
