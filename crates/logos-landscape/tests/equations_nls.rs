//! The plain-NetLogo equations of `landscape/nls` (`terrain.nls` and `equations.nls`) against this
//! crate's functions, on the world of `tools/landscape/equations_nls_check.py`.
//!
//! That script runs the `.nls` in NetLogo 7.0.4 and in Logos's native engine and compares every
//! number as a double (it fails on a single different bit); it saves the numbers in
//! `corpus/landscape/equations/equations-nls-netlogo.txt`. This test holds the crate to the same
//! numbers, to the bit, for hillshade, D8 flow accumulation, cost distance, the wetness index,
//! hillslope diffusion and walking time. Slope is the one known difference: NetLogo's only arc
//! tangent rounds at the size of 360, so the plain code is within 1e-12 degrees of `slope`.
//! Record the numbers again after changing a `.nls` or the world.

mod common;

use std::collections::HashMap;

use common::{assert_same_bits, blank, corpus};
use logos_landscape::hydro::{self, Method};
use logos_landscape::{Grid, cost, erosion, terrain};

const WIDTH: usize = 12;
const HEIGHT: usize = 9;

/// The recorded numbers by name, each line of `name=value,value,...`.
fn recorded() -> HashMap<String, Vec<f64>> {
    let path = corpus().join("equations/equations-nls-netlogo.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "{}: {e} (tools/landscape/equations_nls_check.py)",
            path.display()
        )
    });
    text.lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once('=')?;
            let values = rest
                .split(',')
                .map(|field| match field.trim() {
                    // The check script also records yes-or-no results of the refusals.
                    "true" => 1.0,
                    "false" => 0.0,
                    f => f.parse().expect("a number"),
                })
                .collect();
            Some((name.to_string(), values))
        })
        .collect()
}

fn world() -> Grid {
    let mut grid = Grid::new(WIDTH, HEIGHT, 30.0).unwrap();
    // The plain code's default, as `update-slope` and the others call it.
    grid.edge_estimates = true;
    grid
}

/// The patch number of the patch at column `pxcor`, row `pycor` (patches count from the north).
fn patch_number(pxcor: usize, pycor: usize) -> usize {
    (HEIGHT - 1 - pycor) * WIDTH + pxcor
}

#[test]
fn the_slope_is_within_the_known_difference() {
    let r = recorded();
    let grid = world();
    let mut out = blank(&grid);
    terrain::slope(&grid, &r["elevation"], &mut out).unwrap();
    for (cell, (a, b)) in out.iter().zip(&r["update-slope"]).enumerate() {
        assert!((a - b).abs() <= 1e-12, "slope, patch {cell}: {a} and {b}");
    }
}

#[test]
fn hillshade_is_the_same_to_the_bit() {
    let r = recorded();
    let grid = world();
    let mut out = blank(&grid);
    terrain::hillshade(&grid, &r["elevation"], 315.0, 45.0, &mut out).unwrap();
    assert_same_bits(&out, &r["update-hillshade-315-45"], "hillshade 315 45");
    terrain::hillshade(&grid, &r["elevation"], 100.5, 23.7, &mut out).unwrap();
    assert_same_bits(
        &out,
        &r["update-hillshade-100.5-23.7"],
        "hillshade 100.5 23.7",
    );
}

#[test]
fn flow_accumulation_is_the_same_to_the_bit() {
    let r = recorded();
    let grid = world();
    let mut out = blank(&grid);
    hydro::flow_accumulation(&grid, &r["elevation"], Method::D8, &mut out).unwrap();
    assert_same_bits(&out, &r["update-flow-accumulation"], "flow accumulation");
}

#[test]
fn cost_distance_is_the_same_to_the_bit() {
    let r = recorded();
    let grid = world();
    let mut out = blank(&grid);
    let two = [patch_number(1, 7), patch_number(10, 1)];
    cost::cost_distance(&grid, &r["cost-per-meter"], &two, &mut out).unwrap();
    assert_same_bits(&out, &r["update-cost-distance-two-sources"], "two sources");
    let one = [patch_number(6, 4)];
    cost::cost_distance(&grid, &r["cost-per-meter"], &one, &mut out).unwrap();
    assert_same_bits(&out, &r["update-cost-distance-one-source"], "one source");
}

#[test]
fn the_wetness_index_is_the_same_to_the_bit() {
    // From the plain code's own accumulation and slope: the slope is the one number that differs
    // (above), so the index is held on the same inputs.
    let r = recorded();
    let grid = world();
    let mut out = blank(&grid);
    terrain::wetness_index(
        &grid,
        &r["update-flow-accumulation"],
        &r["update-slope"],
        &mut out,
    )
    .unwrap();
    assert_same_bits(&out, &r["update-wetness-index"], "wetness index");
}

#[test]
fn hillslope_diffusion_is_the_same_to_the_bit() {
    let r = recorded();
    let grid = world();
    let mut out = blank(&grid);
    erosion::hillslope_diffusion(&grid, &r["elevation"], 200.0, 1.0, &mut out).unwrap();
    assert_same_bits(
        &out,
        &r["update-hillslope-diffusion-200-1"],
        "kappa 200, 1 year",
    );
    erosion::hillslope_diffusion(&grid, &r["elevation"], 50.0, 2.5, &mut out).unwrap();
    assert_same_bits(
        &out,
        &r["update-hillslope-diffusion-50-2.5"],
        "kappa 50, 2.5 years",
    );
    // Refused beyond a quarter, as the plain code stops with an error.
    assert!(erosion::hillslope_diffusion(&grid, &r["elevation"], 300.0, 1.0, &mut out).is_err());
    assert!(erosion::hillslope_diffusion(&grid, &r["elevation"], -1.0, 1.0, &mut out).is_err());
    assert!(erosion::hillslope_diffusion(&grid, &r["elevation"], 225.0, 1.0, &mut out).is_ok());
}

#[test]
fn walking_time_is_the_same_to_the_bit() {
    let r = recorded();
    let grid = world();
    let mut out = blank(&grid);
    let two = [patch_number(1, 7), patch_number(10, 1)];
    cost::walking_time(&grid, &r["elevation"], &two, &mut out).unwrap();
    assert_same_bits(&out, &r["update-walking-time-two-sources"], "two sources");
    let one = [patch_number(6, 4)];
    cost::walking_time(&grid, &r["elevation"], &one, &mut out).unwrap();
    assert_same_bits(&out, &r["update-walking-time-one-source"], "one source");
}
