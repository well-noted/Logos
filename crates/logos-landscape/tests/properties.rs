//! Property tests: invariants of the landscape primitives on random worlds.
//! Each test states its claim in words; `proptest` draws the world's shape, its wrapping, its holes and its settings, and a seed for the values, and
//! shrinks a failure to a small case.
//!
//! The tolerances are stated where a claim holds in exact arithmetic and the code computes in
//! 64-bit floating point. Where a claim holds exactly in the code (a bound, a copy of a value,
//! a doubling), the test asks for it exactly.

// A cell's index reads several grids at once here.
#![allow(clippy::needless_range_loop)]

use logos_landscape::erosion::{self, Erosion, Exponent, LandDyn, Law, Options};
use logos_landscape::hydro::{self, Method};
use logos_landscape::water::{self, CLAMP_BOUND, Water};
use logos_landscape::{Boundary, Field, Grid, cost, terrain};
use proptest::prelude::*;

const NODATA: f64 = -9999.0;

/// SplitMix64, for the values of a world drawn from one seed.
struct Draw(u64);

impl Draw {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.next()
    }
}

/// The shape of a random world: its size, cell size, which edges wrap, and whether it has
/// cells without data.
#[derive(Clone, Debug)]
struct World {
    width: usize,
    height: usize,
    cell_size: f64,
    wrap_x: bool,
    wrap_y: bool,
    holes: bool,
    seed: u64,
}

fn world(min: usize, max: usize) -> impl Strategy<Value = World> {
    (
        min..=max,
        min..=max,
        prop::sample::select(vec![1.0, 10.0, 30.0]),
        any::<bool>(),
        any::<bool>(),
        prop::bool::weighted(0.3),
        any::<u64>(),
    )
        .prop_map(
            |(width, height, cell_size, wrap_x, wrap_y, holes, seed)| World {
                width,
                height,
                cell_size,
                wrap_x,
                wrap_y,
                holes,
                seed,
            },
        )
}

impl World {
    fn grid(&self) -> Grid {
        Grid::new(self.width, self.height, self.cell_size)
            .unwrap()
            .wrapping(self.wrap_x, self.wrap_y)
    }

    /// A rough surface: waves that fit the world (so a wrapping edge has no step), noise, and
    /// a few cells without data when the world has holes.
    fn terrain(&self, draw: &mut Draw, relief: f64) -> Vec<f64> {
        let (w, h) = (self.width as f64, self.height as f64);
        let (kx, ky) = (
            1.0 + (draw.next() * 2.0).floor(),
            1.0 + (draw.next() * 2.0).floor(),
        );
        let (px, py) = (draw.between(0.0, 6.3), draw.between(0.0, 6.3));
        // A tilt only along an edge that doesn't wrap.
        let tilt = (
            if self.wrap_x {
                0.0
            } else {
                draw.between(-0.2, 0.2)
            },
            if self.wrap_y {
                0.0
            } else {
                draw.between(-0.2, 0.2)
            },
        );
        (0..self.width * self.height)
            .map(|i| {
                let (row, col) = ((i / self.width) as f64, (i % self.width) as f64);
                if self.holes && draw.next() < 0.06 {
                    return NODATA;
                }
                let wave = (std::f64::consts::TAU * kx * col / w + px).sin()
                    + (std::f64::consts::TAU * ky * row / h + py).cos();
                100.0
                    + relief * (wave + draw.between(-0.5, 0.5))
                    + self.cell_size * (tilt.0 * col + tilt.1 * row)
            })
            .collect()
    }
}

/// The sum of the values with data.
fn total(grid: &Grid, values: &[f64]) -> f64 {
    values.iter().filter(|&&v| !grid.is_missing(v)).sum()
}

// ---------------------------------------------------------------------------------------------
// Erosion: the sediment balance.

#[derive(Clone, Debug)]
struct ErosionCase {
    world: World,
    law: u8,
    varied_density: bool,
    soil: u8,
    edge_estimates: bool,
    keep_on_rock: bool,
}

fn erosion_case() -> impl Strategy<Value = ErosionCase> {
    (
        world(6, 14),
        0u8..3,
        any::<bool>(),
        0u8..3,
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(
            |(world, law, varied_density, soil, edge_estimates, keep_on_rock)| ErosionCase {
                world,
                law,
                varied_density,
                soil,
                edge_estimates,
                keep_on_rock,
            },
        )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// One year of `erosion-step`: what eroded, plus what the soil cap held back, plus the
    /// sediment made where neighbors' densities differ, equals what was laid down, plus what
    /// was dropped on bare rock, plus what left through the edges of the region that changed,
    /// to rounding. The flux through the edges doesn't depend on the bedrock, the cap and the
    /// bare-rock rule only ever shrink a change toward 0, and no cell ends below its rock. In a
    /// world that wraps both ways with data everywhere nothing leaves, and with one density
    /// nothing is made at the edges between cells: both exactly 0.
    #[test]
    fn erosion_balances_sediment(case in erosion_case()) {
        let mut grid = case.world.grid();
        grid.edge_estimates = case.edge_estimates;
        let mut draw = Draw(case.world.seed);
        let elevation = case.world.terrain(&mut draw, 3.0);
        let density: Vec<f64> = (0..grid.len()).map(|_| draw.between(1100.0, 1700.0)).collect();
        let usped_r: Vec<f64> = (0..grid.len()).map(|_| draw.between(50.0, 300.0)).collect();
        let law = match case.law {
            0 => Law::StreamPower {
                rain: 100.0,
                storm_seconds: 86_400.0,
                manning: Field::Even(0.03),
                m: Exponent::M,
                n: Exponent::N,
            },
            1 => Law::ShearStress { rain: 60.0, storm_seconds: 3600.0, n: Exponent::Fixed(1.5) },
            _ => Law::Usped { r: Field::Varied(&usped_r), m: Exponent::Fixed(1.0), n: Exponent::Fixed(1.0) },
        };
        let settings = Erosion {
            law,
            k: Field::Even(0.3),
            c: Field::Even(0.1),
            p: Field::Even(1.0),
            density: if case.varied_density { Field::Varied(&density) } else { Field::Even(1250.0) },
            storms: 20.0,
            peak: 0.05,
        };
        // Deep soil, a thin layer, or a thin layer with bare cells.
        let rock: Vec<f64> = elevation
            .iter()
            .map(|&z| {
                if grid.is_missing(z) {
                    return z;
                }
                match case.soil {
                    0 => z - 100.0,
                    1 => z - draw.between(0.0, 0.002),
                    _ => if draw.next() < 0.3 { z } else { z - draw.between(0.0, 0.002) },
                }
            })
            .collect();
        let options = Options {
            method: Method::LeastCost(5.0),
            deposit_on_bare_rock: case.keep_on_rock,
            ..Options::default()
        };
        let mut z = elevation.clone();
        let mut change = vec![0.0; grid.len()];
        let moved = erosion::erosion_step(&grid, &mut z, &rock, &settings, &options, Some(&mut change)).unwrap();
        let scale = moved.eroded + moved.deposited + moved.capped + moved.dropped
            + moved.exported.abs() + moved.mismatch.abs();
        prop_assert!(
            moved.residual().abs() <= 1e-10 * scale + 1e-300,
            "{moved:?}, off by {}", moved.residual()
        );
        prop_assert!(moved.capped >= 0.0 && moved.dropped >= 0.0 && moved.limited == 0.0);
        if !case.varied_density {
            prop_assert_eq!(moved.mismatch, 0.0);
        }
        if grid.wrap_x && grid.wrap_y && !case.world.holes {
            prop_assert_eq!(moved.exported, 0.0);
        }
        // The same year with no bedrock: nothing capped or dropped, the same flux out.
        let none = vec![NODATA; grid.len()];
        let mut free = elevation.clone();
        let mut wanted = vec![0.0; grid.len()];
        let uncapped = erosion::erosion_step(&grid, &mut free, &none, &settings, &options, Some(&mut wanted)).unwrap();
        prop_assert_eq!((uncapped.capped, uncapped.dropped), (0.0, 0.0));
        prop_assert_eq!(uncapped.exported.to_bits(), moved.exported.to_bits());
        prop_assert_eq!(uncapped.mismatch.to_bits(), moved.mismatch.to_bits());
        for i in 0..grid.len() {
            if grid.is_missing(elevation[i]) {
                prop_assert_eq!(z[i], NODATA);
                continue;
            }
            let (got, asked) = (change[i], wanted[i]);
            prop_assert!(
                got == asked || (asked < 0.0 && asked <= got && got <= 0.0) || (asked > 0.0 && got == 0.0),
                "cell {i}: asked {asked}, got {got}"
            );
            if elevation[i] > rock[i] {
                prop_assert!(z[i] >= rock[i], "cell {i} went below its rock");
            }
        }
    }

    /// One LandDyn year: the same balance, with the limiter's share and the sediment made or
    /// lost where two zones meet, to rounding.
    #[test]
    fn landdyn_balances_sediment(w in world(6, 14), limiter in any::<bool>()) {
        let grid = w.grid();
        let mut draw = Draw(w.seed);
        let elevation = w.terrain(&mut draw, 3.0);
        let rock: Vec<f64> = elevation.iter().map(|&z| if grid.is_missing(z) { z } else { z - draw.between(0.0, 0.01) }).collect();
        let settings = LandDyn { limiter, ..LandDyn::default() };
        let mut z = elevation.clone();
        let moved = erosion::landdyn_step(&grid, &mut z, &rock, &settings, &Options::default(), None).unwrap();
        let scale = moved.eroded + moved.deposited + moved.capped + moved.dropped
            + moved.exported.abs() + moved.mismatch.abs() + moved.limited.abs();
        prop_assert!(moved.residual().abs() <= 1e-10 * scale + 1e-300, "{moved:?}");
        if !limiter {
            prop_assert_eq!(moved.limited, 0.0);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The water step.

#[derive(Clone, Debug)]
struct WaterCase {
    world: World,
    closed: bool,
    rain: f64,
    infiltration: f64,
    manning: f64,
    wet: f64,
    steps: usize,
}

fn water_case() -> impl Strategy<Value = WaterCase> {
    (
        world(3, 14),
        any::<bool>(),
        0.0..300.0f64,
        prop_oneof![Just(0.0), 0.0..80.0f64],
        0.01..0.12f64,
        prop_oneof![Just(0.0), 0.0..2.0f64],
        1usize..40,
    )
        .prop_map(
            |(world, closed, rain, infiltration, manning, wet, steps)| WaterCase {
                world,
                closed,
                rain,
                infiltration,
                manning,
                wet,
                steps,
            },
        )
}

/// Runs `case.steps` steps of the water step, each `stretch` times the stable step (at most
/// 5 s), and checks every step: depths at 0 or more, rain = change in storage + infiltrated +
/// left - clamped within `1e-10` of the water involved, and the clamp at most
/// [`CLAMP_BOUND`] of any cell's turnover.
fn check_water(case: &WaterCase, stretch: f64) -> Result<(), TestCaseError> {
    let mut grid = case.world.grid();
    if case.closed {
        grid.boundary = Boundary::Closed;
    }
    let mut draw = Draw(case.world.seed);
    let elevation = case.world.terrain(&mut draw, 2.0);
    let mut depth: Vec<f64> = elevation
        .iter()
        .map(|&z| {
            if grid.is_missing(z) {
                NODATA
            } else {
                case.wet * draw.next()
            }
        })
        .collect();
    let area = grid.cell_size() * grid.cell_size();
    let mut water = Water::new();
    for step in 0..case.steps {
        let dt = stretch * water::stable_dt(&grid, &depth, 5.0).unwrap();
        let before = total(&grid, &depth) * area;
        let moved = water
            .step(
                &grid,
                &elevation,
                &mut depth,
                case.rain,
                case.infiltration,
                case.manning,
                dt,
            )
            .unwrap();
        let after = total(&grid, &depth) * area;
        for i in 0..grid.len() {
            if !grid.is_missing(elevation[i]) {
                prop_assert!(depth[i] >= 0.0, "step {step}, cell {i}: {}", depth[i]);
            }
        }
        let accounted = (after - before) + moved.infiltrated + moved.left - moved.clamped;
        let scale = before + after + moved.rain + moved.infiltrated + moved.left;
        prop_assert!(
            (accounted - moved.rain).abs() <= 1e-10 * scale + 1e-300,
            "step {step}: rain {} against {accounted}",
            moved.rain
        );
        prop_assert!(moved.clamped >= 0.0);
        prop_assert!(
            moved.worst_clamp <= CLAMP_BOUND,
            "step {step}: the clamp added {} of a cell's turnover, more than rounding ({CLAMP_BOUND})",
            moved.worst_clamp
        );
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// The water step at the stable time step: water is conserved to rounding, every depth
    /// stays at 0 or more, and the clamp to 0 never adds more than rounding (at most
    /// `CLAMP_BOUND`, 8 machine epsilons, of a cell's turnover).
    #[test]
    fn water_is_conserved_and_the_clamp_is_rounding(case in water_case()) {
        check_water(&case, 1.0)?;
    }

    /// The same at up to ten times the stable step: the scaling of the outflows, not the
    /// time step, is what keeps depths at 0 or more, so the clamp stays rounding even where
    /// the flows themselves are no longer accurate.
    #[test]
    fn the_clamp_is_rounding_at_any_time_step(case in water_case(), stretch in 1.0..10.0f64) {
        check_water(&case, stretch)?;
    }

    /// Still water on any bed under a closed boundary stays still, to the last bit.
    #[test]
    fn still_water_stays_still(w in world(3, 12), level in 1.0..5.0f64) {
        let mut grid = w.grid();
        grid.boundary = Boundary::Closed;
        let mut draw = Draw(w.seed);
        let elevation = w.terrain(&mut draw, 0.3);
        let top = elevation.iter().copied().filter(|&z| !grid.is_missing(z)).fold(f64::MIN, f64::max);
        let mut depth: Vec<f64> = elevation.iter().map(|&z| if grid.is_missing(z) { NODATA } else { top + level - z }).collect();
        let start = depth.clone();
        let mut water = Water::new();
        for _ in 0..5 {
            let dt = water::stable_dt(&grid, &depth, 5.0).unwrap();
            water.step(&grid, &elevation, &mut depth, 0.0, 0.0, 0.03, dt).unwrap();
        }
        for i in 0..grid.len() {
            let level_before = elevation[i] + start[i];
            let level_after = elevation[i] + depth[i];
            if !grid.is_missing(elevation[i]) {
                prop_assert!((level_after - level_before).abs() <= 1e-12 * level_before, "cell {i}");
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Soil creep, terrain derivatives, filling, flow, cost.

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// `hillslope-diffusion` moves soil and makes none: the changes sum to 0 to rounding. With
    /// `κ dt / L²` at most a quarter, each new elevation lies between the lowest and highest of
    /// the cell and its four edge neighbors (a maximum principle), to rounding.
    #[test]
    fn creep_conserves_soil_and_makes_no_new_extremes(w in world(3, 14), rate in 0.0..=0.25f64) {
        let grid = w.grid();
        let mut draw = Draw(w.seed);
        let elevation = w.terrain(&mut draw, 5.0);
        let (kappa, dt) = (rate * grid.cell_size() * grid.cell_size(), 1.0);
        let mut change = vec![0.0; grid.len()];
        erosion::hillslope_diffusion(&grid, &elevation, kappa, dt, &mut change).unwrap();
        let size: f64 = change.iter().filter(|&&v| !grid.is_missing(v)).map(|v| v.abs()).sum();
        prop_assert!(total(&grid, &change).abs() <= 1e-12 * (size + 1.0));
        for i in 0..grid.len() {
            if grid.is_missing(elevation[i]) {
                prop_assert_eq!(change[i], NODATA);
                continue;
            }
            let (mut low, mut high) = (elevation[i], elevation[i]);
            for k in [0, 2, 4, 6] {
                if let Some(n) = grid.neighbor(i, k) && !grid.is_missing(elevation[n]) {
                    low = low.min(elevation[n]);
                    high = high.max(elevation[n]);
                }
            }
            let new = elevation[i] + change[i];
            let slack = 1e-12 * high.abs();
            prop_assert!(new >= low - slack && new <= high + slack, "cell {i}: {new} outside [{low}, {high}]");
        }
    }

    /// Slope is in [0, 90), aspect in [0, 360), hillshade in [0, 255], wherever they have a
    /// value.
    #[test]
    fn terrain_measures_stay_in_their_ranges(w in world(3, 14), relief in 0.0..200.0f64, azimuth in 0.0..360.0f64, altitude in 0.0..=90.0f64) {
        let grid = w.grid();
        let mut draw = Draw(w.seed);
        let elevation = w.terrain(&mut draw, relief);
        let (mut slope, mut aspect, mut shade) = (vec![0.0; grid.len()], vec![0.0; grid.len()], vec![0.0; grid.len()]);
        terrain::slope(&grid, &elevation, &mut slope).unwrap();
        terrain::aspect(&grid, &elevation, &mut aspect).unwrap();
        terrain::hillshade(&grid, &elevation, azimuth, altitude, &mut shade).unwrap();
        for i in 0..grid.len() {
            if !grid.is_missing(slope[i]) {
                prop_assert!((0.0..90.0).contains(&slope[i]), "slope {}", slope[i]);
            }
            if !grid.is_missing(aspect[i]) {
                prop_assert!((0.0..360.0).contains(&aspect[i]), "aspect {}", aspect[i]);
            }
            if !grid.is_missing(shade[i]) {
                prop_assert!((0.0..=255.0).contains(&shade[i]), "hillshade {}", shade[i]);
            }
        }
    }

    /// On a plane the slope is exact: `atan(|∇z|)` at every cell with a whole window, whatever
    /// the cell size, to rounding.
    #[test]
    fn slope_is_exact_on_a_plane(width in 3usize..12, height in 3usize..12, size in prop::sample::select(vec![1.0, 10.0, 30.0]), a in -3.0..3.0f64, b in -3.0..3.0f64) {
        let grid = Grid::new(width, height, size).unwrap();
        // Rows run south, so the rise per meter to the north is minus the rise per row.
        let elevation: Vec<f64> = (0..grid.len())
            .map(|i| 500.0 + a * size * grid.col(i) as f64 + b * size * grid.row(i) as f64)
            .collect();
        let mut slope = vec![0.0; grid.len()];
        terrain::slope(&grid, &elevation, &mut slope).unwrap();
        let expected = (a * a + b * b).sqrt().atan().to_degrees();
        for &s in slope.iter().filter(|&&s| s != NODATA) {
            prop_assert!((s - expected).abs() <= 1e-9, "{s} against {expected}");
        }
    }

    /// Turning the world a quarter turn clockwise turns every aspect by 90 degrees, to
    /// rounding (Horn's weights are the same along both axes).
    #[test]
    fn aspect_turns_with_the_world(w in world(3, 12)) {
        let grid = w.grid();
        let mut draw = Draw(w.seed);
        let elevation = w.terrain(&mut draw, 10.0);
        let (width, height) = (grid.width(), grid.height());
        // Clockwise: the cell at (row, col) goes to (col, height - 1 - row).
        let turned_grid = Grid::new(height, width, grid.cell_size()).unwrap().wrapping(grid.wrap_y, grid.wrap_x);
        let mut turned = vec![0.0; grid.len()];
        for row in 0..height {
            for col in 0..width {
                turned[col * height + (height - 1 - row)] = elevation[row * width + col];
            }
        }
        let (mut before, mut after) = (vec![0.0; grid.len()], vec![0.0; grid.len()]);
        terrain::aspect(&grid, &elevation, &mut before).unwrap();
        terrain::aspect(&turned_grid, &turned, &mut after).unwrap();
        for row in 0..height {
            for col in 0..width {
                let (b, a) = (before[row * width + col], after[col * height + (height - 1 - row)]);
                prop_assert_eq!(b == NODATA, a == NODATA);
                if b != NODATA {
                    let turn = (a - b).rem_euclid(360.0);
                    prop_assert!((turn - 90.0).abs() <= 1e-7, "({row}, {col}): {b} became {a}");
                }
            }
        }
    }

    /// `fill-depressions` only raises cells, every value it writes is a copy of an input
    /// value (which is why the CPU and the GPU can agree in bits), filling again changes
    /// nothing, and no cell is left in a pit: each cell that is not an outlet has a neighbor
    /// at its height or lower.
    #[test]
    fn filling_raises_copies_and_is_idempotent(w in world(3, 14), closed in any::<bool>()) {
        let mut grid = w.grid();
        if closed {
            grid.boundary = Boundary::Closed;
            grid.outlets = vec![0];
        }
        let mut draw = Draw(w.seed);
        let elevation = w.terrain(&mut draw, 4.0);
        if grid.outlet_mask(&elevation).iter().all(|&o| !o) {
            return Ok(());
        }
        let mut filled = vec![0.0; grid.len()];
        hydro::fill_depressions(&grid, &elevation, &mut filled).unwrap();
        let inputs: std::collections::HashSet<u64> = elevation.iter().map(|v| v.to_bits()).collect();
        for i in 0..grid.len() {
            if grid.is_missing(elevation[i]) {
                prop_assert_eq!(filled[i], NODATA);
                continue;
            }
            prop_assert!(filled[i] >= elevation[i]);
            prop_assert!(inputs.contains(&filled[i].to_bits()), "cell {i}: {} is not an input value", filled[i]);
        }
        let mut again = vec![0.0; grid.len()];
        hydro::fill_depressions(&grid, &filled, &mut again).unwrap();
        prop_assert!(filled.iter().zip(&again).all(|(a, b)| a.to_bits() == b.to_bits()));
        let outlets = grid.outlet_mask(&filled);
        for i in (0..grid.len()).filter(|&i| !grid.is_missing(filled[i]) && !outlets[i]) {
            // A cell cut off from every outlet keeps its elevation and may be a pit.
            let reachable = (0..8).any(|k| grid.neighbor(i, k).is_some_and(|n| !grid.is_missing(filled[n]) && filled[n] <= filled[i]));
            prop_assert!(reachable || filled[i] == elevation[i], "cell {i} is in a pit");
        }
    }

    /// Flow accumulation counts each cell at least once and at most every cell, by every
    /// method; weighting every cell by 2 doubles it exactly (the sums are linear and a
    /// doubling is exact in floating point).
    #[test]
    fn flow_accumulation_is_bounded_and_linear(w in world(3, 14), method in 0u8..3) {
        let grid = w.grid();
        let mut draw = Draw(w.seed);
        let elevation = w.terrain(&mut draw, 4.0);
        let method = match method { 0 => Method::D8, 1 => Method::Mfd(1.5), _ => Method::LeastCost(5.0) };
        let cells = elevation.iter().filter(|&&z| !grid.is_missing(z)).count() as f64;
        let mut counted = vec![0.0; grid.len()];
        if hydro::flow_accumulation(&grid, &elevation, method, &mut counted).is_err() {
            // No outlet at all (a world that wraps both ways with no holes): D8 refuses it.
            return Ok(());
        }
        let weights: Vec<f64> = (0..grid.len()).map(|_| 0.25 + draw.next()).collect();
        let doubled: Vec<f64> = weights.iter().map(|w| 2.0 * w).collect();
        let (mut once, mut twice) = (vec![0.0; grid.len()], vec![0.0; grid.len()]);
        hydro::flow_accumulation_weighted(&grid, &elevation, method, &weights, &mut once).unwrap();
        hydro::flow_accumulation_weighted(&grid, &elevation, method, &doubled, &mut twice).unwrap();
        for i in 0..grid.len() {
            if grid.is_missing(elevation[i]) {
                continue;
            }
            prop_assert!(counted[i] >= 1.0 - 1e-12 && counted[i] <= cells * (1.0 + 1e-12), "cell {i}: {}", counted[i]);
            prop_assert_eq!(twice[i].to_bits(), (2.0 * once[i]).to_bits());
        }
    }

    /// `cost-distance` is 0 at the sources and never more than a neighbor's distance plus the
    /// step between them (no shorter path is left over), to rounding; and from one cell to
    /// another it is the same both ways.
    #[test]
    fn cost_distance_is_a_shortest_distance(w in world(3, 12), a in any::<prop::sample::Index>(), b in any::<prop::sample::Index>()) {
        let grid = w.grid();
        let mut draw = Draw(w.seed);
        let cost: Vec<f64> = (0..grid.len()).map(|_| if w.holes && draw.next() < 0.08 { NODATA } else { draw.between(0.1, 5.0) }).collect();
        let (a, b) = (a.index(grid.len()), b.index(grid.len()));
        prop_assume!(!grid.is_missing(cost[a]) && !grid.is_missing(cost[b]));
        let (mut from_a, mut from_b) = (vec![0.0; grid.len()], vec![0.0; grid.len()]);
        cost::cost_distance(&grid, &cost, &[a], &mut from_a).unwrap();
        cost::cost_distance(&grid, &cost, &[b], &mut from_b).unwrap();
        prop_assert_eq!(from_a[a], 0.0);
        for u in 0..grid.len() {
            if grid.is_missing(from_a[u]) {
                continue;
            }
            prop_assert!(from_a[u] >= 0.0);
            for k in 0..8 {
                if let Some(v) = grid.neighbor(u, k) && !grid.is_missing(cost[v]) {
                    let step = (cost[u] + cost[v]) / 2.0 * grid.step_length(k);
                    prop_assert!(!grid.is_missing(from_a[v]), "{v} is next to a reached cell");
                    prop_assert!(from_a[v] <= (from_a[u] + step) * (1.0 + 1e-12), "{v} from {u}");
                }
            }
        }
        prop_assert_eq!(grid.is_missing(from_a[b]), grid.is_missing(from_b[a]));
        if !grid.is_missing(from_a[b]) {
            prop_assert!((from_a[b] - from_b[a]).abs() <= 1e-9 * from_a[b].max(1.0));
        }
    }
}
