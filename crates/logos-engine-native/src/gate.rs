//! The statistical gate: whether two samples of a value, one from NetLogo and one from
//! this engine, have the same distribution, by the two-sample Kolmogorov-Smirnov test with its
//! exact p-value. The conformance suite runs it on the recorded seeds (`tests/conformance.rs`)
//! and Compare engines runs it on a user's own experiment.
//!
//! The p-value is exact for two samples of the same size `n` and continuous distributions; with
//! ties, as counts have, it is conservative. Over 20 runs the test sees large differences only:
//! 20 seeds of 25 iterations were found to miss a change that moves a count
//! by little.

/// The gate's level: the chance that it fails when every distribution compared together is
/// the same is at most this (Bonferroni: each test's p-value is held to the level divided by
/// the number of tests).
pub const GATE_LEVEL: f64 = 0.01;

/// The exact p-value of the two-sample Kolmogorov-Smirnov statistic for two samples of `n`
/// values each, whose statistic is `k / n`: the chance of a statistic of `k / n` or more when
/// both come from one continuous distribution (Gnedenko and Korolyuk's formula, two-sided).
/// With ties, as counts have, it is conservative.
pub fn ks_p_value(n: usize, k: usize) -> f64 {
    if k == 0 {
        return 1.0;
    }
    let choose =
        |a: usize, b: usize| (0..b).fold(1.0f64, |c, i| c * (a - i) as f64 / (i + 1) as f64);
    let all = choose(2 * n, n);
    let sum: f64 = (1..=n / k)
        .map(|j| {
            let term = choose(2 * n, n - j * k) / all;
            if j % 2 == 1 { term } else { -term }
        })
        .sum();
    (2.0 * sum).clamp(0.0, 1.0)
}

/// The largest sample [`ks_p_value`] works out: beyond it the binomial coefficients are too
/// large for a double.
pub const MAX_SAMPLE: usize = 500;

/// Two samples compared: the Kolmogorov-Smirnov statistic (the largest distance between their
/// distribution functions) and its p-value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KsTest {
    /// The statistic as a count of values out of `n`.
    pub k: usize,
    pub n: usize,
    pub statistic: f64,
    pub p_value: f64,
}

/// The two-sample test of `a` against `b`, which must be of the same size (1 to
/// [`MAX_SAMPLE`]). Values are ordered with [`f64::total_cmp`], so a value that is not a number
/// (a failed run, say) counts as larger than every number and a sample with more of them
/// differs.
pub fn ks_test(a: &[f64], b: &[f64]) -> KsTest {
    assert_eq!(a.len(), b.len(), "the samples' sizes");
    let n = a.len();
    assert!(
        (1..=MAX_SAMPLE).contains(&n),
        "a sample of {n} values is outside 1 to {MAX_SAMPLE}"
    );
    let mut points: Vec<f64> = a.iter().chain(b).copied().collect();
    points.sort_by(f64::total_cmp);
    let below = |v: &[f64], x: f64| v.iter().filter(|y| y.total_cmp(&x).is_le()).count();
    let k = points
        .iter()
        .map(|&x| below(a, x).abs_diff(below(b, x)))
        .max()
        .unwrap_or(0);
    KsTest {
        k,
        n,
        statistic: k as f64 / n as f64,
        p_value: ks_p_value(n, k),
    }
}

/// Whether every value of both samples is the same, bit for bit: the gate leaves such a value
/// out, as it says nothing about the distributions.
pub fn all_the_same(a: &[f64], b: &[f64]) -> bool {
    let mut all = a.iter().chain(b);
    match all.next() {
        Some(first) => all.all(|x| x.to_bits() == first.to_bits()),
        None => true,
    }
}

/// The mean and the sample standard deviation (`n - 1`), for reports.
pub fn mean_sd(v: &[f64]) -> (f64, f64) {
    let n = v.len() as f64;
    let mean = v.iter().sum::<f64>() / n;
    let sd = (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
    (mean, sd)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The exact p-values of the Kolmogorov-Smirnov statistic, against values worked out by hand
    /// from the formula and against simple cases.
    #[test]
    fn ks_p_values_are_exact() {
        // All of one sample below all of the other: 2 / C(2n, n).
        assert!((ks_p_value(20, 20) - 2.0 / 137_846_528_820.0).abs() < 1e-20);
        assert_eq!(ks_p_value(20, 0), 1.0);
        // n = 2: D = 1/2 has p 1 (every arrangement but ties gives at least that), D = 1 has 1/3.
        assert!((ks_p_value(2, 1) - 1.0).abs() < 1e-12);
        assert!((ks_p_value(2, 2) - 1.0 / 3.0).abs() < 1e-12);
        // n = 20, D = 1/2: 2 (C(40, 10) - C(40, 0)) / C(40, 20).
        let p = 2.0 * (847_660_528.0 - 1.0) / 137_846_528_820.0;
        assert!((ks_p_value(20, 10) - p).abs() < 1e-12);
    }

    /// The statistic on samples whose distance is known: the same sample, one shifted past the
    /// other, interleaved values, and values that are not numbers.
    #[test]
    fn ks_statistics_of_known_samples() {
        let a: Vec<f64> = (0..20).map(f64::from).collect();
        let same = ks_test(&a, &a);
        assert_eq!((same.k, same.p_value), (0, 1.0));
        // Shifted by 10 of 20: the distribution functions are 10 values apart at most.
        let b: Vec<f64> = (10..30).map(f64::from).collect();
        let half = ks_test(&a, &b);
        assert_eq!((half.k, half.statistic), (10, 0.5));
        assert!((half.p_value - ks_p_value(20, 10)).abs() < 1e-15);
        // All of one above all of the other.
        let c: Vec<f64> = (100..120).map(f64::from).collect();
        let apart = ks_test(&a, &c);
        assert_eq!(apart.k, 20);
        assert!(apart.p_value < GATE_LEVEL / 100.0);
        // Interleaved: 0, 2, 4 ... against 1, 3, 5 ...: never more than one apart.
        let even: Vec<f64> = (0..20).map(|i| f64::from(2 * i)).collect();
        let odd: Vec<f64> = (0..20).map(|i| f64::from(2 * i + 1)).collect();
        assert_eq!(ks_test(&even, &odd).k, 1);
        // Three failed runs (not a number) in one sample only.
        let mut failed = a.clone();
        failed[..3].fill(f64::NAN);
        assert_eq!(ks_test(&a, &failed).k, 3);
    }

    #[test]
    fn constant_samples_and_summaries() {
        assert!(all_the_same(&[2.0, 2.0], &[2.0, 2.0]));
        assert!(!all_the_same(&[2.0, 2.0], &[2.0, 3.0]));
        // Bit for bit: 0 and -0 differ.
        assert!(!all_the_same(&[0.0], &[-0.0]));
        let (mean, sd) = mean_sd(&[1.0, 2.0, 3.0]);
        assert_eq!((mean, sd), (2.0, 1.0));
    }

    #[test]
    fn the_largest_sample_has_a_p_value() {
        let p = ks_p_value(MAX_SAMPLE, 1);
        assert!(p.is_finite() && p > 0.99, "{p}");
        let p = ks_p_value(MAX_SAMPLE, MAX_SAMPLE);
        assert!(p.is_finite() && p >= 0.0, "{p}");
    }
}
