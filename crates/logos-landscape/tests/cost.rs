//! Cost distance, walking time and cost paths: analytic cases, and Dijkstra's result against a
//! slow, plain relaxation on every cost surface.

// A cell's index reads several grids at once here.
#![allow(clippy::needless_range_loop)]

mod common;

use common::{
    all_cases, assert_no_nan, assert_same_bits, blank, rolled, rolled_index, terrain_text,
};
use logos_landscape::corpus::all_cost_cases;
use logos_landscape::synthetic::{self, CostCase};
use logos_landscape::{Error, Grid, cost};

const NODATA: f64 = -9999.0;
const ROOT2: f64 = std::f64::consts::SQRT_2;

fn distance(case: &CostCase) -> Vec<f64> {
    let mut out = blank(&case.grid);
    cost::cost_distance(&case.grid, &case.cost, &case.sources, &mut out).unwrap();
    out
}

/// The least cost the slow way (Bellman and Ford): lower every cell to the cheapest way in from
/// a neighbor, pass after pass, until nothing changes.
fn relaxed(
    grid: &Grid,
    usable: &[bool],
    sources: &[usize],
    step: impl Fn(usize, usize, usize) -> f64,
) -> Vec<f64> {
    let mut best = vec![f64::INFINITY; grid.len()];
    for &source in sources {
        if usable[source] {
            best[source] = 0.0;
        }
    }
    loop {
        let mut changed = false;
        for cell in 0..grid.len() {
            if !usable[cell] || best[cell] == f64::INFINITY {
                continue;
            }
            for k in 0..8 {
                if let Some(n) = grid.neighbor(cell, k)
                    && usable[n]
                {
                    let through = best[cell] + step(cell, n, k);
                    if through < best[n] {
                        best[n] = through;
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    best.iter()
        .map(|&v| if v == f64::INFINITY { NODATA } else { v })
        .collect()
}

#[test]
fn an_even_cost_gives_the_eight_neighbor_distance() {
    let case = &synthetic::cost_cases()[0];
    let grid = &case.grid;
    let out = distance(case);
    let source = case.sources[0];
    for i in 0..grid.len() {
        let dr = grid.row(i).abs_diff(grid.row(source)) as f64;
        let dc = grid.col(i).abs_diff(grid.col(source)) as f64;
        // Diagonal steps for the shorter offset, straight ones for the rest, 10 m cells.
        let expected = 10.0 * (dr.min(dc) * ROOT2 + (dr - dc).abs());
        assert!(
            (out[i] - expected).abs() <= 1e-12 * expected,
            "cell {i}: {} for {expected}",
            out[i]
        );
    }
    assert_eq!(out[source], 0.0);
    // Twice the cost per meter, twice the distance; twice the cell size too.
    let dear: Vec<f64> = case.cost.iter().map(|c| c * 2.0).collect();
    let mut twice = blank(grid);
    cost::cost_distance(grid, &dear, &case.sources, &mut twice).unwrap();
    let wide = Grid::new(grid.width(), grid.height(), 20.0).unwrap();
    let mut wider = blank(grid);
    cost::cost_distance(&wide, &case.cost, &case.sources, &mut wider).unwrap();
    for i in 0..grid.len() {
        assert_eq!(twice[i], 2.0 * out[i]);
        assert_eq!(wider[i], 2.0 * out[i]);
    }
}

#[test]
fn a_step_costs_the_mean_of_its_two_cells_times_its_length() {
    // The 5 by 5 surface r.cost was probed with (GRASS 8.5.0), from the middle cell. r.cost
    // counts a step's length in cells, so with 1 m cells the values are the same.
    let grid = Grid::new(5, 5, 1.0).unwrap();
    #[rustfmt::skip]
    let surface = [
        1.0, 2.0, 3.0, 4.0, 5.0,
        2.0, 3.0, 5.0, 7.0, 11.0,
        1.0, 1.0, 2.0, NODATA, 1.0,
        4.0, NODATA, 1.0, 1.0, 3.0,
        NODATA, 6.0, 1.0, 0.0, 2.0,
    ];
    #[rustfmt::skip]
    let grass = [
        5.121320343559643, 6.0, 7.5, 9.86396103067893, 14.36396103067893,
        3.621320343559643, 3.5, 3.5, 6.3639610306789285, 9.535533905932738,
        2.5, 1.5, 0.0, NODATA, 3.5355339059327378,
        5.0, NODATA, 1.5, 2.121320343559643, 4.121320343559643,
        NODATA, 6.0, 2.5, 2.2071067811865475, 3.2071067811865475,
    ];
    let mut out = blank(&grid);
    cost::cost_distance(&grid, &surface, &[12], &mut out).unwrap();
    for i in 0..25 {
        assert!(
            (out[i] - grass[i]).abs() <= 1e-14,
            "cell {i}: {} and {}",
            out[i],
            grass[i]
        );
    }
    // With 10 m cells every value is ten times that.
    let wide = Grid::new(5, 5, 10.0).unwrap();
    let mut wider = blank(&grid);
    cost::cost_distance(&wide, &surface, &[12], &mut wider).unwrap();
    for i in 0..25 {
        if grass[i] != NODATA {
            assert!((wider[i] - 10.0 * grass[i]).abs() <= 1e-13);
        }
    }
}

#[test]
fn dijkstra_matches_the_slow_way_bit_for_bit_on_every_surface() {
    for case in all_cost_cases(&terrain_text()) {
        let grid = &case.grid;
        let usable: Vec<bool> = case.cost.iter().map(|&c| !grid.is_missing(c)).collect();
        let slow = relaxed(grid, &usable, &case.sources, |from, to, k| {
            (case.cost[from] + case.cost[to]) / 2.0 * grid.step_length(k)
        });
        let fast = distance(&case);
        assert_same_bits(&fast, &slow, case.name);
        assert_no_nan(&fast, case.name);
        for i in 0..grid.len() {
            assert_eq!(fast[i] == NODATA, !usable[i], "{} cell {i}", case.name);
        }
    }
    // Walking time, on the grids with data everywhere and on the one with gaps.
    for case in all_cases()
        .into_iter()
        .filter(|case| ["hill", "rough", "holes", "terrain100"].contains(&case.name))
    {
        let grid = &case.grid;
        let z = &case.elevation;
        let usable: Vec<bool> = z.iter().map(|&v| !grid.is_missing(v)).collect();
        let sources = [grid.index(9, 3), grid.index(2, 20)];
        let slow = relaxed(grid, &usable, &sources, |from, to, k| {
            let length = grid.step_length(k);
            0.6 * length
                * logos_landscape::strict::exp(3.5 * ((z[to] - z[from]) / length + 0.05).abs())
        });
        let mut fast = blank(grid);
        cost::walking_time(grid, z, &sources, &mut fast).unwrap();
        assert_same_bits(&fast, &slow, case.name);
    }
}

#[test]
fn a_wall_is_gone_around_and_a_closed_room_is_never_reached() {
    let case = &synthetic::cost_cases()[2];
    let grid = &case.grid;
    let out = distance(case);
    // East of the wall the way leads through the gap at its foot (rows 14 to 17 of column 12),
    // so a cell just across the wall from the source is far by cost though near by distance.
    let across = grid.index(4, 13);
    let before = grid.index(4, 11);
    assert!(
        out[across] > 3.0 * out[before],
        "{} and {}",
        out[across],
        out[before]
    );
    assert_eq!(out[grid.index(4, 12)], NODATA);
    // Wall a cell in completely: it has a cost but no source reaches it.
    let mut sealed = case.cost.clone();
    let room = grid.index(8, 20);
    for k in 0..8 {
        sealed[grid.neighbor(room, k).unwrap()] = f64::NAN;
    }
    let mut out = blank(grid);
    cost::cost_distance(grid, &sealed, &case.sources, &mut out).unwrap();
    assert_eq!(out[room], NODATA);
    assert_no_nan(&out, "sealed");
    // From inside the room only the room is reached.
    cost::cost_distance(grid, &sealed, &[room], &mut out).unwrap();
    assert_eq!(out.iter().filter(|&&v| v != NODATA).count(), 1);
    assert_eq!(out[room], 0.0);
}

#[test]
fn sources_and_costs_are_checked() {
    let case = &synthetic::cost_cases()[1];
    let grid = &case.grid;
    let mut out = blank(grid);
    // No source, or only a source without a cost: nothing is reached.
    cost::cost_distance(grid, &case.cost, &[], &mut out).unwrap();
    assert!(out.iter().all(|&v| v == NODATA));
    let mut gap = case.cost.clone();
    gap[7] = NODATA;
    cost::cost_distance(grid, &gap, &[7], &mut out).unwrap();
    assert!(out.iter().all(|&v| v == NODATA));
    // A source twice is a source once.
    cost::cost_distance(grid, &case.cost, &[40, 40, 300], &mut out).unwrap();
    let mut once = blank(grid);
    cost::cost_distance(grid, &case.cost, &[300, 40], &mut once).unwrap();
    assert_same_bits(&out, &once, "sources in any order");
    assert!(matches!(
        cost::cost_distance(grid, &case.cost, &[grid.len()], &mut out),
        Err(Error::Argument(_))
    ));
    let mut negative = case.cost.clone();
    negative[9] = -0.5;
    let message = cost::cost_distance(grid, &negative, &[0], &mut out)
        .unwrap_err()
        .to_string();
    assert_eq!(message, "a cost can't be negative: patch number 9 has -0.5");
    assert!(cost::cost_distance(grid, &case.cost[1..], &[0], &mut out).is_err());
    // The patch that costs nothing is crossed for nothing.
    cost::cost_distance(grid, &case.cost, &[grid.index(8, 16)], &mut out).unwrap();
    assert_eq!(out[grid.index(9, 17)], 0.0);
}

#[test]
fn walking_follows_toblers_hiking_function() {
    // Level ground: 6 exp(-3.5 × 0.05) = 5.04 km/h, the same in every direction.
    let grid = Grid::new(9, 7, 10.0).unwrap();
    let level = vec![3.0; grid.len()];
    let source = grid.index(3, 4);
    let mut out = blank(&grid);
    cost::walking_time(&grid, &level, &[source], &mut out).unwrap();
    let per_meter = 0.6 * 0.175f64.exp();
    assert!(
        (1.0 / per_meter * 3.6 - 5.036).abs() < 0.001,
        "km/h on the level"
    );
    for i in 0..grid.len() {
        let dr = grid.row(i).abs_diff(3) as f64;
        let dc = grid.col(i).abs_diff(4) as f64;
        let expected = per_meter * 10.0 * (dr.min(dc) * ROOT2 + (dr - dc).abs());
        assert!(
            (out[i] - expected).abs() <= 1e-12 * expected.max(1.0),
            "cell {i}"
        );
    }
    // A slope that falls 5% to the east: walking east is the fastest walking there is, 6 km/h
    // (0.6 s per meter); walking back up it is slower than on the level.
    let tilted: Vec<f64> = (0..grid.len())
        .map(|i| 50.0 - 0.5 * grid.col(i) as f64)
        .collect();
    cost::walking_time(&grid, &tilted, &[grid.index(3, 0)], &mut out).unwrap();
    assert!((out[grid.index(3, 8)] - 0.6 * 80.0).abs() < 1e-12);
    cost::walking_time(&grid, &tilted, &[grid.index(3, 8)], &mut out).unwrap();
    let uphill = out[grid.index(3, 0)];
    assert!(
        (uphill - 0.6 * 80.0 * 0.35f64.exp()).abs() < 1e-10,
        "{uphill}"
    );
    // A cliff is walked around: 8 cells straight over a 30 m wall of rock, or around its end.
    let mut cliff = level.clone();
    for row in 0..6 {
        cliff[grid.index(row, 4)] = 33.0;
    }
    cost::walking_time(&grid, &cliff, &[grid.index(3, 0)], &mut out).unwrap();
    let around = out[grid.index(3, 8)];
    assert!(
        around > per_meter * 80.0 && around < per_meter * 80.0 * 1.5,
        "{around}"
    );
    // No elevation, no walking.
    let mut gap = level.clone();
    gap[source] = NODATA;
    cost::walking_time(&grid, &gap, &[source], &mut out).unwrap();
    assert!(out.iter().all(|&v| v == NODATA));
}

/// The cost of walking `path` back to front, by the cost-distance rule.
fn cost_along(case: &CostCase, path: &[usize]) -> f64 {
    let grid = &case.grid;
    let mut sum = 0.0;
    for pair in path.windows(2).rev() {
        let (to, from) = (pair[0], pair[1]);
        let k = (0..8)
            .find(|&k| grid.neighbor(from, k) == Some(to))
            .expect("neighbors");
        sum += (case.cost[from] + case.cost[to]) / 2.0 * grid.step_length(k);
    }
    sum
}

#[test]
fn a_path_runs_downhill_on_the_accumulated_surface_to_a_source() {
    for case in all_cost_cases(&terrain_text()) {
        let grid = &case.grid;
        let surface = distance(&case);
        for start in (0..grid.len()).step_by(11) {
            let path = cost::cost_path(grid, &surface, start).unwrap();
            if surface[start] == NODATA {
                assert!(path.is_empty());
                continue;
            }
            assert_eq!(path[0], start);
            let end = *path.last().unwrap();
            assert!(
                case.sources.contains(&end),
                "{}: the path from {start} ends at {end}",
                case.name
            );
            for pair in path.windows(2) {
                assert!(surface[pair[1]] <= surface[pair[0]]);
            }
            // The path can't be cheaper than the least cost; on an even cost it is the least.
            let along = cost_along(&case, &path);
            assert!(along >= surface[start] * (1.0 - 1e-12), "{}", case.name);
            if case.name == "cost-even" {
                assert!((along - surface[start]).abs() <= 1e-12 * surface[start].max(1.0));
            } else {
                assert!(
                    along <= surface[start] * 1.25,
                    "{}: {along} for {}",
                    case.name,
                    surface[start]
                );
            }
        }
    }
    // Straight south of the source on an even cost, the way back is straight north.
    let case = &synthetic::cost_cases()[0];
    let grid = &case.grid;
    let surface = distance(case);
    let path = cost::cost_path(grid, &surface, grid.index(9, 5)).unwrap();
    let expected: Vec<usize> = (4..=9).rev().map(|row| grid.index(row, 5)).collect();
    assert_eq!(path, expected);
    // Equally steep neighbors: the lower patch number wins, whatever its direction.
    let small = Grid::new(3, 3, 1.0).unwrap();
    #[rustfmt::skip]
    let tied = [
        9.0, 1.0, 9.0,
        1.0, 2.0, 1.0,
        9.0, 1.0, 9.0,
    ];
    assert_eq!(cost::cost_path(&small, &tied, 4).unwrap(), [4, 1]);
    #[rustfmt::skip]
    let tied = [
        9.0, 9.0, 9.0,
        9.0, 2.0, 1.0,
        9.0, 1.0, 9.0,
    ];
    assert_eq!(cost::cost_path(&small, &tied, 4).unwrap(), [4, 5]);
    // A cell with no lower neighbor is where a path ends, and where it starts and ends.
    assert_eq!(cost::cost_path(&small, &tied, 5).unwrap(), [5]);
    // A level stretch (cells that cost nothing to cross) is crossed to its nearest way down:
    // here from the right end of a level row of 3s, west to the cell above the 2.
    let strip = Grid::new(5, 2, 1.0).unwrap();
    #[rustfmt::skip]
    let level = [
        3.0, 3.0, 3.0, 3.0, 3.0,
        0.0, 2.0, 9.0, 9.0, 9.0,
    ];
    assert_eq!(cost::cost_path(&strip, &level, 4).unwrap(), [4, 3, 2, 6, 5]);
    // Two ways down the same number of steps away: the lower patch number.
    #[rustfmt::skip]
    let level = [
        2.0, 3.0, 3.0, 3.0, 2.0,
        9.0, 9.0, 9.0, 9.0, 9.0,
    ];
    assert_eq!(cost::cost_path(&strip, &level, 2).unwrap(), [2, 1, 0]);
    // The path follows the surface, which is not always the way to the nearest source: with
    // these costs and a source at each end, the middle cell is 2 from the first and 2.3 from
    // the last, but the surface falls faster toward the last.
    let row = Grid::new(5, 1, 1.0).unwrap();
    let mut surface = vec![0.0; 5];
    cost::cost_distance(&row, &[1.0, 1.0, 1.0, 1.8, 0.0], &[0, 4], &mut surface).unwrap();
    assert_eq!(surface, [0.0, 1.0, 2.0, 0.9, 0.0]);
    assert_eq!(cost::cost_path(&row, &surface, 2).unwrap(), [2, 3, 4]);
    // A level stretch with no way down ends the path where it started.
    assert_eq!(cost::cost_path(&strip, &[4.0; 10], 7).unwrap(), [7]);
    // On the surface with a patch that costs nothing, a path that enters the patch leaves it
    // again and reaches a source.
    let case = &synthetic::cost_cases()[1];
    let surface = distance(case);
    let through = cost::cost_path(&case.grid, &surface, 22).unwrap();
    let patch = case.grid.index(8, 17);
    assert!(through.contains(&patch) && case.sources.contains(through.last().unwrap()));
    assert!(matches!(
        cost::cost_path(grid, &surface, grid.len()),
        Err(Error::Argument(_))
    ));
    assert!(cost::cost_path(grid, &surface[1..], 0).is_err());
}

#[test]
fn a_wrapping_world_is_crossed_the_short_way() {
    let case = &synthetic::cost_cases()[1];
    let torus = case.grid.clone().wrapping(true, true);
    let mut out = blank(&torus);
    let even = vec![1.0; torus.len()];
    cost::cost_distance(&torus, &even, &[torus.index(0, 0)], &mut out).unwrap();
    // The far corner is one diagonal step away, and nothing is further than half the world.
    assert!((out[torus.index(17, 23)] - 10.0 * ROOT2).abs() < 1e-12);
    let furthest = out.iter().copied().fold(0.0, f64::max);
    assert!(
        (furthest - 10.0 * (9.0 * ROOT2 + 3.0)).abs() < 1e-9,
        "{furthest}"
    );
    // The same surface from a shifted origin gives the same values, shifted.
    let (down, right) = (7, 15);
    let moved = rolled(&torus, &case.cost, down, right);
    let sources: Vec<usize> = case
        .sources
        .iter()
        .map(|&s| rolled_index(&torus, s, down, right))
        .collect();
    cost::cost_distance(&torus, &case.cost, &case.sources, &mut out).unwrap();
    let mut there = blank(&torus);
    cost::cost_distance(&torus, &moved, &sources, &mut there).unwrap();
    assert_same_bits(
        &rolled(&torus, &out, down, right),
        &there,
        "cost distance on a torus",
    );
    let waves = synthetic::case("waves-torus");
    let source = waves.grid.index(2, 3);
    cost::walking_time(&waves.grid, &waves.elevation, &[source], &mut out).unwrap();
    cost::walking_time(
        &waves.grid,
        &rolled(&waves.grid, &waves.elevation, down, right),
        &[rolled_index(&waves.grid, source, down, right)],
        &mut there,
    )
    .unwrap();
    assert_same_bits(
        &rolled(&waves.grid, &out, down, right),
        &there,
        "walking time on a torus",
    );
}
