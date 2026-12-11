//! Inequality measures over non-negative values: Gini coefficient, Lorenz curve, a bootstrap
//! interval for the Gini, and Theil's T index with its between/within group decomposition.
//!
//! Each function takes the values as a slice and checks them first: an empty slice, a value that
//! is not finite, or a negative value is an error with a message, not a number. The bootstrap
//! draws from the same seeded generator (`crate::design::Rng`) as the experiment designs, so a
//! seed gives the same interval every time. The pages for users are
//! `docs/inequality-statistics.md` and `docs/theil-index.md`.

use crate::design::Rng;

/// A percentile-bootstrap confidence interval for the Gini coefficient.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BootstrapResult {
    pub estimate: f64,
    pub lower: f64,
    pub upper: f64,
}

fn checked_values(values: &[f64]) -> Result<(), String> {
    if values.is_empty() {
        return Err("inequality statistics need at least one value".into());
    }
    if values.iter().any(|value| !value.is_finite()) {
        return Err("inequality statistics need finite values".into());
    }
    if values.iter().any(|value| *value < 0.0) {
        return Err("inequality statistics do not accept negative values".into());
    }
    Ok(())
}

/// Computes the Gini coefficient of non-negative values.
pub fn gini(values: &[f64]) -> Result<f64, String> {
    checked_values(values)?;
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let total: f64 = sorted.iter().sum();
    if !total.is_finite() {
        return Err("inequality statistics overflowed".into());
    }
    if total == 0.0 || sorted[0] == sorted[sorted.len() - 1] {
        // An all-zero or all-equal population has no inequality; returning zero here keeps
        // the contract exact where separately rounded sums would leave an ulp of error.
        return Ok(0.0);
    }
    let weighted: f64 = sorted
        .iter()
        .enumerate()
        .map(|(index, value)| (index as f64 + 1.0) * value)
        .sum();
    let n = sorted.len() as f64;
    // The uncorrected (population) Gini; one holder of everything gives (n - 1) / n.
    Ok(((2.0 * weighted) / (n * total) - (n + 1.0) / n).clamp(0.0, (n - 1.0) / n))
}

/// Returns `(population share, value share)` points for the Lorenz curve.
///
/// The returned curve starts at `(0, 0)` and ends at `(1, 1)` when the total
/// is positive. For an all-zero population, every value share is zero.
pub fn lorenz(values: &[f64]) -> Result<Vec<(f64, f64)>, String> {
    checked_values(values)?;
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let total: f64 = sorted.iter().sum();
    if !total.is_finite() {
        return Err("inequality statistics overflowed".into());
    }
    let n = sorted.len() as f64;
    let mut cumulative = 0.0;
    let mut curve = Vec::with_capacity(sorted.len() + 1);
    curve.push((0.0, 0.0));
    for (index, value) in sorted.into_iter().enumerate() {
        cumulative += value;
        let share = if total == 0.0 {
            0.0
        } else {
            cumulative / total
        };
        curve.push(((index as f64 + 1.0) / n, share));
    }
    Ok(curve)
}

/// Computes a percentile-bootstrap confidence interval for the Gini coefficient.
pub fn percentile_bootstrap(
    values: &[f64],
    replications: usize,
    confidence: f64,
    seed: u64,
) -> Result<BootstrapResult, String> {
    checked_values(values)?;
    if replications == 0 {
        return Err("the bootstrap needs at least one replication".into());
    }
    if !(0.0 < confidence && confidence < 1.0) {
        return Err("bootstrap confidence must be between 0 and 1".into());
    }

    let estimate = gini(values)?;
    let mut rng = Rng::new(seed);
    let mut estimates = Vec::with_capacity(replications);
    let mut sample = Vec::with_capacity(values.len());
    for _ in 0..replications {
        sample.clear();
        for _ in values {
            sample.push(values[rng.usize_below(values.len())]);
        }
        estimates.push(gini(&sample)?);
    }
    estimates.sort_by(f64::total_cmp);
    let alpha = (1.0 - confidence) / 2.0;
    let lower = percentile(&estimates, alpha);
    let upper = percentile(&estimates, 1.0 - alpha);
    Ok(BootstrapResult {
        estimate,
        lower,
        upper,
    })
}

/// Theil's T index of non-negative values, `(1/N) sum (x / mu) ln(x / mu)` with `mu` the mean and
/// `0 ln 0 = 0` (natural logarithm; Theil 1967, *Economics and Information Theory*). It is zero
/// when all values are equal. A mean of zero is an error.
pub fn theil_index(values: &[f64]) -> Result<f64, String> {
    checked_values(values)?;
    let total: f64 = values.iter().sum();
    if !total.is_finite() {
        return Err("inequality statistics overflowed".into());
    }
    if total == 0.0 {
        return Err("the Theil index is undefined when the mean is zero".into());
    }
    let n = values.len() as f64;
    let mean = total / n;
    Ok(values
        .iter()
        .filter(|&&value| value > 0.0)
        .map(|&value| (value / mean) * (value / mean).ln())
        .sum::<f64>()
        / n)
}

/// Theil's T index split into `(between, within)` groups (Theil 1967; Shorrocks 1980,
/// *Econometrica* 48): `between = sum_g (Y_g / Y) ln(mu_g / mu)` and
/// `within = sum_g (Y_g / Y) T_g = sum_i (x_i / Y) ln(x_i / mu_g)`, so that
/// `between + within = T`. `groups[i]` is the group of `values[i]`; the lists must be the same
/// length. A group whose total is zero contributes nothing.
pub fn theil_decomposition(values: &[f64], groups: &[usize]) -> Result<(f64, f64), String> {
    checked_values(values)?;
    if values.len() != groups.len() {
        return Err("values and groups must be the same length".into());
    }
    let total: f64 = values.iter().sum();
    if !total.is_finite() {
        return Err("inequality statistics overflowed".into());
    }
    if total == 0.0 {
        return Err("the Theil index is undefined when the mean is zero".into());
    }
    let mean = total / values.len() as f64;
    let mut by_group: std::collections::BTreeMap<usize, Vec<f64>> = Default::default();
    for (&value, &group) in values.iter().zip(groups) {
        by_group.entry(group).or_default().push(value);
    }
    let (mut between, mut within) = (0.0, 0.0);
    for members in by_group.values() {
        let group_total: f64 = members.iter().sum();
        if group_total == 0.0 {
            continue;
        }
        let group_mean = group_total / members.len() as f64;
        between += (group_total / total) * (group_mean / mean).ln();
        within += members
            .iter()
            .filter(|&&value| value > 0.0)
            .map(|&value| (value / total) * (value / group_mean).ln())
            .sum::<f64>();
    }
    Ok((between, within))
}

/// Linear-interpolation percentile on position `(N - 1) p` (Hyndman and Fan 1996, type 7).
fn percentile(sorted: &[f64], probability: f64) -> f64 {
    let position = probability * (sorted.len() - 1) as f64;
    let lower = position.floor() as usize;
    let upper = position.ceil() as usize;
    if lower == upper {
        sorted[lower]
    } else {
        sorted[lower] + (sorted[upper] - sorted[lower]) * (position - lower as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::{gini, lorenz, percentile, percentile_bootstrap, theil_decomposition, theil_index};

    #[test]
    fn gini_matches_the_hand_computed_four_person_example() {
        // Hand-computed from the sorted-data form (Damgaard and Weiner 2000): for [1, 2, 3, 4], the weighted sum is 30,
        // so 2*30/(4*10) - 5/4 = 0.25.
        assert_eq!(gini(&[1.0, 2.0, 3.0, 4.0]).unwrap(), 0.25);
        assert_eq!(gini(&[7.0, 7.0, 7.0]).unwrap(), 0.0);
        assert!((gini(&[0.0, 0.0, 1.0]).unwrap() - 2.0 / 3.0).abs() < 1e-15);
    }

    #[test]
    fn lorenz_matches_the_hand_computed_four_person_curve() {
        // Hand-computed from Lorenz (1905): sorted [1, 2, 3, 4] has cumulative shares
        // [0, 0.1, 0.3, 0.6, 1.0] at population shares [0, .25, .5, .75, 1].
        assert_eq!(
            lorenz(&[4.0, 1.0, 3.0, 2.0]).unwrap(),
            vec![(0.0, 0.0), (0.25, 0.1), (0.5, 0.3), (0.75, 0.6), (1.0, 1.0)]
        );
    }

    #[test]
    fn all_equal_values_give_exactly_zero() {
        // Ten copies of 0.1 do not sum to exactly 1.0 in floating point.
        assert_eq!(gini(&[0.1; 10]).unwrap(), 0.0);
    }

    #[test]
    fn one_holder_of_four_gives_three_quarters() {
        // (n - 1) / n for n = 4: 2*4*8/(4*8) - 5/4 = 0.75.
        assert_eq!(gini(&[0.0, 0.0, 0.0, 8.0]).unwrap(), 0.75);
    }

    #[test]
    fn percentile_interpolates_linearly_type_7() {
        // Hyndman and Fan (1996) type 7: position (N - 1) p. For [0, 1, 2, 3, 4],
        // p = 0.1 sits at position 0.4 (value 0.4) and p = 0.975 at 3.9 (value 3.9).
        let sorted = [0.0, 1.0, 2.0, 3.0, 4.0];
        assert!((percentile(&sorted, 0.1) - 0.4).abs() < 1e-12);
        assert!((percentile(&sorted, 0.975) - 3.9).abs() < 1e-12);
        assert_eq!(percentile(&sorted, 0.5), 2.0);
        assert_eq!(percentile(&[5.0], 0.3), 5.0);
    }

    #[test]
    fn bootstrap_of_a_constant_population_is_all_zero() {
        // Every resample of a constant population has Gini 0.
        let r = percentile_bootstrap(&[5.0; 4], 50, 0.95, 1).unwrap();
        assert_eq!((r.estimate, r.lower, r.upper), (0.0, 0.0, 0.0));
        // One value: n = 1 always gives 0.
        let one = percentile_bootstrap(&[3.0], 10, 0.9, 1).unwrap();
        assert_eq!((one.estimate, one.lower, one.upper), (0.0, 0.0, 0.0));
    }

    #[test]
    fn bootstrap_is_seeded_and_has_the_original_estimate() {
        let a = percentile_bootstrap(&[1.0, 2.0, 3.0, 4.0], 100, 0.95, 42).unwrap();
        let b = percentile_bootstrap(&[1.0, 2.0, 3.0, 4.0], 100, 0.95, 42).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.estimate, 0.25);
        let c = percentile_bootstrap(&[1.0, 2.0, 3.0, 4.0], 100, 0.95, 43).unwrap();
        assert_ne!((a.lower, a.upper), (c.lower, c.upper));
    }

    #[test]
    fn invalid_and_negative_values_are_rejected() {
        assert!(gini(&[]).is_err());
        assert!(gini(&[1.0, -1.0]).is_err());
        assert!(lorenz(&[f64::NAN]).is_err());
        assert!(gini(&[f64::INFINITY]).is_err());
        assert!(gini(&[f64::MAX, f64::MAX]).is_err());
        assert!(percentile_bootstrap(&[1.0], 5, 0.0, 1).is_err());
        assert!(percentile_bootstrap(&[1.0], 0, 0.95, 1).is_err());
        assert!(percentile_bootstrap(&[1.0], 1, 1.0, 1).is_err());
    }

    #[test]
    fn theil_index_matches_hand_values() {
        // Theil (1967). For [1, 2, 3, 4], mu = 2.5 and the terms (x/mu) ln(x/mu) are
        // 0.4 ln 0.4 = -0.366516, 0.8 ln 0.8 = -0.178515, 1.2 ln 1.2 = 0.218786 and
        // 1.6 ln 1.6 = 0.752006; their sum 0.425761 over 4 is 0.106440.
        assert!((theil_index(&[1.0, 2.0, 3.0, 4.0]).unwrap() - 0.106440135286223).abs() < 1e-12);
        // Equal values, a single value, and a zero value (0 ln 0 = 0): one holder of everything
        // among n has ln n.
        assert_eq!(theil_index(&[5.0, 5.0, 5.0]).unwrap(), 0.0);
        assert_eq!(theil_index(&[3.0]).unwrap(), 0.0);
        assert!((theil_index(&[0.0, 0.0, 0.0, 8.0]).unwrap() - 4.0_f64.ln()).abs() < 1e-12);
    }

    #[test]
    fn theil_decomposition_adds_up_by_hand() {
        // [1, 3, 2, 6] in groups {1, 3} and {2, 6}: Y = 12, mu = 3, group means 2 and 4.
        // between = (4/12) ln(2/3) + (8/12) ln(4/3) = 0.056633
        // within = (1/12) ln(1/2) + (3/12) ln(3/2) + (2/12) ln(2/4) + (6/12) ln(6/4) = 0.130812
        // T = (1/4) [(1/3) ln(1/3) + 1 ln 1 + (2/3) ln(2/3) + 2 ln 2] = 0.187445
        // (the within term of Shorrocks 1980, with the shares x_i / Y).
        let (between, within) = theil_decomposition(&[1.0, 3.0, 2.0, 6.0], &[0, 0, 1, 1]).unwrap();
        assert!((between - 0.056633012265).abs() < 1e-11, "{between}");
        assert!((within - 0.130812035941).abs() < 1e-11, "{within}");
        let whole = theil_index(&[1.0, 3.0, 2.0, 6.0]).unwrap();
        assert!((whole - 0.187445048206).abs() < 1e-11);
        assert!((between + within - whole).abs() < 1e-12);
        // Groups that are internally equal have no within term: [1, 1, 3, 3] has between
        // (1/4) ln(1/2) + (3/4) ln(3/2) = 0.130812, which is the whole index.
        let (between, within) = theil_decomposition(&[1.0, 1.0, 3.0, 3.0], &[7, 7, 9, 9]).unwrap();
        assert!((between - 0.130812035941).abs() < 1e-11);
        assert_eq!(within, 0.0);
        // A group of zeros adds nothing.
        let (between, within) = theil_decomposition(&[0.0, 0.0, 2.0, 2.0], &[0, 0, 1, 1]).unwrap();
        assert!((between - 2.0_f64.ln()).abs() < 1e-12);
        assert_eq!(within, 0.0);
    }

    #[test]
    fn theil_errors() {
        assert!(theil_index(&[]).is_err());
        assert!(theil_index(&[1.0, -1.0]).is_err());
        assert!(theil_index(&[0.0, 0.0]).is_err());
        assert!(theil_index(&[1.0, f64::NAN]).is_err());
        assert!(theil_decomposition(&[1.0, 2.0], &[0]).is_err());
        assert!(theil_decomposition(&[0.0, 0.0], &[0, 1]).is_err());
        assert!(theil_decomposition(&[], &[]).is_err());
    }
}
