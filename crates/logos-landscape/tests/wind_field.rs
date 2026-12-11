//! Local wind fields from terrain: the factor on a ridge against RWEQ's own speed-up equation,
//! a hill and a hollow with their known order, and the factors in the wind erosion step.

#![allow(clippy::needless_range_loop)]

mod common;

use common::{assert_no_nan, assert_same_bits, blank};
use logos_landscape::wind::{self, Options, Outputs, Surface, Weather};
use logos_landscape::wind_field::{terrain_factor, terrain_factors};
use logos_landscape::{Field, Grid};

const NORTH: usize = 0;
const NORTH_EAST: usize = 1;
const EAST: usize = 2;
const WEST: usize = 6;

/// A ridge running north to south across a world `width` cells wide: `z = H a² / (a² + x²)`,
/// `x` the distance east of the middle column's center.
fn ridge(grid: &Grid, height: f64, half_width: f64) -> Vec<f64> {
    let middle = (grid.width() / 2) as f64;
    (0..grid.len())
        .map(|cell| {
            let x = (grid.col(cell) as f64 - middle) * grid.cell_size();
            height * half_width * half_width / (half_width * half_width + x * x)
        })
        .collect()
}

/// Fryrear, Chen and Lester (2001), equation 20, p. 272: the wind over a hill of height `HH`
/// and half-width `a`, at `x` from its crest, as a multiple of the wind far away:
/// `1 + (HH a / (a² + x²)) ((a² - x²) / (a² + x²))`.
fn equation_20(height: f64, a: f64, x: f64) -> f64 {
    1.0 + (height * a / (a * a + x * x)) * ((a * a - x * x) / (a * a + x * x))
}

#[test]
fn a_ridge_speeds_the_wind_as_rweqs_hill_equation_says() {
    // A ridge 20 m high with a half-width of 200 m, on 10 m cells, 8 km of ground.
    let grid = Grid::new(801, 3, 10.0).unwrap();
    let (height, a) = (20.0, 200.0);
    let z = ridge(&grid, height, a);
    let mut factor = blank(&grid);
    terrain_factor(&grid, &z, WEST, &mut factor).unwrap();
    let middle = 400;
    // On the crest the wind is faster by H / a: a tenth.
    let crest = factor[grid.index(1, middle)];
    assert!((crest - 1.1).abs() < 0.001, "{crest}");
    // Along the whole ridge the factor is the equation's, to a thousandth of the wind.
    for col in 100..701 {
        let x = (col as f64 - middle as f64) * 10.0;
        let want = equation_20(height, a, x);
        let got = factor[grid.index(1, col)];
        assert!(
            (got - want).abs() < 0.001,
            "{x} m from the crest: {got} and {want}"
        );
    }
    // Unchanged at the half-width, slowest at the foot (a sqrt 3 from the crest, by H / 8a).
    let at = |meters: f64| factor[grid.index(1, (middle as f64 + meters / 10.0).round() as usize)];
    assert!((at(200.0) - 1.0).abs() < 0.001 && (at(-200.0) - 1.0).abs() < 0.001);
    let foot = at(200.0 * 3f64.sqrt());
    assert!((foot - (1.0 - height / (8.0 * a))).abs() < 0.001, "{foot}");
    assert!(at(340.0) < at(250.0) && at(340.0) < at(600.0));
    // Far away the wind is the regional wind.
    assert!((at(3000.0) - 1.0).abs() < 0.002);
    // Every row is the same, and the wind from the east sees the same ridge.
    for col in 0..801 {
        assert_eq!(
            factor[grid.index(0, col)].to_bits(),
            factor[grid.index(2, col)].to_bits()
        );
    }
    let mut from_east = blank(&grid);
    terrain_factor(&grid, &z, EAST, &mut from_east).unwrap();
    for cell in 0..grid.len() {
        assert!((from_east[cell] - factor[cell]).abs() < 1e-12);
    }
    // Along the ridge the ground is level, and the wind is the regional wind exactly.
    let mut along = blank(&grid);
    terrain_factor(&grid, &z, NORTH, &mut along).unwrap();
    assert!(along.iter().all(|&f| f == 1.0));
}

#[test]
fn a_hill_is_exposed_and_a_hollow_is_sheltered() {
    let n = 41;
    let grid = Grid::new(n, n, 50.0).unwrap();
    let bump = |height: f64| -> Vec<f64> {
        (0..grid.len())
            .map(|cell| {
                let x = (grid.col(cell) as f64 - 20.0) * 50.0;
                let y = (grid.row(cell) as f64 - 20.0) * 50.0;
                1000.0 + height * (-(x * x + y * y) / (2.0 * 300.0 * 300.0)).exp()
            })
            .collect()
    };
    let center = grid.index(20, 20);
    let hill = terrain_factors(&grid, &bump(40.0)).unwrap();
    let hollow = terrain_factors(&grid, &bump(-40.0)).unwrap();
    for heading in 0..8 {
        let (up, down) = (&hill[heading], &hollow[heading]);
        assert_no_nan(up, "a wind factor");
        // The top of the hill is the windiest cell, the bottom of the hollow the stillest.
        let most = up.iter().copied().fold(0.0, f64::max);
        let least = down.iter().copied().fold(2.0, f64::min);
        assert_eq!(up[center], most, "heading {heading}");
        assert_eq!(down[center], least, "heading {heading}");
        assert!(up[center] > 1.05 && down[center] < 0.95);
        // A hollow is a hill upside down: the two factors are as far from 1.
        for cell in 0..grid.len() {
            assert!((up[cell] - 1.0 + (down[cell] - 1.0)).abs() < 1e-12);
            assert!((0.0..=2.0).contains(&up[cell]));
        }
        // The corner of the world, far from the hill along any wind, is at the regional wind.
        assert!((up[0] - 1.0).abs() < 0.02, "{}", up[0]);
        // The opposite heading gives the same grid.
        for cell in 0..grid.len() {
            assert!((up[cell] - hill[(heading + 4) % 8][cell]).abs() < 1e-12);
        }
    }
    // At the foot of the hill along the wind the air is slowed: three widths upwind and
    // downwind of the top, on the west wind's line and on the north-east wind's.
    let west = &hill[WEST];
    assert!(west[grid.index(20, 8)] < 1.0 && west[grid.index(20, 32)] < 1.0);
    let diagonal = &hill[NORTH_EAST];
    assert!(diagonal[grid.index(11, 29)] < 1.0 && diagonal[grid.index(29, 11)] < 1.0);
    // Level ground and a plane tilted the wind's way far from its ends leave the wind alone.
    let flat = terrain_factors(&grid, &vec![250.0; grid.len()]).unwrap();
    assert!(flat.iter().all(|g| g.iter().all(|&f| f == 1.0)));
    // A second call gives the same bits.
    let again = terrain_factors(&grid, &bump(40.0)).unwrap();
    for heading in 0..8 {
        assert_same_bits(&hill[heading], &again[heading], "the factors");
    }
}

#[test]
fn cliffs_gaps_and_wrapping_are_handled() {
    let grid = Grid::new(9, 1, 30.0).unwrap();
    // A cliff of 300 m between two cells is far outside the theory: the factor is held
    // within 0 to 2.
    let cliff = [0.0, 0.0, 0.0, 0.0, 300.0, 300.0, 300.0, 300.0, 300.0];
    let mut factor = blank(&grid);
    terrain_factor(&grid, &cliff, WEST, &mut factor).unwrap();
    assert_eq!(factor[4], 2.0);
    assert_eq!(factor[3], 0.0);
    assert!(factor.iter().all(|f| (0.0..=2.0).contains(f)));
    // A cell without an elevation gets NODATA and ends the line: the cells either side of it
    // don't feel each other's ground.
    let mut holed = cliff;
    holed[4] = f64::NAN;
    terrain_factor(&grid, &holed, WEST, &mut factor).unwrap();
    assert_eq!(factor[4], grid.nodata);
    for col in [0, 1, 2, 3, 5, 6, 7, 8] {
        assert_eq!(factor[col], 1.0, "column {col}");
    }
    // What is refused.
    assert!(terrain_factor(&grid, &cliff[..5], WEST, &mut factor).is_err());
    assert!(terrain_factor(&grid, &cliff, 8, &mut factor).is_err());
    let tube = grid.wrapping(true, false);
    let error = terrain_factor(&tube, &cliff, WEST, &mut factor)
        .unwrap_err()
        .to_string();
    assert!(error.contains("wraps"), "{error}");
}

#[test]
fn the_factors_drive_the_wind_erosion_step() {
    // A ridge across a west wind: its crest loses more soil than the level ground far from
    // it, and its foot less.
    let grid = Grid::new(121, 2, 50.0).unwrap();
    let z = ridge(&grid, 30.0, 300.0);
    let factors = terrain_factors(&grid, &z).unwrap();
    let surface = Surface::bare(85.0, 10.0, 4.0);
    let mut weather = Weather::new(8.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0], 1.0);
    let (mut qmax, mut s) = (blank(&grid), blank(&grid));
    wind::factors(
        &grid,
        &surface,
        &weather,
        &Options::default(),
        WEST,
        &mut qmax,
        &mut s,
    )
    .unwrap();
    let level = qmax[0];
    assert!(qmax.iter().all(|&q| q == level));
    weather.heading_factor = Some(std::array::from_fn(|k| Field::Varied(&factors[k])));
    wind::factors(
        &grid,
        &surface,
        &weather,
        &Options::default(),
        WEST,
        &mut qmax,
        &mut s,
    )
    .unwrap();
    let crest = grid.index(0, 60);
    let foot = grid.index(0, 60 + 10);
    assert!(qmax[crest] > 1.3 * level, "{} and {level}", qmax[crest]);
    assert!(qmax[foot] < level);
    assert!((qmax[0] / level - 1.0).abs() < 0.05);
    // The step runs with them and its account balances.
    let mut loss = blank(&grid);
    let balance = wind::step(
        &grid,
        &surface,
        &weather,
        &Options::default(),
        Outputs {
            loss: Some(&mut loss),
            ..Outputs::default()
        },
    )
    .unwrap();
    assert!(balance.eroded > 0.0);
    assert!(balance.residual().abs() <= 1e-12 * balance.eroded);
    // The wind picks up as it climbs to the crest and lays down as it slows beyond it.
    assert!(balance.deposited > 0.0);
}
