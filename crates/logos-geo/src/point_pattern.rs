//! Point-pattern statistics for rectangular observation windows.
//!
//! The translation edge correction is Ohser and Stoyan (1981); see also Baddeley, Rubak and
//! Turner (2015), *Spatial Point Patterns*, section 7.4. L is the transform of Besag (1977).

use crate::{Envelope, Error, Result};

/// Ripley's K estimator at `radius`, using translation edge correction.
///
/// For an ordered pair with displacement `(dx, dy)`, the correction is
/// `area(window) / area(window intersect (window + (dx, dy)))`. Thus points
/// near an edge are not discarded, and the weighted pair sum is unbiased for
/// `lambda^2 K` (the estimate of K itself is only ratio-unbiased).
///
/// Distinct points at the same location are different points: they form a pair at distance
/// zero, so `K(0)` is not zero for them. The radius must be less than the shorter side of the
/// window, where the weight is defined; spatstat's default largest radius is a quarter of the
/// shorter side (Baddeley et al. 2015).
pub fn ripley_k(points: &[(f64, f64)], window: Envelope, radius: f64) -> Result<f64> {
    validate(points, window, radius)?;

    let area = window.width() * window.height();
    let n = points.len() as f64;
    let mut weighted_pairs = 0.0;
    let radius_squared = radius * radius;

    for (i, &(x, y)) in points.iter().enumerate() {
        for (j, &(other_x, other_y)) in points.iter().enumerate() {
            if i == j {
                continue;
            }
            let dx = other_x - x;
            let dy = other_y - y;
            if dx * dx + dy * dy <= radius_squared {
                let overlap_width = window.width() - dx.abs();
                let overlap_height = window.height() - dy.abs();
                // `validate` keeps the radius below the shorter side, so both overlaps are positive.
                debug_assert!(overlap_width > 0.0 && overlap_height > 0.0);
                weighted_pairs += area / (overlap_width * overlap_height);
            }
        }
    }

    Ok(area * weighted_pairs / (n * (n - 1.0)))
}

/// Ripley's L transform, `sqrt(K / pi)`, at `radius`.
pub fn ripley_l(points: &[(f64, f64)], window: Envelope, radius: f64) -> Result<f64> {
    Ok((ripley_k(points, window, radius)? / std::f64::consts::PI).sqrt())
}

fn validate(points: &[(f64, f64)], window: Envelope, radius: f64) -> Result<()> {
    if !window.min_x.is_finite()
        || !window.max_x.is_finite()
        || !window.min_y.is_finite()
        || !window.max_y.is_finite()
        || !(window.width() > 0.0 && window.height() > 0.0)
    {
        return Err(Error::Invalid(
            "Ripley's statistics need a rectangle with positive area".into(),
        ));
    }
    if !radius.is_finite() || radius < 0.0 {
        return Err(Error::Invalid(
            "Ripley's radius must be finite and non-negative".into(),
        ));
    }
    if radius >= window.width().min(window.height()) {
        return Err(Error::Invalid(
            "Ripley's radius must be less than the shorter side of the rectangle".into(),
        ));
    }
    if points.len() < 2 {
        return Err(Error::Invalid(
            "Ripley's statistics need at least two points".into(),
        ));
    }
    if points
        .iter()
        .any(|&(x, y)| !x.is_finite() || !y.is_finite() || !window.contains(x, y))
    {
        return Err(Error::Invalid(
            "Ripley's points must be finite and inside the rectangle".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translation_corrected_lattice_matches_hand_computed_k_and_l() {
        // For the 3-by-3 unit lattice in a 2-by-2 window, r=1 has four
        // displacement directions. Each contributes 6 pairs * 4/2 = 12,
        // so K = 4*(4*12)/(9*8) = 8/3.
        let points: Vec<(f64, f64)> = (0..3)
            .flat_map(|x| (0..3).map(move |y| (x as f64, y as f64)))
            .collect();
        let window = Envelope::new(0.0, 2.0, 0.0, 2.0);
        let k = ripley_k(&points, window, 1.0).unwrap();
        assert_eq!(k, 8.0 / 3.0);
        assert!(
            (ripley_l(&points, window, 1.0).unwrap() - (8.0 / 3.0 / std::f64::consts::PI).sqrt())
                .abs()
                < 1e-15
        );
    }

    #[test]
    fn invalid_inputs_are_reported() {
        let window = Envelope::new(0.0, 1.0, 0.0, 1.0);
        assert!(ripley_k(&[(0.0, 0.0)], window, 1.0).is_err());
        assert!(ripley_k(&[(0.0, 0.0), (1.0, 1.0)], window, -1.0).is_err());
        // A point outside the rectangle.
        assert!(ripley_k(&[(0.0, 0.0), (2.0, 0.0)], window, 0.5).is_err());
        // A radius at the shorter side, where the translation weight is undefined.
        assert!(ripley_k(&[(0.0, 0.0), (1.0, 0.0)], window, 1.0).is_err());
        assert!(ripley_k(&[(0.0, 0.0), (1.0, 0.0)], window, 2.0).is_err());
    }

    #[test]
    fn lattice_radius_steps_by_hand() {
        let points: Vec<(f64, f64)> = (0..3)
            .flat_map(|x| (0..3).map(move |y| (x as f64, y as f64)))
            .collect();
        let window = Envelope::new(0.0, 2.0, 0.0, 2.0);
        // Between 1 and sqrt 2 no pair is added, so K stays 8/3.
        assert!((ripley_k(&points, window, 1.2).unwrap() - 8.0 / 3.0).abs() < 1e-12);
        // At r = sqrt 2 the 16 ordered diagonal pairs join, each with overlap 1 * 1 and weight
        // 4: K = 4 (48 + 64) / 72 = 56/9.
        let k = ripley_k(&points, window, 2.0_f64.sqrt()).unwrap();
        assert!((k - 56.0 / 9.0).abs() < 1e-12, "{k}");
    }

    #[test]
    fn rectangular_window_by_hand() {
        // Window 3 wide and 2 high (area 6) with points (0, 0) and (1, 0), r = 1: two ordered
        // pairs, each with overlap (3 - 1)(2 - 0) = 4 and weight 6/4 = 3/2, so
        // K = 6 * 3 / (2 * 1) = 9. Swapping the sides would give 12.
        let window = Envelope::new(0.0, 3.0, 0.0, 2.0);
        let k = ripley_k(&[(0.0, 0.0), (1.0, 0.0)], window, 1.0).unwrap();
        assert!((k - 9.0).abs() < 1e-12, "{k}");
    }

    #[test]
    fn coincident_points_are_a_pair_at_distance_zero() {
        // Two points at (0.5, 0.5) in the unit square, r = 0: both ordered pairs count with
        // weight 1, so K = 1 * 2 / (2 * 1) = 1.
        let window = Envelope::new(0.0, 1.0, 0.0, 1.0);
        let k = ripley_k(&[(0.5, 0.5), (0.5, 0.5)], window, 0.0).unwrap();
        assert_eq!(k, 1.0);
    }
}
