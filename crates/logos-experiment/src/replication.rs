//! Adaptive replication based on the 95% confidence interval for a run's mean.

/// The result of an adaptive replication.
#[derive(Debug, Clone, PartialEq)]
pub struct AdaptiveReplicates {
    /// Outputs in the order in which their seeds were requested.
    pub outputs: Vec<f64>,
    pub mean: f64,
    /// The two-sided 95% confidence interval's half-width.
    pub half_width: f64,
    /// Whether the target was reached before the replicate cap.
    pub reached_target: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplicationError {
    /// The requested half-width must be finite and positive.
    InvalidTarget,
    /// At least two replicates are needed to estimate a confidence interval, and the
    /// minimum must be between two and the cap.
    InvalidCap,
    /// The half-width could not be computed (an output so large that its variance overflows).
    NumericOverflow,
    /// A run returned a non-finite output.
    NonFiniteOutput,
}

impl std::fmt::Display for ReplicationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidTarget => f.write_str("the confidence interval target must be positive"),
            Self::InvalidCap => f.write_str(
                "the replicate cap must be at least two, and the minimum between two and the cap",
            ),
            Self::NumericOverflow => f.write_str("the confidence interval could not be computed"),
            Self::NonFiniteOutput => f.write_str("a run returned a non-finite output"),
        }
    }
}

impl std::error::Error for ReplicationError {}

/// Runs seeds `0, 1, 2, ...` in order until the 95% confidence interval half-width is
/// strictly below `target_half_width`, or `max_replicates` outputs have been collected.
/// The target is not tested before `min_replicates` outputs exist: an interval from two or
/// three runs of an integer-valued output can have zero width by chance, so a sequential
/// procedure starts from a modest first sample (Law and Kelton, *Simulation Modeling and
/// Analysis*, sequential procedure for a fixed-width interval).
///
/// The closure owns all model execution and state. This function only accumulates its
/// numeric outputs, so it is deterministic for a deterministic closure.
pub fn adaptive_replicates<F>(
    target_half_width: f64,
    min_replicates: usize,
    max_replicates: usize,
    mut run: F,
) -> Result<AdaptiveReplicates, ReplicationError>
where
    F: FnMut(u64) -> f64,
{
    if !target_half_width.is_finite() || target_half_width <= 0.0 {
        return Err(ReplicationError::InvalidTarget);
    }
    if max_replicates < 2 || min_replicates < 2 || min_replicates > max_replicates {
        return Err(ReplicationError::InvalidCap);
    }

    // Not `with_capacity(max_replicates)`: a cap of `usize::MAX` means "no cap" and must not
    // try to allocate that much.
    let mut outputs = Vec::new();
    let mut mean = 0.0;
    let mut sum_squared_deviations = 0.0;
    let mut half_width = f64::INFINITY;
    let mut reached_target = false;

    for seed in 0..max_replicates {
        let output = run(seed as u64);
        if !output.is_finite() {
            return Err(ReplicationError::NonFiniteOutput);
        }
        outputs.push(output);

        let n = outputs.len() as f64;
        let delta = output - mean;
        mean += delta / n;
        sum_squared_deviations += delta * (output - mean);
        if outputs.len() >= 2 {
            let standard_error = (sum_squared_deviations / (n - 1.0) / n).sqrt();
            half_width = student_t_975(outputs.len() - 1) * standard_error;
            if !half_width.is_finite() {
                return Err(ReplicationError::NumericOverflow);
            }
            if outputs.len() >= min_replicates && half_width < target_half_width {
                reached_target = true;
                break;
            }
        }
    }

    Ok(AdaptiveReplicates {
        outputs,
        mean,
        half_width,
        reached_target,
    })
}

/// The half-width of the 95% confidence interval of the mean of `outputs`: the same
/// arithmetic `adaptive_replicates` stops on. Needs at least two finite outputs.
pub fn half_width(outputs: &[f64]) -> Result<f64, ReplicationError> {
    if outputs.len() < 2 {
        return Err(ReplicationError::InvalidCap);
    }
    let (mut mean, mut sum_squared_deviations) = (0.0, 0.0);
    for (i, &output) in outputs.iter().enumerate() {
        if !output.is_finite() {
            return Err(ReplicationError::NonFiniteOutput);
        }
        let n = (i + 1) as f64;
        let delta = output - mean;
        mean += delta / n;
        sum_squared_deviations += delta * (output - mean);
    }
    let n = outputs.len() as f64;
    let half = student_t_975(outputs.len() - 1) * (sum_squared_deviations / (n - 1.0) / n).sqrt();
    if half.is_finite() {
        Ok(half)
    } else {
        Err(ReplicationError::NumericOverflow)
    }
}

// 95% two-sided Student-t critical values for 1--30 degrees of freedom: NIST/SEMATECH
// e-Handbook of Statistical Methods, section 1.3.6.7.2 (for example, df=1 is 12.706 and
// df=2 is 4.303).
fn student_t_975(degrees_of_freedom: usize) -> f64 {
    const TABLE: [f64; 30] = [
        12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228, 2.201, 2.179, 2.160,
        2.145, 2.131, 2.120, 2.110, 2.101, 2.093, 2.086, 2.080, 2.074, 2.069, 2.064, 2.060, 2.056,
        2.052, 2.048, 2.045, 2.042,
    ];
    if let Some(value) = degrees_of_freedom.checked_sub(1).and_then(|i| TABLE.get(i)) {
        return *value;
    }
    // Above 30: the first two correction terms of the expansion of the t quantile about the
    // normal quantile z (Abramowitz and Stegun 26.7.5). The omitted term is about 1e-4 at
    // df = 31 and under 2e-5 by df = 60, which is adequate for a stopping rule.
    let df = degrees_of_freedom as f64;
    let z: f64 = 1.959_963_984_540_054;
    z + (z.powi(3) + z) / (4.0 * df)
        + (5.0 * z.powi(5) + 16.0 * z.powi(3) + 3.0 * z) / (96.0 * df * df)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_when_the_target_is_reached() {
        let mut seeds = Vec::new();
        let result = adaptive_replicates(1.0, 2, 10, |seed| {
            seeds.push(seed);
            1.0
        })
        .unwrap();
        assert_eq!(result.outputs, [1.0, 1.0]);
        assert_eq!(result.mean, 1.0);
        assert_eq!(result.half_width, 0.0);
        assert!(result.reached_target);
        assert_eq!(seeds, [0, 1]);
    }

    #[test]
    fn reaches_the_cap_when_variance_stays_high() {
        let result = adaptive_replicates(0.001, 2, 3, |seed| seed as f64).unwrap();
        assert_eq!(result.outputs, [0.0, 1.0, 2.0]);
        assert!(!result.reached_target);
        assert!((result.mean - 1.0).abs() < f64::EPSILON);
        assert!((result.half_width - (4.303 / 3.0_f64.sqrt())).abs() < 0.001);
    }

    #[test]
    fn rejects_invalid_inputs_and_outputs() {
        assert_eq!(
            adaptive_replicates(0.0, 2, 2, |_| 1.0),
            Err(ReplicationError::InvalidTarget)
        );
        assert_eq!(
            adaptive_replicates(1.0, 2, 1, |_| 1.0),
            Err(ReplicationError::InvalidCap)
        );
        assert_eq!(
            adaptive_replicates(1.0, 1, 5, |_| 1.0),
            Err(ReplicationError::InvalidCap)
        );
        assert_eq!(
            adaptive_replicates(1.0, 6, 5, |_| 1.0),
            Err(ReplicationError::InvalidCap)
        );
        assert_eq!(
            adaptive_replicates(1.0, 2, 2, |_| f64::NAN),
            Err(ReplicationError::NonFiniteOutput)
        );
    }

    #[test]
    fn the_minimum_sample_is_run_before_the_target_is_tested() {
        // Constant output has half-width 0 from the second run, but ten runs are required.
        let result = adaptive_replicates(1.0, 10, 20, |_| 4.0).unwrap();
        assert_eq!(result.outputs.len(), 10);
        assert!(result.reached_target);
    }

    #[test]
    fn stops_midway_on_a_hand_computed_interval() {
        // Outputs 10, 12, 10, 12, ... have a sample variance of 4/3 at n = 4 (mean 11, squared
        // deviations 1 + 1 + 1 + 1 = 4, over n - 1 = 3), so the standard error is
        // sqrt((4/3) / 4) = 0.57735 and the half-width is t(3) * 0.57735 = 3.182 * 0.57735 =
        // 1.8372 (t from NIST/SEMATECH 1.3.6.7.2). That is below 2.0 and above 1.0.
        let result =
            adaptive_replicates(2.0, 2, 50, |seed| 10.0 + 2.0 * (seed % 2) as f64).unwrap();
        // n = 2: half-width 12.706 * 1 = 12.7; n = 3: 4.303 * 0.6667 = 2.869, still above 2.
        assert_eq!(result.outputs.len(), 4);
        assert!(result.reached_target);
        assert!(
            (result.half_width - 1.8372).abs() < 1e-3,
            "{}",
            result.half_width
        );
        let tighter =
            adaptive_replicates(1.0, 2, 50, |seed| 10.0 + 2.0 * (seed % 2) as f64).unwrap();
        assert!(tighter.outputs.len() > 4);
    }

    #[test]
    fn half_width_is_what_the_stopping_rule_uses() {
        let outputs: Vec<f64> = (0..4).map(|s| 10.0 + 2.0 * (s % 2) as f64).collect();
        let by_rule = adaptive_replicates(2.0, 2, 50, |seed| 10.0 + 2.0 * (seed % 2) as f64)
            .unwrap()
            .half_width;
        assert_eq!(half_width(&outputs), Ok(by_rule));
        assert_eq!(half_width(&[1.0]), Err(ReplicationError::InvalidCap));
        assert_eq!(
            half_width(&[1.0, f64::NAN]),
            Err(ReplicationError::NonFiniteOutput)
        );
    }

    #[test]
    fn a_cap_of_usize_max_does_not_allocate_it() {
        let result = adaptive_replicates(1.0, 2, usize::MAX, |_| 1.0).unwrap();
        assert_eq!(result.outputs.len(), 2);
    }

    #[test]
    fn variance_overflow_is_an_error() {
        let result =
            adaptive_replicates(1.0, 2, 5, |seed| if seed == 0 { 1.0e200 } else { -1.0e200 });
        assert_eq!(result, Err(ReplicationError::NumericOverflow));
    }

    #[test]
    fn critical_values_match_the_published_table() {
        // NIST/SEMATECH 1.3.6.7.2 (or R qt(0.975, df)): exact quantiles to four places.
        assert_eq!(student_t_975(1), 12.706);
        assert_eq!(student_t_975(10), 2.228);
        assert_eq!(student_t_975(30), 2.042);
        for (df, exact) in [(31, 2.0395), (60, 2.0003), (120, 1.9799), (10_000, 1.9602)] {
            assert!(
                (student_t_975(df) - exact).abs() < 1e-4,
                "df {df}: {}",
                student_t_975(df)
            );
        }
    }
}
