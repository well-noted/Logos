//! Common random numbers for comparing two parameter settings.
//!
//! Both settings are evaluated for each seed before the next seed is used. Pairing
//! observations this way removes variation caused by the random seed from the
//! difference between settings.

use serde::Serialize;

/// An error while forming paired observations.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum PairingError<E> {
    #[error("common-random-numbers comparison needs at least one seed")]
    EmptySeeds,
    #[error("the two settings produced different numbers of observations")]
    DifferentLengths,
    #[error("the observation for seed {seed} is not finite")]
    NonFinite { seed: i64 },
    #[error("the difference for seed {seed} is too large to represent")]
    DifferenceOverflow { seed: i64 },
    #[error("running a setting for seed {seed}: {source}")]
    Run { seed: i64, source: E },
}

/// The paired observations and their differences, in seed order.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedObservation {
    pub seed: i64,
    pub first: f64,
    pub second: f64,
    /// `first - second`.
    pub difference: f64,
}

/// A summary of a common-random-numbers comparison.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedReport {
    pub observations: Vec<PairedObservation>,
    pub differences: Vec<f64>,
    pub mean: f64,
    /// Sample standard deviation; `None` when there is only one pair.
    pub standard_deviation: Option<f64>,
    /// The two-sided 95% t-interval for the mean difference; `None` when there is only one
    /// pair, which cannot say how much the difference varies.
    pub t_interval: Option<(f64, f64)>,
    pub t_quantile: Option<f64>,
}

impl PairedReport {
    fn from_observations(observations: Vec<PairedObservation>) -> Self {
        let differences: Vec<f64> = observations.iter().map(|o| o.difference).collect();
        let n = differences.len();
        let mean = differences.iter().sum::<f64>() / n as f64;
        let standard_deviation = (n > 1).then(|| {
            (differences
                .iter()
                .map(|difference| (difference - mean).powi(2))
                .sum::<f64>()
                / (n - 1) as f64)
                .sqrt()
        });
        let t_quantile = (n > 1).then(|| t_quantile_95(n - 1));
        let t_interval = standard_deviation.zip(t_quantile).map(|(sd, t)| {
            let margin = t * sd / (n as f64).sqrt();
            (mean - margin, mean + margin)
        });
        PairedReport {
            observations,
            differences,
            mean,
            standard_deviation,
            t_interval,
            t_quantile,
        }
    }
}

fn paired<E>(seed: i64, first: f64, second: f64) -> Result<PairedObservation, PairingError<E>> {
    let difference = first - second;
    if !difference.is_finite() {
        return Err(PairingError::DifferenceOverflow { seed });
    }
    Ok(PairedObservation {
        seed,
        first,
        second,
        difference,
    })
}

/// Pairs two already-run settings over the same seed list.
pub fn from_values(
    seeds: &[i64],
    first: &[f64],
    second: &[f64],
) -> Result<PairedReport, PairingError<std::convert::Infallible>> {
    if seeds.is_empty() {
        return Err(PairingError::EmptySeeds);
    }
    if first.len() != seeds.len() || second.len() != seeds.len() {
        return Err(PairingError::DifferentLengths);
    }
    let observations = seeds
        .iter()
        .copied()
        .zip(first.iter().copied().zip(second.iter().copied()))
        .map(|(seed, (first, second))| {
            if !first.is_finite() {
                return Err(PairingError::NonFinite { seed });
            }
            if !second.is_finite() {
                return Err(PairingError::NonFinite { seed });
            }
            paired(seed, first, second)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(PairedReport::from_observations(observations))
}

/// Runs two parameter settings for every seed and summarizes their paired differences.
///
/// The first setting is evaluated before the second setting for each seed, so callers
/// can use this with a deterministic runner while keeping the seed pairing explicit.
pub fn run<S, E, F>(
    first_setting: &S,
    second_setting: &S,
    seeds: &[i64],
    mut evaluate: F,
) -> Result<PairedReport, PairingError<E>>
where
    F: FnMut(&S, i64) -> Result<f64, E>,
{
    if seeds.is_empty() {
        return Err(PairingError::EmptySeeds);
    }
    let mut observations = Vec::with_capacity(seeds.len());
    for &seed in seeds {
        let first =
            evaluate(first_setting, seed).map_err(|source| PairingError::Run { seed, source })?;
        let second =
            evaluate(second_setting, seed).map_err(|source| PairingError::Run { seed, source })?;
        if !first.is_finite() {
            return Err(PairingError::NonFinite { seed });
        }
        if !second.is_finite() {
            return Err(PairingError::NonFinite { seed });
        }
        observations.push(paired(seed, first, second)?);
    }
    Ok(PairedReport::from_observations(observations))
}

/// Two-sided 95% Student t critical values, rounded from the NIST table
/// (https://www.itl.nist.gov/div898/handbook/eda/section3/eda3672.htm; the rows for 50, 80,
/// 100 and 120 degrees of freedom are the same quantiles from a standard t table). A degrees
/// of freedom between two rows takes the row below it, whose critical value is larger, so the
/// interval is never too narrow; above 120 the 120 row (1.980) is used.
fn t_quantile_95(degrees_of_freedom: usize) -> f64 {
    const TABLE: &[(usize, f64)] = &[
        (1, 12.706),
        (2, 4.303),
        (3, 3.182),
        (4, 2.776),
        (5, 2.571),
        (6, 2.447),
        (7, 2.365),
        (8, 2.306),
        (9, 2.262),
        (10, 2.228),
        (11, 2.201),
        (12, 2.179),
        (13, 2.160),
        (14, 2.145),
        (15, 2.131),
        (16, 2.120),
        (17, 2.110),
        (18, 2.101),
        (19, 2.093),
        (20, 2.086),
        (21, 2.080),
        (22, 2.074),
        (23, 2.069),
        (24, 2.064),
        (25, 2.060),
        (26, 2.056),
        (27, 2.052),
        (28, 2.048),
        (29, 2.045),
        (30, 2.042),
        (40, 2.021),
        (50, 2.009),
        (60, 2.000),
        (80, 1.990),
        (100, 1.984),
        (120, 1.980),
    ];
    TABLE
        .iter()
        .rev()
        .find(|(df, _)| *df <= degrees_of_freedom)
        .map_or(TABLE[0].1, |(_, quantile)| *quantile)
}

#[cfg(test)]
mod tests {
    use super::{PairingError, from_values, run, t_quantile_95};

    #[test]
    fn reports_paired_differences_and_interval() {
        // Hand calculation: differences are 1, 2, 3, 4, 5; mean = 3, the squared deviations
        // sum to 4 + 1 + 0 + 1 + 4 = 10, so the sample variance is 10 / 4 = 2.5. The NIST
        // t table gives t(4) = 2.776, so the margin is 2.776 * sqrt(2.5) / sqrt(5) = 1.962937
        // and the interval is (1.037063, 4.962937).
        let report = from_values(
            &[11, 12, 13, 14, 15],
            &[2., 4., 6., 8., 10.],
            &[1., 2., 3., 4., 5.],
        )
        .unwrap();
        assert_eq!(report.differences, [1., 2., 3., 4., 5.]);
        assert_eq!(report.mean, 3.);
        assert!((report.standard_deviation.unwrap() - 2.5_f64.sqrt()).abs() < 1e-12);
        assert_eq!(report.t_quantile, Some(2.776));
        let (low, high) = report.t_interval.unwrap();
        assert!((low - 1.037063).abs() < 1e-5, "{low}");
        assert!((high - 4.962937).abs() < 1e-5, "{high}");
    }

    #[test]
    fn critical_values_never_come_from_a_larger_degrees_of_freedom() {
        // t(0.975, 35) is 2.030 and t(0.975, 45) is 2.014: each lookup must be at least the
        // true value, so it takes the row at 30 (2.042) and at 40 (2.021).
        assert_eq!(t_quantile_95(35), 2.042);
        assert_eq!(t_quantile_95(45), 2.021);
        assert_eq!(t_quantile_95(1), 12.706);
        assert_eq!(t_quantile_95(121), 1.980);
        assert_eq!(t_quantile_95(10_000), 1.980);
    }

    #[test]
    fn one_pair_has_no_interval() {
        let report = from_values(&[1], &[3.], &[1.]).unwrap();
        assert_eq!(report.mean, 2.);
        assert_eq!(report.standard_deviation, None);
        assert_eq!(report.t_interval, None);
        assert_eq!(report.t_quantile, None);
    }

    #[test]
    fn runner_uses_each_seed_for_both_settings() {
        let report = run(&2, &5, &[3, 7], |setting, seed| {
            Ok::<f64, ()>(*setting as f64 + seed as f64)
        })
        .unwrap();
        assert_eq!(report.differences, [-3., -3.]);
        assert_eq!(report.observations[0].seed, 3);
    }

    #[test]
    fn rejects_bad_pairs() {
        assert_eq!(from_values(&[], &[], &[]), Err(PairingError::EmptySeeds));
        assert_eq!(
            from_values(&[1], &[1.], &[]),
            Err(PairingError::DifferentLengths)
        );
        assert_eq!(
            from_values(&[1], &[f64::NAN], &[1.]),
            Err(PairingError::NonFinite { seed: 1 })
        );
    }

    #[test]
    fn rejects_overflow_and_non_finite_second_values() {
        assert_eq!(
            from_values(&[4], &[f64::MAX], &[-f64::MAX]),
            Err(PairingError::DifferenceOverflow { seed: 4 })
        );
        assert_eq!(
            from_values(&[2], &[1.], &[f64::INFINITY]),
            Err(PairingError::NonFinite { seed: 2 })
        );
    }

    #[test]
    fn runner_errors_name_the_seed() {
        let result = run(&1, &2, &[5, 6], |setting, seed| {
            if seed == 6 && *setting == 2 {
                Err("boom")
            } else {
                Ok(1.0)
            }
        });
        assert_eq!(
            result,
            Err(PairingError::Run {
                seed: 6,
                source: "boom"
            })
        );
    }
}
