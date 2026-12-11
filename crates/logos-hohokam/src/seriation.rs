//! Frequency seriation of assemblages.
//!
//! The score is the sum, over types, of the minimum over peak positions of (the decreases
//! before the peak plus the increases after it): zero when every type's frequency rises to one
//! peak and then falls in the proposed order, the "battleship curve" criterion of frequency
//! seriation (Dunnell 1970; Lipo, Madsen, Dunnell and Hunt 1997). It is a measure of departure
//! from unimodality, not the least total change that would make the frequencies unimodal.
//! Small problems are searched exhaustively; larger ones use a stable barycenter order
//! followed by deterministic improving swaps.

use std::cmp::Ordering;

/// Orders assemblages so that their type frequencies are as unimodal as possible.
///
/// The returned values are the input row indices.  Frequencies are expected to
/// be non-negative; non-finite values are treated as zero.  Equal solutions
/// are resolved by the frequency barycenter and then by the original index, so
/// the result does not depend on hash-map or thread iteration order.
pub fn frequency_seriation<T: AsRef<[f64]>>(assemblages: &[T]) -> Vec<usize> {
    if assemblages.len() <= 1 {
        return (0..assemblages.len()).collect();
    }

    let rows: Vec<Vec<f64>> = assemblages
        .iter()
        .map(|row| row.as_ref().iter().map(|&v| clean(v)).collect())
        .collect();
    let barycentres = barycentres(&rows);

    if rows.len() <= 8 {
        let mut best = Vec::new();
        let mut best_score = None;
        let mut used = vec![false; rows.len()];
        search(
            &rows,
            &barycentres,
            &mut used,
            &mut Vec::with_capacity(rows.len()),
            &mut best,
            &mut best_score,
        );
        best
    } else {
        let mut order: Vec<usize> = (0..rows.len()).collect();
        order.sort_by(|&a, &b| compare_rows(a, b, &barycentres));
        improve(&rows, &mut order);
        order
    }
}

/// Short alias for [`frequency_seriation`].
pub fn seriate<T: AsRef<[f64]>>(assemblages: &[T]) -> Vec<usize> {
    frequency_seriation(assemblages)
}

fn clean(value: f64) -> f64 {
    if value.is_finite() && value >= 0.0 {
        value
    } else {
        0.0
    }
}

fn barycentres(rows: &[Vec<f64>]) -> Vec<f64> {
    rows.iter()
        .map(|row| {
            let total: f64 = row.iter().sum();
            if total == 0.0 {
                0.0
            } else {
                row.iter()
                    .enumerate()
                    .map(|(i, &value)| i as f64 * value)
                    .sum::<f64>()
                    / total
            }
        })
        .collect()
}

fn compare_rows(a: usize, b: usize, barycentres: &[f64]) -> Ordering {
    barycentres[a]
        .total_cmp(&barycentres[b])
        .then_with(|| a.cmp(&b))
}

fn search(
    rows: &[Vec<f64>],
    barycentres: &[f64],
    used: &mut [bool],
    order: &mut Vec<usize>,
    best: &mut Vec<usize>,
    best_score: &mut Option<f64>,
) {
    if order.len() == rows.len() {
        let score = unimodality_score(rows, order);
        let replace = best_score.is_none_or(|current| {
            score < current
                || (score == current
                    && order_key(order, barycentres) < order_key(best, barycentres))
        });
        if replace {
            *best = order.clone();
            *best_score = Some(score);
        }
        return;
    }

    let mut candidates: Vec<usize> = (0..rows.len()).filter(|&i| !used[i]).collect();
    candidates.sort_by(|&a, &b| compare_rows(a, b, barycentres));
    for candidate in candidates {
        used[candidate] = true;
        order.push(candidate);
        search(rows, barycentres, used, order, best, best_score);
        order.pop();
        used[candidate] = false;
    }
}

fn order_key(order: &[usize], barycentres: &[f64]) -> Vec<(u64, usize)> {
    order
        .iter()
        .map(|&i| (barycentres[i].to_bits(), i))
        .collect()
}

fn improve(rows: &[Vec<f64>], order: &mut [usize]) {
    let mut score = unimodality_score(rows, order);
    loop {
        let mut changed = false;
        for i in 0..order.len() - 1 {
            order.swap(i, i + 1);
            let candidate = unimodality_score(rows, order);
            if candidate < score {
                score = candidate;
                changed = true;
            } else {
                order.swap(i, i + 1);
            }
        }
        if !changed {
            break;
        }
    }
}

/// The score of an order: for each type, the least over peak positions of the decreases before
/// the peak plus the increases after it, summed over types. Linear in the number of rows for
/// each type: running totals of decreases from the left and increases from the right.
fn unimodality_score(rows: &[Vec<f64>], order: &[usize]) -> f64 {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut descents = vec![0.0; order.len()];
    let mut ascents = vec![0.0; order.len()];
    (0..columns)
        .map(|column| {
            let value = |position: usize| rows[order[position]].get(column).copied().unwrap_or(0.0);
            // descents[k]: decreases among the values up to position k.
            for k in 1..order.len() {
                descents[k] = descents[k - 1] + (value(k - 1) - value(k)).max(0.0);
            }
            // ascents[k]: increases among the values from position k on.
            if let Some(last) = ascents.last_mut() {
                *last = 0.0;
            }
            for k in (0..order.len().saturating_sub(1)).rev() {
                ascents[k] = ascents[k + 1] + (value(k + 1) - value(k)).max(0.0);
            }
            (0..order.len())
                .map(|peak| descents[peak] + ascents[peak])
                .fold(f64::INFINITY, f64::min)
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::{frequency_seriation, unimodality_score};

    /// The score computed naively: re-sum both sides for every peak.
    fn naive_score(rows: &[Vec<f64>], order: &[usize]) -> f64 {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        (0..columns)
            .map(|column| {
                let values: Vec<f64> = order
                    .iter()
                    .map(|&row| rows[row].get(column).copied().unwrap_or(0.0))
                    .collect();
                (0..values.len())
                    .map(|peak| {
                        let left: f64 = values[..=peak]
                            .windows(2)
                            .map(|pair| (pair[0] - pair[1]).max(0.0))
                            .sum();
                        let right: f64 = values[peak..]
                            .windows(2)
                            .map(|pair| (pair[1] - pair[0]).max(0.0))
                            .sum();
                        left + right
                    })
                    .fold(f64::INFINITY, f64::min)
            })
            .sum()
    }

    #[test]
    fn brute_force_finds_perfect_seriation() {
        // Hand-computed perfect seriation. Barycenters are 0.25, 1.333, 0 and 2.333. In the order
        // [2, 0, 1, 3] the columns read 4,3,0,0 / 0,1,2,0 / 0,0,1,2 / 0,0,0,1: each rises to
        // one peak and falls afterwards, so the score is zero. The reversal also scores zero
        // and loses the barycenter tie-break.
        let rows = vec![
            vec![3.0, 1.0, 0.0, 0.0],
            vec![0.0, 2.0, 1.0, 0.0],
            vec![4.0, 0.0, 0.0, 0.0],
            vec![0.0, 0.0, 2.0, 1.0],
        ];
        let order = frequency_seriation(&rows);
        assert_eq!(order, vec![2, 0, 1, 3]);
        assert_eq!(unimodality_score(&rows, &order), 0.0);
        // [2, 0, 3, 1] reads 4,3,0,0 / 0,1,0,2 / 0,0,2,1 / 0,0,1,0 down the columns; the second
        // column is the only one that is not unimodal: with its peak at position 1 the later
        // increase costs 2 (0 to 2), with its peak at position 3 the earlier decrease costs 1
        // (1 to 0), so its least is 1. The other columns score 0, for a total of 1.
        assert_eq!(unimodality_score(&rows, &[2, 0, 3, 1]), 1.0);
    }

    #[test]
    fn the_linear_score_agrees_with_the_first_version() {
        // Pseudo-random counts (a fixed generator), with ragged rows.
        let mut state = 12345u64;
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) % 7
        };
        for size in [2usize, 3, 5, 8, 13] {
            let rows: Vec<Vec<f64>> = (0..size)
                .map(|row| (0..4 + row % 2).map(|_| next() as f64).collect())
                .collect();
            let order: Vec<usize> = (0..size).rev().collect();
            assert_eq!(
                unimodality_score(&rows, &order),
                naive_score(&rows, &order),
                "size {size}"
            );
        }
        // Fractions can differ in the last bits (the right side is summed from the other end).
        let rows = vec![
            vec![0.1, 0.7],
            vec![0.3, 0.2],
            vec![0.25, 0.9],
            vec![0.05, 0.4],
        ];
        let order = [2, 0, 3, 1];
        assert!((unimodality_score(&rows, &order) - naive_score(&rows, &order)).abs() < 1e-12);
    }

    #[test]
    fn improving_swaps_repair_the_barycentre_order() {
        // Nine assemblages in a perfect order (every column rises to one peak and falls), a case
        // where sorting by barycenter alone is wrong: the
        // barycenters of rows 7 and 8 are 3.231 and 3.125, so the barycenter order is
        // [2, 0, 1, 3, 4, 5, 6, 8, 7]. Its column scores are 3, 3, 1, 0 and 3, a total of 10
        // (for example column 0 reads 3,0,0,4,6,6,4,0,0: with the peak at the 6s the only cost is
        // the early fall from 3 to 0). One adjacent swap of rows 8 and 7 gives
        // the original order, whose score is 0.
        let rows = vec![
            vec![0.0, 1.0, 0.0, 0.0, 0.0],
            vec![0.0, 3.0, 0.0, 0.0, 0.0],
            vec![3.0, 4.0, 0.0, 0.0, 0.0],
            vec![4.0, 5.0, 4.0, 0.0, 0.0],
            vec![6.0, 3.0, 4.0, 2.0, 0.0],
            vec![6.0, 0.0, 4.0, 2.0, 1.0],
            vec![4.0, 0.0, 4.0, 3.0, 9.0],
            vec![0.0, 0.0, 1.0, 8.0, 4.0],
            vec![0.0, 0.0, 0.0, 7.0, 1.0],
        ];
        assert_eq!(unimodality_score(&rows, &[2, 0, 1, 3, 4, 5, 6, 8, 7]), 10.0);
        let order = frequency_seriation(&rows);
        assert_eq!(order, (0..9).collect::<Vec<_>>());
        assert_eq!(unimodality_score(&rows, &order), 0.0);
        // These assemblages presented in another order give the same seriation, in terms of the
        // original rows (checked here for this presentation; the heuristic can stop at a local
        // optimum for others, such as the reversed presentation).
        let shuffled_ids = [5usize, 1, 8, 3, 0, 7, 2, 6, 4];
        let shuffled: Vec<Vec<f64>> = shuffled_ids.iter().map(|&i| rows[i].clone()).collect();
        let back: Vec<usize> = frequency_seriation(&shuffled)
            .into_iter()
            .map(|position| shuffled_ids[position])
            .collect();
        let forward: Vec<usize> = (0..9).collect();
        let reversed: Vec<usize> = (0..9).rev().collect();
        assert!(back == forward || back == reversed, "{back:?}");
    }

    #[test]
    fn heuristic_is_deterministic_for_large_inputs() {
        let rows: Vec<Vec<f64>> = (0..9)
            .map(|i| (0..9).map(|j| if i == j { 4.0 } else { 1.0 }).collect())
            .collect();
        let first = frequency_seriation(&rows);
        assert_eq!(first, frequency_seriation(&rows));
        assert_eq!(first, (0..9).collect::<Vec<_>>());
    }
}
