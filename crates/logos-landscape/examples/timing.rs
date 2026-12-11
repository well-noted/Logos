//! Times each primitive once on a square grid of an uneven surface with hollows.
//!
//! ```text
//! cargo run --release -p logos-landscape --example timing -- 1000
//! ```
//!
//! The argument is the grid's side in cells (1000 when left out). One run each, on one thread:
//! a first look at what a size costs, not a benchmark.

use std::time::Instant;

use logos_landscape::erosion::{self, Erosion, Exponent, Law, Options};
use logos_landscape::hydro::{self, Method};
use logos_landscape::terrain::{self, Curvature};
use logos_landscape::water::Water;
use logos_landscape::{Field, Grid, cost, strict, view};

fn main() {
    let side: usize = std::env::args()
        .nth(1)
        .map(|text| text.parse().expect("the side in cells"))
        .unwrap_or(1000);
    let grid = Grid::new(side, side, 10.0).expect("a valid grid");
    let wave = |degrees: f64| strict::sin(strict::to_radians(degrees));
    let z: Vec<f64> = (0..grid.len())
        .map(|i| {
            let (c, r) = (grid.col(i) as f64, grid.row(i) as f64);
            200.0
                + 0.02 * c
                + 0.03 * r
                + 8.0 * wave(3.7 * c + 1.1 * r) * wave(2.9 * r - 1.3 * c)
                + 2.0 * wave(7.1 * c + 5.3 * r)
        })
        .collect();
    let mut out = vec![0.0; grid.len()];
    let mut filled = vec![0.0; grid.len()];
    let middle = grid.index(side / 2, side / 2);
    println!("{side} x {side} cells");
    let time = |name: &str, run: &mut dyn FnMut()| {
        let start = Instant::now();
        run();
        println!(
            "{name:28} {:8.1} ms",
            start.elapsed().as_secs_f64() * 1000.0
        );
    };
    time("slope", &mut || {
        terrain::slope(&grid, &z, &mut out).unwrap()
    });
    time("aspect", &mut || {
        terrain::aspect(&grid, &z, &mut out).unwrap()
    });
    time("curvature profile", &mut || {
        terrain::curvature(&grid, &z, Curvature::Profile, &mut out).unwrap()
    });
    time("hillshade", &mut || {
        terrain::hillshade(&grid, &z, 315.0, 45.0, &mut out).unwrap()
    });
    time("fill-depressions", &mut || {
        hydro::fill_depressions(&grid, &z, &mut filled).unwrap()
    });
    time("flow-direction (filled)", &mut || {
        hydro::flow_direction(&grid, &filled, &mut out).unwrap()
    });
    time("flow-accumulation d8", &mut || {
        hydro::flow_accumulation(&grid, &filled, Method::D8, &mut out).unwrap()
    });
    time("flow-accumulation mfd 5", &mut || {
        hydro::flow_accumulation(&grid, &filled, Method::Mfd(5.0), &mut out).unwrap()
    });
    time("basins", &mut || {
        hydro::basins(&grid, &filled, &mut out).unwrap()
    });
    time("cost-distance", &mut || {
        cost::cost_distance(&grid, &z, &[middle], &mut out).unwrap()
    });
    time("walking-time", &mut || {
        cost::walking_time(&grid, &z, &[middle], &mut out).unwrap()
    });
    time("viewshed, radius 100 cells", &mut || {
        view::viewshed(&grid, &z, middle, 1.75, 0.0, 1000.0).unwrap();
    });
    time("flow-accumulation least-cost 5", &mut || {
        hydro::flow_accumulation(&grid, &z, Method::LeastCost(5.0), &mut out).unwrap()
    });
    let mut depth = vec![0.0; grid.len()];
    let mut water = Water::new();
    time("water-step, 10 steps", &mut || {
        for _ in 0..10 {
            water
                .step(&grid, &z, &mut depth, 50.0, 0.0, 0.05, 2.0)
                .unwrap();
        }
    });
    let erosion = Erosion {
        law: Law::StreamPower {
            rain: 100.0,
            storm_seconds: 86_400.0,
            manning: Field::Even(0.03),
            m: Exponent::M,
            n: Exponent::N,
        },
        k: Field::Even(0.3),
        c: Field::Even(0.05),
        p: Field::Even(1.0),
        density: Field::Even(1218.4),
        storms: 20.0,
        peak: 0.05,
    };
    let rock: Vec<f64> = z.iter().map(|v| v - 1.5).collect();
    let mut surface = z.clone();
    time("erosion-step, one year", &mut || {
        erosion::erosion_step(
            &grid,
            &mut surface,
            &rock,
            &erosion,
            &Options::default(),
            None,
        )
        .unwrap();
    });
}
