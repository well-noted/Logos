//! The smallest worlds: one to four cells across and down, with every wrapping, both
//! boundaries, level ground, gaps and marked outlets. In a wrapping world this narrow a cell
//! meets itself or the same neighbor on two sides. Every primitive must finish, give no NaN,
//! and keep its own promises there too.

// A cell's index reads several grids at once here.
#![allow(clippy::needless_range_loop)]

mod common;

use common::assert_no_nan;
use logos_landscape::erosion::{self, Erosion, Exponent, LandDyn, Law, Options};
use logos_landscape::hydro::{self, FlowDirections, Method, NO_FLOW};
use logos_landscape::terrain::{self, Curvature};
use logos_landscape::walkers::{Settings, SplitMix, Walkers};
use logos_landscape::water::Water;
use logos_landscape::{Boundary, Error, Field, Grid, HEADINGS, cost, view};

const NODATA: f64 = -9999.0;

/// A few surfaces for a world of `len` cells: level, a ramp, uneven, and uneven with gaps.
fn surfaces(len: usize) -> Vec<Vec<f64>> {
    let uneven: Vec<f64> = (0..len)
        .map(|i| ((i * 7 + 3) % 5) as f64 + ((i * 3) % 4) as f64 * 0.25)
        .collect();
    let mut gaps = uneven.clone();
    gaps[len / 2] = NODATA;
    if len > 3 {
        gaps[len - 1] = f64::NAN;
    }
    vec![
        vec![2.0; len],
        (0..len).map(|i| i as f64).collect(),
        uneven,
        gaps,
        vec![NODATA; len],
    ]
}

#[test]
fn every_primitive_holds_on_the_smallest_worlds() {
    let mut worlds = 0;
    for width in 1..=4 {
        for height in 1..=4 {
            for (wrap_x, wrap_y) in [(false, false), (true, false), (false, true), (true, true)] {
                for boundary in [Boundary::Open, Boundary::Closed] {
                    for marked in [false, true] {
                        let mut grid = Grid::new(width, height, 10.0)
                            .unwrap()
                            .wrapping(wrap_x, wrap_y);
                        grid.boundary = boundary;
                        if marked {
                            grid.outlets = vec![0, grid.len() / 2];
                        }
                        for z in surfaces(grid.len()) {
                            check(&grid, &z);
                            let mut estimating = grid.clone();
                            estimating.edge_estimates = true;
                            estimating.earth_curvature = true;
                            check(&estimating, &z);
                            worlds += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(worlds, 16 * 4 * 2 * 2 * 5);
}

fn check(grid: &Grid, z: &[f64]) {
    let what = format!("{grid:?} on {z:?}");
    let len = grid.len();
    let data: Vec<usize> = (0..len).filter(|&i| !grid.is_missing(z[i])).collect();
    let mut out = vec![0.0; len];

    // Terrain: a number or NODATA everywhere, NODATA where there is no data.
    type Run = fn(&Grid, &[f64], &mut [f64]) -> Result<(), Error>;
    let runs: [Run; 6] = [
        terrain::slope,
        terrain::aspect,
        |g, z, o| terrain::curvature(g, z, Curvature::Profile, o),
        |g, z, o| terrain::curvature(g, z, Curvature::Plan, o),
        |g, z, o| terrain::curvature(g, z, Curvature::Tangential, o),
        |g, z, o| terrain::hillshade(g, z, 315.0, 45.0, o),
    ];
    for run in runs {
        run(grid, z, &mut out).unwrap();
        assert_no_nan(&out, &what);
        for i in 0..len {
            assert!(out[i] == NODATA || data.contains(&i), "{what}");
        }
    }

    // Filling: refused only when there is data and no outlet; otherwise never lower than the
    // surface, and filling again changes nothing.
    let outlets = grid.outlet_mask(z);
    let mut filled = vec![0.0; len];
    let surface = match hydro::fill_depressions(grid, z, &mut filled) {
        Ok(()) => {
            assert_no_nan(&filled, &what);
            for &i in &data {
                assert!(filled[i] >= z[i], "{what}");
            }
            let mut again = vec![0.0; len];
            hydro::fill_depressions(grid, &filled, &mut again).unwrap();
            assert_eq!(again, filled, "{what}");
            filled
        }
        Err(error) => {
            assert_eq!(error, Error::NoOutlet, "{what}");
            assert!(!data.is_empty() && outlets.iter().all(|&o| !o), "{what}");
            z.to_vec()
        }
    };

    // Directions: never uphill, never off the world, never in a loop; with D8 no water is
    // lost; with multiple flow directions none to rounding.
    for z in [z, &surface[..]] {
        let mut dirs = vec![0.0; len];
        hydro::flow_direction(grid, z, &mut dirs).unwrap();
        assert_no_nan(&dirs, &what);
        let mut ends = Vec::new();
        for &i in &data {
            let mut at = i;
            let mut steps = 0;
            while dirs[at] != NO_FLOW {
                let k = HEADINGS
                    .iter()
                    .position(|&h| h == dirs[at])
                    .expect("a heading");
                let to = grid.neighbor(at, k).expect("inside the world");
                assert!(z[to] <= z[at], "{what}: uphill from {at}");
                at = to;
                steps += 1;
                assert!(steps <= len, "{what}: a loop from {i}");
            }
            if at == i {
                ends.push(i);
            }
        }
        let mut acc = vec![0.0; len];
        hydro::flow_accumulation(grid, z, Method::D8, &mut acc).unwrap();
        assert_no_nan(&acc, &what);
        let total: f64 = ends.iter().map(|&i| acc[i]).sum();
        assert_eq!(total, data.len() as f64, "{what}");
        for p in [1.0, 5.0, 2.5] {
            hydro::flow_accumulation(grid, z, Method::Mfd(p), &mut acc).unwrap();
            assert_no_nan(&acc, &what);
            let total: f64 = ends.iter().map(|&i| acc[i]).sum();
            assert!((total - data.len() as f64).abs() < 1e-9, "{what}: {total}");
        }
        let flow = FlowDirections::new(grid, z).unwrap();
        let mut basins = vec![0.0; len];
        flow.basins(grid, &mut basins).unwrap();
        assert_no_nan(&basins, &what);
        hydro::flow_accumulation(grid, z, Method::D8, &mut acc).unwrap();
        for i in 0..len {
            let catchment = flow.catchment(grid, i).unwrap();
            if data.contains(&i) {
                assert_eq!(catchment.len() as f64, acc[i], "{what}");
                assert!(basins[i] >= 1.0, "{what}");
            } else {
                assert!(catchment.is_empty() && basins[i] == NODATA, "{what}");
            }
        }
    }

    // Travel: 0 at a source with data, never negative, and a path always ends.
    let cost_per_meter: Vec<f64> = z
        .iter()
        .map(|&v| if grid.is_missing(v) { v } else { v + 0.5 })
        .collect();
    let sources = [0, len - 1];
    for walking in [false, true] {
        if walking {
            cost::walking_time(grid, z, &sources, &mut out).unwrap();
        } else {
            cost::cost_distance(grid, &cost_per_meter, &sources, &mut out).unwrap();
        }
        assert_no_nan(&out, &what);
        for i in 0..len {
            if data.contains(&i) {
                assert!(out[i] >= 0.0, "{what}");
            } else {
                assert_eq!(out[i], NODATA, "{what}");
            }
        }
        for &source in &sources {
            assert!(!data.contains(&source) || out[source] == 0.0, "{what}");
        }
        for start in 0..len {
            let path = cost::cost_path(grid, &out, start).unwrap();
            assert_eq!(path.is_empty(), !data.contains(&start), "{what}");
            assert!(path.len() <= len, "{what}");
            if let Some(&end) = path.last() {
                assert_eq!(out[end], 0.0, "{what}: the path from {start} ends at {end}");
            }
        }
    }

    // Water: no depth below zero, no NaN, and rain in = stored + infiltrated + left.
    let mut depth = vec![0.3; len];
    let mut water = Water::new();
    let mut fallen = 0.0;
    let mut gone = 0.0;
    for _ in 0..12 {
        let moved = water
            .step(grid, z, &mut depth, 500.0, 40.0, 0.05, 2.0)
            .unwrap();
        fallen += moved.rain;
        gone += moved.infiltrated + moved.left;
    }
    assert_no_nan(&depth, &what);
    for i in 0..len {
        assert_eq!(depth[i] == NODATA, !data.contains(&i), "{what}");
    }
    let area = grid.cell_size() * grid.cell_size();
    let stored: f64 = data.iter().map(|&i| depth[i]).sum::<f64>() * area;
    let start = 0.3 * area * data.len() as f64;
    assert!(
        (stored + gone - start - fallen).abs() <= 1e-9 * (start + fallen).max(1.0),
        "{what}: {stored} stored, {gone} gone, {start} at first, {fallen} fallen"
    );
    water.discharge(grid, &mut out).unwrap();
    assert_no_nan(&out, &what);

    // The same by walkers.
    let mut depth = vec![0.3; len];
    let mut walkers = Walkers::new();
    let mut random = SplitMix(9);
    let settings = Settings {
        crowd: 4,
        ..Settings::default()
    };
    let mut fallen = 0.0;
    let mut gone = 0.0;
    for _ in 0..12 {
        let moved = walkers
            .step(
                grid,
                z,
                &mut depth,
                500.0,
                40.0,
                0.05,
                2.0,
                &settings,
                &mut random,
            )
            .unwrap();
        fallen += moved.rain;
        gone += moved.infiltrated + moved.left;
    }
    assert_no_nan(&depth, &what);
    for i in 0..len {
        assert_eq!(depth[i] == NODATA, !data.contains(&i), "{what}");
    }
    let stored: f64 = data.iter().map(|&i| depth[i]).sum::<f64>() * area;
    assert!(
        (stored + gone - start - fallen).abs() <= 1e-9 * (start + fallen).max(1.0),
        "{what}: walkers: {stored} stored, {gone} gone, {start} at first, {fallen} fallen"
    );
    assert!(walkers.count() <= 4 * len, "{what}");

    // Erosion: a year leaves no NaN, takes nothing below the rock, and changes no cell
    // without data; soil creep adds up to nothing; the least-cost accumulation loses no water.
    let erosion = Erosion {
        law: Law::StreamPower {
            rain: 100.0,
            storm_seconds: 86_400.0,
            manning: Field::Even(0.03),
            m: Exponent::M,
            n: Exponent::N,
        },
        k: Field::Even(0.3),
        c: Field::Even(0.1),
        p: Field::Even(1.0),
        density: Field::Even(1218.4),
        storms: 20.0,
        peak: 0.05,
    };
    let rock: Vec<f64> = z
        .iter()
        .map(|&v| if grid.is_missing(v) { v } else { v - 0.2 })
        .collect();
    let mut eroding = z.to_vec();
    for _ in 0..3 {
        erosion::erosion_step(
            grid,
            &mut eroding,
            &rock,
            &erosion,
            &Options::default(),
            None,
        )
        .unwrap();
    }
    for i in 0..len {
        if data.contains(&i) {
            assert!(eroding[i].is_finite() && eroding[i] >= rock[i], "{what}");
        } else {
            assert!(grid.is_missing(eroding[i]), "{what}");
        }
    }
    let mut zoned = z.to_vec();
    for cutoffs in [[0.09, 0.65, 2.2], [0.0, 0.0, 0.0], [1e9, 1e9, 1e9]] {
        let settings = LandDyn {
            cutoffs,
            c: Field::Even(0.1),
            ..LandDyn::default()
        };
        erosion::landdyn_step(
            grid,
            &mut zoned,
            &rock,
            &settings,
            &Options::default(),
            None,
        )
        .unwrap();
    }
    for i in 0..len {
        if data.contains(&i) {
            assert!(zoned[i].is_finite() && zoned[i] >= rock[i], "{what}");
        } else {
            assert!(grid.is_missing(zoned[i]), "{what}");
        }
    }
    erosion::hillslope_diffusion(grid, z, 0.01, 100.0, &mut out).unwrap();
    assert_no_nan(&out, &what);
    let crept: f64 = data.iter().map(|&i| out[i]).sum();
    assert!(crept.abs() < 1e-12, "{what}: {crept}");
    hydro::flow_accumulation(grid, z, Method::LeastCost(5.0), &mut out).unwrap();
    assert_no_nan(&out, &what);
    for &i in &data {
        assert!(
            out[i] >= 1.0 - 1e-12 && out[i] <= data.len() as f64 + 1e-9,
            "{what}"
        );
    }

    // Sight: a cell with data sees itself and its neighbors; one without sees nothing.
    for from in 0..len {
        let seen = view::viewshed(grid, z, from, 1.75, 0.0, f64::INFINITY).unwrap();
        if !data.contains(&from) {
            assert!(seen.is_empty(), "{what}");
            continue;
        }
        assert!(seen.contains(&from), "{what}");
        assert!(seen.iter().all(|i| data.contains(i)), "{what}");
        for k in 0..8 {
            if let Some(n) = grid.neighbor(from, k)
                && data.contains(&n)
            {
                assert!(
                    view::visible(grid, z, from, n, 1.75, 0.0).unwrap(),
                    "{what}"
                );
            }
        }
    }
}
