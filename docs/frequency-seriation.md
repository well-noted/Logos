# Frequency seriation

`logos-hohokam::seriation::frequency_seriation` orders archaeological
assemblages by making each type's frequency as unimodal as possible (the "battleship curve" criterion:
Dunnell 1970; Lipo, Madsen, Dunnell, and Hunt 1997). The score of an order is the sum, over
types, of the minimum over peak positions of (the decreases before the peak plus the increases
after it); it is zero when every type rises to one peak and then falls. It measures departure
from unimodality and is not the least total change that would make the frequencies unimodal. It returns
the original row indices, for example:

```rust
fn main() {
    let assemblages = vec![vec![3.0, 1.0, 0.0], vec![0.0, 2.0, 1.0]];
    let order = logos_hohokam::seriation::frequency_seriation(&assemblages);
    assert_eq!(order.len(), 2);
}
```

Up to eight assemblages are checked exhaustively. Larger collections start with
a frequency-barycentre ordering and use deterministic improving adjacent swaps.
Ties are resolved by barycentre and input index, so repeated runs produce the
same order.

Non-finite or negative frequencies count as zero, and rows shorter than the longest are padded
with zeros. The score is computed in time linear in the number of assemblages for each type, so
one pass of improving swaps costs the square of the number of assemblages times the number of
types. Frequencies near the largest finite number can overflow the barycentre, which makes the
barycentre order meaningless (the exhaustive search for eight or fewer is unaffected).
