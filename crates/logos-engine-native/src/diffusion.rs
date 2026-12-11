//! The arithmetic of `diffuse` and `diffuse4` on the patches' old values, apart from the
//! world, so the CPU and the GPU ([`crate::gpu`], with the `gpu` feature) can be compared on
//! the same numbers. The primitive itself is in [`crate::prims`].
//!
//! The arithmetic is NetLogo's: the four orthogonal
//! neighbors are added as (the two smallest) + (the two largest), the same for the four
//! diagonal ones, then the first sum and the second; a neighbor past an edge that doesn't
//! wrap counts as the patch itself. The new value is `old + amount * (sum / 8 - old)` (4 for
//! `diffuse4`). Daisyworld, Heatbugs and Ants match their recordings only with this order of
//! additions, which depends on the values.

use crate::topology::Topology;
use crate::value::PatchId;

/// The neighbors in the order their values are gathered: north, east, south, west.
pub const ORTHOGONAL: [(i32, i32); 4] = [(0, 1), (1, 0), (0, -1), (-1, 0)];
/// Then north-east, south-east, south-west, north-west.
pub const DIAGONAL: [(i32, i32); 4] = [(1, 1), (1, -1), (-1, -1), (-1, 1)];

/// The new value of every patch, in patch order, from the old values. `eight` is `diffuse`,
/// otherwise `diffuse4`. `amount` must be between 0 and 1, which the primitive checks.
pub fn diffuse(old: &[f64], topology: &Topology, eight: bool, amount: f64) -> Vec<f64> {
    let directions = if eight { 8.0 } else { 4.0 };
    let (w, h) = (topology.width() as usize, topology.height() as usize);
    debug_assert_eq!(old.len(), w * h);
    // Patches are numbered row by row from the top, so a patch off the edges has its
    // neighbors one row or column away, in the order of the offsets above (north is a row up),
    // and found without wrapping; the edges look them up.
    let at_edge = |i: usize| {
        let p = PatchId(i as u32);
        let mine = old[i];
        let group = |offsets: [(i32, i32); 4]| {
            sum_of_four(offsets.map(|(dx, dy)| {
                topology
                    .patch_at_offset(p, dx, dy)
                    .map_or(mine, |n| old[n.0 as usize])
            }))
        };
        if eight {
            group(ORTHOGONAL) + group(DIAGONAL)
        } else {
            group(ORTHOGONAL)
        }
    };
    let mut new = Vec::with_capacity(old.len());
    for row in 0..h {
        for column in 0..w {
            let i = row * w + column;
            let mine = old[i];
            let sum = if row > 0 && row + 1 < h && column > 0 && column + 1 < w {
                let orthogonal = sum_of_four([old[i - w], old[i + 1], old[i + w], old[i - 1]]);
                if eight {
                    orthogonal
                        + sum_of_four([
                            old[i - w + 1],
                            old[i + w + 1],
                            old[i + w - 1],
                            old[i - w - 1],
                        ])
                } else {
                    orthogonal
                }
            } else {
                at_edge(i)
            };
            new.push(mine + amount * (sum / directions - mine));
        }
    }
    new
}

/// Each patch's eight neighbors, orthogonal then diagonal as above, as patch numbers; a
/// neighbor past an edge that doesn't wrap is the patch itself. The GPU gathers values with it.
pub fn neighbor_table(topology: &Topology) -> Vec<u32> {
    let mut table = Vec::with_capacity(topology.patch_count() * 8);
    for i in 0..topology.patch_count() as u32 {
        for (dx, dy) in ORTHOGONAL.into_iter().chain(DIAGONAL) {
            table.push(
                topology
                    .patch_at_offset(PatchId(i), dx, dy)
                    .map_or(i, |n| n.0),
            );
        }
    }
    table
}

/// Four values added as (the two smallest) + (the two largest), which gives the same result
/// whatever order the values come in. They are put in `f64::total_cmp`'s order by a fixed
/// network of five compare-and-swaps: that order is total and only equal bits compare equal,
/// so any sort gives the same four values in the same places.
#[inline(always)]
fn sum_of_four(mut v: [f64; 4]) -> f64 {
    #[inline(always)]
    fn order(v: &mut [f64; 4], a: usize, b: usize) {
        if v[a].total_cmp(&v[b]).is_gt() {
            v.swap(a, b);
        }
    }
    order(&mut v, 0, 1);
    order(&mut v, 2, 3);
    order(&mut v, 0, 2);
    order(&mut v, 1, 3);
    order(&mut v, 1, 2);
    (v[0] + v[1]) + (v[2] + v[3])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The network sorts as `sort_by(f64::total_cmp)` does, bit for bit, over every order of
    /// values with ties, signed zeros and both kinds of infinity among them.
    #[test]
    fn sum_of_four_is_the_sorted_sum() {
        let pool = [
            -0.0,
            0.0,
            1.0,
            1.0,
            -2.5,
            0.1,
            0.2,
            1e300,
            -1e-300,
            f64::INFINITY,
            f64::NEG_INFINITY,
            3.0e-17,
        ];
        let n = pool.len();
        for a in 0..n {
            for b in 0..n {
                for c in 0..n {
                    for d in 0..n {
                        let v = [pool[a], pool[b], pool[c], pool[d]];
                        let mut s = v;
                        s.sort_by(f64::total_cmp);
                        let want = (s[0] + s[1]) + (s[2] + s[3]);
                        let got = sum_of_four(v);
                        assert_eq!(got.to_bits(), want.to_bits(), "{v:?}");
                    }
                }
            }
        }
    }

    /// The interior shortcut gives what looking every neighbor up gives, bit for bit, on
    /// worlds that wrap, that don't, and that are one or two patches across.
    #[test]
    fn diffuse_matches_the_lookup_everywhere() {
        let slow = |old: &[f64], t: &Topology, eight: bool, amount: f64| -> Vec<f64> {
            let directions = if eight { 8.0 } else { 4.0 };
            (0..old.len())
                .map(|i| {
                    let p = PatchId(i as u32);
                    let mine = old[i];
                    let group = |offsets: [(i32, i32); 4]| {
                        let mut v = offsets.map(|(dx, dy)| {
                            t.patch_at_offset(p, dx, dy)
                                .map_or(mine, |n| old[n.0 as usize])
                        });
                        v.sort_by(f64::total_cmp);
                        (v[0] + v[1]) + (v[2] + v[3])
                    };
                    let sum = if eight {
                        group(ORTHOGONAL) + group(DIAGONAL)
                    } else {
                        group(ORTHOGONAL)
                    };
                    mine + amount * (sum / directions - mine)
                })
                .collect()
        };
        let mut seed = 12345u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 11) as f64 / (1u64 << 53) as f64) * 100.0 - 20.0
        };
        for (min_x, max_x, min_y, max_y) in [
            (-8, 8, -8, 8),
            (0, 20, -3, 4),
            (0, 0, 0, 5),
            (-1, 0, 0, 0),
            (0, 2, 0, 2),
        ] {
            for (wx, wy) in [(true, true), (false, false), (true, false), (false, true)] {
                let t = Topology::new((min_x, max_x), (min_y, max_y), wx, wy).unwrap();
                let old: Vec<f64> = (0..t.patch_count()).map(|_| next()).collect();
                for eight in [true, false] {
                    for amount in [0.0, 0.37, 0.9, 1.0] {
                        let a = diffuse(&old, &t, eight, amount);
                        let b = slow(&old, &t, eight, amount);
                        let same = a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits());
                        assert!(
                            same,
                            "world {min_x}..{max_x} x {min_y}..{max_y}, wraps {wx} {wy}, eight {eight}"
                        );
                    }
                }
            }
        }
    }
}
