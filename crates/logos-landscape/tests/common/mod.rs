//! Helpers the test files share.
#![allow(dead_code)]

use std::path::PathBuf;

use logos_landscape::Grid;
use logos_landscape::synthetic::Case;

/// `corpus/landscape/` in the repository.
pub fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/landscape")
}

/// The text of `corpus/landscape/grids/terrain100.asc`.
pub fn terrain_text() -> String {
    std::fs::read_to_string(corpus().join("grids/terrain100.asc"))
        .expect("corpus/landscape/grids/terrain100.asc is in the repository")
}

/// The text of `corpus/landscape/grids/evol30.asc`.
pub fn evol_text() -> String {
    std::fs::read_to_string(corpus().join("grids/evol30.asc"))
        .expect("corpus/landscape/grids/evol30.asc is in the repository")
}

/// Every test grid: the synthetic ones and the main terrain.
pub fn all_cases() -> Vec<Case> {
    logos_landscape::corpus::all_cases(&terrain_text())
}

/// A grid of zeros to write a result into.
pub fn blank(grid: &Grid) -> Vec<f64> {
    vec![0.0; grid.len()]
}

/// The values moved `down` rows and `right` columns, those pushed off one side coming back on
/// the other: the same surface seen from a shifted origin in a world that wraps.
pub fn rolled(grid: &Grid, values: &[f64], down: usize, right: usize) -> Vec<f64> {
    let (w, h) = (grid.width(), grid.height());
    let mut out = vec![0.0; values.len()];
    for row in 0..h {
        for col in 0..w {
            out[((row + down) % h) * w + (col + right) % w] = values[row * w + col];
        }
    }
    out
}

/// Where cell `index` goes under [`rolled`].
pub fn rolled_index(grid: &Grid, index: usize, down: usize, right: usize) -> usize {
    let (w, h) = (grid.width(), grid.height());
    ((index / w + down) % h) * w + (index % w + right) % w
}

/// A hash of the exact bits of a result (FNV-1a over each value's bits), to pin a result's
/// bits in a test.
pub fn bits(values: &[f64]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for value in values {
        for byte in value.to_bits().to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

/// Fails unless `a` and `b` are the same to the last bit, cell by cell.
pub fn assert_same_bits(a: &[f64], b: &[f64], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}: sizes");
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        assert!(
            x.to_bits() == y.to_bits(),
            "{what}: cell {i} is {x:?} and {y:?}"
        );
    }
}

/// Fails if a result holds a NaN: outputs are numbers or the NODATA value.
pub fn assert_no_nan(values: &[f64], what: &str) {
    assert!(values.iter().all(|v| !v.is_nan()), "{what} holds a NaN");
}
