//! `gis:convolve` against NetLogo 7.0.4, bit for bit.
//!
//! `tests/gis/convolve-recorded.txt` holds what NetLogo printed for a created 9 by 8 raster
//! convolved with each kernel below (`print` writes Java's full double text). The blocks are
//! `#K name` followed by one line of nine numbers for each of the eight rows. The
//! "separable" kernels are products of a column and a row: NetLogo adds nothing to them and
//! works in two single-precision-scaled passes; the others add 0.5 (see `Raster::convolve`).
//!
//! The same kernels on `GIS Gradient Example`'s `local-elevation.asc` (195 by 195 cells, 38,025
//! values for each of the two gradients) also matched NetLogo in every cell.

use std::collections::HashMap;
use std::path::PathBuf;

use logos_geo::{Envelope, Raster};

const WIDTH: usize = 9;
const HEIGHT: usize = 8;

fn source() -> Raster {
    let mut r = Raster::filled(
        WIDTH,
        HEIGHT,
        Envelope::from_list([0.0, 9.0, 0.0, 8.0]),
        0.0,
    )
    .unwrap();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let v = (((x * 37 + y * 11) % 101) as f64) * 0.37 + (y as f64) * 1.7;
            r.set_value(x as i64, y as i64, v).unwrap();
        }
    }
    r
}

fn recorded() -> HashMap<String, Vec<f64>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/gis/convolve-recorded.txt");
    let text = std::fs::read_to_string(path).unwrap();
    let mut blocks: HashMap<String, Vec<f64>> = HashMap::new();
    let mut name = String::new();
    for line in text.lines() {
        if line.starts_with("##") || line.trim().is_empty() {
            continue;
        }
        if let Some(n) = line.strip_prefix("#K ") {
            name = n.trim().to_string();
            blocks.insert(name.clone(), Vec::new());
            continue;
        }
        let values = blocks.get_mut(&name).unwrap();
        for word in line.split_whitespace() {
            values.push(if word == "NaN" {
                f64::NAN
            } else {
                word.parse().unwrap()
            });
        }
    }
    blocks
}

/// Same bits, with every NaN alike.
fn same(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a.to_bits() == b.to_bits()
}

fn check(name: &str, rows: usize, cols: usize, kernel: &[f64], key_col: usize, key_row: usize) {
    let want = &recorded()[name];
    let got = source()
        .convolve(rows, cols, kernel, key_col, key_row)
        .unwrap();
    assert_eq!(want.len(), WIDTH * HEIGHT, "{name}");
    for (i, (g, w)) in got.values.iter().zip(want).enumerate() {
        assert!(
            same(*g, *w),
            "{name}: cell ({}, {}) is {g:?}, NetLogo's {w:?}",
            i % WIDTH,
            i / WIDTH
        );
    }
}

#[test]
fn the_source_raster_is_what_netlogo_made() {
    // The "src" block is the raster after `gis:convolve r 1 1 [1] 0 0`, which adds 0.5.
    let want = &recorded()["src"];
    for (g, w) in source().values.iter().zip(want) {
        assert_eq!((g + 0.5).to_bits(), w.to_bits());
    }
}

#[test]
fn separable_kernels_add_nothing_and_match_in_every_bit() {
    check("hg", 3, 3, &[1., 1., 1., 0., 0., 0., -1., -1., -1.], 1, 1);
    check("vg", 3, 3, &[1., 0., -1., 1., 0., -1., 1., 0., -1.], 1, 1);
    check(
        "sobelx",
        3,
        3,
        &[1., 0., -1., 2., 0., -2., 1., 0., -1.],
        1,
        1,
    );
    check("gauss", 3, 3, &[1., 2., 1., 2., 4., 2., 1., 2., 1.], 1, 1);
    check("r1", 3, 3, &[1., 2., 3., 2., 4., 6., 3., 6., 9.], 1, 1);
    check("ones", 3, 3, &[1.0; 9], 1, 1);
    check("const2", 3, 3, &[2.0; 9], 1, 1);
}

#[test]
fn other_kernels_add_one_half() {
    check("lap", 3, 3, &[0., 1., 0., 1., -4., 1., 0., 1., 0.], 1, 1);
    check("gen", 3, 3, &[1., 2., 3., 4., 5., 6., 7., 8., 9.], 1, 1);
    check("row1x2", 1, 2, &[-1., 1.], 0, 0);
    check("zeros", 3, 3, &[0.0; 9], 1, 1);
}

#[test]
fn flat_ground_has_no_gradient_and_the_identity_adds_one_half() {
    // The case behind GIS Gradient Example's turtle headings: a flat raster's gradient is zero,
    // so the model's `aspect = 0` branch is taken, not `atan 0.5 0.5` (= 45).
    let flat = Raster::filled(5, 5, Envelope::from_list([0.0, 5.0, 0.0, 5.0]), 7.25).unwrap();
    let hg = flat
        .convolve(3, 3, &[1., 1., 1., 0., 0., 0., -1., -1., -1.], 1, 1)
        .unwrap();
    assert_eq!(hg.value(2, 2).unwrap().to_bits(), 0.0f64.to_bits());
    let vg = flat
        .convolve(3, 3, &[1., 0., -1., 1., 0., -1., 1., 0., -1.], 1, 1)
        .unwrap();
    assert_eq!(vg.value(2, 2).unwrap().to_bits(), 0.0f64.to_bits());
    assert!(hg.value(0, 0).unwrap().is_nan());
    let id = flat.convolve(1, 1, &[1.0], 0, 0).unwrap();
    assert_eq!(id.value(2, 2), Some(7.75));
    let id3 = flat
        .convolve(3, 3, &[0., 0., 0., 0., 1., 0., 0., 0., 0.], 1, 1)
        .unwrap();
    assert_eq!(id3.value(2, 2), Some(7.25));
}

#[test]
fn ramp_values_printed_by_netlogo_7_0_4() {
    // Printed by NetLogo 7.0.4 for a created 5 by 5 raster with value 10 * y + x, at cell (2, 2)
    let mut ramp = Raster::filled(5, 5, Envelope::from_list([0.0, 5.0, 0.0, 5.0]), 0.0).unwrap();
    for y in 0..5 {
        for x in 0..5 {
            ramp.set_value(x, y, (10 * y + x) as f64).unwrap();
        }
    }
    let at = |k: &[f64], rows, cols, kr, kc| {
        ramp.convolve(rows, cols, k, kc, kr)
            .unwrap()
            .value(2, 2)
            .unwrap()
    };
    let gh = [1., 1., 1., 0., 0., 0., -1., -1., -1.];
    let gv = [1., 0., -1., 1., 0., -1., 1., 0., -1.];
    assert_eq!(at(&gh, 3, 3, 1, 1), -60.00000178813934);
    assert_eq!(at(&gv, 3, 3, 1, 1), 6.000000178813934);
    assert_eq!(at(&[1.0; 9], 3, 3, 1, 1), 198.00000590085983);
    assert_eq!(at(&[1., 2., 1., 2., 4., 2., 1., 2., 1.], 3, 3, 1, 1), 352.0);
    // A kernel that is not a column times a row, and a row kernel, add 0.5.
    assert_eq!(at(&[1., 0., -1.], 1, 3, 0, 1), 2.5);
}
