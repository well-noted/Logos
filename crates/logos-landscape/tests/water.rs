//! The water step, the stable time step, discharge, infiltration and event runoff: what must
//! hold exactly (still water stays still, water is neither made nor lost, no depth below zero),
//! and a steady flow down a plane against kinematic wave theory.

// A cell's index reads several grids at once here.
#![allow(clippy::needless_range_loop)]

mod common;

use common::{all_cases, assert_no_nan, assert_same_bits, blank, rolled};
use logos_landscape::synthetic;
use logos_landscape::water::{self, Balance, COURANT, GRAVITY, Water};
use logos_landscape::{Boundary, Error, Grid};

const NODATA: f64 = -9999.0;

fn volume(grid: &Grid, depth: &[f64]) -> f64 {
    let area = grid.cell_size() * grid.cell_size();
    depth.iter().filter(|&&h| h != NODATA).sum::<f64>() * area
}

/// Steps `seconds` of rain at the stable time step (at most 5 s), adding up what moved.
#[allow(clippy::too_many_arguments)]
fn run(
    water: &mut Water,
    grid: &Grid,
    z: &[f64],
    depth: &mut [f64],
    rain: f64,
    infiltration: f64,
    manning: f64,
    seconds: f64,
) -> Balance {
    let mut total = Balance::default();
    let mut clock = 0.0;
    while clock < seconds {
        let dt = water::stable_dt(grid, depth, 5.0)
            .unwrap()
            .min(seconds - clock);
        let moved = water
            .step(grid, z, depth, rain, infiltration, manning, dt)
            .unwrap();
        total.rain += moved.rain;
        total.infiltrated += moved.infiltrated;
        total.left += moved.left;
        clock += dt;
    }
    total
}

#[test]
fn still_water_stays_still() {
    // A lake with a level surface over an uneven bed, walls all around: nothing moves, to the
    // last bit, whatever the time step.
    let case = synthetic::case("rough");
    let mut grid = case.grid.clone();
    grid.boundary = Boundary::Closed;
    let surface = 130.0;
    let lake: Vec<f64> = case.elevation.iter().map(|z| surface - z).collect();
    assert!(lake.iter().all(|&h| h > 1.0));
    let mut depth = lake.clone();
    let mut water = Water::new();
    for dt in [0.1, 1.0, 30.0] {
        let moved = water
            .step(&grid, &case.elevation, &mut depth, 0.0, 0.0, 0.03, dt)
            .unwrap();
        assert_eq!(moved, Balance::default());
        assert_same_bits(&depth, &lake, "the lake");
    }
    let mut flow = blank(&grid);
    water.discharge(&grid, &mut flow).unwrap();
    assert!(flow.iter().all(|&q| q == 0.0));
    // A dry world stays dry.
    let mut dry = blank(&grid);
    water
        .step(&grid, &case.elevation, &mut dry, 0.0, 0.0, 0.03, 10.0)
        .unwrap();
    assert!(dry.iter().all(|&h| h == 0.0));
}

#[test]
fn water_is_neither_made_nor_lost() {
    for case in all_cases() {
        let grid = &case.grid;
        let z = &case.elevation;
        for (rain, infiltration) in [(60.0, 0.0), (60.0, 20.0), (10.0, 30.0)] {
            let mut depth = blank(grid);
            let mut water = Water::new();
            let seconds = if grid.len() > 1000 { 240.0 } else { 900.0 };
            let moved = run(
                &mut water,
                grid,
                z,
                &mut depth,
                rain,
                infiltration,
                0.05,
                seconds,
            );
            assert_no_nan(&depth, case.name);
            for i in 0..grid.len() {
                if grid.is_missing(z[i]) {
                    assert_eq!(depth[i], NODATA);
                } else {
                    assert!(depth[i] >= 0.0, "{} cell {i}: {}", case.name, depth[i]);
                }
            }
            let stored = volume(grid, &depth);
            let accounted = stored + moved.infiltrated + moved.left;
            assert!(
                (accounted - moved.rain).abs() <= 1e-10 * moved.rain,
                "{} rain {rain} infiltration {infiltration}: {} m3 of rain, {accounted} accounted for",
                case.name,
                moved.rain
            );
            // The rain that fell is the rate times the time times the area with data.
            let cells = z.iter().filter(|&&v| !grid.is_missing(v)).count() as f64;
            let expected = rain / 3_600_000.0 * seconds * cells * 100.0;
            assert!(
                (moved.rain - expected).abs() <= 1e-9 * expected,
                "{}",
                case.name
            );
            if infiltration > rain {
                // Everything soaks in where it falls.
                assert_eq!((stored, moved.left), (0.0, 0.0));
                assert!((moved.infiltrated - moved.rain).abs() <= 1e-12 * moved.rain);
            } else if !grid.wrap_y {
                assert!(moved.left > 0.0, "{}: water reaches the outlets", case.name);
            }
        }
    }
}

#[test]
fn rain_in_a_walled_world_only_gathers() {
    let case = synthetic::case("pit");
    let mut grid = case.grid.clone();
    grid.boundary = Boundary::Closed;
    let z = &case.elevation;
    let mut depth = blank(&grid);
    let mut water = Water::new();
    let moved = run(&mut water, &grid, z, &mut depth, 100.0, 0.0, 0.05, 1800.0);
    assert_eq!(moved.left, 0.0);
    let stored = volume(&grid, &depth);
    assert!((stored - moved.rain).abs() <= 1e-10 * moved.rain);
    // It gathers in the hollow: the deepest water is at the hollow's lowest cell, and the
    // high ground is nearly dry.
    let lowest = (0..grid.len())
        .min_by(|&a, &b| z[a].total_cmp(&z[b]))
        .unwrap();
    let deepest = (0..grid.len())
        .max_by(|&a, &b| depth[a].total_cmp(&depth[b]))
        .unwrap();
    assert_eq!(deepest, lowest);
    let highest = (0..grid.len())
        .max_by(|&a, &b| z[a].total_cmp(&z[b]))
        .unwrap();
    assert!(
        depth[lowest] > 0.5 && depth[highest] < 0.01,
        "{} and {}",
        depth[lowest],
        depth[highest]
    );
    // Left alone, each pond comes to rest with a level surface: neighboring cells that are
    // both under water stand at the same level.
    run(&mut water, &grid, z, &mut depth, 0.0, 0.0, 0.05, 7200.0);
    let mut joined = 0;
    for i in 0..grid.len() {
        for k in [2, 4] {
            if let Some(n) = grid.neighbor(i, k)
                && depth[i] > 0.05
                && depth[n] > 0.05
            {
                let apart = (z[i] + depth[i]) - (z[n] + depth[n]);
                assert!(apart.abs() < 0.01, "cells {i} and {n}: {apart} m apart");
                joined += 1;
            }
        }
    }
    assert!(joined > 20, "{joined} pairs of cells under water");
    assert!((volume(&grid, &depth) - stored).abs() <= 1e-9 * stored);
}

#[test]
fn steady_rain_on_a_plane_follows_the_kinematic_wave() {
    // A strip 60 cells long that falls 1% to the east, with a wall at its west end and an
    // outlet at its east end. Under steady rain the flow per meter of width at a distance x
    // from the wall comes to rain × x, and the depth to what Manning's equation gives for it:
    // h = (n q / sqrt(S))^(3/5).
    let (cells, cell, fall, n, rain) = (60, 10.0, 0.01, 0.03, 50.0);
    let mut grid = Grid::new(cells, 1, cell).unwrap();
    grid.boundary = Boundary::Closed;
    grid.outlets = vec![cells - 1];
    let z: Vec<f64> = (0..cells).map(|i| 100.0 - fall * cell * i as f64).collect();
    let mut depth = blank(&grid);
    let mut water = Water::new();
    run(
        &mut water,
        &grid,
        &z,
        &mut depth,
        rain,
        0.0,
        n,
        2.0 * 3600.0,
    );
    let before = depth.clone();
    let moved = run(&mut water, &grid, &z, &mut depth, rain, 0.0, n, 600.0);
    // Steady: the depths have stopped changing and what leaves is what falls.
    for i in 0..cells {
        assert!(
            (depth[i] - before[i]).abs() < 1e-6,
            "cell {i}: {} then {}",
            before[i],
            depth[i]
        );
    }
    assert!(
        (moved.left - moved.rain).abs() < 1e-3 * moved.rain,
        "{} of {}",
        moved.left,
        moved.rain
    );
    let per_second = rain / 3_600_000.0;
    let mut flow = blank(&grid);
    water.discharge(&grid, &mut flow).unwrap();
    for i in 5..cells - 5 {
        // The rain that fell upslope of the cell's middle.
        let q = per_second * cell * (i as f64 + 0.5);
        let expected = (n * q / f64::sqrt(fall)).powf(0.6);
        assert!(
            (depth[i] - expected).abs() < 0.05 * expected,
            "cell {i}: {} m for {expected} m",
            depth[i]
        );
        assert!(
            (flow[i] - q * cell).abs() < 0.02 * q * cell,
            "cell {i}: {} m3/s",
            flow[i]
        );
    }
}

#[test]
fn a_step_is_the_formula() {
    // Two cells on a level bed, 1 m of water in the west one, walls around. From rest, the flow
    // with gravity alone is c = g hf dt (η_a - η_b) / L with hf = 1: 0.980665 m²/s for dt = 1
    // and L = 10. Friction b = g dt n² / hf^(7/3) brings it to q = 2c / (1 + sqrt(1 + 4 b c)),
    // and the west cell loses q dt / L.
    let mut grid = Grid::new(2, 1, 10.0).unwrap();
    grid.boundary = Boundary::Closed;
    let z = [0.0, 0.0];
    let mut depth = [1.0, 0.0];
    let mut water = Water::new();
    water
        .step(&grid, &z, &mut depth, 0.0, 0.0, 0.03, 1.0)
        .unwrap();
    let free = GRAVITY / 10.0;
    let friction = GRAVITY * 0.03 * 0.03;
    let q = 2.0 * free / (1.0 + f64::sqrt(1.0 + 4.0 * friction * free));
    assert!((q - 0.97232).abs() < 1e-5, "{q}");
    // It solves q (1 + b q) = c.
    assert!((q * (1.0 + friction * q) - free).abs() < 1e-15);
    assert!((depth[0] - (1.0 - q / 10.0)).abs() < 1e-15);
    assert!((depth[1] - q / 10.0).abs() < 1e-15);
    let mut flow = [0.0; 2];
    water.discharge(&grid, &mut flow).unwrap();
    // Each cell has the flow on one of its two east-west edges: half of q, times the cell size.
    assert!((flow[0] - q / 2.0 * 10.0).abs() < 1e-14);
    assert_eq!(flow[0], flow[1]);
    // The second step starts from the first step's flow.
    let (ha, hb) = (depth[0], depth[1]);
    let through = ha.max(hb);
    let free = q - GRAVITY * through * (hb - ha) / 10.0;
    let friction = GRAVITY * 0.03 * 0.03 / through.powf(7.0 / 3.0);
    let expected = 2.0 * free / (1.0 + f64::sqrt(1.0 + 4.0 * friction * free));
    water
        .step(&grid, &z, &mut depth, 0.0, 0.0, 0.03, 1.0)
        .unwrap();
    assert!(
        (depth[1] - (hb + expected / 10.0)).abs() < 1e-14,
        "{}",
        depth[1]
    );
    // Without friction it is the flow with gravity alone.
    let mut depth = [1.0, 0.0];
    Water::new()
        .step(&grid, &z, &mut depth, 0.0, 0.0, 0.0, 1.0)
        .unwrap();
    assert!((depth[1] - GRAVITY / 100.0).abs() < 1e-15);
    // A step too long for the water there: the west cell gives all it has and no more.
    let mut depth = [1.0, 0.0];
    let mut water = Water::new();
    water
        .step(&grid, &z, &mut depth, 0.0, 0.0, 0.03, 60.0)
        .unwrap();
    assert_eq!(depth, [0.0, 1.0]);
    // A bed step higher than the water holds it back.
    let mut depth = [1.0, 0.0];
    let mut water = Water::new();
    water
        .step(&grid, &[0.0, 1.5], &mut depth, 0.0, 0.0, 0.03, 1.0)
        .unwrap();
    assert_eq!(depth, [1.0, 0.0]);
}

#[test]
fn outlets_take_the_water_that_reaches_them() {
    // Open boundary: every edge cell is an outlet, so a world of one row is all outlets and
    // rain leaves as it falls.
    let grid = Grid::new(5, 1, 10.0).unwrap();
    let z = [3.0; 5];
    let mut depth = [0.0; 5];
    let mut water = Water::new();
    let moved = water
        .step(&grid, &z, &mut depth, 36.0, 0.0, 0.03, 100.0)
        .unwrap();
    assert_eq!(depth, [0.0; 5]);
    assert!((moved.rain - 0.001 * 500.0).abs() < 1e-12 && (moved.left - moved.rain).abs() < 1e-12);
    // A cell beside a gap in the data is an outlet too; the gap itself is outside the world.
    let grid = Grid::new(5, 5, 10.0).unwrap();
    let mut z = vec![3.0; 25];
    z[6] = NODATA;
    let mut depth = vec![0.5; 25];
    let mut water = Water::new();
    water
        .step(&grid, &z, &mut depth, 0.0, 0.0, 0.03, 1.0)
        .unwrap();
    assert_eq!(depth[6], NODATA);
    assert_eq!(depth[12], 0.0, "beside the gap, diagonally");
    assert!(depth[18] > 0.0);
    let mut flow = vec![0.0; 25];
    water.discharge(&grid, &mut flow).unwrap();
    assert_eq!(flow[6], NODATA);
    assert_no_nan(&flow, "discharge");
}

#[test]
fn a_wrapping_world_flows_the_same_from_any_origin() {
    let case = synthetic::case("waves-torus");
    let grid = &case.grid;
    let (down, right) = (4, 9);
    let mut moved_grid = grid.clone();
    moved_grid.outlets = grid
        .outlets
        .iter()
        .map(|&cell| common::rolled_index(grid, cell, down, right))
        .collect();
    let moved_z = rolled(grid, &case.elevation, down, right);
    let mut here = blank(grid);
    let mut there = blank(grid);
    let (mut water_here, mut water_there) = (Water::new(), Water::new());
    for _ in 0..200 {
        let a = water_here
            .step(grid, &case.elevation, &mut here, 80.0, 5.0, 0.04, 2.0)
            .unwrap();
        let b = water_there
            .step(&moved_grid, &moved_z, &mut there, 80.0, 5.0, 0.04, 2.0)
            .unwrap();
        assert_eq!(a.left.to_bits(), b.left.to_bits());
    }
    assert_same_bits(
        &rolled(grid, &here, down, right),
        &there,
        "depth on a torus",
    );
    let mut flow_here = blank(grid);
    let mut flow_there = blank(grid);
    water_here.discharge(grid, &mut flow_here).unwrap();
    water_there.discharge(&moved_grid, &mut flow_there).unwrap();
    assert_same_bits(
        &rolled(grid, &flow_here, down, right),
        &flow_there,
        "discharge on a torus",
    );
    assert!(here.iter().any(|&h| h > 0.01));
}

#[test]
fn rain_infiltration_and_roughness_may_vary_by_cell() {
    let mut grid = Grid::new(4, 4, 10.0).unwrap();
    grid.boundary = Boundary::Closed;
    let z = vec![1.0; 16];
    // Rain on the west half only, infiltration on the top row only: after a step too short to
    // move much, the pattern shows.
    let rain: Vec<f64> = (0..16)
        .map(|i| if i % 4 < 2 { 36.0 } else { 0.0 })
        .collect();
    let soak: Vec<f64> = (0..16).map(|i| if i < 4 { 360.0 } else { 0.0 }).collect();
    let rough: Vec<f64> = vec![0.05; 16];
    let mut depth = blank(&grid);
    let mut water = Water::new();
    let moved = water
        .step(&grid, &z, &mut depth, &rain, &soak, &rough, 100.0)
        .unwrap();
    assert!((moved.rain - 8.0 * 0.001 * 100.0).abs() < 1e-12);
    assert!((moved.infiltrated - 2.0 * 0.001 * 100.0).abs() < 1e-12);
    assert!((volume(&grid, &depth) + moved.infiltrated - moved.rain).abs() < 1e-12);
    // A missing rain or infiltration value counts as none.
    let mut gaps = rain.clone();
    gaps[5] = NODATA;
    let mut depth = blank(&grid);
    let moved = Water::new()
        .step(&grid, &z, &mut depth, &gaps, 0.0, 0.05, 100.0)
        .unwrap();
    assert!((moved.rain - 7.0 * 0.001 * 100.0).abs() < 1e-12);
    // What is refused.
    let mut water = Water::new();
    for (rain, soak, n, dt) in [
        (-1.0, 0.0, 0.03, 1.0),
        (1.0, -1.0, 0.03, 1.0),
        (1.0, 0.0, -0.03, 1.0),
        (1.0, 0.0, 0.03, -1.0),
        (f64::NAN, 0.0, 0.03, 1.0),
        (1.0, 0.0, 0.03, f64::INFINITY),
    ] {
        assert!(matches!(
            water.step(&grid, &z, &mut depth, rain, soak, n, dt),
            Err(Error::Argument(_))
        ));
    }
    let mut negative = vec![0.1; 16];
    negative[3] = -0.2;
    let message = water
        .step(&grid, &z, &mut negative, 0.0, 0.0, 0.03, 1.0)
        .unwrap_err()
        .to_string();
    assert_eq!(
        message,
        "a water depth can't be negative: patch number 3 has -0.2"
    );
    assert!(
        water
            .step(&grid, &z[1..], &mut depth, 0.0, 0.0, 0.03, 1.0)
            .is_err()
    );
    assert!(
        water
            .step(&grid, &z, &mut depth, &rain[1..], 0.0, 0.03, 1.0)
            .is_err()
    );
    // Rain too heavy for a number is refused rather than written as an infinite depth.
    let mut depth = vec![0.0; 16];
    assert!(matches!(
        Water::new().step(&grid, &z, &mut depth, 1e300, 0.0, 0.03, 1e10),
        Err(Error::Argument(_))
    ));
    // A world of another shape with as many cells starts from rest: no flow is carried over.
    let mut water = Water::new();
    let mut depth = vec![0.0; 16];
    depth[5] = 1.0;
    water
        .step(&grid, &z, &mut depth, 0.0, 0.0, 0.03, 0.5)
        .unwrap();
    let mut long = Grid::new(16, 1, 10.0).unwrap();
    long.boundary = Boundary::Closed;
    let mut level = vec![0.2; 16];
    let moved = water
        .step(&long, &z, &mut level, 0.0, 0.0, 0.03, 0.5)
        .unwrap();
    assert_eq!(moved, Balance::default());
    assert_eq!(
        level,
        vec![0.2; 16],
        "still water in the new world stays still"
    );
    // Without friction the formula still holds (the paper's scheme with n = 0).
    let mut depth = vec![0.0; 16];
    depth[5] = 1.0;
    Water::new()
        .step(&grid, &z, &mut depth, 0.0, 0.0, 0.0, 0.5)
        .unwrap();
    assert_no_nan(&depth, "no friction");
    assert!((depth.iter().sum::<f64>() - 1.0).abs() < 1e-14);
}

#[test]
fn the_stable_step_is_the_courant_condition() {
    let grid = Grid::new(3, 2, 10.0).unwrap();
    let depth = [0.0, 0.5, 2.0, NODATA, f64::NAN, 0.1];
    let expected = COURANT * 10.0 / (GRAVITY * 2.0f64).sqrt();
    assert_eq!(water::stable_dt(&grid, &depth, 60.0).unwrap(), expected);
    assert!((expected - 1.5806).abs() < 1e-4);
    // The limit is the answer when it is smaller, and when the world is dry.
    assert_eq!(water::stable_dt(&grid, &depth, 1.0).unwrap(), 1.0);
    assert_eq!(water::stable_dt(&grid, &[0.0; 6], 60.0).unwrap(), 60.0);
    assert_eq!(water::stable_dt(&grid, &[NODATA; 6], 60.0).unwrap(), 60.0);
    for limit in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(water::stable_dt(&grid, &depth, limit).is_err());
    }
    assert!(water::stable_dt(&grid, &depth[1..], 60.0).is_err());
    assert_eq!((GRAVITY, COURANT), (9.806_65, 0.7));
}

#[test]
fn infiltration_fills_the_soil_and_no_more() {
    let grid = Grid::new(5, 1, 10.0).unwrap();
    // 36 mm/h for 100 s is 1 mm. In turn: plenty of water and room; little water; little room;
    // no water; a missing depth.
    let mut depth = [0.01, 0.0004, 0.01, 0.0, NODATA];
    let mut room = [0.5, 0.5, 0.0003, 0.5, 0.5];
    let moved = water::infiltrate(&grid, &mut depth, &mut room, 36.0, 100.0).unwrap();
    assert!((depth[0] - 0.009).abs() < 1e-15 && (room[0] - 0.499).abs() < 1e-15);
    assert_eq!((depth[1], room[1]), (0.0, 0.5 - 0.0004));
    assert_eq!((depth[2], room[2]), (0.01 - 0.0003, 0.0));
    assert_eq!((depth[3], room[3]), (0.0, 0.5));
    assert_eq!((depth[4], room[4]), (NODATA, 0.5));
    assert!((moved - (0.001 + 0.0004 + 0.0003) * 100.0).abs() < 1e-12);
    // A rate per cell; what is refused.
    let rates = [0.0, 36.0, 36.0, 36.0, 36.0];
    let mut depth = [0.01; 5];
    let mut room = [0.5; 5];
    water::infiltrate(&grid, &mut depth, &mut room, &rates[..], 100.0).unwrap();
    assert_eq!(depth[0], 0.01);
    assert!(depth[1] < 0.01);
    assert!(water::infiltrate(&grid, &mut depth, &mut room, -1.0, 100.0).is_err());
    assert!(water::infiltrate(&grid, &mut depth, &mut room, 1.0, f64::NAN).is_err());
    assert!(water::infiltrate(&grid, &mut depth, &mut room[1..], 1.0, 1.0).is_err());
}

#[test]
fn the_curve_number_gives_the_storms_runoff() {
    let grid = Grid::new(4, 1, 10.0).unwrap();
    let mut out = [0.0; 4];
    // CN 80: S = 63.5 mm, Ia = 12.7 mm. A 100 mm storm runs off (87.3)² / 150.8 = 50.54 mm.
    water::runoff_curve_number(&grid, 100.0, 80.0, &mut out).unwrap();
    assert!((out[0] - 87.3 * 87.3 / 150.8).abs() < 1e-12 && (out[0] - 50.54).abs() < 0.01);
    // A storm smaller than the initial abstraction gives none; CN 100 sheds everything.
    let rain = [100.0, 12.0, 30.0, NODATA];
    let cn = [80.0, 80.0, 100.0, 80.0];
    water::runoff_curve_number(&grid, &rain[..], &cn[..], &mut out).unwrap();
    assert!((out[0] - 50.54).abs() < 0.01);
    assert_eq!(&out[1..], [0.0, 30.0, NODATA]);
    // The runoff never exceeds the rain and grows with the curve number.
    let mut last = 0.0;
    for cn in [30.0, 50.0, 70.0, 90.0, 99.0] {
        water::runoff_curve_number(&grid, 60.0, cn, &mut out).unwrap();
        assert!(out[0] >= last && out[0] <= 60.0, "CN {cn}: {}", out[0]);
        last = out[0];
    }
    // A bad curve number anywhere is refused before anything is written.
    let mut untouched = [7.0; 4];
    assert!(
        water::runoff_curve_number(&grid, 60.0, &[80.0, 80.0, 80.0, 120.0][..], &mut untouched)
            .is_err()
    );
    assert_eq!(untouched, [7.0; 4]);
    for cn in [0.0, 100.5, -5.0] {
        assert!(matches!(
            water::runoff_curve_number(&grid, 60.0, cn, &mut out),
            Err(Error::Argument(_))
        ));
    }
    assert!(water::runoff_curve_number(&grid, -1.0, 80.0, &mut out).is_err());
    assert!(water::runoff_curve_number(&grid, &rain[1..], 80.0, &mut out).is_err());
}
