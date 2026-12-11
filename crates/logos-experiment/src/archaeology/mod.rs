//! Archaeological assemblage similarity measures.
//!
//! The Brainerd-Robinson coefficient: Robinson, W. S. (1951), "A Method for Chronologically
//! Ordering Archaeological Deposits", *American Antiquity* 16(4): 293-301, with Brainerd, G. W.
//! (1951), "The Place of Chronological Ordering in Archaeological Analysis", *American
//! Antiquity* 16(4): 301-313.

pub mod network;
pub mod sum_calibration;

/// Panics unless every count is finite and non-negative.
fn check_counts(counts: &[f64]) {
    assert!(
        counts.iter().all(|c| c.is_finite() && *c >= 0.0),
        "counts must be finite and non-negative"
    );
}

/// Converts counts for one assemblage into percentages, or `None` for an assemblage with no
/// recorded artifacts, which has no profile.
///
/// Panics if a count is negative or not finite.
pub fn percentage_profile(counts: &[f64]) -> Option<Vec<f64>> {
    check_counts(counts);
    let total: f64 = counts.iter().sum();
    (total > 0.0).then(|| counts.iter().map(|count| count * 100.0 / total).collect())
}

/// Calculates the Brainerd-Robinson coefficient for two assemblages.
///
/// Inputs are counts in the same artifact-type order. The coefficient is
/// `200 - sum(abs(profile_a - profile_b))`, and ranges from 0 (no type in common) to 200
/// (identical percentages). An assemblage with no artifacts has no percentage profile, so the
/// coefficient with it is `NaN`, not a score: a seriation or clustering that reads it must
/// leave that assemblage out.
///
/// Panics if the lengths differ or a count is negative or not finite.
pub fn brainerd_robinson(a: &[f64], b: &[f64]) -> f64 {
    assert_eq!(
        a.len(),
        b.len(),
        "assemblages must have the same number of artifact types"
    );
    let (Some(a), Some(b)) = (percentage_profile(a), percentage_profile(b)) else {
        return f64::NAN;
    };
    200.0
        - a.iter()
            .zip(b.iter())
            .map(|(a, b)| (a - b).abs())
            .sum::<f64>()
}

/// Calculates the pairwise Brainerd-Robinson coefficients for assemblage rows.
///
/// Each row contains counts for the same artifact types. The row and column of an empty
/// assemblage, including its diagonal entry, are `NaN`.
pub fn brainerd_robinson_matrix(assemblages: &[Vec<f64>]) -> Vec<Vec<f64>> {
    if let Some(first) = assemblages.first() {
        assert!(
            assemblages.iter().all(|row| row.len() == first.len()),
            "assemblages must have the same number of artifact types"
        );
    }
    assemblages
        .iter()
        .map(|a| {
            assemblages
                .iter()
                .map(|b| brainerd_robinson(a, b))
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_types_by_hand() {
        // Profiles [60, 40] and [50, 50] already sum to 100: BR = 200 - (10 + 10) = 180.
        assert_eq!(brainerd_robinson(&[60.0, 40.0], &[50.0, 50.0]), 180.0);
    }

    #[test]
    fn three_types_with_unequal_totals_by_hand() {
        // Hand-computed (Robinson 1951's definition). [1, 2, 7] has total 10, so 10, 20, 70
        // percent; [12, 6, 2] has total 20, so 60, 30, 10 percent. The differences are
        // 50 + 10 + 60 = 120, so BR = 80. Scaling a row's counts changes nothing.
        assert_eq!(brainerd_robinson(&[1.0, 2.0, 7.0], &[12.0, 6.0, 2.0]), 80.0);
        assert_eq!(brainerd_robinson(&[1.0, 2.0, 7.0], &[6.0, 3.0, 1.0]), 80.0);
        assert_eq!(
            brainerd_robinson(&[10.0, 20.0, 70.0], &[6.0, 3.0, 1.0]),
            80.0
        );
    }

    #[test]
    fn the_bounds_are_zero_and_two_hundred() {
        // Disjoint types: 100 + 100 = 200 apart, so 0. Identical percentages: 200.
        assert_eq!(brainerd_robinson(&[1.0, 0.0], &[0.0, 1.0]), 0.0);
        assert_eq!(brainerd_robinson(&[5.0, 15.0], &[1.0, 3.0]), 200.0);
    }

    #[test]
    fn counts_are_converted_to_percentages() {
        assert_eq!(percentage_profile(&[3.0, 1.0]), Some(vec![75.0, 25.0]));
        assert_eq!(brainerd_robinson(&[3.0, 1.0], &[1.0, 1.0]), 150.0);
    }

    #[test]
    fn an_empty_assemblage_has_no_profile_and_no_score() {
        assert_eq!(percentage_profile(&[]), None);
        assert_eq!(percentage_profile(&[0.0, 0.0]), None);
        assert!(brainerd_robinson(&[0.0, 0.0], &[0.0, 0.0]).is_nan());
        assert!(brainerd_robinson(&[0.0, 0.0], &[3.0, 1.0]).is_nan());
        assert!(brainerd_robinson(&[], &[]).is_nan());
    }

    #[test]
    fn matrix_is_symmetric_with_200_diagonal_except_for_empty_rows() {
        let matrix = brainerd_robinson_matrix(&[vec![3.0, 1.0], vec![1.0, 1.0], vec![0.0, 0.0]]);
        assert_eq!(matrix.len(), 3);
        for (i, row) in matrix.iter().enumerate() {
            for (j, value) in row.iter().enumerate() {
                if i == 2 || j == 2 {
                    // The empty assemblage: its row, its column and its diagonal.
                    assert!(value.is_nan(), "({i}, {j})");
                } else {
                    assert_eq!(*value, matrix[j][i]);
                }
            }
            if i != 2 {
                assert_eq!(row[i], 200.0);
            }
        }
        // 75/25 against 50/50: 25 + 25 = 50, so 150.
        assert_eq!(matrix[0][1], 150.0);
        assert!(brainerd_robinson_matrix(&[]).is_empty());
    }

    #[test]
    #[should_panic(expected = "same number of artifact types")]
    fn mismatched_lengths_panic() {
        brainerd_robinson(&[1.0, 2.0], &[1.0]);
    }

    #[test]
    #[should_panic(expected = "finite and non-negative")]
    fn negative_counts_panic() {
        brainerd_robinson(&[1.0, -2.0], &[1.0, 1.0]);
    }

    #[test]
    #[should_panic(expected = "finite and non-negative")]
    fn non_finite_counts_panic() {
        percentage_profile(&[1.0, f64::NAN]);
    }
}
