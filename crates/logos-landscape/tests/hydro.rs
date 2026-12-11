//! Depression filling, flow directions, accumulation, catchments and basins: analytic cases,
//! and each primitive against a slow, plain version of itself on every test grid.

// A cell's index reads several grids at once here.
#![allow(clippy::needless_range_loop)]

mod common;

use common::{all_cases, assert_no_nan, assert_same_bits, blank, rolled, rolled_index};
use logos_landscape::hydro::{self, FlowDirections, Method, NO_FLOW};
use logos_landscape::synthetic::{self, Case};
use logos_landscape::{Boundary, Error, Grid, HEADINGS};

const NODATA: f64 = -9999.0;

fn filled(case: &Case) -> Vec<f64> {
    let mut out = blank(&case.grid);
    hydro::fill_depressions(&case.grid, &case.elevation, &mut out).unwrap();
    out
}

fn accumulation(grid: &Grid, z: &[f64], method: Method) -> Vec<f64> {
    let mut out = blank(grid);
    hydro::flow_accumulation(grid, z, method, &mut out).unwrap();
    out
}

fn directions(grid: &Grid, z: &[f64]) -> Vec<f64> {
    let mut out = blank(grid);
    hydro::flow_direction(grid, z, &mut out).unwrap();
    out
}

/// The cell a heading leads to.
fn downstream(grid: &Grid, cell: usize, heading: f64) -> usize {
    let k = HEADINGS
        .iter()
        .position(|&h| h == heading)
        .expect("a heading");
    grid.neighbor(cell, k)
        .expect("a direction never points off the world")
}

/// Follows the directions from `cell` to where its water ends; fails on a loop.
fn end_of(grid: &Grid, dirs: &[f64], mut cell: usize) -> usize {
    for _ in 0..=grid.len() {
        if dirs[cell] == NO_FLOW {
            return cell;
        }
        cell = downstream(grid, cell, dirs[cell]);
    }
    panic!("the flow directions loop");
}

/// Filling the slow way (after Planchon and Darboux 2001): start every cell that is not an
/// outlet infinitely high and lower it, pass after pass, to the higher of its own elevation and
/// its lowest neighbor, until nothing changes.
fn filled_slowly(grid: &Grid, z: &[f64]) -> Vec<f64> {
    let outlets = grid.outlet_mask(z);
    let mut w: Vec<f64> = (0..grid.len())
        .map(|i| {
            if grid.is_missing(z[i]) {
                NODATA
            } else if outlets[i] {
                z[i]
            } else {
                f64::INFINITY
            }
        })
        .collect();
    loop {
        let mut changed = false;
        for i in 0..grid.len() {
            if grid.is_missing(z[i]) || outlets[i] {
                continue;
            }
            let lowest = (0..8)
                .filter_map(|k| grid.neighbor(i, k))
                .filter(|&n| !grid.is_missing(z[n]))
                .map(|n| w[n])
                .fold(f64::INFINITY, f64::min);
            let level = z[i].max(lowest);
            if level < w[i] {
                w[i] = level;
                changed = true;
            }
        }
        if !changed {
            return w;
        }
    }
}

#[test]
fn filling_matches_the_slow_way_bit_for_bit_on_every_grid() {
    for case in all_cases() {
        let fast = filled(&case);
        assert_same_bits(
            &fast,
            &filled_slowly(&case.grid, &case.elevation),
            case.name,
        );
        assert_no_nan(&fast, case.name);
        // Never lower than the surface, and filling a filled surface changes nothing.
        for i in 0..case.grid.len() {
            if !case.grid.is_missing(case.elevation[i]) {
                assert!(fast[i] >= case.elevation[i]);
            }
        }
        let mut again = blank(&case.grid);
        hydro::fill_depressions(&case.grid, &fast, &mut again).unwrap();
        assert_same_bits(&again, &fast, case.name);
    }
}

#[test]
fn the_hollow_fills_to_its_spill_level_and_nothing_else_changes() {
    let case = synthetic::case("pit");
    let fast = filled(&case);
    let raised: Vec<usize> = (0..case.grid.len())
        .filter(|&i| fast[i] > case.elevation[i])
        .collect();
    assert!(raised.len() > 10, "the hollow is {} cells", raised.len());
    // One hollow, one level; the level is the elevation of the cell it spills over.
    let level = fast[raised[0]];
    assert!(raised.iter().all(|&i| fast[i] == level));
    assert!(case.elevation.contains(&level));
    // The surfaces with nothing to fill come back unchanged.
    for name in ["plane", "cone", "valley", "hill", "flat"] {
        let case = synthetic::case(name);
        assert_same_bits(&filled(&case), &case.elevation, name);
    }
}

#[test]
fn filling_needs_somewhere_for_the_water_to_go() {
    let waves = synthetic::case("waves");
    let mut out = blank(&waves.grid);
    // A world that wraps both ways has no edge.
    let torus = waves.grid.clone().wrapping(true, true);
    assert_eq!(
        hydro::fill_depressions(&torus, &waves.elevation, &mut out),
        Err(Error::NoOutlet)
    );
    // Nor has a world with walls around it.
    let mut walled = waves.grid.clone();
    walled.boundary = Boundary::Closed;
    assert_eq!(
        hydro::fill_depressions(&walled, &waves.elevation, &mut out),
        Err(Error::NoOutlet)
    );
    assert!(
        Error::NoOutlet
            .to_string()
            .contains("landscape:set-outlets")
    );
    // Without an outlet the other primitives still answer: the water gathers in the pits.
    let dirs = directions(&torus, &waves.elevation);
    let pits = dirs.iter().filter(|&&d| d == NO_FLOW).count();
    assert!((1..20).contains(&pits), "{pits} pits");
    let acc = accumulation(&torus, &waves.elevation, Method::D8);
    let held: f64 = (0..torus.len())
        .filter(|&i| dirs[i] == NO_FLOW)
        .map(|i| acc[i])
        .sum();
    assert_eq!(held, torus.len() as f64);
    // A marked outlet that is not a cell of the world marks nothing.
    let mut unmarked = torus.clone();
    unmarked.outlets = vec![torus.len() + 5];
    assert_eq!(
        hydro::fill_depressions(&unmarked, &waves.elevation, &mut out),
        Err(Error::NoOutlet)
    );
    // With one outlet marked, the whole walled world drains to it.
    walled.outlets = vec![walled.index(4, 9)];
    hydro::fill_depressions(&walled, &waves.elevation, &mut out).unwrap();
    let acc = accumulation(&walled, &out, Method::D8);
    assert_eq!(acc[walled.index(4, 9)], walled.len() as f64);
    let acc = accumulation(&walled, &out, Method::Mfd(1.0));
    assert!((acc[walled.index(4, 9)] - walled.len() as f64).abs() < 1e-9);
    // A cell without data is an outlet in a world that wraps, under the open boundary.
    let mut z = waves.elevation.clone();
    z[100] = f64::NAN;
    hydro::fill_depressions(&torus, &z, &mut out).unwrap();
    assert_eq!(out[100], NODATA);
    // A world with no data at all has nothing to fill.
    let empty = vec![NODATA; torus.len()];
    hydro::fill_depressions(&torus, &empty, &mut out).unwrap();
    assert!(out.iter().all(|&v| v == NODATA));
}

#[test]
fn a_plane_drains_down_its_steepest_neighbor() {
    let case = synthetic::case("plane");
    let grid = &case.grid;
    let dirs = directions(grid, &case.elevation);
    for i in 0..grid.len() {
        let (row, col) = (grid.row(i), grid.col(i));
        let edge = row == 0 || col == 0 || row + 1 == grid.height() || col + 1 == grid.width();
        // The plane falls 0.11 per meter to the north and 0.07 to the west: north-west, at
        // 0.18 / sqrt 2 = 0.127 per meter, beats north at 0.11.
        assert_eq!(dirs[i], if edge { NO_FLOW } else { 315.0 }, "cell {i}");
    }
    // Each inner cell's water crosses to the north-west until an edge: the accumulation of an
    // edge cell is the length of the diagonal that ends at it.
    let acc = accumulation(grid, &case.elevation, Method::D8);
    assert_eq!(acc[grid.index(0, 0)], 17.0);
    assert_eq!(acc[grid.index(0, 5)], 17.0);
    assert_eq!(acc[grid.index(5, 0)], 12.0);
    assert_eq!(acc[grid.index(0, 21)], 2.0);
    assert_eq!(acc[grid.index(0, 22)], 1.0);
    assert_eq!(acc[grid.index(17, 23)], 1.0);
}

#[test]
fn a_valley_gathers_its_sides_into_its_floor() {
    let case = synthetic::case("valley");
    let grid = &case.grid;
    let dirs = directions(grid, &case.elevation);
    let acc = accumulation(grid, &case.elevation, Method::D8);
    for row in 1..17 {
        // The sides run straight to the floor in column 12; the floor runs south.
        for col in 1..12 {
            assert_eq!(dirs[grid.index(row, col)], 90.0);
            assert_eq!(acc[grid.index(row, col)], col as f64);
        }
        for col in 13..23 {
            assert_eq!(dirs[grid.index(row, col)], 270.0);
            assert_eq!(acc[grid.index(row, col)], (23 - col) as f64);
        }
        assert_eq!(dirs[grid.index(row, 12)], 180.0);
        // 21 side cells and the floor cell itself join in each row.
        assert_eq!(acc[grid.index(row, 12)], 22.0 * row as f64);
    }
    assert_eq!(dirs[grid.index(17, 12)], NO_FLOW);
    assert_eq!(acc[grid.index(17, 12)], 353.0);
    // The catchment of the floor's last inner cell is the 16 inner rows.
    let catchment = hydro::catchment(grid, &case.elevation, grid.index(16, 12)).unwrap();
    assert_eq!(catchment.len(), 352);
    assert!(
        catchment.windows(2).all(|pair| pair[0] < pair[1]),
        "in patch order"
    );
    assert!(
        catchment
            .iter()
            .all(|&i| (1..17).contains(&grid.row(i)) && (1..23).contains(&grid.col(i)))
    );
    // Multiple flow directions spread the water but lose none: the floor's last inner cell
    // still gathers nearly everything, and less than D8 gives it.
    let mfd = accumulation(grid, &case.elevation, Method::Mfd(1.0));
    let at_foot = mfd[grid.index(16, 12)];
    assert!(at_foot > 150.0 && at_foot < 352.0, "{at_foot}");
}

#[test]
fn a_flat_drains_through_its_one_gap() {
    let case = synthetic::case("flat");
    let grid = &case.grid;
    let gap = grid.index(17, 6);
    let dirs = directions(grid, &case.elevation);
    for i in 0..grid.len() {
        let (row, col) = (grid.row(i), grid.col(i));
        let rim = row == 0 || col == 0 || row + 1 == grid.height() || col + 1 == grid.width();
        if rim {
            assert_eq!(dirs[i], NO_FLOW);
        } else {
            assert_ne!(dirs[i], NO_FLOW, "the floor cell {i} is routed");
            assert_eq!(end_of(grid, &dirs, i), gap);
        }
    }
    let acc = accumulation(grid, &case.elevation, Method::D8);
    assert_eq!(acc[gap], 353.0);
    let mfd = accumulation(grid, &case.elevation, Method::Mfd(5.0));
    assert!((mfd[gap] - 353.0).abs() < 1e-9, "{}", mfd[gap]);
    // The floor beside the higher block flows away from it: the cell west of the block's
    // middle goes west, not along the block.
    let beside = grid.index(8, 17);
    assert!(
        [225.0, 270.0, 315.0].contains(&dirs[beside]),
        "{}",
        dirs[beside]
    );
    // Without the gap in the rim the floor has no way out and keeps its water.
    let mut z = case.elevation.clone();
    z[gap] = 10.0;
    let dirs = directions(grid, &z);
    assert_eq!(dirs[grid.index(8, 8)], NO_FLOW);
    // The block still drains onto the floor.
    assert_ne!(dirs[grid.index(8, 18)], NO_FLOW);
}

#[test]
fn a_pit_holds_its_catchment_until_it_is_filled() {
    let case = synthetic::case("pit");
    let grid = &case.grid;
    let dirs = directions(grid, &case.elevation);
    let lowest = (0..grid.len())
        .filter(|&i| !grid.outlet_mask(&case.elevation)[i])
        .min_by(|&a, &b| case.elevation[a].total_cmp(&case.elevation[b]))
        .unwrap();
    assert_eq!(dirs[lowest], NO_FLOW);
    let held = hydro::catchment(grid, &case.elevation, lowest).unwrap();
    assert!(held.len() > 20);
    let acc = accumulation(grid, &case.elevation, Method::D8);
    assert_eq!(acc[lowest], held.len() as f64);
    // Filled, every cell reaches an outlet.
    let surface = filled(&case);
    let dirs = directions(grid, &surface);
    let outlets = grid.outlet_mask(&surface);
    for i in 0..grid.len() {
        assert_eq!(dirs[i] == NO_FLOW, outlets[i], "cell {i}");
        assert!(outlets[end_of(grid, &dirs, i)]);
    }
}

#[test]
fn on_every_grid_the_primitives_agree_with_each_other() {
    for case in all_cases() {
        let grid = &case.grid;
        for surface in [case.elevation.clone(), filled(&case)] {
            let dirs = directions(grid, &surface);
            let outlets = grid.outlet_mask(&surface);
            assert_no_nan(&dirs, case.name);
            let data: Vec<usize> = (0..grid.len())
                .filter(|&i| !grid.is_missing(surface[i]))
                .collect();
            // Directions: an outlet has none; a direction leads to a cell that is not higher,
            // and to the steepest descent where there is a lower neighbor.
            for &i in &data {
                if outlets[i] {
                    assert_eq!(dirs[i], NO_FLOW);
                    continue;
                }
                let descents: Vec<f64> = (0..8)
                    .map(|k| match grid.neighbor(i, k) {
                        Some(n) if !grid.is_missing(surface[n]) => {
                            (surface[i] - surface[n]) / grid.step_length(k)
                        }
                        _ => f64::NEG_INFINITY,
                    })
                    .collect();
                let steepest = descents.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                if steepest > 0.0 {
                    let k = descents.iter().position(|&d| d == steepest).unwrap();
                    assert_eq!(dirs[i], HEADINGS[k], "{} cell {i}", case.name);
                } else if dirs[i] != NO_FLOW {
                    let to = downstream(grid, i, dirs[i]);
                    assert_eq!(
                        surface[to], surface[i],
                        "{}: a flat's route is level",
                        case.name
                    );
                }
            }
            // The slow way to accumulate: walk down from every cell, counting it at each cell
            // on its way.
            let mut slow = vec![0.0; grid.len()];
            for &i in &data {
                let mut at = i;
                loop {
                    slow[at] += 1.0;
                    if dirs[at] == NO_FLOW {
                        break;
                    }
                    at = downstream(grid, at, dirs[at]);
                }
            }
            for i in 0..grid.len() {
                if grid.is_missing(surface[i]) {
                    assert_eq!(dirs[i], NODATA);
                    slow[i] = NODATA;
                }
            }
            let acc = accumulation(grid, &surface, Method::D8);
            assert_same_bits(&acc, &slow, case.name);
            // A weight of 1 everywhere is the plain count; of 2.5, 2.5 times it.
            let mut weighted = blank(grid);
            let ones = vec![1.0; grid.len()];
            hydro::flow_accumulation_weighted(grid, &surface, Method::D8, &ones, &mut weighted)
                .unwrap();
            assert_same_bits(&weighted, &acc, case.name);
            let heavy = vec![2.5; grid.len()];
            hydro::flow_accumulation_weighted(grid, &surface, Method::D8, &heavy, &mut weighted)
                .unwrap();
            for &i in &data {
                assert_eq!(weighted[i], 2.5 * acc[i]);
            }
            // Catchments: as many cells as the accumulation counts, each ending at or passing
            // through the cell.
            let flow = FlowDirections::new(grid, &surface).unwrap();
            for &i in data.iter().step_by(7) {
                let catchment = flow.catchment(grid, i).unwrap();
                assert_eq!(catchment.len() as f64, acc[i], "{} cell {i}", case.name);
                assert!(catchment.contains(&i));
            }
            // Basins: one per cell that drains nowhere, numbered in patch order, and each cell
            // carries the number of the cell its water ends at.
            let mut basins = blank(grid);
            hydro::basins(grid, &surface, &mut basins).unwrap();
            let ends: Vec<usize> = data
                .iter()
                .copied()
                .filter(|&i| dirs[i] == NO_FLOW)
                .collect();
            for (n, &end) in ends.iter().enumerate() {
                assert_eq!(basins[end], (n + 1) as f64);
            }
            for &i in &data {
                assert_eq!(basins[i], basins[end_of(grid, &dirs, i)]);
            }
            // No water is lost or made: what arrives at the cells that drain nowhere is every
            // cell, with D8 exactly and with multiple flow directions to rounding.
            let total: f64 = ends.iter().map(|&i| acc[i]).sum();
            assert_eq!(total, data.len() as f64);
            for p in [1.0, 5.0, 1.5] {
                let mfd = accumulation(grid, &surface, Method::Mfd(p));
                assert_no_nan(&mfd, case.name);
                let total: f64 = ends.iter().map(|&i| mfd[i]).sum();
                let cells = data.len() as f64;
                assert!(
                    (total - cells).abs() < 1e-9 * cells,
                    "{} p={p}: {total}",
                    case.name
                );
                for &i in &data {
                    assert!(mfd[i] >= 1.0 - 1e-12 && mfd[i] <= cells + 1e-6);
                }
            }
        }
    }
}

#[test]
fn multiple_flow_directions_spread_by_descent() {
    // One raised cell with three lower neighbors to the south: with exponent 1 the water
    // divides in proportion to the descents; a large exponent sends nearly all of it down the
    // steepest.
    let mut grid = Grid::new(5, 4, 1.0).unwrap();
    grid.boundary = Boundary::Closed;
    #[rustfmt::skip]
    let z = [
        9.0, 9.0, 9.0, 9.0, 9.0,
        9.0, 9.0, 5.0, 9.0, 9.0,
        9.0, 4.0, 3.0, 4.5, 9.0,
        9.0, 9.0, 9.0, 9.0, 9.0,
    ];
    let source = grid.index(1, 2);
    let mut weight = vec![0.0; 20];
    weight[source] = 1.0;
    let share = |method: Method| {
        let mut out = blank(&grid);
        hydro::flow_accumulation_weighted(&grid, &z, method, &weight, &mut out).unwrap();
        // The side cells drain on into the middle one, so read them before that: their own
        // weight is 0, so their value is their share.
        (
            out[grid.index(2, 1)],
            out[grid.index(2, 3)],
            out[grid.index(2, 2)],
        )
    };
    let root2 = std::f64::consts::SQRT_2;
    let (to_sw, to_s, to_se) = (1.0 / root2, 2.0, 0.5 / root2);
    let all = to_sw + to_s + to_se;
    let (sw, se, middle) = share(Method::Mfd(1.0));
    assert!((sw - to_sw / all).abs() < 1e-15 && (se - to_se / all).abs() < 1e-15);
    assert!(
        (middle - 1.0).abs() < 1e-15,
        "everything ends in the lowest cell"
    );
    let (sw, se, _) = share(Method::Mfd(2.0));
    let all = to_sw * to_sw + to_s * to_s + to_se * to_se;
    assert!((sw - to_sw * to_sw / all).abs() < 1e-15 && (se - to_se * to_se / all).abs() < 1e-15);
    // A fractional exponent goes through exp and ln and agrees with powf to rounding.
    let (sw, _, _) = share(Method::Mfd(1.5));
    let all = to_sw.powf(1.5) + to_s.powf(1.5) + to_se.powf(1.5);
    assert!((sw - to_sw.powf(1.5) / all).abs() < 1e-14);
    let (sw, se, _) = share(Method::Mfd(60.0));
    assert!(sw < 1e-20 && se < 1e-30);
    assert_eq!(share(Method::D8), (0.0, 0.0, 1.0));
    let mut out = blank(&grid);
    for p in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(matches!(
            hydro::flow_accumulation(&grid, &z, Method::Mfd(p), &mut out),
            Err(Error::Argument(_))
        ));
    }
}

#[test]
fn a_cone_sheds_water_evenly() {
    // The cone is the same seen in a mirror, left to right and top to bottom, so its
    // accumulation is too (to rounding: the sums are taken in a different order).
    let case = synthetic::case("cone");
    let grid = &case.grid;
    let (w, h) = (grid.width(), grid.height());
    let acc = accumulation(grid, &case.elevation, Method::Mfd(1.0));
    for row in 0..h {
        for col in 0..w {
            let here = acc[grid.index(row, col)];
            for other in [grid.index(row, w - 1 - col), grid.index(h - 1 - row, col)] {
                assert!(
                    (here - acc[other]).abs() < 1e-9 * here,
                    "row {row} col {col}"
                );
            }
        }
    }
    // The four cells around the apex receive nothing.
    assert_eq!(acc[grid.index(8, 11)], 1.0);
}

#[test]
fn a_wrapping_world_drains_the_same_from_any_origin() {
    for name in ["waves-wrap-x", "waves-torus"] {
        let case = synthetic::case(name);
        let grid = &case.grid;
        let (down, right) = if grid.wrap_y { (11, 3) } else { (0, 19) };
        let mut moved_grid = grid.clone();
        moved_grid.outlets = grid
            .outlets
            .iter()
            .map(|&cell| rolled_index(grid, cell, down, right))
            .collect();
        let moved = rolled(grid, &case.elevation, down, right);
        let here = filled(&case);
        let mut there = blank(grid);
        hydro::fill_depressions(&moved_grid, &moved, &mut there).unwrap();
        assert_same_bits(&rolled(grid, &here, down, right), &there, name);
        for surface in [&case.elevation, &here] {
            let moved = rolled(grid, surface, down, right);
            assert_same_bits(
                &rolled(grid, &directions(grid, surface), down, right),
                &directions(&moved_grid, &moved),
                name,
            );
            for method in [Method::D8, Method::Mfd(5.0)] {
                assert_same_bits(
                    &rolled(grid, &accumulation(grid, surface, method), down, right),
                    &accumulation(&moved_grid, &moved, method),
                    name,
                );
            }
        }
        // On the filled torus everything reaches the one marked outlet.
        if grid.wrap_y {
            let acc = accumulation(grid, &here, Method::D8);
            assert_eq!(acc[grid.outlets[0]], grid.len() as f64);
            // Water crosses the edges: some cell in the west column drains west.
            let dirs = directions(grid, &here);
            assert!(
                (0..grid.height())
                    .any(|row| [225.0, 270.0, 315.0].contains(&dirs[grid.index(row, 0)]))
            );
        }
    }
}

#[test]
fn cells_without_data_are_outside_the_world() {
    let case = synthetic::case("holes");
    let grid = &case.grid;
    let surface = filled(&case);
    let dirs = directions(grid, &surface);
    let acc = accumulation(grid, &surface, Method::Mfd(5.0));
    let mut basins = blank(grid);
    hydro::basins(grid, &surface, &mut basins).unwrap();
    for i in 0..grid.len() {
        let missing = grid.is_missing(case.elevation[i]);
        for out in [&surface, &dirs, &acc, &basins] {
            assert_eq!(out[i] == NODATA, missing, "cell {i}");
        }
    }
    // A cell beside the block without data is an outlet under the open boundary...
    let beside = grid.index(5, 10);
    assert_eq!(dirs[beside], NO_FLOW);
    assert!(
        hydro::catchment(grid, &surface, grid.index(6, 10))
            .unwrap()
            .is_empty()
    );
    // ...and an ordinary cell beside a wall under the closed one.
    let mut walled = grid.clone();
    walled.boundary = Boundary::Closed;
    walled.outlets = vec![grid.index(17, 23)];
    let mut out = blank(grid);
    hydro::fill_depressions(&walled, &case.elevation, &mut out).unwrap();
    let dirs = directions(&walled, &out);
    assert_ne!(dirs[beside], NO_FLOW);
    let acc = accumulation(&walled, &out, Method::D8);
    assert_eq!(acc[grid.index(17, 23)], (grid.len() - 25) as f64);
    assert!(matches!(
        hydro::catchment(grid, &surface, grid.len()),
        Err(Error::Argument(_))
    ));
}

#[test]
fn the_least_cost_method_crosses_hollows_and_is_mfd_where_there_are_none() {
    // No hollows and no level ground: the same shares, so the same bits.
    for name in ["plane", "cone", "valley", "hill"] {
        let case = synthetic::case(name);
        let filled = filled(&case);
        assert_same_bits(&filled, &case.elevation, name);
        assert_same_bits(
            &accumulation(&case.grid, &filled, Method::LeastCost(5.0)),
            &accumulation(&case.grid, &filled, Method::Mfd(5.0)),
            name,
        );
    }
    // With hollows, on the surface as it is: plain multiple flow leaves water in the pits,
    // the least-cost method carries all of it to the outlets.
    for name in ["pit", "rough", "holes"] {
        let case = synthetic::case(name);
        let grid = &case.grid;
        let z = &case.elevation;
        let outlets = grid.outlet_mask(z);
        let cells = z.iter().filter(|&&v| !grid.is_missing(v)).count() as f64;
        let leaving = |acc: &[f64]| -> f64 {
            (0..grid.len())
                .filter(|&i| outlets[i])
                .map(|i| acc[i])
                .sum()
        };
        let plain = accumulation(grid, z, Method::Mfd(5.0));
        let searched = accumulation(grid, z, Method::LeastCost(5.0));
        assert_no_nan(&searched, name);
        assert!(
            leaving(&plain) < cells - 5.0,
            "{name}: {} of {cells}",
            leaving(&plain)
        );
        assert!(
            (leaving(&searched) - cells).abs() < 1e-9 * cells,
            "{name}: {} of {cells}",
            leaving(&searched)
        );
        for i in 0..grid.len() {
            assert_eq!(searched[i] == NODATA, grid.is_missing(z[i]));
        }
        // A weight of 1 is the plain count.
        let mut weighted = blank(grid);
        hydro::flow_accumulation_weighted(
            grid,
            z,
            Method::LeastCost(5.0),
            &vec![1.0; grid.len()],
            &mut weighted,
        )
        .unwrap();
        assert_same_bits(&weighted, &searched, name);
    }
    // A world with no outlet at all: the search starts from the lowest cell, which gathers
    // everything.
    let waves = synthetic::case("waves");
    let torus = waves.grid.clone().wrapping(true, true);
    let acc = accumulation(&torus, &waves.elevation, Method::LeastCost(5.0));
    let lowest = (0..torus.len())
        .min_by(|&a, &b| waves.elevation[a].total_cmp(&waves.elevation[b]))
        .unwrap();
    assert!(
        (acc[lowest] - torus.len() as f64).abs() < 1e-9 * torus.len() as f64,
        "{}",
        acc[lowest]
    );
    let mut out = blank(&torus);
    assert!(matches!(
        hydro::flow_accumulation(&torus, &waves.elevation, Method::LeastCost(0.0), &mut out),
        Err(Error::Argument(_))
    ));
}
