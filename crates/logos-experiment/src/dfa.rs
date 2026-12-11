//! Scaling analysis of a time series: the detrended fluctuation analysis exponent (`dfa_alpha`)
//! and the log-log slope of the periodogram (`power_spectrum_slope`).
//!
//! `dfa_alpha` removes the mean, integrates the series into a profile, cuts it into boxes of
//! log-spaced sizes, removes a straight line from each box, and fits the log of the mean
//! fluctuation against the log of the box size; the slope is the exponent. `power_spectrum_slope`
//! fits the log of the periodogram against the log of the frequency over a range of frequencies.
//! Both return the points they fit, so a caller can draw the fit, and `None` when the series is
//! too short or has no variance. The arithmetic is plain `f64` in a fixed order, so a result is
//! the same on every computer. The page for users is `docs/power-spectrum.md`.

/// The result of detrended fluctuation analysis.
pub struct DfaResult {
    pub alpha: f64,
    /// `(log10 n, log10 F(n))` for each box size used.
    pub points: Vec<(f64, f64)>,
}

/// The result of a log-log fit to a time series' periodogram.
pub struct PowerSpectrumResult {
    pub slope: f64,
    /// `(log10 frequency, log10 power)` for each frequency used.
    pub points: Vec<(f64, f64)>,
}

/// Computes the DFA-1 scaling exponent of a time series.
pub fn dfa_alpha(
    series: &[f64],
    min_box: usize,
    max_box: usize,
    n_boxes: usize,
) -> Option<DfaResult> {
    if series.is_empty()
        || min_box < 4
        || max_box < min_box
        || max_box > series.len() / 4
        || n_boxes == 0
    {
        return None;
    }

    let mut mean = 0.0;
    for &value in series {
        mean += value;
    }
    mean /= series.len() as f64;

    let mut profile = Vec::with_capacity(series.len());
    let mut total = 0.0;
    for &value in series {
        total += value - mean;
        profile.push(total);
    }

    let mut box_sizes = Vec::with_capacity(n_boxes);
    let log_min = (min_box as f64).log10();
    let log_max = (max_box as f64).log10();
    for index in 0..n_boxes {
        let exponent = if n_boxes == 1 {
            log_min
        } else {
            log_min + (log_max - log_min) * index as f64 / (n_boxes - 1) as f64
        };
        let size = 10.0_f64.powf(exponent).round() as usize;
        let size = size.clamp(min_box, max_box);
        if box_sizes.last() != Some(&size) {
            box_sizes.push(size);
        }
    }

    if box_sizes.len() < 3 {
        return None;
    }

    let mut points = Vec::with_capacity(box_sizes.len());
    for &box_size in &box_sizes {
        let box_count = profile.len() / box_size;
        let x_sum = (0..box_size).map(|x| x as f64).sum::<f64>();
        let x_squared_sum = (0..box_size)
            .map(|x| {
                let x = x as f64;
                x * x
            })
            .sum::<f64>();
        let denominator = box_size as f64 * x_squared_sum - x_sum * x_sum;
        let mut squared_residuals = 0.0;

        for box_index in 0..box_count {
            let start = box_index * box_size;
            let end = start + box_size;
            let mut y_sum = 0.0;
            let mut xy_sum = 0.0;
            for (offset, &value) in profile[start..end].iter().enumerate() {
                let x = offset as f64;
                y_sum += value;
                xy_sum += x * value;
            }
            let slope = (box_size as f64 * xy_sum - x_sum * y_sum) / denominator;
            let intercept = (y_sum - slope * x_sum) / box_size as f64;
            for (offset, &value) in profile[start..end].iter().enumerate() {
                let x = offset as f64;
                let residual = value - (intercept + slope * x);
                squared_residuals += residual * residual;
            }
        }

        let fluctuation = (squared_residuals / (box_count * box_size) as f64).sqrt();
        if fluctuation == 0.0 {
            return None;
        }
        points.push(((box_size as f64).log10(), fluctuation.log10()));
    }

    let point_count = points.len() as f64;
    let x_sum = points.iter().map(|&(x, _)| x).sum::<f64>();
    let y_sum = points.iter().map(|&(_, y)| y).sum::<f64>();
    let xy_sum = points.iter().map(|&(x, y)| x * y).sum::<f64>();
    let x_squared_sum = points.iter().map(|&(x, _)| x * x).sum::<f64>();
    let denominator = point_count * x_squared_sum - x_sum * x_sum;
    let alpha = (point_count * xy_sum - x_sum * y_sum) / denominator;

    Some(DfaResult { alpha, points })
}

/// Computes the slope of a time series' periodogram on a log-log scale.
///
/// Frequencies are the integer DFT bins from `min_frequency` through
/// `max_frequency`, inclusive. The mean is removed before computing the
/// periodogram, so the zero-frequency component is not part of the fit. The periodogram is
/// `I(f_k) = |sum_t x_t exp(-2 pi i k t / N)|^2 / N` at `f_k = k / N` cycles per sample
/// (Priestley 1981, *Spectral Analysis and Time Series*, section 6.1), computed directly in
/// `O(N K)` with no window. A series with no variance, a bin whose power is only rounding
/// residue (below `1e-12` of the series' total squared deviation), or non-finite values gives
/// `None`.
pub fn power_spectrum_slope(
    series: &[f64],
    min_frequency: usize,
    max_frequency: usize,
) -> Option<PowerSpectrumResult> {
    if series.len() < 4
        || min_frequency == 0
        || min_frequency > max_frequency
        || max_frequency > series.len() / 2
    {
        return None;
    }

    let mean = series.iter().sum::<f64>() / series.len() as f64;
    let centered: Vec<_> = series.iter().map(|&value| value - mean).collect();
    let n = centered.len() as f64;
    let total_squares: f64 = centered.iter().map(|value| value * value).sum();
    let mut points = Vec::with_capacity(max_frequency - min_frequency + 1);

    for frequency in min_frequency..=max_frequency {
        let (mut real, mut imaginary) = (0.0, 0.0);
        for (index, &value) in centered.iter().enumerate() {
            // Reduce k t modulo N first so the phase stays accurate for long series.
            let turns = (frequency * index) % centered.len();
            let phase = 2.0 * std::f64::consts::PI * turns as f64 / n;
            real += value * phase.cos();
            imaginary -= value * phase.sin();
        }
        let power = (real * real + imaginary * imaginary) / n;
        if !power.is_finite() || power <= 1e-12 * total_squares {
            return None;
        }
        points.push(((frequency as f64 / n).log10(), power.log10()));
    }

    if points.len() < 2 {
        return None;
    }
    let point_count = points.len() as f64;
    let x_sum = points.iter().map(|&(x, _)| x).sum::<f64>();
    let y_sum = points.iter().map(|&(_, y)| y).sum::<f64>();
    let xy_sum = points.iter().map(|&(x, y)| x * y).sum::<f64>();
    let x_squared_sum = points.iter().map(|&(x, _)| x * x).sum::<f64>();
    let denominator = point_count * x_squared_sum - x_sum * x_sum;
    if denominator == 0.0 {
        return None;
    }
    let slope = (point_count * xy_sum - x_sum * y_sum) / denominator;

    Some(PowerSpectrumResult { slope, points })
}

#[cfg(test)]
mod tests {
    use super::{dfa_alpha, power_spectrum_slope};

    fn noise(count: usize) -> Vec<f64> {
        let mut state = 0x1234_5678_9abc_def0_u64;
        let mut values = Vec::with_capacity(count);
        while values.len() < count {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let uniform_1 = (state as f64 + 1.0) / (u64::MAX as f64 + 2.0);
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let uniform_2 = (state as f64 + 1.0) / (u64::MAX as f64 + 2.0);
            let radius = (-2.0 * uniform_1.ln()).sqrt();
            let angle = 2.0 * std::f64::consts::PI * uniform_2;
            values.push(radius * angle.cos());
            if values.len() < count {
                values.push(radius * angle.sin());
            }
        }
        values
    }

    #[test]
    fn white_noise_has_half_scaling_exponent() {
        let result = dfa_alpha(&noise(4096), 16, 512, 24).unwrap();
        assert!(
            (0.40..0.60).contains(&result.alpha),
            "alpha = {}",
            result.alpha
        );
    }

    #[test]
    fn random_walk_has_three_halves_scaling_exponent() {
        let mut walk = Vec::with_capacity(4096);
        let mut total = 0.0;
        for value in noise(4096) {
            total += value;
            walk.push(total);
        }
        let result = dfa_alpha(&walk, 16, 512, 24).unwrap();
        assert!(
            (1.35..1.65).contains(&result.alpha),
            "alpha = {}",
            result.alpha
        );
    }

    // White noise has a flat spectrum; a random walk has S(f) = sigma^2 / (4 sin^2(pi f)), which
    // is proportional to f^-2 at low frequency (Priestley 1981; Percival and Walden 1993,
    // *Spectral Analysis for Physical Applications*). Each log10 periodogram point scatters
    // about 0.56, so the slope over 125 bins has a standard error near 0.12 and the seeded
    // series are checked within 0.25.
    #[test]
    fn white_noise_has_flat_power_spectrum() {
        let result = power_spectrum_slope(&noise(1024), 4, 128).unwrap();
        assert!(
            (-0.25..0.25).contains(&result.slope),
            "slope = {}",
            result.slope
        );
    }

    #[test]
    fn random_walk_has_inverse_square_power_spectrum() {
        let mut walk = Vec::with_capacity(1024);
        let mut total = 0.0;
        for value in noise(1024) {
            total += value;
            walk.push(total);
        }
        let result = power_spectrum_slope(&walk, 4, 128).unwrap();
        assert!(
            (-2.25..-1.75).contains(&result.slope),
            "slope = {}",
            result.slope
        );
    }

    #[test]
    fn short_series_has_hand_computed_periodogram_slope() {
        // For [1, 0, 0, 0], both the k=1 and k=2 periodogram powers are 1/4,
        // so their two-point log-log slope is 0.
        let result = power_spectrum_slope(&[1.0, 0.0, 0.0, 0.0], 1, 2).unwrap();
        assert!(result.slope.abs() < 1e-12);
    }

    #[test]
    fn periodogram_slope_of_a_ramp_by_hand() {
        // [1, 2, 3, 4], centered [-1.5, -0.5, 0.5, 1.5]. k = 1: X = -2 + 2i, so the power is
        // 8 / 4 = 2. k = 2: X = c0 - c1 + c2 - c3 = -2, so the power is
        // 4 / 4 = 1. The slope is (log 1 - log 2) / (log 0.5 - log 0.25) = -1.
        let result = power_spectrum_slope(&[1.0, 2.0, 3.0, 4.0], 1, 2).unwrap();
        assert!((result.slope + 1.0).abs() < 1e-12, "{}", result.slope);
        assert!((result.points[0].1 - 2f64.log10()).abs() < 1e-12);
        assert!(result.points[1].1.abs() < 1e-12);
    }

    #[test]
    fn a_bin_with_only_rounding_residue_gives_none() {
        // [0, 0, 1, 1] has no power at k = 2 (the alternating sum is 0); sin(pi) leaves about
        // 1e-33 there, which must not become a log of -33.
        assert!(power_spectrum_slope(&[0.0, 0.0, 1.0, 1.0], 1, 2).is_none());
    }

    #[test]
    fn invalid_power_spectrum_inputs_return_none() {
        assert!(power_spectrum_slope(&[1.0; 8], 1, 4).is_none());
        assert!(power_spectrum_slope(&[], 1, 2).is_none());
        assert!(power_spectrum_slope(&[1.0; 8], 0, 2).is_none());
        assert!(power_spectrum_slope(&[1.0; 8], 2, 1).is_none());
        assert!(power_spectrum_slope(&[1.0; 8], 1, 5).is_none());
    }

    #[test]
    fn alternating_series_gives_hand_computed_fluctuation() {
        // The series +1, -1, ... has mean 0, so the profile is 1, 0, 1, 0, ... . In a box of
        // 4 (x = 0..3, y = 1, 0, 1, 0) the least-squares line has slope
        // (4*2 - 6*2) / (4*14 - 6^2) = -0.2 and intercept (2 + 0.2*6) / 4 = 0.8, so it is
        // 0.8, 0.6, 0.4, 0.2. The residuals are 0.2, -0.6, 0.6, -0.2, their squares sum to
        // 0.8, and every box is the same, so F(4) = sqrt(0.8 / 4) = sqrt(0.2).
        let series: Vec<_> = (0..32)
            .map(|index| if index % 2 == 0 { 1.0 } else { -1.0 })
            .collect();
        let result = dfa_alpha(&series, 4, 8, 3).unwrap();
        assert_eq!(result.points.len(), 3);
        let (log_n, log_f) = result.points[0];
        assert!((log_n - 4.0_f64.log10()).abs() < 1e-12);
        assert!(
            (log_f - 0.2_f64.sqrt().log10()).abs() < 1e-12,
            "log10 F(4) = {log_f}"
        );
    }

    #[test]
    fn invalid_inputs_return_none() {
        assert!(dfa_alpha(&[], 4, 8, 3).is_none());
        assert!(dfa_alpha(&[1.0; 15], 4, 4, 1).is_none());
        assert!(dfa_alpha(&[1.0; 32], 3, 8, 3).is_none());
        assert!(dfa_alpha(&[1.0; 32], 8, 4, 3).is_none());
        assert!(dfa_alpha(&[1.0; 32], 4, 9, 3).is_none());
    }
}
