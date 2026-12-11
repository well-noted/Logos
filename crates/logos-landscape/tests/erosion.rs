//! Transport capacity, net erosion and deposition, soil creep and the yearly step: cases with
//! known answers. The comparison with the GRASS add-on is in `tests/grass.rs`.

// A cell's index reads several grids at once here.
#![allow(clippy::needless_range_loop)]

mod common;

use common::{all_cases, assert_no_nan, assert_same_bits, blank, rolled, rolled_index};
use logos_landscape::erosion::{
    self, Erosion, Exponent, LandDyn, Law, Moved, Options, PEAK_FLOW, WATER_WEIGHT,
};
use logos_landscape::hydro::Method;
use logos_landscape::synthetic;
use logos_landscape::{Boundary, Error, Field, Grid};

const NODATA: f64 = -9999.0;

/// Stream power with plain exponents of 1, so the answers can be worked out by hand.
fn simple<'a>() -> Erosion<'a> {
    Erosion {
        law: Law::StreamPower {
            rain: 100.0,
            storm_seconds: 86_400.0,
            manning: Field::Even(0.03),
            m: Exponent::Fixed(1.0),
            n: Exponent::Fixed(1.0),
        },
        k: Field::Even(0.3),
        c: Field::Even(0.1),
        p: Field::Even(1.0),
        density: Field::Even(1218.4),
        storms: 20.0,
        peak: 0.05,
    }
}

/// The add-on's own settings, as the MedLand-GRASS example's recording used them.
fn recorded<'a>(cover: &'a [f64]) -> Erosion<'a> {
    Erosion {
        law: Law::StreamPower {
            rain: 100.0,
            storm_seconds: 86_400.0,
            manning: Field::Even(0.03),
            m: Exponent::M,
            n: Exponent::N,
        },
        c: Field::Varied(cover),
        ..simple()
    }
}

/// A plane 12 cells wide and `rows` long that falls `fall` per meter to the south.
fn plane(rows: usize, fall: f64) -> (Grid, Vec<f64>) {
    let grid = Grid::new(12, rows, 10.0).unwrap();
    let z = (0..grid.len())
        .map(|i| 500.0 - fall * 10.0 * grid.row(i) as f64)
        .collect();
    (grid, z)
}

fn inner(grid: &Grid, cell: usize, rings: usize) -> bool {
    let (row, col) = (grid.row(cell), grid.col(cell));
    row >= rings && col >= rings && row + rings < grid.height() && col + rings < grid.width()
}

#[test]
fn an_exponent_is_level_outside_its_thresholds_and_straight_between() {
    assert_eq!(Exponent::Fixed(1.3).at(77.0), 1.3);
    let m = Exponent::M;
    assert_eq!(
        (m.at(0.0), m.at(10.0), m.at(100.0), m.at(1e6)),
        (2.0, 2.0, 1.0, 1.0)
    );
    assert!((m.at(55.0) - 1.5).abs() < 1e-15);
    let n = Exponent::N;
    assert_eq!((n.at(5.0), n.at(45.0), n.at(80.0)), (2.0, 0.5, 0.5));
    assert!((n.at(27.5) - 1.25).abs() < 1e-15);
    assert_eq!((WATER_WEIGHT, PEAK_FLOW), (9810.0, 0.595));
}

#[test]
fn stream_power_is_the_formula_of_the_manual() {
    // On a plane the slope is the same everywhere, so the capacity depends on the accumulation
    // alone: Kt × (1 / N) × 9810 × h^m × g^n with h = (rain / 1000) × A / (0.595 × t).
    let (grid, z) = plane(10, 0.2);
    let acc: Vec<f64> = (0..grid.len())
        .map(|i| 1.0 + 30.0 * grid.row(i) as f64)
        .collect();
    let cover = vec![0.1; grid.len()];
    let erosion = recorded(&cover);
    let mut capacity = blank(&grid);
    erosion::transport_capacity(
        &grid,
        &z,
        &acc,
        0.3,
        &cover,
        1.0,
        &erosion.law,
        &mut capacity,
    )
    .unwrap();
    let degrees = 0.2f64.atan().to_degrees();
    for i in 0..grid.len() {
        if !inner(&grid, i, 1) {
            assert_eq!(capacity[i], NODATA, "no slope on the edge");
            continue;
        }
        let a = acc[i];
        let h = 0.1 * a / (0.595 * 86_400.0);
        let expected = 0.3
            * 0.1
            * (1.0 / 0.03)
            * 9810.0
            * h.powf(Exponent::M.at(a))
            * 0.2f64.powf(Exponent::N.at(degrees));
        assert!(
            (capacity[i] - expected).abs() <= 1e-12 * expected,
            "cell {i}: {} for {expected}",
            capacity[i]
        );
    }
    // More cover protection (a smaller C), a rougher channel or a gentler slope: less.
    let mut less = blank(&grid);
    erosion::transport_capacity(&grid, &z, &acc, 0.3, 0.005, 1.0, &erosion.law, &mut less).unwrap();
    let cell = grid.index(5, 5);
    assert!((less[cell] - capacity[cell] / 20.0).abs() <= 1e-12 * capacity[cell]);
    // Level ground carries nothing.
    erosion::transport_capacity(
        &grid,
        &vec![3.0; grid.len()],
        &acc,
        0.3,
        0.1,
        1.0,
        &erosion.law,
        &mut less,
    )
    .unwrap();
    assert_eq!(less[cell], 0.0);
}

#[test]
fn the_other_two_laws_are_the_formulas_of_the_manual() {
    let (grid, z) = plane(10, 0.2);
    let acc: Vec<f64> = (0..grid.len())
        .map(|i| 1.0 + 30.0 * grid.row(i) as f64)
        .collect();
    let mut capacity = blank(&grid);
    let cell = grid.index(6, 4);
    let a = acc[cell];
    let h = 0.1 * a / (0.595 * 86_400.0);
    // Shear stress: Kt × (9810 × h × g)^n, n scaled by the accumulation.
    let shear = Law::ShearStress {
        rain: 100.0,
        storm_seconds: 86_400.0,
        n: Exponent::N,
    };
    erosion::transport_capacity(&grid, &z, &acc, 0.3, 0.1, 1.0, &shear, &mut capacity).unwrap();
    let expected = 0.03 * (9810.0 * h * 0.2).powf(Exponent::N.at(a));
    assert!((capacity[cell] - expected).abs() <= 1e-12 * expected);
    // USPED: R × Kt × (A × cell size)^m × (sin β)^n.
    let usped = Law::Usped {
        r: Field::Even(720.0),
        m: Exponent::M,
        n: Exponent::N,
    };
    erosion::transport_capacity(&grid, &z, &acc, 0.3, 0.1, 1.0, &usped, &mut capacity).unwrap();
    let sine = 0.2f64.atan().sin();
    let expected = 720.0
        * 0.03
        * (a * 10.0).powf(Exponent::M.at(a))
        * sine.powf(Exponent::N.at(0.2f64.atan().to_degrees()));
    assert!((capacity[cell] - expected).abs() <= 1e-12 * expected);
}

#[test]
fn where_the_flow_gathers_strength_the_ground_erodes_evenly() {
    // A plane whose accumulation grows by 3 cells per row downslope. With m = n = 1 the
    // capacity grows in a straight line, so every cell erodes by the same amount:
    // dT/ds = Kt (1/N) 9810 g (rain/1000) (dA/ds) / (0.595 t), times the seconds of peak flow
    // in a year, over the density.
    let (grid, z) = plane(12, 0.2);
    let acc: Vec<f64> = (0..grid.len())
        .map(|i| 1.0 + 3.0 * grid.row(i) as f64)
        .collect();
    let erosion = simple();
    let mut change = blank(&grid);
    erosion.net_change(&grid, &z, &acc, &mut change).unwrap();
    let per_meter = 0.03 * (1.0 / 0.03) * 9810.0 * 0.2 * 0.1 * 0.3 / (0.595 * 86_400.0);
    let expected = -per_meter * (0.05 * 86_400.0 * 20.0) / 1218.4;
    assert!(expected < -1e-4, "{expected}");
    for i in 0..grid.len() {
        if inner(&grid, i, 2) {
            assert!(
                (change[i] - expected).abs() <= 1e-12 * expected.abs(),
                "cell {i}: {}",
                change[i]
            );
        } else {
            assert_eq!(change[i], NODATA, "the two outer rings have no answer");
        }
    }
    // The same accumulation everywhere: nothing changes, exactly.
    erosion
        .net_change(&grid, &z, &vec![40.0; grid.len()], &mut change)
        .unwrap();
    for i in (0..grid.len()).filter(|&i| inner(&grid, i, 2)) {
        assert_eq!(change[i], 0.0);
    }
    // Twice as many storms, twice the change; a denser soil, less.
    let twice = Erosion {
        storms: 40.0,
        ..erosion
    };
    let mut doubled = blank(&grid);
    erosion.net_change(&grid, &z, &acc, &mut change).unwrap();
    twice.net_change(&grid, &z, &acc, &mut doubled).unwrap();
    let cell = grid.index(6, 6);
    assert!((doubled[cell] - 2.0 * change[cell]).abs() <= 1e-15);
    // USPED's change is per year as it stands: storms and peak don't enter.
    let usped = Erosion {
        law: Law::Usped {
            r: Field::Even(720.0),
            m: Exponent::Fixed(1.0),
            n: Exponent::Fixed(1.0),
        },
        ..erosion
    };
    usped.net_change(&grid, &z, &acc, &mut change).unwrap();
    let sine = 0.2f64.atan().sin();
    let expected = -(720.0 * 0.03 * 10.0 * sine * 0.3) / 1218.4;
    assert!(
        (change[cell] - expected).abs() <= 1e-12 * expected.abs(),
        "{} for {expected}",
        change[cell]
    );
}

#[test]
fn sediment_is_laid_down_where_the_slope_eases() {
    // A slope that is steep for its upper half and gentle below, with the same accumulation
    // throughout: the capacity drops at the break, and sediment is laid down there.
    let grid = Grid::new(12, 14, 10.0).unwrap();
    let z: Vec<f64> = (0..grid.len())
        .map(|i| {
            let row = grid.row(i) as f64;
            if row <= 7.0 {
                300.0 - 3.0 * row
            } else {
                279.0 - 0.25 * (row - 7.0)
            }
        })
        .collect();
    let mut change = blank(&grid);
    simple()
        .net_change(&grid, &z, &vec![50.0; grid.len()], &mut change)
        .unwrap();
    let col = 6;
    assert_eq!(
        change[grid.index(4, col)],
        0.0,
        "an even slope above the break"
    );
    assert!(
        change[grid.index(7, col)] > 0.0 && change[grid.index(8, col)] > 0.0,
        "deposition at the break"
    );
    assert_eq!(change[grid.index(10, col)], 0.0, "an even slope below it");
    assert_no_nan(&change, "the slope break");
}

#[test]
fn a_year_takes_no_more_soil_than_there_is_and_keeps_the_edges() {
    let case = synthetic::case("rough");
    let grid = &case.grid;
    let cover = vec![0.1; grid.len()];
    let erosion = recorded(&cover);
    // Soil a meter and a half deep: the cap doesn't bind.
    let deep: Vec<f64> = case.elevation.iter().map(|z| z - 1.5).collect();
    let mut z = case.elevation.clone();
    let mut change = blank(grid);
    let moved = erosion::erosion_step(
        grid,
        &mut z,
        &deep,
        &erosion,
        &Options::default(),
        Some(&mut change),
    )
    .unwrap();
    assert!(moved.eroded > 0.0 && moved.deposited > 0.0);
    // The cap doesn't bind and the density is one number: only the edges carry sediment off.
    assert_eq!(
        (moved.capped, moved.dropped, moved.limited, moved.mismatch),
        (0.0, 0.0, 0.0, 0.0)
    );
    assert!(
        moved.residual().abs() <= 1e-9 * moved.eroded,
        "eroded {} = deposited {} + exported {}: off by {}",
        moved.eroded,
        moved.deposited,
        moved.exported,
        moved.residual()
    );
    let mut net = 0.0;
    for i in 0..grid.len() {
        assert_eq!(z[i].to_bits(), (case.elevation[i] + change[i]).to_bits());
        if inner(grid, i, 2) {
            net += change[i];
        } else {
            assert_eq!(change[i], 0.0, "the two outer rings stay as they are");
        }
    }
    assert!(
        (net * 100.0 + moved.exported).abs() <= 1e-9 * moved.eroded,
        "the account adds up"
    );
    // The same change as the transport law asks for.
    let mut acc = blank(grid);
    logos_landscape::hydro::flow_accumulation(
        grid,
        &case.elevation,
        Method::LeastCost(5.0),
        &mut acc,
    )
    .unwrap();
    let mut wanted = blank(grid);
    erosion
        .net_change(grid, &case.elevation, &acc, &mut wanted)
        .unwrap();
    for i in (0..grid.len()).filter(|&i| inner(grid, i, 2)) {
        assert_eq!(change[i].to_bits(), wanted[i].to_bits());
    }
    // A millimeter of soil on every other cell and none on the rest: erosion stops at the
    // rock, and a bare cell stays exactly as it is, as the add-on runs.
    let worst = wanted
        .iter()
        .copied()
        .filter(|&v| v != NODATA)
        .fold(0.0, f64::min);
    assert!(
        worst < -0.002,
        "something erodes more than the soil there is: {worst}"
    );
    let thin: Vec<f64> = case
        .elevation
        .iter()
        .enumerate()
        .map(|(i, z)| if i % 2 == 0 { *z } else { z - 0.001 })
        .collect();
    for keep in [false, true] {
        let options = Options {
            deposit_on_bare_rock: keep,
            ..Options::default()
        };
        let mut z = case.elevation.clone();
        let capped =
            erosion::erosion_step(grid, &mut z, &thin, &erosion, &options, Some(&mut change))
                .unwrap();
        assert!(capped.eroded < moved.eroded / 2.0);
        // The flux through the edges is what the transport asked for, whatever the cap does.
        assert_eq!(capped.exported.to_bits(), moved.exported.to_bits());
        assert!(capped.capped > moved.eroded / 2.0);
        assert!(
            capped.residual().abs() <= 1e-9 * moved.eroded,
            "bare rock kept: {keep}: {capped:?}"
        );
        if keep {
            // The manual's rule: everything laid down stays, so more is laid down than the
            // capped erosion supplies.
            assert_eq!(capped.deposited.to_bits(), moved.deposited.to_bits());
            assert_eq!(capped.dropped, 0.0);
            assert!(capped.eroded < capped.deposited);
        } else {
            assert!(capped.deposited < moved.deposited);
            assert!(capped.dropped > 0.0);
        }
        for i in 0..grid.len() {
            assert!(z[i] >= thin[i], "cell {i} is below the rock");
            if !inner(grid, i, 2) {
                continue;
            }
            let soil = case.elevation[i] - thin[i];
            let expected = if soil == 0.0 && !keep {
                0.0
            } else if -wanted[i] > soil {
                -soil
            } else {
                wanted[i]
            };
            assert_eq!(change[i], expected, "cell {i}, bare rock gains: {keep}");
        }
    }
    // Bedrock above the surface counts as no soil; a cell with no bedrock value isn't capped.
    let mut odd = deep.clone();
    odd[grid.index(8, 8)] = 1e6;
    odd[grid.index(8, 9)] = NODATA;
    let mut z = case.elevation.clone();
    erosion::erosion_step(
        grid,
        &mut z,
        &odd,
        &erosion,
        &Options::default(),
        Some(&mut change),
    )
    .unwrap();
    assert_eq!(change[grid.index(8, 8)], 0.0);
    assert_eq!(change[grid.index(8, 9)], wanted[grid.index(8, 9)]);
}

#[test]
fn many_years_stay_finite_and_above_the_rock() {
    for case in all_cases()
        .into_iter()
        .filter(|case| ["rough", "hill", "valley", "holes", "pit"].contains(&case.name))
    {
        let grid = &case.grid;
        let cover: Vec<f64> = (0..grid.len())
            .map(|i| if i % 3 == 0 { 0.1 } else { 0.005 })
            .collect();
        let erosion = recorded(&cover);
        let rock: Vec<f64> = case
            .elevation
            .iter()
            .map(|&z| if grid.is_missing(z) { z } else { z - 0.5 })
            .collect();
        let mut z = case.elevation.clone();
        let mut total = Moved::default();
        for _ in 0..25 {
            let moved =
                erosion::erosion_step(grid, &mut z, &rock, &erosion, &Options::default(), None)
                    .unwrap();
            total.eroded += moved.eroded;
            total.deposited += moved.deposited;
        }
        assert_no_nan(&z, case.name);
        for i in 0..grid.len() {
            if grid.is_missing(case.elevation[i]) {
                assert_eq!(z[i], NODATA, "{}: a cell without data is NODATA", case.name);
            } else {
                assert!(
                    z[i] >= rock[i] && z[i].is_finite(),
                    "{} cell {i}",
                    case.name
                );
            }
        }
        assert!(total.eroded > 0.0, "{}: something moved", case.name);
    }
}

#[test]
fn a_wrapping_world_erodes_the_same_from_any_origin() {
    let case = synthetic::case("waves-torus");
    let grid = &case.grid;
    let (down, right) = (6, 13);
    let mut moved_grid = grid.clone();
    moved_grid.outlets = grid
        .outlets
        .iter()
        .map(|&cell| rolled_index(grid, cell, down, right))
        .collect();
    let cover: Vec<f64> = (0..grid.len())
        .map(|i| 0.01 + 0.002 * (i % 7) as f64)
        .collect();
    let moved_cover = rolled(grid, &cover, down, right);
    let rock: Vec<f64> = case.elevation.iter().map(|z| z - 0.3).collect();
    let mut here = case.elevation.clone();
    let mut there = rolled(grid, &case.elevation, down, right);
    let moved_rock = rolled(grid, &rock, down, right);
    for _ in 0..3 {
        let a = erosion::erosion_step(
            grid,
            &mut here,
            &rock,
            &recorded(&cover),
            &Options::default(),
            None,
        )
        .unwrap();
        let b = erosion::erosion_step(
            &moved_grid,
            &mut there,
            &moved_rock,
            &recorded(&moved_cover),
            &Options::default(),
            None,
        )
        .unwrap();
        assert!((a.eroded - b.eroded).abs() <= 1e-9 * a.eroded);
    }
    assert_same_bits(
        &rolled(grid, &here, down, right),
        &there,
        "three years on a torus",
    );
    // No edges, so no cell is held fixed: all of them changed or were asked to.
    let changed = (0..grid.len())
        .filter(|&i| here[i] != case.elevation[i])
        .count();
    assert!(changed > grid.len() * 9 / 10, "{changed} cells changed");
}

#[test]
fn routing_can_follow_r_watersheds_millimeters_and_a_flow_share() {
    let case = synthetic::case("rough");
    let grid = &case.grid;
    let cover = vec![0.05; grid.len()];
    let rock: Vec<f64> = case.elevation.iter().map(|z| z - 1.0).collect();
    let run = |options: &Options| {
        let mut z = case.elevation.clone();
        let moved =
            erosion::erosion_step(grid, &mut z, &rock, &recorded(&cover), options, None).unwrap();
        (z, moved)
    };
    let (plain, moved) = run(&Options::default());
    // Rounding the options surface to millimeters changes the flow a little, not the slopes.
    let (rounded, moved_rounded) = run(&Options {
        millimeters: true,
        ..Options::default()
    });
    assert!(plain != rounded);
    assert!((moved.eroded - moved_rounded.eroded).abs() < 0.02 * moved.eroded);
    // Half the rain running off: less water, less erosion.
    let (_, half) = run(&Options {
        flow_share: Field::Even(50.0),
        ..Options::default()
    });
    assert!(half.eroded < moved.eroded);
    // The plain multiple-flow method stops at hollows, so it differs where there are any.
    let (stopped, _) = run(&Options {
        method: Method::Mfd(5.0),
        ..Options::default()
    });
    assert!(stopped != plain);
    let mut z = case.elevation.clone();
    assert!(
        erosion::erosion_step(
            grid,
            &mut z,
            &rock,
            &recorded(&cover),
            &Options {
                flow_share: Field::Even(-1.0),
                ..Options::default()
            },
            None
        )
        .is_err()
    );
}

#[test]
fn soil_creep_moves_soil_and_makes_none() {
    for case in all_cases()
        .into_iter()
        .filter(|case| case.name != "terrain100")
    {
        let grid = &case.grid;
        let mut change = blank(grid);
        erosion::hillslope_diffusion(grid, &case.elevation, 0.01, 100.0, &mut change).unwrap();
        assert_no_nan(&change, case.name);
        let (mut sum, mut size) = (0.0, 0.0f64);
        for i in 0..grid.len() {
            assert_eq!(
                change[i] == NODATA,
                grid.is_missing(case.elevation[i]),
                "{} cell {i}",
                case.name
            );
            if change[i] != NODATA {
                sum += change[i];
                size += change[i].abs();
            }
        }
        assert!(
            sum.abs() <= 1e-12 * size.max(1.0),
            "{}: {sum} of {size}",
            case.name
        );
    }
    // A hilltop sinks and a hollow fills: on the Gaussian hill the top goes down.
    let hill = synthetic::case("hill");
    let mut change = blank(&hill.grid);
    erosion::hillslope_diffusion(&hill.grid, &hill.elevation, 0.01, 100.0, &mut change).unwrap();
    assert!(change[hill.grid.index(9, 11)] < 0.0);
    // A wave on a ring decays at the rate the finite differences give: for z = sin(2π col / 24)
    // the change is κ dt / L² × (2 cos(2π / 24) - 2) × z.
    let ring = Grid::new(24, 1, 10.0).unwrap().wrapping(true, false);
    let wave: Vec<f64> = (0..24)
        .map(|c| (std::f64::consts::TAU * c as f64 / 24.0).sin())
        .collect();
    let mut change = blank(&ring);
    erosion::hillslope_diffusion(&ring, &wave, 2.0, 5.0, &mut change).unwrap();
    let factor = 2.0 * 5.0 / 100.0 * (2.0 * (std::f64::consts::TAU / 24.0).cos() - 2.0);
    for c in 0..24 {
        assert!((change[c] - factor * wave[c]).abs() < 1e-15, "cell {c}");
    }
    // A plane keeps its shape except at the ends, where nothing comes in from outside.
    let (grid, z) = plane(8, 0.1);
    let mut change = blank(&grid);
    erosion::hillslope_diffusion(&grid, &z, 1.0, 10.0, &mut change).unwrap();
    assert!(change[grid.index(4, 5)].abs() < 1e-12);
    assert!(change[grid.index(0, 5)] < 0.0 && change[grid.index(7, 5)] > 0.0);
    // No time or no diffusivity, no change; too long a step is refused.
    erosion::hillslope_diffusion(&grid, &z, 0.0, 10.0, &mut change).unwrap();
    assert!(change.iter().all(|&v| v == 0.0));
    let message = erosion::hillslope_diffusion(&grid, &z, 1.0, 30.0, &mut change)
        .unwrap_err()
        .to_string();
    assert!(message.contains("at most 0.25"), "{message}");
    assert!(erosion::hillslope_diffusion(&grid, &z, 1.0, 25.0, &mut change).is_ok());
    assert!(erosion::hillslope_diffusion(&grid, &z, -1.0, 1.0, &mut change).is_err());
    assert!(erosion::hillslope_diffusion(&grid, &z[1..], 1.0, 1.0, &mut change).is_err());
}

#[test]
fn settings_are_checked() {
    let (grid, z) = plane(8, 0.1);
    let acc = vec![5.0; grid.len()];
    let mut out = blank(&grid);
    let good = simple();
    let bad_law = [
        Law::StreamPower {
            rain: -1.0,
            storm_seconds: 86_400.0,
            manning: Field::Even(0.03),
            m: Exponent::M,
            n: Exponent::N,
        },
        Law::StreamPower {
            rain: 100.0,
            storm_seconds: 0.0,
            manning: Field::Even(0.03),
            m: Exponent::M,
            n: Exponent::N,
        },
        Law::StreamPower {
            rain: 100.0,
            storm_seconds: 86_400.0,
            manning: Field::Even(-0.03),
            m: Exponent::M,
            n: Exponent::N,
        },
        Law::ShearStress {
            rain: 100.0,
            storm_seconds: 86_400.0,
            n: Exponent::Fixed(f64::NAN),
        },
        Law::Usped {
            r: Field::Even(720.0),
            m: Exponent::Scaled {
                from: 10.0,
                at_from: 2.0,
                to: 5.0,
                at_to: 1.0,
            },
            n: Exponent::N,
        },
    ];
    for law in bad_law {
        let erosion = Erosion { law, ..good };
        assert!(
            matches!(
                erosion.net_change(&grid, &z, &acc, &mut out),
                Err(Error::Argument(_))
            ),
            "{law:?}"
        );
    }
    for erosion in [
        Erosion {
            k: Field::Even(-0.3),
            ..good
        },
        Erosion {
            storms: -1.0,
            ..good
        },
        Erosion {
            peak: f64::NAN,
            ..good
        },
        Erosion {
            density: Field::Even(-5.0),
            ..good
        },
    ] {
        assert!(erosion.net_change(&grid, &z, &acc, &mut out).is_err());
    }
    // A density or a roughness of 0 would be divided by, and is refused, naming the patch
    // when it is one cell's.
    let weightless = Erosion {
        density: Field::Even(0.0),
        ..good
    };
    assert!(weightless.net_change(&grid, &z, &acc, &mut out).is_err());
    let mut rough = vec![0.03; grid.len()];
    rough[17] = 0.0;
    let smooth = Erosion {
        law: Law::StreamPower {
            rain: 100.0,
            storm_seconds: 86_400.0,
            manning: Field::Varied(&rough),
            m: Exponent::M,
            n: Exponent::N,
        },
        ..good
    };
    let message = smooth
        .net_change(&grid, &z, &acc, &mut out)
        .unwrap_err()
        .to_string();
    assert_eq!(
        message,
        "Manning's coefficient must be more than 0: patch number 17 has 0"
    );
    // A cell with no roughness or density value has no answer, and neither have its neighbors.
    rough[17] = NODATA;
    let patchy = Erosion {
        law: Law::StreamPower {
            rain: 100.0,
            storm_seconds: 86_400.0,
            manning: Field::Varied(&rough),
            m: Exponent::M,
            n: Exponent::N,
        },
        ..good
    };
    patchy.net_change(&grid, &z, &acc, &mut out).unwrap();
    assert_no_nan(&out, "a missing roughness");
    let (row, col) = (grid.row(17), grid.col(17));
    assert_eq!(out[grid.index(row + 1, col + 1)], NODATA);
    assert_ne!(out[grid.index(row + 2, col + 2)], NODATA);
    assert!(good.net_change(&grid, &z, &acc[1..], &mut out).is_err());
    let mut elevation = z.clone();
    assert!(
        erosion::erosion_step(
            &grid,
            &mut elevation,
            &z[1..],
            &good,
            &Options::default(),
            None
        )
        .is_err()
    );
    // A world with no outlet still erodes: the least-cost search starts from its lowest cell.
    let mut walled = grid.clone();
    walled.boundary = Boundary::Closed;
    let rock: Vec<f64> = z.iter().map(|v| v - 1.0).collect();
    let moved = erosion::erosion_step(
        &walled,
        &mut elevation,
        &rock,
        &good,
        &Options::default(),
        None,
    )
    .unwrap();
    assert!(moved.eroded >= 0.0);
    assert_no_nan(&elevation, "a walled world");
}

#[test]
fn the_soft_knee_bends_the_extremes_and_leaves_the_rest() {
    let grid = Grid::new(40, 1, 1.0).unwrap();
    // 20 erosion values, -1 to -20, and 16 deposition values, 1 to 16, with two cells of no
    // change and two without data.
    let mut change: Vec<f64> = (1..=20).map(|v| -f64::from(v)).collect();
    change.extend((1..=16).map(f64::from));
    change.extend([0.0, 0.0, NODATA, f64::NAN]);
    let before = change.clone();
    erosion::soft_knee(&grid, &mut change);
    // Erosion sorted is -20 ... -1. The first quartile is the value in place round(20 × 0.25)
    // = 5, which is -16; the 1st percentile is in place round(0.2) = 0, taken as the first,
    // -20. So the knee is -16 and the extreme stays where it is: nothing changes on this side.
    for i in 0..20 {
        assert_eq!(change[i], before[i], "erosion cell {i}");
    }
    // Deposition sorted is 1 ... 16. The third quartile is in place 12, which is 12; the 99th
    // percentile is in place round(15.84) = 16, which is 16: again the extreme stays.
    for i in 20..36 {
        assert_eq!(change[i], before[i], "deposition cell {i}");
    }
    assert_eq!(&change[36..38], [0.0, 0.0]);
    assert!(
        change[38] == NODATA && change[39].is_nan(),
        "cells without data are not touched"
    );
    // A spike on each side: 400 values of -1 to -400 with one of -10000, and the same in
    // deposition. The knee is the value in place round(401 × 0.25) = 100 from the far end, the
    // target the one in place round(4.01) = 4.
    let grid = Grid::new(802, 1, 1.0).unwrap();
    let mut change: Vec<f64> = (1..=400).map(|v| -f64::from(v)).collect();
    change.push(-10_000.0);
    change.extend((1..=400).map(f64::from));
    change.push(10_000.0);
    let before = change.clone();
    erosion::soft_knee(&grid, &mut change);
    // Erosion ascending: -10000, -400, -399, ...: place 100 is -302, place 4 is -398.
    assert_eq!(
        change[400], -398.0,
        "the spike comes down to the 1st percentile"
    );
    for i in 0..400 {
        if before[i] >= -302.0 {
            assert_eq!(change[i], before[i], "the first three quartiles stay");
        } else {
            let expected = -302.0 + (before[i] + 302.0) * (-398.0 + 302.0) / (-10_000.0 + 302.0);
            assert!((change[i] - expected).abs() < 1e-12);
            assert!(
                change[i] > before[i] && change[i] < -302.0,
                "bent toward the knee, in order"
            );
        }
    }
    // Deposition ascending: 1, ..., 400, 10000: place round(300.75) = 301 is 301, place
    // round(396.99) = 397 is 397.
    assert_eq!(change[801], 397.0);
    assert_eq!(change[401 + 300], 301.0);
    assert!(change[401 + 399] > 301.0 && change[401 + 399] < 305.0);
    // Nothing to limit: an empty side, or all values alike, is left alone.
    let mut flat = vec![-2.0; 802];
    erosion::soft_knee(&grid, &mut flat);
    assert!(flat.iter().all(|&v| v == -2.0));
}

#[test]
fn each_landdyn_zone_follows_its_own_process() {
    // A plane with an accumulation that grows downslope, so every process erodes evenly, and
    // cutoffs that put the whole plane in one zone at a time.
    let (grid, z) = plane(12, 0.2);
    let rock: Vec<f64> = z.iter().map(|v| v - 5.0).collect();
    // The year takes its accumulation from the surface; to give it one by hand, the flow
    // shares are set so that the plane's own accumulation is the wanted one: on a plane that
    // falls due south every cell drains to the cell below, so a share of 300% in each cell
    // adds 3 per row. (The top two rows and the edges stay fixed anyway.)
    let options = Options {
        flow_share: Field::Even(300.0),
        method: Method::D8,
        ..Options::default()
    };
    let sine = 0.2f64.atan().sin();
    let base = LandDyn {
        c: Field::Even(0.1),
        limiter: false,
        ..LandDyn::default()
    };
    let run = |cutoffs: [f64; 3]| {
        let mut elevation = z.clone();
        let mut change = blank(&grid);
        erosion::landdyn_step(
            &grid,
            &mut elevation,
            &rock,
            &LandDyn { cutoffs, ..base },
            &options,
            Some(&mut change),
        )
        .unwrap();
        change
    };
    let cell = grid.index(6, 6);
    // The top row is the world's edge, an outlet, and passes nothing on, so with D8 and a
    // share of 3 the accumulation in row r is 3 r: it grows by 3 a row, 0.3 per meter.
    // Sheetwash everywhere: R K C (A L) sin β, so -R K C L sin β × 0.3 × 100 / density.
    let sheet = run([0.0, 1e9, 1e9]);
    let expected = -(4.54 * 0.42 * 0.1 * 10.0 * sine * 0.3) * 100.0 / 1250.0;
    assert!(
        (sheet[cell] - expected).abs() <= 1e-9 * expected.abs(),
        "{} for {expected}",
        sheet[cell]
    );
    // Creep everywhere: the flux kappa sin β is the same in every cell, so nothing changes.
    let creep = run([1e9, 1e9, 1e9]);
    assert_eq!(creep[cell], 0.0);
    // Rills everywhere: R K C (A L)^1.6 sin^1.3 β grows faster than in a straight line, so the
    // loss grows downslope, and is more than sheetwash's.
    let rills = run([0.0, 0.0, 1e9]);
    assert!(rills[cell] < sheet[cell] && rills[grid.index(8, 6)] < rills[cell]);
    // Channels everywhere: Kt (9806.65 h sin β)^1.5 with h = (rain / 1000) A / (0.595 t) and
    // t = 86400 / (1.4 × 10) instants; the change is its divergence × storms × 0.25 t / density.
    let channels = run([0.0, 0.0, 0.0]);
    let instants = 86_400.0 / 14.0;
    let flux =
        |a: f64| 0.0001 * (9806.65 * (20.61 / 1000.0) * a / (0.595 * instants) * sine).powf(1.5);
    // Rows 5 and 7, the neighbors of row 6 up and down the slope.
    let (above, below) = (3.0 * 5.0, 3.0 * 7.0);
    let expected = -(flux(below) - flux(above)) / 20.0 * 25.0 * 0.25 * instants / 1250.0;
    assert!(
        (channels[cell] - expected).abs() <= 1e-9 * expected.abs(),
        "{} for {expected}",
        channels[cell]
    );
    // The zones meet at the cutoffs: with cutoffs at accumulations of 10 and 16, the rows above
    // are sheetwash, those between rills, and those below channels.
    let mixed = run([0.0, 10.0, 16.0]);
    assert_eq!(mixed[grid.index(2, 6)], sheet[grid.index(2, 6)]);
    assert_eq!(mixed[grid.index(4, 6)], rills[grid.index(4, 6)]);
    assert_eq!(mixed[grid.index(8, 6)], channels[grid.index(8, 6)]);
    // Set to rills alone with no limiter, the year is USPED's of the add-on with the same
    // exponents, times 100 (the two scripts convert mass to depth differently).
    let usped = Erosion {
        law: Law::Usped {
            r: Field::Even(4.54),
            m: Exponent::Fixed(1.6),
            n: Exponent::Fixed(1.3),
        },
        k: Field::Even(0.42),
        c: Field::Even(0.1),
        density: Field::Even(1250.0),
        ..simple()
    };
    let mut elevation = z.clone();
    let mut later = blank(&grid);
    erosion::erosion_step(
        &grid,
        &mut elevation,
        &rock,
        &usped,
        &options,
        Some(&mut later),
    )
    .unwrap();
    for i in (0..grid.len()).filter(|&i| inner(&grid, i, 2)) {
        assert!(
            (rills[i] - 100.0 * later[i]).abs() <= 1e-9 * rills[i].abs(),
            "cell {i}"
        );
    }
}

#[test]
fn a_landdyn_year_keeps_the_rock_the_edges_and_its_account() {
    let case = synthetic::case("rough");
    let grid = &case.grid;
    let cover: Vec<f64> = (0..grid.len())
        .map(|i| if i % 3 == 0 { 0.1 } else { 0.005 })
        .collect();
    let shares: Vec<f64> = cover
        .iter()
        .map(|&c| if c > 0.05 { 97.0 } else { 9.0 })
        .collect();
    let options = Options {
        flow_share: Field::Varied(&shares),
        ..Options::default()
    };
    let settings = LandDyn {
        c: Field::Varied(&cover),
        ..LandDyn::default()
    };
    let rock: Vec<f64> = case
        .elevation
        .iter()
        .enumerate()
        .map(|(i, z)| if i % 5 == 0 { *z } else { z - 0.4 })
        .collect();
    let mut z = case.elevation.clone();
    let mut total = Moved::default();
    for _ in 0..20 {
        let before = z.clone();
        let mut change = blank(grid);
        let moved =
            erosion::landdyn_step(grid, &mut z, &rock, &settings, &options, Some(&mut change))
                .unwrap();
        total.eroded += moved.eroded;
        total.deposited += moved.deposited;
        let scale = moved.eroded
            + moved.deposited
            + moved.capped
            + moved.dropped
            + moved.limited.abs()
            + moved.mismatch.abs();
        assert!(moved.residual().abs() <= 1e-9 * scale, "{moved:?}");
        for i in 0..grid.len() {
            assert!(z[i] >= rock[i], "cell {i} is below the rock");
            assert_eq!(z[i].to_bits(), (before[i] + change[i]).to_bits());
            if !inner(grid, i, 2) || before[i] == rock[i] {
                assert_eq!(change[i], 0.0, "edges and bare cells stay");
            }
        }
    }
    assert_no_nan(&z, "twenty LandDyn years");
    assert!(total.eroded > 0.0 && total.deposited > 0.0);
    // The limiter holds the year down: without it more moves.
    let mut limited = case.elevation.clone();
    let mut free = case.elevation.clone();
    let deep: Vec<f64> = case.elevation.iter().map(|z| z - 50.0).collect();
    let with = erosion::landdyn_step(grid, &mut limited, &deep, &settings, &options, None).unwrap();
    let without = erosion::landdyn_step(
        grid,
        &mut free,
        &deep,
        &LandDyn {
            limiter: false,
            ..settings
        },
        &options,
        None,
    )
    .unwrap();
    assert!(
        without.eroded > with.eroded,
        "{} against {}",
        without.eroded,
        with.eroded
    );
    // The account adds up both ways, and the limiter's share is what it changed: the edges and
    // the zones carry the same sediment with it and without it.
    for moved in [with, without] {
        let scale = moved.eroded + moved.deposited + moved.limited.abs() + moved.mismatch.abs();
        assert!(moved.residual().abs() <= 1e-9 * scale, "{moved:?}");
    }
    assert!(with.limited != 0.0 && without.limited == 0.0, "{with:?}");
    assert_eq!(with.exported.to_bits(), without.exported.to_bits());
    assert_eq!(with.mismatch.to_bits(), without.mismatch.to_bits());
    // What is refused.
    let mut elevation = case.elevation.clone();
    for bad in [
        LandDyn {
            cutoffs: [2.0, 1.0, 3.0],
            ..settings
        },
        LandDyn {
            speed: 0.0,
            ..settings
        },
        LandDyn {
            storm_seconds: 0.0,
            ..settings
        },
        LandDyn {
            kappa: -1.0,
            ..settings
        },
        LandDyn {
            density: Field::Even(0.0),
            ..settings
        },
    ] {
        assert!(matches!(
            erosion::landdyn_step(grid, &mut elevation, &rock, &bad, &options, None),
            Err(Error::Argument(_))
        ));
    }
}
