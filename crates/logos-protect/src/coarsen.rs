//! `coarsen`: snap a coordinate to the centre of the grid cell that contains it.
//!
//! The formula is `centre = (floor(v / g) + 0.5) * g`, with the cell origin at the coordinate
//! system's 0, applied to each coordinate column on its own (x and y, or lon and lat).
//!
//! - Projected coordinates in metres: `g = grid_km * 1000`.
//! - Geographic degrees: `g = grid_km * 1000 / METRES_PER_DEGREE` degrees, with
//!   1 degree = `EARTH_RADIUS_M * PI / 180` = 111195.08 m on the IUGG mean sphere of radius
//!   6371008.8 m (the derived dictionary records the radius). The same angular cell is used for
//!   longitude and latitude, so away from the equator a cell is narrower east to west than
//!   north to south (by the cosine of the latitude).
//!
//! Determinism: only IEEE 754 division, `floor`, addition and multiplication, each exactly
//! rounded, so every platform gives the same bits. Values are parsed with Rust's
//! correctly rounded `f64` parser and written with its shortest round-trip form.
//!
//! Edge cases:
//! - Negative values: `floor` rounds toward minus infinity, so -0.3 g is in the cell
//!   [-g, 0) with centre -0.5 g (cells don't fold about 0).
//! - A value on a cell edge: cells are closed below and open above, `[k g, (k+1) g)`, as
//!   decided by the rounded quotient `v / g`. A value within an ulp of an edge goes to the
//!   cell that quotient names; it is the same cell on every platform.
//! - NaN, infinities, and values so large that `v / g` is beyond 2^50 (where a cell index no
//!   longer has room for the half) are errors.
//! - Idempotent: a centre's quotient is within a few ulps of `k + 0.5`, so it floors to `k`
//!   again and gives the same centre.
//! - Bounded: each coordinate moves at most `g / 2`, a point at most `g * sqrt(2) / 2`.

use crate::constants::METRES_PER_DEGREE;

/// The units of a coordinate column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Units {
    Metres,
    Degrees,
}

/// The largest cell index (in absolute value) `coarsen` accepts.
const MAX_CELL_INDEX: f64 = (1u64 << 50) as f64;

/// Why a value can't be coarsened. Never carries the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoarsenError {
    NotFinite,
    TooLarge,
}

impl CoarsenError {
    pub fn problem(self) -> &'static str {
        match self {
            CoarsenError::NotFinite => "not a finite number",
            CoarsenError::TooLarge => "too large to coarsen",
        }
    }
}

/// The cell size in the column's own units for a grid of `grid_km` kilometres.
pub fn cell_size(grid_km: f64, units: Units) -> f64 {
    let metres = grid_km * 1000.0;
    match units {
        Units::Metres => metres,
        Units::Degrees => metres / METRES_PER_DEGREE,
    }
}

/// The centre of the cell of size `cell` (> 0, finite) that contains `v`.
pub fn coarsen(v: f64, cell: f64) -> Result<f64, CoarsenError> {
    debug_assert!(cell.is_finite() && cell > 0.0);
    if !v.is_finite() {
        return Err(CoarsenError::NotFinite);
    }
    let k = (v / cell).floor();
    if k.abs() > MAX_CELL_INDEX {
        return Err(CoarsenError::TooLarge);
    }
    // Normalise -0.0 so the written form never shows a sign that hints at the raw value.
    let c = (k + 0.5) * cell;
    Ok(if c == 0.0 { 0.0 } else { c })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small deterministic generator for the property tests (no global randomness).
    struct XorShift(u64);
    impl XorShift {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
        /// Uniform in [-range, range).
        fn f(&mut self, range: f64) -> f64 {
            let u = (self.next() >> 11) as f64 / (1u64 << 53) as f64;
            (u * 2.0 - 1.0) * range
        }
    }

    fn grids() -> Vec<(f64, f64)> {
        // (cell, range of test values)
        vec![
            (cell_size(1.0, Units::Metres), 5.0e6),
            (cell_size(10.0, Units::Metres), 1.0e7),
            (cell_size(5.0, Units::Degrees), 180.0),
            (cell_size(10.0, Units::Degrees), 180.0),
            (cell_size(1.0, Units::Degrees), 90.0),
        ]
    }

    #[test]
    fn one_degree_is_the_stated_arc() {
        // The arc of a degree on the 6371008.8 m sphere.
        assert!((METRES_PER_DEGREE - 111_195.08).abs() < 0.005);
    }

    #[test]
    fn idempotent() {
        let mut r = XorShift(0x9e37_79b9_7f4a_7c15);
        for (cell, range) in grids() {
            for _ in 0..20_000 {
                let v = r.f(range);
                let c = coarsen(v, cell).unwrap();
                assert_eq!(
                    coarsen(c, cell).unwrap().to_bits(),
                    c.to_bits(),
                    "{v} {cell}"
                );
            }
        }
    }

    #[test]
    fn bounded_displacement() {
        let mut r = XorShift(0x2545_f491_4f6c_dd1d);
        for (cell, range) in grids() {
            let bound = cell * std::f64::consts::SQRT_2 / 2.0 * (1.0 + 1e-9);
            for _ in 0..20_000 {
                let (x, y) = (r.f(range), r.f(range));
                let (cx, cy) = (coarsen(x, cell).unwrap(), coarsen(y, cell).unwrap());
                assert!((cx - x).abs() <= cell / 2.0 * (1.0 + 1e-9));
                assert!((cy - y).abs() <= cell / 2.0 * (1.0 + 1e-9));
                assert!(((cx - x).powi(2) + (cy - y).powi(2)).sqrt() <= bound);
            }
        }
    }

    #[test]
    fn one_cell_one_output() {
        let mut r = XorShift(0x1234_5678_9abc_def1);
        for (cell, range) in grids() {
            for _ in 0..5_000 {
                let v = r.f(range);
                let k = (v / cell).floor();
                // Another point strictly inside the same cell.
                let w = (k + 0.25 + 0.5 * ((r.next() >> 11) as f64 / (1u64 << 53) as f64)) * cell;
                if (w / cell).floor() != k {
                    continue;
                }
                assert_eq!(coarsen(v, cell), coarsen(w, cell));
            }
        }
    }

    #[test]
    fn edges_and_negatives() {
        let g = 10_000.0;
        assert_eq!(coarsen(0.0, g), Ok(5_000.0));
        assert_eq!(coarsen(-0.0, g), Ok(5_000.0));
        assert_eq!(coarsen(10_000.0, g), Ok(15_000.0)); // closed below
        assert_eq!(coarsen(9_999.999, g), Ok(5_000.0));
        assert_eq!(coarsen(-1.0, g), Ok(-5_000.0));
        assert_eq!(coarsen(-10_000.0, g), Ok(-5_000.0));
        assert_eq!(coarsen(-10_000.001, g), Ok(-15_000.0));
        assert_eq!(coarsen(f64::NAN, g), Err(CoarsenError::NotFinite));
        assert_eq!(coarsen(f64::INFINITY, g), Err(CoarsenError::NotFinite));
        assert_eq!(coarsen(f64::NEG_INFINITY, g), Err(CoarsenError::NotFinite));
        assert_eq!(coarsen(1e300, g), Err(CoarsenError::TooLarge));
    }

    #[test]
    fn known_bits() {
        // Fixed expected outputs, so a platform that rounded differently would fail here.
        let d = cell_size(10.0, Units::Degrees);
        assert_eq!(
            format!("{}", coarsen(-111.987_654_3, d).unwrap()),
            "-112.01035130189119"
        );
        assert_eq!(
            format!("{}", coarsen(33.123_456_7, d).unwrap()),
            "33.13995540324922"
        );
        assert_eq!(coarsen(412_345.6, 10_000.0), Ok(415_000.0));
    }
}
