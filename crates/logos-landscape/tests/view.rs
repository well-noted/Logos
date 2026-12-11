//! Lines of sight and viewsheds: hand-made scenes, and the general line of sight against a
//! plain horizon test along rows, columns and diagonals, where the line passes through cell
//! centers only.

mod common;

use common::{all_cases, rolled, rolled_index};
use logos_landscape::synthetic;
use logos_landscape::{Error, Grid, view};

const NODATA: f64 = -9999.0;

fn seen(grid: &Grid, z: &[f64], from: usize, eye: f64, target: f64, radius: f64) -> Vec<usize> {
    view::viewshed(grid, z, from, eye, target, radius).unwrap()
}

#[test]
fn level_ground_is_seen_as_far_as_the_radius() {
    let grid = Grid::new(15, 11, 10.0).unwrap();
    let level = vec![2.0; grid.len()];
    let from = grid.index(5, 7);
    assert_eq!(
        seen(&grid, &level, from, 1.75, 0.0, f64::INFINITY).len(),
        grid.len()
    );
    for radius in [0.0, 10.0, 14.0, 14.2, 35.0, 1e9] {
        let within: Vec<usize> = (0..grid.len())
            .filter(|&i| {
                let (dr, dc) = (grid.row(i) as f64 - 5.0, grid.col(i) as f64 - 7.0);
                10.0 * (dr * dr + dc * dc).sqrt() <= radius
            })
            .collect();
        assert_eq!(
            seen(&grid, &level, from, 1.75, 0.0, radius),
            within,
            "radius {radius}"
        );
    }
    // A radius of 0 is the cell itself; 10 m adds the four beside it; 14.2 m the diagonals.
    assert_eq!(seen(&grid, &level, from, 1.75, 0.0, 0.0), [from]);
    assert_eq!(seen(&grid, &level, from, 1.75, 0.0, 10.0).len(), 5);
    assert_eq!(seen(&grid, &level, from, 1.75, 0.0, 14.0).len(), 5);
    assert_eq!(seen(&grid, &level, from, 1.75, 0.0, 14.2).len(), 9);
    // Even with the eye on the ground: level ground doesn't rise above a level line.
    assert_eq!(
        seen(&grid, &level, from, 0.0, 0.0, f64::INFINITY).len(),
        grid.len()
    );
}

#[test]
fn a_wall_hides_what_is_behind_it() {
    let grid = Grid::new(9, 9, 10.0).unwrap();
    let mut z = vec![0.0; grid.len()];
    for col in 0..9 {
        z[grid.index(4, col)] = 5.0;
    }
    let from = grid.index(7, 4);
    let visible = seen(&grid, &z, from, 1.75, 0.0, f64::INFINITY);
    for i in 0..grid.len() {
        // The near side and the wall's own top are seen; the ground behind is not.
        assert_eq!(visible.contains(&i), grid.row(i) >= 4, "cell {i}");
    }
    // Something 10 m tall behind the wall shows over it.
    assert_eq!(
        seen(&grid, &z, from, 1.75, 10.0, f64::INFINITY).len(),
        grid.len()
    );
    // From the top of the wall both sides are seen.
    assert_eq!(
        seen(&grid, &z, grid.index(4, 4), 1.75, 0.0, f64::INFINITY).len(),
        grid.len()
    );
    // A taller observer sees over it: from 9 m up, the ground at the far edge, though not yet
    // the ground close behind the wall.
    assert!(view::visible(&grid, &z, from, grid.index(0, 4), 9.0, 0.0).unwrap());
    assert!(!view::visible(&grid, &z, from, grid.index(2, 4), 9.0, 0.0).unwrap());
}

#[test]
fn between_two_centers_the_terrain_is_the_line_between_them() {
    // From the bottom-left cell to the top-middle one, the sight line crosses the middle row
    // halfway between a 10 m post and level ground: the terrain there counts as 5 m.
    let grid = Grid::new(3, 3, 1.0).unwrap();
    #[rustfmt::skip]
    let z = [
        0.0, 0.0, 0.0,
        10.0, 0.0, 0.0,
        0.0, 0.0, 0.0,
    ];
    let (from, to) = (grid.index(2, 0), grid.index(0, 1));
    assert!(!view::visible(&grid, &z, from, to, 4.0, 4.0).unwrap());
    assert!(view::visible(&grid, &z, from, to, 6.0, 6.0).unwrap());
    // Touching is not blocking: the line at exactly 5 m passes.
    assert!(view::visible(&grid, &z, from, to, 5.0, 5.0).unwrap());
    assert!(!view::visible(&grid, &z, from, to, 5.0, 4.999).unwrap());
    // A line with a rise: eye at 2 m, target at 8 m, 5 m in the middle.
    assert!(view::visible(&grid, &z, from, to, 2.0, 8.0).unwrap());
    assert!(!view::visible(&grid, &z, from, to, 2.0, 7.9).unwrap());
    // Neighbors always see each other: nothing lies between them.
    assert!(view::visible(&grid, &z, grid.index(1, 1), grid.index(1, 0), 0.0, 0.0).unwrap());
    assert!(view::visible(&grid, &z, from, from, 0.0, 0.0).unwrap());
}

/// The plain test for a target in line with the observer through cell centers: it is seen
/// unless a cell between them stands above the straight line from eye to target.
#[allow(clippy::too_many_arguments)]
fn in_line(
    grid: &Grid,
    z: &[f64],
    from: usize,
    steps: i64,
    dr: i64,
    dc: i64,
    eye: f64,
    target: f64,
) -> Option<bool> {
    let cell = |n: i64| {
        let row = grid.row(from) as i64 + dr * n;
        let col = grid.col(from) as i64 + dc * n;
        (row >= 0 && col >= 0 && row < grid.height() as i64 && col < grid.width() as i64)
            .then(|| grid.index(row as usize, col as usize))
    };
    let to = cell(steps)?;
    let (h0, h1) = (z[from] + eye, z[to] + target);
    Some((1..steps).all(|n| {
        let ground = z[cell(n).expect("between two cells of the world")];
        // ground <= h0 + (h1 - h0) n / steps, multiplied out.
        (ground - h0) * steps as f64 <= (h1 - h0) * n as f64 + 1e-9
    }))
}

#[test]
fn along_rows_columns_and_diagonals_it_is_the_plain_horizon_test() {
    let mut checked = 0;
    for case in all_cases()
        .into_iter()
        .filter(|case| ["rough", "hill", "valley", "terrain100"].contains(&case.name))
    {
        let grid = &case.grid;
        let z = &case.elevation;
        for from in (0..grid.len()).step_by(grid.len() / 12 + 1) {
            for (dr, dc) in [
                (0, 1),
                (0, -1),
                (1, 0),
                (-1, 0),
                (1, 1),
                (1, -1),
                (-1, 1),
                (-1, -1),
            ] {
                for steps in 1..grid.width() as i64 {
                    for (eye, target) in [(1.75, 0.0), (0.5, 3.0)] {
                        let Some(plain) = in_line(grid, z, from, steps, dr, dc, eye, target) else {
                            continue;
                        };
                        let to = grid.index(
                            (grid.row(from) as i64 + dr * steps) as usize,
                            (grid.col(from) as i64 + dc * steps) as usize,
                        );
                        let ours = view::visible(grid, z, from, to, eye, target).unwrap();
                        assert_eq!(ours, plain, "{} from {from} to {to}", case.name);
                        checked += 1;
                    }
                }
            }
        }
    }
    assert!(checked > 5000, "{checked} lines");
}

#[test]
fn what_one_sees_sees_one_back_at_the_same_height() {
    let case = synthetic::case("rough");
    let grid = &case.grid;
    let mut seen_pairs = 0;
    for a in 0..grid.len() {
        for b in (a + 1)..grid.len() {
            let there = view::visible(grid, &case.elevation, a, b, 1.75, 1.75).unwrap();
            let back = view::visible(grid, &case.elevation, b, a, 1.75, 1.75).unwrap();
            assert_eq!(there, back, "cells {a} and {b}");
            seen_pairs += usize::from(there);
        }
    }
    // The surface is rough enough that many pairs are hidden and many are not.
    let pairs = grid.len() * (grid.len() - 1) / 2;
    assert!(
        seen_pairs > pairs / 10 && seen_pairs < pairs * 9 / 10,
        "{seen_pairs} of {pairs}"
    );
    // A viewshed is the set of cells `visible?` says yes to.
    let from = grid.index(8, 12);
    let visible = seen(grid, &case.elevation, from, 1.75, 0.0, 90.0);
    for to in 0..grid.len() {
        let (dr, dc) = (grid.row(to) as f64 - 8.0, grid.col(to) as f64 - 12.0);
        let near = 10.0 * (dr * dr + dc * dc).sqrt() <= 90.0;
        let yes = view::visible(grid, &case.elevation, from, to, 1.75, 0.0).unwrap();
        assert_eq!(visible.contains(&to), near && yes, "cell {to}");
    }
    assert!(
        visible.windows(2).all(|pair| pair[0] < pair[1]),
        "in patch order"
    );
}

#[test]
fn cells_without_data_are_not_seen_and_do_not_hide() {
    let grid = Grid::new(6, 1, 10.0).unwrap();
    let z = [0.0, NODATA, 0.0, f64::NAN, 0.0, 0.0];
    assert_eq!(seen(&grid, &z, 0, 1.0, 0.0, f64::INFINITY), [0, 2, 4, 5]);
    assert!(!view::visible(&grid, &z, 0, 1, 1.0, 0.0).unwrap());
    assert!(!view::visible(&grid, &z, 1, 0, 1.0, 0.0).unwrap());
    assert!(seen(&grid, &z, 3, 1.0, 0.0, f64::INFINITY).is_empty());
    // A real obstacle in the same place does hide.
    let z = [0.0, 50.0, 0.0, 0.0, 0.0, 0.0];
    assert_eq!(seen(&grid, &z, 0, 1.0, 0.0, f64::INFINITY), [0, 1]);
    // Beside a gap, the terrain between two centers is the one center that has data.
    let grid = Grid::new(3, 3, 1.0).unwrap();
    #[rustfmt::skip]
    let z = [
        0.0, 0.0, 0.0,
        10.0, NODATA, 0.0,
        0.0, 0.0, 0.0,
    ];
    assert!(!view::visible(&grid, &z, grid.index(2, 0), grid.index(0, 1), 6.0, 6.0).unwrap());
    assert!(view::visible(&grid, &z, grid.index(2, 0), grid.index(0, 1), 10.0, 10.0).unwrap());
    // The grid with gaps: no cell without data is ever in a viewshed.
    let case = synthetic::case("holes");
    let visible = seen(
        &case.grid,
        &case.elevation,
        case.grid.index(9, 5),
        1.75,
        0.0,
        f64::INFINITY,
    );
    assert!(
        visible
            .iter()
            .all(|&i| !case.grid.is_missing(case.elevation[i]))
    );
    assert!(visible.len() > 20);
}

#[test]
fn the_earth_curves_away_when_asked() {
    // A level line of 1 km cells, the eye 2 m up: the horizon is sqrt(2 × 6371000 × 2) = 5048 m
    // away.
    let mut grid = Grid::new(9, 1, 1000.0).unwrap();
    let level = [0.0; 9];
    assert_eq!(seen(&grid, &level, 0, 2.0, 0.0, f64::INFINITY).len(), 9);
    grid.earth_curvature = true;
    assert_eq!(
        seen(&grid, &level, 0, 2.0, 0.0, f64::INFINITY),
        [0, 1, 2, 3, 4, 5]
    );
    // 6 km away the ground is (6000 - 5048)² / 2R = 7 cm below the horizon: a post of 10 cm
    // shows over it, one of 5 cm doesn't.
    assert!(view::visible(&grid, &level, 0, 6, 2.0, 0.1).unwrap());
    assert!(!view::visible(&grid, &level, 0, 6, 2.0, 0.05).unwrap());
    assert_eq!(view::EARTH_RADIUS, 6_371_000.0);
}

#[test]
fn a_wrapping_world_is_looked_across_the_short_way() {
    // A ring of 24 cells with a tower 6 cells east of the observer: the cell opposite (12 away
    // either way) is looked at eastward and hidden; the next one is looked at westward.
    let ring = Grid::new(24, 1, 10.0).unwrap().wrapping(true, false);
    let mut z = vec![0.0; 24];
    z[6] = 100.0;
    assert!(!view::visible(&ring, &z, 0, 12, 1.75, 0.0).unwrap());
    assert!(view::visible(&ring, &z, 0, 13, 1.75, 0.0).unwrap());
    assert!(view::visible(&ring, &z, 0, 23, 1.75, 0.0).unwrap());
    assert!(!view::visible(&ring, &z, 0, 7, 1.75, 0.0).unwrap());
    // Without the wrapping the same cells are all behind the tower.
    let line = Grid::new(24, 1, 10.0).unwrap();
    assert_eq!(seen(&line, &z, 0, 1.75, 0.0, f64::INFINITY).len(), 7);
    assert_eq!(seen(&ring, &z, 0, 1.75, 0.0, f64::INFINITY).len(), 7 + 11);
    // The radius is measured the short way too.
    assert_eq!(seen(&ring, &z, 0, 1.75, 0.0, 20.0), [0, 1, 2, 22, 23]);
    // The same surface from a shifted origin gives the same viewshed, shifted.
    let case = synthetic::case("waves-torus");
    let grid = &case.grid;
    let (down, right) = (5, 17);
    let moved = rolled(grid, &case.elevation, down, right);
    for from in [0, 100, 431] {
        let mut here: Vec<usize> = seen(grid, &case.elevation, from, 1.75, 0.5, 80.0)
            .into_iter()
            .map(|i| rolled_index(grid, i, down, right))
            .collect();
        here.sort_unstable();
        let there = seen(
            grid,
            &moved,
            rolled_index(grid, from, down, right),
            1.75,
            0.5,
            80.0,
        );
        assert_eq!(here, there);
        assert!(here.len() > 5 && here.len() < 200);
    }
}

#[test]
fn heights_radius_and_patches_are_checked() {
    let grid = Grid::new(4, 4, 1.0).unwrap();
    let z = vec![0.0; 16];
    for (eye, target, radius) in [
        (f64::NAN, 0.0, 1.0),
        (0.0, f64::INFINITY, 1.0),
        (0.0, 0.0, -1.0),
        (0.0, 0.0, f64::NAN),
    ] {
        assert!(matches!(
            view::viewshed(&grid, &z, 0, eye, target, radius),
            Err(Error::Argument(_))
        ));
    }
    assert!(view::viewshed(&grid, &z, 16, 1.0, 0.0, 1.0).is_err());
    assert!(view::visible(&grid, &z, 0, 16, 1.0, 0.0).is_err());
    assert!(view::visible(&grid, &z, 16, 0, 1.0, 0.0).is_err());
    assert!(view::visible(&grid, &z[1..], 0, 1, 1.0, 0.0).is_err());
    assert!(view::visible(&grid, &z, 0, 1, 1.0, f64::NAN).is_err());
    // Heights may be negative: an eye below the surface of a level plain still sees along it
    // only where nothing rises above the line, which level ground does.
    assert!(!view::visible(&grid, &z, 0, 3, -1.0, 0.0).unwrap());
    assert!(view::visible(&grid, &z, 0, 1, -1.0, 0.0).unwrap());
}
