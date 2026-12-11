//! The names and numbers of `logos-protect`. The sensitivity vocabulary, its strictness order
//! and the transform defaults come from `logos_project::sensitivity`, their one home;
//! only what is particular to this crate is defined here.

pub use logos_project::sensitivity::Class;

/// The coarsening grid when a column says `transform = "coarsen"` without `grid_km`.
pub const DEFAULT_GRID_KM: f64 = logos_project::sensitivity::defaults::GRID_KM;
/// Small-cell suppression when a column says `transform = "aggregate"` without `min_cell`.
pub const DEFAULT_MIN_CELL: u64 = logos_project::sensitivity::defaults::MIN_CELL as u64;

/// The minimums and the sphere for degrees, from their one home: the smallest grid and
/// `min_cell` that `coarsen` and `aggregate` (and the dictionary check) accept, and the IUGG
/// mean Earth radius that turns a grid in km into degrees.
pub use logos_project::sensitivity::defaults::{EARTH_RADIUS_M, MIN_GRID_KM, MIN_MIN_CELL};

/// Metres in one degree of arc on that sphere, computed from the radius (111195.08 m), never
/// stored as a rounded decimal.
pub const METRES_PER_DEGREE: f64 = EARTH_RADIUS_M * std::f64::consts::PI / 180.0;

/// Pseudonyms: this prefix, then the first hex digits of the HMAC-SHA256.
pub const PSEUDONYM_PREFIX: &str = "p-";
pub const PSEUDONYM_HEX_DIGITS: usize = 12;
/// The secret key, relative to the project folder; never exported (data/private is
/// excluded from exports and companions).
pub const PSEUDONYM_KEY_PATH: &str = "data/private/pseudonym.key";
pub const PSEUDONYM_KEY_BYTES: usize = 32;

/// The column `aggregate` adds: how many source rows each output row stands for.
pub const COUNT_COLUMN: &str = "count";

/// Derived files: `<name>.derived.csv` and `<name>.derived.dictionary.toml`.
pub const DERIVED_SUFFIX: &str = ".derived";
pub const DICTIONARY_SUFFIX: &str = ".dictionary.toml";

/// `unit` values that mean projected metres, and geographic degrees (compared lowercase).
pub const UNITS_METRES: &[&str] = &["m", "metre", "metres", "meter", "meters"];
pub const UNITS_DEGREES: &[&str] = &[
    "degree",
    "degrees",
    "deg",
    "decimal degrees",
    "degrees_east",
    "degrees_north",
    "°",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn d5_values() {
        assert_eq!(MIN_GRID_KM, 1.0);
        assert_eq!(MIN_MIN_CELL, 2);
        assert_eq!(EARTH_RADIUS_M, 6_371_008.8);
        let per_degree = EARTH_RADIUS_M * std::f64::consts::PI / 180.0;
        assert!((METRES_PER_DEGREE - per_degree).abs() < 1e-9);
        assert!((METRES_PER_DEGREE - 111_195.080_2).abs() < 1e-4);
        assert_eq!(DEFAULT_GRID_KM, 10.0);
        assert_eq!(DEFAULT_MIN_CELL, 5);
    }

    /// The one strictness order, as this crate sees it through `logos-project`.
    #[test]
    fn d1_strictness_order() {
        let order = [
            Class::Public,
            Class::Unreviewed,
            Class::Personal,
            Class::SiteLocation,
            Class::CommunityControlled,
            Class::Restricted,
        ];
        for w in order.windows(2) {
            assert!(w[0].strictness() < w[1].strictness(), "{w:?}");
            assert_eq!(w[0].strictest(w[1]), w[1]);
            assert_eq!(w[1].strictest(w[0]), w[1]);
        }
        assert_eq!(order.len(), Class::ALL.len());
    }
}
