//! Compares the two ways of moving water on the test grids: the default water step and the
//! random walkers, after the same minutes of the same rain.
//!
//! ```text
//! cargo run --release -p logos-landscape --example compare_water -- corpus/landscape
//! ```
//!
//! For each grid it prints the mean depth by each method, how the two patterns agree (the
//! correlation of the logarithms of depth over the cells that are not outlets), how far apart
//! the depths are cell by cell, where the largest differences lie, and how much the walkers'
//! own result changes from one seed to the next.

use std::path::Path;

use logos_landscape::corpus;
use logos_landscape::synthetic::Case;
use logos_landscape::terrain;
use logos_landscape::walkers::{Settings, SplitMix, Walkers};
use logos_landscape::water::{self, Water};

const RAIN: f64 = 50.0;
const MANNING: f64 = 0.1;
const SEEDS: [u64; 5] = [1, 2, 3, 4, 5];
// The whole comparison takes about a quarter of an hour: most of it is the 100 x 100 terrain,
// half a million walkers for 360 steps, five times.

fn inertial(case: &Case, seconds: f64) -> Vec<f64> {
    let mut depth = vec![0.0; case.grid.len()];
    let mut water = Water::new();
    let mut clock = 0.0;
    while clock < seconds {
        let dt = water::stable_dt(&case.grid, &depth, 5.0)
            .unwrap()
            .min(seconds - clock);
        water
            .step(
                &case.grid,
                &case.elevation,
                &mut depth,
                RAIN,
                0.0,
                MANNING,
                dt,
            )
            .unwrap();
        clock += dt;
    }
    depth
}

fn walked(case: &Case, seconds: f64, seed: u64, settings: &Settings) -> (Vec<f64>, usize) {
    let mut depth = vec![0.0; case.grid.len()];
    let mut walkers = Walkers::new();
    let mut random = SplitMix(seed);
    let steps = (seconds / 5.0).round() as usize;
    for _ in 0..steps {
        walkers
            .step(
                &case.grid,
                &case.elevation,
                &mut depth,
                RAIN,
                0.0,
                MANNING,
                5.0,
                settings,
                &mut random,
            )
            .unwrap();
    }
    (depth, walkers.count())
}

fn correlation(pairs: &[(f64, f64)]) -> f64 {
    let n = pairs.len() as f64;
    let (ma, mb) = (
        pairs.iter().map(|p| p.0).sum::<f64>() / n,
        pairs.iter().map(|p| p.1).sum::<f64>() / n,
    );
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (a, b) in pairs {
        ab += (a - ma) * (b - mb);
        aa += (a - ma) * (a - ma);
        bb += (b - mb) * (b - mb);
    }
    ab / (aa * bb).sqrt()
}

fn main() {
    let folder = std::env::args()
        .nth(1)
        .expect("give the corpus folder, for example corpus/landscape");
    let grids = Path::new(&folder).join("grids");
    let read = |name: &str| std::fs::read_to_string(grids.join(name)).expect("a corpus grid");
    let terrain100 = read("terrain100.asc");
    let erosion = corpus::erosion_case(&read("evol30.asc"));
    let mut cases: Vec<(Case, f64, f64)> = corpus::all_cases(&terrain100)
        .into_iter()
        .filter_map(|case| match case.name {
            "valley" | "hill" | "pit" | "rough" => Some((case, 20.0, 1.0)),
            "terrain100" => Some((case, 30.0, 1.0)),
            _ => None,
        })
        .collect();
    cases.push((
        Case {
            name: "evol30",
            grid: erosion.grid.clone(),
            elevation: erosion.elevation.clone(),
        },
        20.0,
        1.0,
    ));
    println!("rain {RAIN} mm/h, Manning {MANNING}, walkers' seeds {SEEDS:?}");
    for (case, minutes, release) in cases {
        let grid = &case.grid;
        let seconds = minutes * 60.0;
        let settings = Settings {
            release,
            ..Settings::default()
        };
        let still = inertial(&case, seconds);
        let runs: Vec<(Vec<f64>, usize)> = SEEDS
            .iter()
            .map(|&seed| walked(&case, seconds, seed, &settings))
            .collect();
        let outlets = grid.outlet_mask(&case.elevation);
        let inner: Vec<usize> = (0..grid.len())
            .filter(|&i| !outlets[i] && !grid.is_missing(case.elevation[i]))
            .collect();
        let mean =
            |values: &[f64]| inner.iter().map(|&i| values[i]).sum::<f64>() / inner.len() as f64;
        // The walkers' mean over the seeds, and their spread cell by cell.
        let average: Vec<f64> = (0..grid.len())
            .map(|i| runs.iter().map(|run| run.0[i]).sum::<f64>() / runs.len() as f64)
            .collect();
        let mut spreads: Vec<f64> = inner
            .iter()
            .filter(|&&i| average[i] > 0.0)
            .map(|&i| {
                let variance = runs
                    .iter()
                    .map(|run| (run.0[i] - average[i]).powi(2))
                    .sum::<f64>()
                    / (runs.len() - 1) as f64;
                variance.sqrt() / average[i]
            })
            .collect();
        spreads.sort_by(f64::total_cmp);
        let logs = |a: &[f64], b: &[f64]| -> Vec<(f64, f64)> {
            inner
                .iter()
                .filter(|&&i| a[i] > 0.0 && b[i] > 0.0)
                .map(|&i| (a[i].ln(), b[i].ln()))
                .collect()
        };
        let one = correlation(&logs(&still, &runs[0].0));
        let all = correlation(&logs(&still, &average));
        let between = correlation(&logs(&runs[0].0, &runs[1].0));
        // Cell by cell: the walkers' depth over the default step's.
        let mut ratios: Vec<(f64, usize)> = inner
            .iter()
            .filter(|&&i| still[i] > 1e-4 && average[i] > 0.0)
            .map(|&i| (average[i] / still[i], i))
            .collect();
        ratios.sort_by(|a, b| a.0.total_cmp(&b.0));
        let at = |share: f64| ratios[((ratios.len() - 1) as f64 * share) as usize].0;
        // Where the largest differences lie: by the slope and the depth of the cell.
        let mut slope = vec![0.0; grid.len()];
        let mut sloped = grid.clone();
        sloped.edge_estimates = true;
        terrain::slope(&sloped, &case.elevation, &mut slope).unwrap();
        let tenth = ratios.len() / 10;
        let describe = |cells: &[(f64, usize)]| {
            let n = cells.len() as f64;
            (
                cells.iter().map(|c| slope[c.1]).sum::<f64>() / n,
                cells.iter().map(|c| still[c.1]).sum::<f64>() / n,
            )
        };
        let (low_slope, low_depth) = describe(&ratios[..tenth]);
        let (high_slope, high_depth) = describe(&ratios[ratios.len() - tenth..]);
        let (all_slope, all_depth) = describe(&ratios);
        println!(
            "\n{} ({} cells, {minutes} min, release {release}): {} walkers at the end",
            case.name,
            inner.len(),
            runs[0].1
        );
        println!(
            "  mean depth: default step {:.4} m, walkers {:.4} m (seeds {:.4} to {:.4})",
            mean(&still),
            mean(&average),
            runs.iter()
                .map(|r| mean(&r.0))
                .fold(f64::INFINITY, f64::min),
            runs.iter().map(|r| mean(&r.0)).fold(0.0, f64::max)
        );
        println!(
            "  pattern (correlation of log depth): default against one seed {one:.3}, against the mean of {} seeds {all:.3}; one seed against another {between:.3}",
            runs.len()
        );
        println!(
            "  walkers' depth over the default's, cell by cell: 10% of cells below {:.2}, half below {:.2}, 90% below {:.2}",
            at(0.1),
            at(0.5),
            at(0.9)
        );
        println!(
            "  where walkers give least: mean slope {low_slope:.1} deg, default depth {low_depth:.4} m; where most: slope {high_slope:.1} deg, depth {high_depth:.4} m; all cells: {all_slope:.1} deg, {all_depth:.4} m"
        );
        println!(
            "  spread between seeds (standard deviation over mean, per cell): half of cells below {:.0}%, 90% below {:.0}%",
            100.0 * spreads[spreads.len() / 2],
            100.0 * spreads[spreads.len() * 9 / 10]
        );
    }
}
