//! The water step by random walkers: it repeats with its seed, loses and makes no water, and
//! on a plane comes to the depths kinematic wave theory gives, as the default step does.

// A cell's index reads several grids at once here.
#![allow(clippy::needless_range_loop)]

mod common;

use common::{all_cases, assert_no_nan, assert_same_bits, blank};
use logos_landscape::synthetic;
use logos_landscape::walkers::{Settings, SplitMix, Uniform, Walkers};
use logos_landscape::water::{self, Balance, Water};
use logos_landscape::{Boundary, Error, Grid};

const NODATA: f64 = -9999.0;

fn volume(grid: &Grid, depth: &[f64]) -> f64 {
    depth.iter().filter(|&&h| h != NODATA).sum::<f64>() * grid.cell_size() * grid.cell_size()
}

/// Steps `steps` times 5 seconds of rain, adding up what moved.
#[allow(clippy::too_many_arguments)]
fn run(
    walkers: &mut Walkers,
    grid: &Grid,
    z: &[f64],
    depth: &mut [f64],
    rain: f64,
    infiltration: f64,
    steps: usize,
    settings: &Settings,
    random: &mut SplitMix,
) -> Balance {
    let mut total = Balance::default();
    for _ in 0..steps {
        let moved = walkers
            .step(
                grid,
                z,
                depth,
                rain,
                infiltration,
                0.1,
                5.0,
                settings,
                random,
            )
            .unwrap();
        total.rain += moved.rain;
        total.infiltrated += moved.infiltrated;
        total.left += moved.left;
    }
    total
}

#[test]
fn a_run_repeats_with_its_seed_and_differs_with_another() {
    let case = synthetic::case("rough");
    let go = |seed: u64| {
        let mut depth = blank(&case.grid);
        let mut walkers = Walkers::new();
        let moved = run(
            &mut walkers,
            &case.grid,
            &case.elevation,
            &mut depth,
            60.0,
            5.0,
            80,
            &Settings::default(),
            &mut SplitMix(seed),
        );
        let mut flow = blank(&case.grid);
        walkers.discharge(&case.grid, &mut flow).unwrap();
        (depth, flow, moved, walkers.count())
    };
    let (a, b, c) = (go(7), go(7), go(8));
    assert_same_bits(&a.0, &b.0, "depth with the same seed");
    assert_same_bits(&a.1, &b.1, "discharge with the same seed");
    assert_eq!((a.2, a.3), (b.2, b.3));
    // In a world that wraps, a walker that crosses an edge comes in on the other side: on a
    // level torus with no outlet nothing ever leaves.
    let torus = Grid::new(6, 5, 10.0).unwrap().wrapping(true, true);
    let level = vec![1.0; 30];
    let mut depth = vec![0.02; 30];
    let mut walkers = Walkers::new();
    let mut random = SplitMix(4);
    let mut left = 0.0;
    for _ in 0..400 {
        left += walkers
            .step(
                &torus,
                &level,
                &mut depth,
                0.0,
                0.0,
                0.1,
                5.0,
                &Settings::default(),
                &mut random,
            )
            .unwrap()
            .left;
    }
    assert_eq!(left, 0.0);
    assert!((depth.iter().sum::<f64>() - 0.6).abs() < 1e-12);
    assert!(a.0 != c.0, "another seed gives another run");
    // The generator's numbers are at least 0 and less than 1.
    let mut random = SplitMix(1);
    for _ in 0..10_000 {
        let u = random.uniform();
        assert!((0.0..1.0).contains(&u));
    }
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "hundreds of thousands of walker steps: run in release"
)]
fn water_is_neither_made_nor_lost() {
    for case in all_cases()
        .into_iter()
        .filter(|case| case.name != "terrain100")
    {
        let grid = &case.grid;
        let z = &case.elevation;
        for (rain, infiltration, settings) in [
            (60.0, 0.0, Settings::default()),
            (
                60.0,
                20.0,
                Settings {
                    per_cell: 3,
                    crowd: 8,
                    ..Settings::default()
                },
            ),
            (
                30.0,
                10.0,
                Settings {
                    release: 0.4,
                    crowd: 0,
                    ..Settings::default()
                },
            ),
        ] {
            let mut depth = blank(grid);
            let mut walkers = Walkers::new();
            let moved = run(
                &mut walkers,
                grid,
                z,
                &mut depth,
                rain,
                infiltration,
                120,
                &settings,
                &mut SplitMix(11),
            );
            assert_no_nan(&depth, case.name);
            for i in 0..grid.len() {
                if grid.is_missing(z[i]) {
                    assert_eq!(depth[i], NODATA);
                } else {
                    assert!(depth[i] >= 0.0, "{} cell {i}", case.name);
                }
            }
            let accounted = volume(grid, &depth) + moved.infiltrated + moved.left;
            assert!(
                (accounted - moved.rain).abs() <= 1e-9 * moved.rain,
                "{}: {} m3 of rain, {accounted} accounted for",
                case.name,
                moved.rain
            );
            // With a release probability the rain comes in fewer, heavier lots, the same on
            // average: over 120 steps on hundreds of cells, within a few percent.
            let cells = z.iter().filter(|&&v| !grid.is_missing(v)).count() as f64;
            let nominal = rain / 3_600_000.0 * 600.0 * cells * 100.0;
            if settings.release < 1.0 {
                assert!(
                    (moved.rain - nominal).abs() < 0.04 * nominal,
                    "{}: {} for {nominal}",
                    case.name,
                    moved.rain
                );
            } else {
                assert!((moved.rain - nominal).abs() <= 1e-9 * nominal);
            }
            if settings.crowd > 0 {
                assert!(walkers.count() <= settings.crowd as usize * grid.len());
            }
            let mut flow = blank(grid);
            walkers.discharge(grid, &mut flow).unwrap();
            assert_no_nan(&flow, case.name);
        }
    }
}

#[test]
fn a_walled_world_keeps_its_water_and_its_walkers_within_the_limit() {
    let case = synthetic::case("pit");
    let mut grid = case.grid.clone();
    grid.boundary = Boundary::Closed;
    let mut depth = blank(&grid);
    let mut walkers = Walkers::new();
    let settings = Settings {
        crowd: 12,
        ..Settings::default()
    };
    let moved = run(
        &mut walkers,
        &grid,
        &case.elevation,
        &mut depth,
        100.0,
        0.0,
        300,
        &settings,
        &mut SplitMix(3),
    );
    assert_eq!(moved.left, 0.0);
    assert!((volume(&grid, &depth) - moved.rain).abs() <= 1e-9 * moved.rain);
    // 300 steps of rain on 432 cells made 129,600 walkers; the limit keeps 12 a cell.
    assert!(
        walkers.count() <= 12 * grid.len(),
        "{} walkers",
        walkers.count()
    );
    // The water gathers in the hollow.
    let lowest = (0..grid.len())
        .min_by(|&a, &b| case.elevation[a].total_cmp(&case.elevation[b]))
        .unwrap();
    let highest = (0..grid.len())
        .max_by(|&a, &b| case.elevation[a].total_cmp(&case.elevation[b]))
        .unwrap();
    assert!(
        depth[lowest] > 20.0 * depth[highest].max(1e-4),
        "{} and {}",
        depth[lowest],
        depth[highest]
    );
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "hundreds of thousands of walker steps: run in release"
)]
fn steady_rain_on_a_plane_follows_the_kinematic_wave() {
    // The slope of the default step's test, 60 cells that fall 1% to the east with a wall at
    // the west end and outlets at the east end, here four cells wide and joined north to
    // south, so that the strip has no sides. Averaged over time, the depth at a distance x from
    // the wall comes to (n × rain × x / sqrt(S))^(3/5), and the discharge to rain × x × the
    // cell size.
    let (cells, rows, cell, fall, n, rain) = (60, 3, 10.0, 0.01, 0.1, 50.0);
    let mut grid = Grid::new(cells, rows, cell).unwrap().wrapping(false, true);
    grid.boundary = Boundary::Closed;
    grid.outlets = (0..rows).map(|row| grid.index(row, cells - 1)).collect();
    let z: Vec<f64> = (0..grid.len())
        .map(|i| 100.0 - fall * cell * grid.col(i) as f64)
        .collect();
    let mut depth = blank(&grid);
    let mut walkers = Walkers::new();
    let mut random = SplitMix(5);
    let settings = Settings {
        crowd: 32,
        ..Settings::default()
    };
    for _ in 0..2000 {
        walkers
            .step(
                &grid,
                &z,
                &mut depth,
                rain,
                0.0,
                n,
                5.0,
                &settings,
                &mut random,
            )
            .unwrap();
    }
    let mut mean_depth = vec![0.0; cells];
    let mut mean_flow = vec![0.0; cells];
    let mut flow = blank(&grid);
    let (mut fallen, mut left) = (0.0, 0.0);
    let rounds = 400;
    for _ in 0..rounds {
        let moved = walkers
            .step(
                &grid,
                &z,
                &mut depth,
                rain,
                0.0,
                n,
                5.0,
                &settings,
                &mut random,
            )
            .unwrap();
        walkers.discharge(&grid, &mut flow).unwrap();
        fallen += moved.rain;
        left += moved.left;
        for i in 0..grid.len() {
            mean_depth[grid.col(i)] += depth[i] / (rounds * rows) as f64;
            mean_flow[grid.col(i)] += flow[i] / (rounds * rows) as f64;
        }
    }
    assert!(
        (left - fallen).abs() < 0.03 * fallen,
        "{left} of {fallen} leaves"
    );
    let per_second = rain / 3_600_000.0;
    for i in 5..cells - 5 {
        let q = per_second * cell * (i as f64 + 0.5);
        let expected = (n * q / f64::sqrt(fall)).powf(0.6);
        assert!(
            (mean_depth[i] - expected).abs() < 0.12 * expected,
            "cell {i}: {} m for {expected} m",
            mean_depth[i]
        );
        assert!(
            (mean_flow[i] - q * cell).abs() < 0.15 * q * cell,
            "cell {i}: {} m3/s for {}",
            mean_flow[i],
            q * cell
        );
    }
}

#[test]
fn the_walkers_follow_the_models_depths() {
    let mut grid = Grid::new(6, 6, 10.0).unwrap();
    grid.boundary = Boundary::Closed;
    let z = vec![1.0; 36];
    // Depths the model set before the first step become walkers: with no time passing, the
    // depths come back as they were.
    let mut depth = vec![0.0; 36];
    depth[14] = 0.25;
    depth[21] = 0.5;
    let mut walkers = Walkers::new();
    let mut random = SplitMix(2);
    let settings = Settings::default();
    let moved = walkers
        .step(
            &grid,
            &z,
            &mut depth,
            0.0,
            0.0,
            0.1,
            0.0,
            &settings,
            &mut random,
        )
        .unwrap();
    assert_eq!(moved, Balance::default());
    assert_eq!(walkers.count(), 2);
    assert!((depth[14] - 0.25).abs() < 1e-15 && (depth[21] - 0.5).abs() < 1e-15);
    assert_eq!(depth.iter().filter(|&&h| h > 0.0).count(), 2);
    // The model empties one cell and doubles the other: the walkers follow.
    depth[14] = 0.0;
    depth[21] = 1.0;
    walkers
        .step(
            &grid,
            &z,
            &mut depth,
            0.0,
            0.0,
            0.1,
            0.0,
            &settings,
            &mut random,
        )
        .unwrap();
    assert_eq!(walkers.count(), 1);
    assert!((depth[21] - 1.0).abs() < 1e-15 && depth[14] == 0.0);
    // Left alone on level ground the water only spreads: nothing is lost in a walled world.
    for _ in 0..50 {
        walkers
            .step(
                &grid,
                &z,
                &mut depth,
                0.0,
                0.0,
                0.1,
                5.0,
                &settings,
                &mut random,
            )
            .unwrap();
    }
    assert!((volume(&grid, &depth) - 100.0).abs() < 1e-9);
    // Rain that soaks in at once leaves no walkers behind, and no water.
    let mut soaked = Walkers::new();
    let mut dry = vec![0.0; 36];
    let moved = soaked
        .step(
            &grid,
            &z,
            &mut dry,
            10.0,
            50.0,
            0.1,
            5.0,
            &settings,
            &mut random,
        )
        .unwrap();
    assert_eq!(soaked.count(), 0);
    assert!((moved.infiltrated - moved.rain).abs() < 1e-15 && dry.iter().all(|&h| h == 0.0));
    // A world of another shape starts without walkers.
    let long = Grid::new(36, 1, 10.0).unwrap();
    let mut level = vec![0.0; 36];
    walkers
        .step(
            &long,
            &z,
            &mut level,
            0.0,
            0.0,
            0.1,
            5.0,
            &settings,
            &mut random,
        )
        .unwrap();
    assert_eq!(walkers.count(), 0);
    walkers.reset();
    let mut flow = vec![1.0; 36];
    walkers.discharge(&long, &mut flow).unwrap();
    assert!(flow.iter().all(|&q| q == 0.0));
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "hundreds of thousands of walker steps: run in release"
)]
fn the_pattern_is_the_default_steps() {
    // After 20 minutes of the same rain on the valley, the walkers' depths (the mean of three
    // seeds) and the default step's correlate, and the mean depths are close.
    let case = synthetic::case("valley");
    let grid = &case.grid;
    let z = &case.elevation;
    let mut still = blank(grid);
    let mut water = Water::new();
    let mut clock = 0.0;
    while clock < 1200.0 {
        let dt = water::stable_dt(grid, &still, 5.0)
            .unwrap()
            .min(1200.0 - clock);
        water.step(grid, z, &mut still, 50.0, 0.0, 0.1, dt).unwrap();
        clock += dt;
    }
    let mut average = blank(grid);
    for seed in [1, 2, 3] {
        let mut depth = blank(grid);
        run(
            &mut Walkers::new(),
            grid,
            z,
            &mut depth,
            50.0,
            0.0,
            240,
            &Settings::default(),
            &mut SplitMix(seed),
        );
        for i in 0..grid.len() {
            average[i] += depth[i] / 3.0;
        }
    }
    let outlets = grid.outlet_mask(z);
    let pairs: Vec<(f64, f64)> = (0..grid.len())
        .filter(|&i| !outlets[i] && still[i] > 0.0 && average[i] > 0.0)
        .map(|i| (still[i].ln(), average[i].ln()))
        .collect();
    assert!(pairs.len() > 340);
    let n = pairs.len() as f64;
    let (ma, mb) = (
        pairs.iter().map(|p| p.0).sum::<f64>() / n,
        pairs.iter().map(|p| p.1).sum::<f64>() / n,
    );
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (a, b) in &pairs {
        ab += (a - ma) * (b - mb);
        aa += (a - ma) * (a - ma);
        bb += (b - mb) * (b - mb);
    }
    let correlation = ab / (aa * bb).sqrt();
    let inner: Vec<usize> = (0..grid.len()).filter(|&i| !outlets[i]).collect();
    let mean = |values: &[f64]| inner.iter().map(|&i| values[i]).sum::<f64>() / inner.len() as f64;
    println!(
        "valley: correlation {correlation:.3}; mean depth {:.4} m by the default step, {:.4} m by walkers",
        mean(&still),
        mean(&average)
    );
    assert!(correlation > 0.9, "{correlation}");
    assert!((mean(&average) / mean(&still) - 1.0).abs() < 0.15);
}

#[test]
fn settings_are_checked() {
    let grid = Grid::new(4, 4, 10.0).unwrap();
    let z = vec![1.0; 16];
    let mut depth = vec![0.0; 16];
    let mut walkers = Walkers::new();
    let mut random = SplitMix(1);
    let good = Settings::default();
    assert_eq!(
        (
            good.diffusion,
            good.deep,
            good.deep_factor,
            good.per_cell,
            good.release,
            good.crowd
        ),
        (0.8, 0.3, 4.0, 1, 1.0, 64)
    );
    for settings in [
        Settings {
            diffusion: -1.0,
            ..good
        },
        Settings {
            deep: f64::NAN,
            ..good
        },
        Settings {
            deep_factor: -2.0,
            ..good
        },
        Settings {
            per_cell: 0,
            ..good
        },
        Settings {
            release: 0.0,
            ..good
        },
        Settings {
            release: 1.5,
            ..good
        },
    ] {
        assert!(matches!(
            walkers.step(
                &grid,
                &z,
                &mut depth,
                10.0,
                0.0,
                0.1,
                5.0,
                &settings,
                &mut random
            ),
            Err(Error::Argument(_))
        ));
    }
    // A roughness of 0 would make the speed infinite; negative rain, depth or time is refused.
    assert!(
        walkers
            .step(
                &grid,
                &z,
                &mut depth,
                10.0,
                0.0,
                0.0,
                5.0,
                &good,
                &mut random
            )
            .is_err()
    );
    assert!(
        walkers
            .step(
                &grid,
                &z,
                &mut depth,
                -1.0,
                0.0,
                0.1,
                5.0,
                &good,
                &mut random
            )
            .is_err()
    );
    assert!(
        walkers
            .step(
                &grid,
                &z,
                &mut depth,
                10.0,
                0.0,
                0.1,
                -5.0,
                &good,
                &mut random
            )
            .is_err()
    );
    assert!(
        walkers
            .step(
                &grid,
                &z[1..],
                &mut depth,
                10.0,
                0.0,
                0.1,
                5.0,
                &good,
                &mut random
            )
            .is_err()
    );
    depth[3] = -0.1;
    assert!(
        walkers
            .step(
                &grid,
                &z,
                &mut depth,
                10.0,
                0.0,
                0.1,
                5.0,
                &good,
                &mut random
            )
            .is_err()
    );
    // A roughness is needed wherever there is ground: a gap in it is refused, by patch.
    let mut rough = vec![0.1; 16];
    rough[5] = NODATA;
    let mut depth = vec![0.0; 16];
    let message = walkers
        .step(
            &grid,
            &z,
            &mut depth,
            10.0,
            0.0,
            &rough,
            5.0,
            &good,
            &mut random,
        )
        .unwrap_err()
        .to_string();
    assert!(
        message.starts_with("Manning's coefficient has no value at patch number 5"),
        "{message}"
    );
    // No diffusion at all is allowed: the walkers then only drift.
    let mut depth = vec![0.0; 16];
    let drift = Settings {
        diffusion: 0.0,
        ..good
    };
    walkers
        .step(
            &grid,
            &z,
            &mut depth,
            10.0,
            0.0,
            0.1,
            5.0,
            &drift,
            &mut random,
        )
        .unwrap();
    assert_no_nan(&depth, "no diffusion");
}
