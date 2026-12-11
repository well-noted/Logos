//! Wind erosion: fifteen groups of cases, numbered as in the section headings below. None
//! needs NetLogo, GRASS or the engine.
//!
//! - 1 to 9: hand-worked cases on the chain along the wind and on the step.
//! - 10 to 12: the same equations as the ecology process library has them
//!   (`crates/logos-capabilities`), on that library's own test values. The library is NetLogo
//!   code, so what is compared with is its equations written out again here, as its own test
//!   does (`tests/ecology.rs`, `rweq`), with the platform's mathematics.
//! - 13 to 15: figures printed in the papers, each read from the paper (the page is named).

#![allow(clippy::needless_range_loop)]

mod common;

use common::{assert_no_nan, assert_same_bits, blank};
use logos_landscape::synthetic::{self, wind_case};
use logos_landscape::wind::{
    self, Balance, BarrierLaw, Barriers, Edge, Law, Options, Outputs, Rose, Surface, Weather,
};
use logos_landscape::{Field, Grid};

/// The headings by number.
const NORTH: usize = 0;
const NORTH_EAST: usize = 1;
const WEST: usize = 6;

/// The rose of a wind from one heading.
fn from(heading: usize) -> [f64; 8] {
    let mut rose = [0.0; 8];
    rose[heading] = 1.0;
    rose
}

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance * a.abs().max(b.abs()).max(1e-300)
}

/// A row of `n` cells, `dx` meters each: the wind from the west crosses them in order.
fn row(n: usize, dx: f64) -> Grid {
    Grid::new(n, 1, dx).unwrap()
}

/// Everything a step writes, and its account.
struct Run {
    balance: Balance,
    loss: Vec<f64>,
    deposit: Vec<f64>,
    dust: Vec<f64>,
    transport: Vec<f64>,
}

fn run(grid: &Grid, surface: &Surface, weather: &Weather, options: &Options) -> Run {
    let (mut loss, mut deposit, mut dust, mut transport) =
        (blank(grid), blank(grid), blank(grid), blank(grid));
    let balance = wind::step(
        grid,
        surface,
        weather,
        options,
        Outputs {
            loss: Some(&mut loss),
            deposit: Some(&mut deposit),
            dust: Some(&mut dust),
            transport: Some(&mut transport),
            change: None,
        },
    )
    .unwrap();
    Run {
        balance,
        loss,
        deposit,
        dust,
        transport,
    }
}

/// The chain by itself over given ground.
fn chain(grid: &Grid, heading: usize, qmax: &[f64], s: &[f64], edge: Edge) -> Run {
    let (mut loss, mut deposit, mut transport) = (blank(grid), blank(grid), blank(grid));
    let balance = wind::transport_step(
        grid,
        heading,
        qmax,
        s,
        edge,
        Outputs {
            loss: Some(&mut loss),
            deposit: Some(&mut deposit),
            transport: Some(&mut transport),
            ..Outputs::default()
        },
    )
    .unwrap();
    Run {
        balance,
        loss,
        deposit,
        dust: blank(grid),
        transport,
    }
}

/// A loam that blows: the ecology library's test soil.
fn loam<'a>() -> Surface<'a> {
    let mut surface = Surface::bare(40.0, 40.0, 20.0);
    surface.organic_matter = Field::Even(1.2);
    surface.caco3 = Field::Even(1.0);
    surface
}

/// A sandy soil with no crust, which blows hard: for the tests that want plenty moving.
fn sand<'a>() -> Surface<'a> {
    Surface::bare(85.0, 10.0, 4.0)
}

/// The residual of an account against what moved.
fn assert_balanced(balance: &Balance, what: &str) {
    let scale = balance.eroded.max(balance.entered);
    assert!(
        balance.residual().abs() <= 1e-12 * scale,
        "{what}: residual {} of {scale}",
        balance.residual()
    );
}

/// A small random number generator for the random worlds (SplitMix64): the tests draw their own
/// numbers, the module draws none.
struct Random(u64);

impl Random {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.next()
    }

    fn field(&mut self, len: usize, low: f64, high: f64) -> Vec<f64> {
        (0..len).map(|_| self.between(low, high)).collect()
    }
}

// ---- 1. Uniform ground is RWEQ ------------------------------------------------------------------

#[test]
fn case_01_uniform_ground_is_rweq_for_any_number_of_cells() {
    let (qmax, s) = (100.0, 150.0);
    let curve = |d: f64| qmax * (1.0 - (-(d / s) * (d / s)).exp());
    // Two worked values of the curve.
    assert!((curve(100.0) - 35.9).abs() < 0.05);
    assert!((curve(402.3) - 99.9).abs() < 0.05);
    for dx in [20.0, 402.336] {
        for n in [1usize, 2, 5, 50] {
            let grid = row(n, dx);
            let got = chain(&grid, WEST, &vec![qmax; n], &vec![s; n], Edge::Open);
            let mut before = 0.0;
            for cell in 0..n {
                let want = curve((cell + 1) as f64 * dx);
                assert!(
                    (got.transport[cell] - want).abs() <= 1e-12 * qmax,
                    "{n} cells of {dx} m, cell {cell}: {} and {want}",
                    got.transport[cell]
                );
                // A cell's loss is the rise in the transport across it, over its length.
                let loss = (got.transport[cell] - before) / dx;
                assert!(close(got.loss[cell], loss, 1e-12) || loss.abs() < 1e-14);
                assert_eq!(got.deposit[cell], 0.0);
                before = got.transport[cell];
            }
            // What the row lost is what crossed its downwind edge.
            assert!(close(got.balance.left, curve(n as f64 * dx) * dx, 1e-12));
            assert_balanced(&got.balance, "uniform ground");
        }
    }
    // Five 20 m cells are 100 m: 35.9 kg/m, and one quarter-quarter section is 99.9.
    let five = chain(&row(5, 20.0), WEST, &[qmax; 5], &[s; 5], Edge::Open);
    assert!((five.transport[4] - 35.881_961_157_004_54).abs() < 1e-10);
    let one = chain(&row(1, 402.336), WEST, &[qmax], &[s], Edge::Open);
    assert!((one.transport[0] - 99.924_923_015_478_7).abs() < 1e-10);
}

// ---- 2. Mass balance ----------------------------------------------------------------------------

#[test]
fn case_02_every_kilogram_is_accounted_for_on_random_worlds() {
    let mut random = Random(20_261_110);
    let (mut capped_worlds, mut free_worlds, mut suspended_worlds) = (0, 0, 0);
    for world in 0..60 {
        let width = 3 + (random.next() * 12.0) as usize;
        let height = 3 + (random.next() * 9.0) as usize;
        let grid = Grid::new(width, height, random.between(10.0, 400.0)).unwrap();
        let len = grid.len();
        let mut sand = random.field(len, 5.0, 90.0);
        let silt = random.field(len, 0.5, 60.0);
        let clay = random.field(len, 1.0, 40.0);
        let organic = random.field(len, 0.2, 4.0);
        let cover = random.field(len, 0.0, 1.0);
        let shelter = random.field(len, 0.0, 0.8);
        let fine = random.field(len, 0.0, 0.5);
        // A few cells without data.
        for _ in 0..(len / 12) {
            sand[(random.next() * len as f64) as usize] = f64::NAN;
        }
        // Soil that runs out, in every third world; one cell in five has no limit.
        let limited = world % 3 == 0;
        let available: Vec<f64> = (0..len)
            .map(|_| {
                if random.next() < 0.2 {
                    f64::NAN
                } else {
                    random.between(0.0, 0.05)
                }
            })
            .collect();
        let mut surface = Surface::bare(&sand, &silt, &clay);
        surface.organic_matter = Field::Varied(&organic);
        surface.cover = Field::Varied(&cover);
        surface.shelter = Field::Varied(&shelter);
        if world % 2 == 0 {
            surface.fine_share = Field::Varied(&fine);
        }
        if limited {
            surface.available = Some(Field::Varied(&available));
        }
        let mut rose = [0.0; 8];
        let mut total = 0.0;
        for share in &mut rose {
            *share = if random.next() < 0.3 {
                0.0
            } else {
                random.next()
            };
            total += *share;
        }
        if total == 0.0 {
            rose[2] = 1.0;
            total = 1.0;
        }
        for share in &mut rose {
            *share /= total;
        }
        let mut weather = Weather::new(random.between(7.0, 20.0), rose, random.between(1.0, 40.0));
        weather.bins = 1 + (random.next() * 12.0) as usize;
        weather.weibull_k = random.between(1.2, 3.0);
        let options = Options {
            edge: if world % 4 == 1 {
                Edge::Supply {
                    fetch: random.between(10.0, 800.0),
                }
            } else {
                Edge::Open
            },
            ..Options::default()
        };
        let got = run(&grid, &surface, &weather, &options);
        let balance = got.balance;
        assert!(balance.eroded > 0.0, "world {world} moved nothing");
        assert_balanced(&balance, &format!("world {world}"));
        // The per-cell outputs add up to the account.
        let area = grid.cell_size() * grid.cell_size();
        let total = |values: &[f64]| -> f64 {
            values
                .iter()
                .filter(|&&v| v != grid.nodata)
                .map(|v| v * area)
                .sum()
        };
        assert!(
            close(total(&got.loss), balance.eroded, 1e-9),
            "world {world}"
        );
        assert!(close(total(&got.deposit), balance.deposited, 1e-9) || balance.deposited == 0.0);
        assert!(close(total(&got.dust), balance.suspended, 1e-9) || balance.suspended == 0.0);
        if balance.capped > 0.0 {
            capped_worlds += 1;
            // No cell lost more than it had and what was laid down on it.
            for cell in 0..len {
                if got.loss[cell] != grid.nodata && available[cell].is_finite() {
                    assert!(got.loss[cell] <= available[cell] + got.deposit[cell] + 1e-12);
                }
            }
        } else {
            free_worlds += 1;
        }
        if balance.suspended > 0.0 {
            suspended_worlds += 1;
        }
        for values in [&got.loss, &got.deposit, &got.dust, &got.transport] {
            assert_no_nan(values, "a wind output");
            assert!(values.iter().all(|&v| v >= 0.0 || v == grid.nodata));
        }
    }
    // The worlds covered both: soil that ran out and soil that didn't, with and without dust.
    assert!(
        capped_worlds >= 10 && free_worlds >= 10,
        "{capped_worlds} {free_worlds}"
    );
    assert!(suspended_worlds >= 10);
}

// ---- 3. Plowed field behind grass, grass behind plowed field ------------------------------------

#[test]
fn case_03_grass_takes_what_a_plowed_field_sends_and_sends_nothing() {
    let dx = 50.0;
    let (field_q, field_s) = (100.0, 150.0);
    let (grass_q, grass_s) = (5.0, 400.0);
    let curve = |d: f64| field_q * (1.0 - (-(d / field_s) * (d / field_s)).exp());
    let mut deposits = Vec::new();
    for cells in [1usize, 2, 4, 8, 16] {
        // Grass, then `cells` of plowed ground, then grass, in a wind from the west.
        let n = cells + 6;
        let grid = row(n, dx);
        let plowed = |cell: usize| (3..3 + cells).contains(&cell);
        let qmax: Vec<f64> = (0..n)
            .map(|c| if plowed(c) { field_q } else { grass_q })
            .collect();
        let s: Vec<f64> = (0..n)
            .map(|c| if plowed(c) { field_s } else { grass_s })
            .collect();
        let got = chain(&grid, WEST, &qmax, &s, Edge::Open);
        // The grass upwind sends the field at most its own small transport.
        assert!(got.transport[2] <= grass_q && got.transport[2] > 0.0);
        // The first grass cell downwind takes all but what grass can carry, and passes that.
        let arriving = got.transport[2 + cells];
        let first = 3 + cells;
        assert!(arriving > grass_q, "{cells} cells send {arriving}");
        assert!(close(got.deposit[first] * dx, arriving - grass_q, 1e-12));
        assert_eq!(got.transport[first], grass_q);
        assert_eq!(got.loss[first], 0.0);
        // The grass beyond is neither fed nor robbed.
        for cell in first + 1..n {
            assert_eq!(got.deposit[cell], 0.0);
            assert_eq!(got.loss[cell], 0.0);
            assert_eq!(got.transport[cell], grass_q);
        }
        assert_balanced(&got.balance, "a field in grass");
        deposits.push(got.deposit[first] * dx);
        // The field's own transport is no less than a field of its length would carry alone,
        // and no more than its capacity.
        assert!(arriving >= curve(cells as f64 * dx) - 1e-9 && arriving <= field_q);
    }
    // The deposit grows with the field and levels off at what the field can send.
    for pair in deposits.windows(2) {
        assert!(pair[1] > pair[0], "{deposits:?}");
    }
    let last = deposits[deposits.len() - 1];
    assert!(close(last, field_q - grass_q, 1e-6), "{last}");
    assert!(deposits[4] - deposits[3] < deposits[1] - deposits[0]);

    // Grass that can carry nothing passes nothing: the field starts from an empty wind.
    let n = 8;
    let qmax: Vec<f64> = (0..n).map(|c| if c < 3 { 0.0 } else { field_q }).collect();
    let s: Vec<f64> = (0..n).map(|c| if c < 3 { 0.0 } else { field_s }).collect();
    let got = chain(&row(n, dx), WEST, &qmax, &s, Edge::Open);
    for cell in 0..3 {
        assert_eq!(got.transport[cell], 0.0);
        assert_eq!(got.loss[cell], 0.0);
    }
    for cell in 3..n {
        assert!(close(
            got.transport[cell],
            curve((cell - 2) as f64 * dx),
            1e-12
        ));
    }

    // The same through the step, on the plowed strip in grass.
    let case = wind_case("plowed-strip");
    let mut surface = sand();
    surface.cover = Field::Varied(&case.cover);
    // A day of 8 m/s: the critical length on the strip is then over two cells.
    let weather = Weather::new(8.0, from(WEST), 1.0);
    let got = run(&case.grid, &surface, &weather, &Options::default());
    let (first, after) = synthetic::STRIP;
    for r in 0..case.grid.height() {
        let at = |col: usize| case.grid.index(r, col);
        // The strip loses soil and gains none; the grass just beyond it gains and loses none.
        for col in first..after {
            assert!(got.loss[at(col)] > 0.0 && got.deposit[at(col)] == 0.0);
        }
        assert!(got.deposit[at(after)] > 0.0 && got.loss[at(after)] == 0.0);
        assert!(got.deposit[at(after)] > 10.0 * got.loss[at(first - 1)]);
        for col in after + 1..case.grid.width() {
            assert_eq!(got.deposit[at(col)], 0.0);
        }
    }
    assert!(got.balance.deposited > 0.9 * got.balance.eroded);
    assert_balanced(&got.balance, "the plowed strip");
}

// ---- 4. Order and symmetry ----------------------------------------------------------------------

/// A square field turned a quarter turn clockwise: the value at (row, col) goes to
/// (col, n - 1 - row).
fn turned(n: usize, values: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; n * n];
    for r in 0..n {
        for c in 0..n {
            out[c * n + (n - 1 - r)] = values[r * n + c];
        }
    }
    out
}

/// A square field mirrored east to west.
fn mirrored(n: usize, values: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; n * n];
    for r in 0..n {
        for c in 0..n {
            out[r * n + (n - 1 - c)] = values[r * n + c];
        }
    }
    out
}

#[test]
fn case_04_the_headings_give_the_same_results_turned_and_mirrored() {
    let n = 9;
    let grid = Grid::new(n, n, 60.0).unwrap();
    let mut random = Random(4);
    let mut qmax = random.field(n * n, 0.0, 150.0);
    let s = random.field(n * n, 60.0, 300.0);
    qmax[30] = f64::NAN;
    let (qmax_t, s_t) = (turned(n, &qmax), turned(n, &s));
    let (qmax_m, s_m) = (mirrored(n, &qmax), mirrored(n, &s));
    for heading in 0..8 {
        let here = chain(&grid, heading, &qmax, &s, Edge::Supply { fetch: 90.0 });
        // A quarter turn clockwise takes a wind from the north to one from the east.
        let there = chain(
            &grid,
            (heading + 2) % 8,
            &qmax_t,
            &s_t,
            Edge::Supply { fetch: 90.0 },
        );
        assert_same_bits(&turned(n, &here.loss), &there.loss, "the loss, turned");
        assert_same_bits(
            &turned(n, &here.deposit),
            &there.deposit,
            "the deposit, turned",
        );
        assert_same_bits(
            &turned(n, &here.transport),
            &there.transport,
            "the transport",
        );
        // A mirror takes a wind from the north-east to one from the north-west.
        let there = chain(
            &grid,
            (8 - heading) % 8,
            &qmax_m,
            &s_m,
            Edge::Supply { fetch: 90.0 },
        );
        assert_same_bits(&mirrored(n, &here.loss), &there.loss, "the loss, mirrored");
        assert_same_bits(
            &mirrored(n, &here.deposit),
            &there.deposit,
            "the deposit, mirrored",
        );
    }

    // The same through the whole step, with the soil and cover turned.
    let sand_pct = random.field(n * n, 30.0, 90.0);
    let cover = random.field(n * n, 0.0, 0.6);
    let (sand_t, cover_t) = (turned(n, &sand_pct), turned(n, &cover));
    for heading in 0..8 {
        let mut surface = Surface::bare(&sand_pct, 10.0, 6.0);
        surface.cover = Field::Varied(&cover);
        let here = run(
            &grid,
            &surface,
            &Weather::new(14.0, from(heading), 10.0),
            &Options::default(),
        );
        let mut surface = Surface::bare(&sand_t, 10.0, 6.0);
        surface.cover = Field::Varied(&cover_t);
        let there = run(
            &grid,
            &surface,
            &Weather::new(14.0, from((heading + 2) % 8), 10.0),
            &Options::default(),
        );
        assert!(here.balance.eroded > 0.0);
        assert_same_bits(
            &turned(n, &here.loss),
            &there.loss,
            "the step's loss, turned",
        );
        assert_same_bits(
            &turned(n, &here.deposit),
            &there.deposit,
            "the step's deposit",
        );
    }

    // A diagonal step is the cell size times the square root of 2: down the long diagonal of
    // uniform ground the transport follows RWEQ's curve at that spacing.
    let got = chain(
        &grid,
        NORTH_EAST,
        &vec![100.0; n * n],
        &vec![150.0; n * n],
        Edge::Open,
    );
    for step in 0..n {
        let cell = grid.index(step, n - 1 - step);
        let d = (step + 1) as f64 * 60.0 * std::f64::consts::SQRT_2;
        let want = 100.0 * (1.0 - (-(d / 150.0) * (d / 150.0)).exp());
        assert!((got.transport[cell] - want).abs() < 1e-10, "{step}");
    }
    // A cell's loss per square meter is the rise over the diagonal's length, so the kilograms
    // lost are what left the world.
    assert_balanced(&got.balance, "a diagonal wind");
    let lost: f64 = got.loss.iter().map(|l| l * 3600.0).sum();
    assert!(close(lost, got.balance.left, 1e-12));

    // A rose of eight equal shares is the average of the eight winds.
    let mut surface = Surface::bare(&sand_pct, 10.0, 6.0);
    surface.cover = Field::Varied(&cover);
    let all = run(
        &grid,
        &surface,
        &Weather::new(14.0, [0.125; 8], 10.0),
        &Options::default(),
    );
    let mut mean_loss = vec![0.0; n * n];
    let mut mean_deposit = vec![0.0; n * n];
    for heading in 0..8 {
        let one = run(
            &grid,
            &surface,
            &Weather::new(14.0, from(heading), 10.0),
            &Options::default(),
        );
        for cell in 0..n * n {
            mean_loss[cell] += one.loss[cell] / 8.0;
            mean_deposit[cell] += one.deposit[cell] / 8.0;
        }
    }
    for cell in 0..n * n {
        assert!(close(all.loss[cell], mean_loss[cell], 1e-12), "cell {cell}");
        assert!(close(all.deposit[cell], mean_deposit[cell], 1e-12) || mean_deposit[cell] == 0.0);
    }
    // A direction between two headings splits as the rose says.
    let split = Rose::from_direction(15.0).0;
    assert!(close(split[0], 2.0 / 3.0, 1e-12) && close(split[1], 1.0 / 3.0, 1e-12));
    let between = run(
        &grid,
        &surface,
        &Weather::new(14.0, split, 10.0),
        &Options::default(),
    );
    let north = run(
        &grid,
        &surface,
        &Weather::new(14.0, from(NORTH), 10.0),
        &Options::default(),
    );
    let north_east = run(
        &grid,
        &surface,
        &Weather::new(14.0, from(NORTH_EAST), 10.0),
        &Options::default(),
    );
    for cell in 0..n * n {
        let want = split[0] * north.loss[cell] + split[1] * north_east.loss[cell];
        assert!(close(between.loss[cell], want, 1e-12));
    }
}

// ---- 5. Limits ----------------------------------------------------------------------------------

#[test]
fn case_05_nothing_moves_below_the_threshold_under_snow_on_wet_soil_or_without_soil() {
    let grid = Grid::new(6, 4, 100.0).unwrap();
    let base = Weather::new(12.0, from(WEST), 15.0);
    let dry = run(&grid, &sand(), &base, &Options::default());
    assert!(dry.balance.eroded > 0.0 && dry.balance.calm_days == 0.0);

    // 5 m/s at 2 m is the threshold: a 10 m wind that gives a hair less moves nothing.
    let mut calm = base;
    calm.speed = Field::Even(4.999_999 / wind::to_two_meters(0.001));
    let got = run(&grid, &sand(), &calm, &Options::default());
    assert_eq!(got.balance.eroded, 0.0);
    assert_eq!(got.balance.calm_days, 15.0);
    assert!(got.loss.iter().all(|&l| l == 0.0));

    // Under snow.
    let mut snowed = sand();
    snowed.snow = Field::Even(1.0);
    assert_eq!(
        run(&grid, &snowed, &base, &Options::default())
            .balance
            .eroded,
        0.0
    );

    // More rain than the period can dry: 200 mm on 15 of 15 days.
    let mut wet = base;
    wet.rain = 200.0;
    wet.rain_days = 15.0;
    assert_eq!(
        run(&grid, &sand(), &wet, &Options::default())
            .balance
            .eroded,
        0.0
    );
    // A little rain only slows it.
    let mut damp = base;
    damp.rain = 12.0;
    damp.rain_days = 3.0;
    let slowed = run(&grid, &sand(), &damp, &Options::default())
        .balance
        .eroded;
    assert!(slowed > 0.0 && slowed < dry.balance.eroded);
    // A soil wetness factor given for the cells replaces the weather's.
    let mut soaked = sand();
    soaked.wetness = Some(Field::Even(0.0));
    assert_eq!(
        run(&grid, &soaked, &base, &Options::default())
            .balance
            .eroded,
        0.0
    );

    // No soil to give: everything the wind wanted is counted as capped, and nothing is lost.
    let mut empty = sand();
    empty.available = Some(Field::Even(0.0));
    let got = run(&grid, &empty, &base, &Options::default());
    assert_eq!(got.balance.eroded, 0.0);
    assert!(got.loss.iter().all(|&l| l == 0.0));
    // With nothing picked up, every cell wants what the first cell of a field would lose.
    let first: f64 = (0..4).map(|r| dry.loss[grid.index(r, 0)] * 10_000.0).sum();
    assert!(
        close(got.balance.capped, 6.0 * first, 1e-12),
        "{}",
        got.balance.capped
    );
    // A limit above what the wind wants changes nothing.
    let mut plenty = sand();
    plenty.available = Some(Field::Even(1e6));
    let got = run(&grid, &plenty, &base, &Options::default());
    assert_eq!(got.balance.capped, 0.0);
    assert_same_bits(&got.loss, &dry.loss, "the loss with soil to spare");

    // A step of no days moves nothing.
    let got = run(
        &grid,
        &sand(),
        &Weather::new(12.0, from(WEST), 0.0),
        &Options::default(),
    );
    assert_eq!(got.balance, Balance::default());
}

// ---- 6. Wind cubed ------------------------------------------------------------------------------

#[test]
fn case_06_loss_goes_with_the_cube_of_the_wind_and_the_rose_and_bins_keep_their_means() {
    // Chepil's law is the cube exactly.
    let grid = Grid::new(4, 3, 400.0).unwrap();
    let mut surface = sand();
    surface.erodibility_index = Some(Field::Even(134.0));
    let options = Options {
        law: Law::ChepilWeq,
        ..Options::default()
    };
    let chepil = |speed: f64| {
        let mut weather = Weather::new(speed, from(WEST), 30.0);
        weather.pe_index = Some(29.0);
        run(&grid, &surface, &weather, &options).balance.eroded
    };
    assert!(close(chepil(12.0) / chepil(6.0), 8.0, 1e-12));
    assert!(close(chepil(9.0) / chepil(6.0), 3.375, 1e-12));

    // RWEQ's wind value U (U - 5)² nears the cube far above the threshold. On a field long
    // enough to fill the wind the loss goes with it.
    let long = Grid::new(40, 1, 400.0).unwrap();
    let rweq = |speed: f64| {
        run(
            &long,
            &sand(),
            &Weather::new(speed, from(WEST), 1.0),
            &Options::default(),
        )
        .balance
        .eroded
    };
    let to_two = wind::to_two_meters(0.001);
    let value = |speed: f64| wind::wind_value(speed * to_two, wind::THRESHOLD_2M);
    assert!(close(
        rweq(40.0) / rweq(20.0),
        value(40.0) / value(20.0),
        1e-9
    ));
    let ratio = rweq(2000.0) / rweq(1000.0);
    assert!((ratio / 8.0 - 1.0).abs() < 0.01, "x{ratio}");

    // One direction's rose points back at it within a degree.
    for tenth in 0..3600 {
        let direction = tenth as f64 / 10.0;
        let rose = Rose::from_direction(direction);
        let total: f64 = rose.0.iter().sum();
        assert!((total - 1.0).abs() < 1e-12);
        let mean = rose.mean_direction().unwrap();
        let apart = (mean - direction).abs();
        let apart = apart.min(360.0 - apart);
        assert!(apart < 1.0, "{direction} came back as {mean}");
    }
    assert_eq!(Rose::from_direction(-90.0), Rose::from_direction(270.0));
    assert_eq!(Rose::from_direction(270.0).0, from(WEST));
    let rose = Rose::from_directions(&[0.0, 0.0, 90.0, 225.0]).unwrap();
    assert_eq!(rose.0, [0.5, 0.0, 0.25, 0.0, 0.0, 0.25, 0.0, 0.0]);
    assert!(Rose::from_directions(&[]).is_err());
    assert!(Rose::from_directions(&[f64::NAN]).is_err());
    assert_eq!(
        Rose([0.5, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0]).mean_direction(),
        None
    );

    // The Weibull bins' mean cube is the distribution's: Γ(1 + 3/k) / Γ(1 + 1/k)³, which for
    // k = 2 is 6/π.
    assert!((wind::weibull_cube(2.0) - 6.0 / std::f64::consts::PI).abs() < 1e-12);
    assert!((wind::gamma(5.0) - 24.0).abs() < 1e-11);
    assert!((wind::gamma(0.5) - std::f64::consts::PI.sqrt()).abs() < 1e-13);
    for k in [1.2, 2.0, 2.2, 3.5] {
        for bins in [2usize, 5, 20, 100] {
            let speeds = wind::weibull_bins(bins, k);
            assert_eq!(speeds.len(), bins);
            let cube: f64 = speeds.iter().map(|u| u * u * u).sum::<f64>() / bins as f64;
            assert!(
                (cube / wind::weibull_cube(k) - 1.0).abs() < 1e-6,
                "{k} {bins}"
            );
            assert!(speeds.windows(2).all(|pair| pair[0] < pair[1]));
        }
    }
    // Their mean is a little above 1: 1.2 percent with 20 bins and k = 2.
    let mean: f64 = wind::weibull_bins(20, 2.0).iter().sum::<f64>() / 20.0;
    assert!((mean - 1.012).abs() < 0.002, "{mean}");
    assert_eq!(wind::weibull_bins(1, 2.0), vec![1.0]);
    // A gusty wind erodes where a steady wind of the same mean doesn't.
    let short = Grid::new(4, 1, 100.0).unwrap();
    let mut gusty = Weather::new(5.5, from(WEST), 15.0);
    assert_eq!(
        run(&short, &sand(), &gusty, &Options::default())
            .balance
            .eroded,
        0.0
    );
    gusty.bins = 20;
    let got = run(&short, &sand(), &gusty, &Options::default());
    assert!(got.balance.eroded > 0.0);
    // 5.5 m/s at 10 m is 4.5 at 2 m: the bins at or below the threshold are the calm days.
    assert!(got.balance.calm_days > 7.0 && got.balance.calm_days < 15.0);
}

// ---- 7. Shelter ---------------------------------------------------------------------------------

#[test]
fn case_07_shelter_cuts_the_loss_by_at_least_its_square() {
    let grid = Grid::new(12, 3, 80.0).unwrap();
    let weather = Weather::new(13.0, from(WEST), 15.0);
    let open = run(&grid, &sand(), &weather, &Options::default());
    for cut in [0.1, 0.3, 0.5] {
        let mut surface = sand();
        surface.shelter = Field::Even(cut);
        let got = run(&grid, &surface, &weather, &Options::default());
        assert_balanced(&got.balance, "sheltered ground");
        let most = (1.0 - cut) * (1.0 - cut);
        assert!(got.balance.eroded <= most * open.balance.eroded);
        assert!(got.balance.eroded > 0.0);
    }
    // Shelter enough to bring the wind under the threshold stops it.
    let mut surface = sand();
    surface.shelter = Field::Even(0.6);
    assert_eq!(
        run(&grid, &surface, &weather, &Options::default())
            .balance
            .eroded,
        0.0
    );

    // The helper's two laws.
    assert_eq!(wind::shelter_cut(0.0, 0.5, 20.0), 0.5);
    assert_eq!(wind::shelter_cut(10.0, 0.5, 20.0), 0.25);
    assert_eq!(wind::shelter_cut(20.0, 0.5, 20.0), 0.0);
    assert_eq!(wind::shelter_cut(-1.0, 0.5, 20.0), 0.0);
    assert_eq!(wind::barrier_wind(50.0, 0.0), 0.0);
    assert_eq!(wind::barrier_wind(50.0, 31.0), 1.0);
    assert_eq!(wind::barrier_wind(50.0, -2.0), 1.0);
    assert_eq!(wind::barrier_wind(0.0, 5.0), 1.0);

    // A line of trees across the wind: the barrier world, with either law.
    let case = wind_case("barrier");
    let column = synthetic::BARRIER_COLUMN;
    for law in [
        BarrierLaw::Linear {
            max_cut: 0.5,
            reach: wind::BARRIER_REACH,
        },
        BarrierLaw::OpticalDensity { percent: 50.0 },
    ] {
        let barriers = Barriers {
            height: Field::Varied(&case.barrier),
            law,
        };
        let mut shelter = blank(&case.grid);
        wind::barrier_shelter(&case.grid, &barriers, WEST, &mut shelter).unwrap();
        for r in 0..case.grid.height() {
            let at = |col: usize| shelter[case.grid.index(r, col)];
            // Nothing upwind; the most just behind the trees; less with distance; none beyond
            // the reach (20 or 30 heights of 10 m is 4 or 6 cells of 50 m).
            for col in 0..column {
                assert_eq!(at(col), 0.0);
            }
            assert!(at(column + 1) > at(column + 2) && at(column + 2) > at(column + 3));
            assert!(at(column + 1) > 0.1 && at(column + 1) < 1.0);
            assert_eq!(at(column + 8), 0.0);
        }
        // From the east the shelter lies on the other side.
        wind::barrier_shelter(&case.grid, &barriers, 2, &mut shelter).unwrap();
        assert!(shelter[case.grid.index(0, column - 1)] > 0.0);
        assert_eq!(shelter[case.grid.index(0, column + 1)], 0.0);
        // Along the trees the wind sees the row end-on: no shelter, in the row or beside it.
        wind::barrier_shelter(&case.grid, &barriers, NORTH, &mut shelter).unwrap();
        assert!(shelter.iter().all(|&cut| cut == 0.0));
        // A diagonal wind crosses the row, a cell at a time: the cell to the south-west of
        // a tree cell is in its lee from the north-east, and the one beyond it less so.
        wind::barrier_shelter(&case.grid, &barriers, NORTH_EAST, &mut shelter).unwrap();
        let lee = |steps: usize| shelter[case.grid.index(4 + steps, column - steps)];
        assert!(lee(1) > lee(2) && lee(2) > 0.0, "{} {}", lee(1), lee(2));
        assert_eq!(shelter[case.grid.index(4, column + 1)], 0.0);

        // In the step: the cells behind the trees lose less than without them, the cells
        // upwind lose the same, and the account balances.
        let weather = Weather::new(13.0, from(WEST), 15.0);
        let bare = run(&case.grid, &sand(), &weather, &Options::default());
        let mut surface = sand();
        surface.barriers = Some(barriers);
        let got = run(&case.grid, &surface, &weather, &Options::default());
        assert_balanced(&got.balance, "the barrier world");
        for r in 0..case.grid.height() {
            let at = |col: usize| case.grid.index(r, col);
            for col in 0..column {
                assert_eq!(got.loss[at(col)].to_bits(), bare.loss[at(col)].to_bits());
            }
            // The wind arrives loaded and is slowed: soil is laid down behind the trees.
            assert!(got.deposit[at(column + 1)] > 0.0);
            assert_eq!(bare.deposit[at(column + 1)], 0.0);
        }
        // Beyond the shelter the wind fills again: as much leaves the world as without trees,
        // and what was laid down behind them was picked up twice.
        assert!(got.balance.deposited > 0.0 && bare.balance.deposited == 0.0);
        assert!(close(got.balance.left, bare.balance.left, 1e-9));
        assert!(close(
            got.balance.eroded,
            bare.balance.eroded + got.balance.deposited,
            1e-9
        ));
    }
    // A cell longer than the reach still feels its barrier: the shelter is averaged over it.
    let coarse = Grid::new(3, 1, 402.336).unwrap();
    let trees = [0.0, 10.0, 0.0];
    let barriers = Barriers {
        height: Field::Varied(&trees),
        law: BarrierLaw::Linear {
            max_cut: 0.5,
            reach: 20.0,
        },
    };
    let mut shelter = blank(&coarse);
    wind::barrier_shelter(&coarse, &barriers, WEST, &mut shelter).unwrap();
    assert_eq!(shelter[0], 0.0);
    assert!(shelter[1] > 0.05 && shelter[1] < 0.25, "{}", shelter[1]);
    assert_eq!(shelter[2], 0.0);
}

// ---- 8. Edges -----------------------------------------------------------------------------------

#[test]
fn case_08_an_open_edge_lets_soil_out_and_a_supply_edge_brings_it_in() {
    let case = wind_case("edge-supply");
    let grid = &case.grid;
    let (rows, columns) = (grid.height(), grid.width());
    let dx = grid.cell_size();
    let weather = Weather::new(12.0, from(WEST), 15.0);
    // The ground's own Qmax and s.
    let (mut qmax, mut s) = (blank(grid), blank(grid));
    wind::factors(
        grid,
        &sand(),
        &weather,
        &Options::default(),
        WEST,
        &mut qmax,
        &mut s,
    )
    .unwrap();
    let (q, sc) = (qmax[0], s[0]);
    assert!(q > 0.0 && qmax.iter().all(|&v| v == q) && s.iter().all(|&v| v == sc));

    // Open: nothing enters, and what reaches the east edge leaves.
    let open = run(grid, &sand(), &weather, &Options::default());
    assert_eq!(open.balance.entered, 0.0);
    let reached = wind::transport_at(q, sc, columns as f64 * dx);
    assert!(close(open.balance.left, reached * dx * rows as f64, 1e-12));
    assert!(close(open.balance.eroded, open.balance.left, 1e-12));
    assert_eq!(open.balance.deposited, 0.0);

    // Supply: each row receives what the same ground would carry after the fetch, and the
    // world is the fetch's continuation.
    let fetch = case.fetch.unwrap();
    let options = Options {
        edge: Edge::Supply { fetch },
        ..Options::default()
    };
    let fed = run(grid, &sand(), &weather, &options);
    let entering = wind::transport_at(q, sc, fetch);
    assert!(close(
        fed.balance.entered,
        entering * dx * rows as f64,
        1e-12
    ));
    for col in 0..columns {
        let want = wind::transport_at(q, sc, fetch + (col + 1) as f64 * dx);
        assert!(close(fed.transport[col], want, 1e-12), "column {col}");
    }
    assert!(fed.balance.eroded < open.balance.eroded);
    assert_balanced(&fed.balance, "the supplied world");
    // A fetch of nothing is the open edge.
    let none = Options {
        edge: Edge::Supply { fetch: 0.0 },
        ..Options::default()
    };
    assert_same_bits(
        &run(grid, &sand(), &weather, &none).loss,
        &open.loss,
        "no fetch",
    );

    // A world that wraps along the wind is refused, in words.
    let tube = grid.clone().wrapping(true, false);
    let error = wind::step(
        &tube,
        &sand(),
        &weather,
        &Options::default(),
        Outputs::default(),
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("wraps") && error.contains("270"), "{error}");
    // Across the wrapping it meets an edge, and runs.
    let north = Weather::new(12.0, from(NORTH), 15.0);
    assert!(
        wind::step(
            &tube,
            &sand(),
            &north,
            &Options::default(),
            Outputs::default()
        )
        .is_ok()
    );
    // A diagonal wind in a world that wraps one way still meets the other edges.
    let diagonal = Weather::new(12.0, from(NORTH_EAST), 15.0);
    let got = run(&tube, &sand(), &diagonal, &Options::default());
    assert_balanced(&got.balance, "a diagonal wind in a tube");
    let torus = grid.clone().wrapping(true, true);
    assert!(
        wind::step(
            &torus,
            &sand(),
            &diagonal,
            &Options::default(),
            Outputs::default()
        )
        .is_err()
    );

    // Other inputs that are refused, each with a message.
    let refuse = |surface: &Surface, weather: &Weather, options: &Options| {
        wind::step(grid, surface, weather, options, Outputs::default())
            .unwrap_err()
            .to_string()
    };
    let mut lopsided = weather;
    lopsided.rose = [0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    assert!(refuse(&sand(), &lopsided, &Options::default()).contains("sum to 1"));
    let mut covered = sand();
    covered.cover = Field::Even(-0.1);
    assert!(refuse(&covered, &weather, &Options::default()).contains("cover"));
    let short = [1.0, 2.0];
    let mut wrong = sand();
    wrong.clay = Field::Varied(&short);
    assert!(refuse(&wrong, &weather, &Options::default()).contains("patches"));
    let chepil = Options {
        law: Law::ChepilWeq,
        ..Options::default()
    };
    assert!(refuse(&sand(), &weather, &chepil).contains("erodibility index"));
    assert!(
        wind::factors(
            grid,
            &sand(),
            &weather,
            &Options::default(),
            8,
            &mut qmax,
            &mut s
        )
        .is_err()
    );
    assert!(Law::from_name("weps").is_err());
    assert_eq!(Law::from_name("rweq").unwrap(), Law::Rweq);
    assert_eq!(Law::from_name("chepil-weq").unwrap(), Law::ChepilWeq);
}

// ---- 9. Repeatable ------------------------------------------------------------------------------

#[test]
fn case_09_a_second_call_gives_the_same_bits_and_a_gap_gives_nodata() {
    let case = wind_case("plowed-strip");
    let grid = &case.grid;
    let len = grid.len();
    let mut random = Random(9);
    let mut sand_pct = random.field(len, 40.0, 90.0);
    let gap = grid.index(5, 11);
    sand_pct[gap] = f64::NAN;
    sand_pct[grid.index(9, 3)] = grid.nodata;
    let density = vec![1300.0; len];
    let mut surface = Surface::bare(&sand_pct, 10.0, 6.0);
    surface.cover = Field::Varied(&case.cover);
    surface.fine_share = Field::Even(0.2);
    surface.density = Some(Field::Varied(&density));
    let mut weather = Weather::new(11.0, [0.1, 0.0, 0.2, 0.05, 0.0, 0.25, 0.4, 0.0], 30.0);
    weather.bins = 12;
    let once = run(grid, &surface, &weather, &Options::default());
    let twice = run(grid, &surface, &weather, &Options::default());
    assert_same_bits(&once.loss, &twice.loss, "the loss");
    assert_same_bits(&once.deposit, &twice.deposit, "the deposit");
    assert_same_bits(&once.dust, &twice.dust, "the dust");
    assert_same_bits(&once.transport, &twice.transport, "the transport");
    assert_eq!(once.balance, twice.balance);
    assert_balanced(&once.balance, "the strip with gaps");

    // The cells without data are NODATA in every output, and nowhere is there a NaN.
    let mut change = blank(grid);
    wind::step(
        grid,
        &surface,
        &weather,
        &Options::default(),
        Outputs {
            change: Some(&mut change),
            ..Outputs::default()
        },
    )
    .unwrap();
    for values in [
        &once.loss,
        &once.deposit,
        &once.dust,
        &once.transport,
        &change,
    ] {
        assert_no_nan(values, "a wind output");
        assert_eq!(values[gap], grid.nodata);
        assert_eq!(values[grid.index(9, 3)], grid.nodata);
        assert_eq!(values.iter().filter(|&&v| v == grid.nodata).count(), 2);
    }
    // The change in depth is the deposit less the loss, over the density.
    for cell in 0..len {
        if cell != gap && cell != grid.index(9, 3) {
            let want = (once.deposit[cell] - once.loss[cell]) / 1300.0;
            assert_eq!(change[cell].to_bits(), want.to_bits());
        }
    }
    // A gap is outside the world: the cell downwind of it starts from an empty wind, as a
    // cell on the upwind edge does. With the wind from the west alone:
    let west = Weather::new(11.0, from(WEST), 15.0);
    let even = Surface::bare(85.0, 10.0, 4.0);
    let mut holed_sand = vec![85.0; len];
    holed_sand[gap] = f64::NAN;
    let holed = Surface::bare(&holed_sand, 10.0, 4.0);
    let whole = run(grid, &even, &west, &Options::default());
    let got = run(grid, &holed, &west, &Options::default());
    assert_eq!(
        got.loss[gap + 1].to_bits(),
        whole.loss[grid.index(5, 0)].to_bits()
    );
    assert_balanced(&got.balance, "a world with a gap");
    // Dust is the fine share of the loss, and the moved account follows the erosion module's.
    for cell in 0..len {
        if once.loss[cell] != grid.nodata {
            assert!(close(once.dust[cell], 0.2 * once.loss[cell], 1e-12) || once.loss[cell] == 0.0);
        }
    }
    let moved = once.balance.moved();
    assert_eq!(moved.exported, once.balance.eroded - once.balance.deposited);
    assert_eq!(once.balance.report()[1], once.balance.eroded);
    let mut sum = once.balance;
    sum += twice.balance;
    assert_eq!(sum.eroded, 2.0 * once.balance.eroded);
}

// ---- 10 to 12. Against the ecology process library ----------------------------------------------

/// The library's test values (`crates/logos-capabilities/tests/ecology.rs`,
/// `netlogo_rweq_matches_its_equations`).
mod library {
    pub const U10: f64 = 10.0;
    pub const Z0: f64 = 0.001;
    pub const DAYS: f64 = 15.0;
    pub const RAIN: f64 = 12.0;
    pub const RAIN_DAYS: f64 = 3.0;
    pub const TEMPERATURE: f64 = 18.0;
    pub const SOLAR: f64 = 22.0;
    pub const SOIL: (f64, f64, f64, f64, f64) = (40.0, 40.0, 20.0, 1.2, 1.0);
    pub const ROUGH: (f64, f64, f64, f64) = (5.0, 50.0, 30.0, 1.0);
    pub const CROP: (f64, f64, f64) = (10.0, 50.0, 0.1);
    pub const RHO_A: f64 = 1.225;
    pub const G: f64 = 9.81;

    /// RWEQ's factors' product for one period, as the library's test writes the equations of
    /// Fryrear, Chen and Lester (2001), with the platform's mathematics.
    pub fn x() -> f64 {
        let (sand, silt, clay, om, caco3) = SOIL;
        let (rh, rs, angle, crr) = ROUGH;
        let (flat, sa, cc) = CROP;
        let u2 = U10 * (2.0 / Z0).ln() / (10.0 / Z0).ln();
        let w = if u2 > 5.0 {
            u2 * (u2 - 5.0).powi(2)
        } else {
            0.0
        };
        let wf = w * DAYS;
        let et = 0.00162 * (SOLAR * DAYS / 0.04184 / 58.5) * (TEMPERATURE + 17.8);
        let sw = ((et - RAIN * RAIN_DAYS / DAYS) / et).clamp(0.0, 1.0);
        let weather = wf * RHO_A / G * sw;
        let ef =
            ((29.09 + 0.31 * sand + 0.17 * silt + 0.33 * sand / clay - 2.59 * om - 0.95 * caco3)
                / 100.0)
                .clamp(0.0, 1.0);
        let scf = 1.0 / (1.0 + 0.0066 * clay * clay + 0.021 * om * om);
        let kr = 4.0 * rh * rh / rs;
        let rc = 1.0 - 0.00032 * angle - 0.000349 * angle.powi(2) + 0.00000258 * angle.powi(3);
        let krm = rc * kr;
        let k = (1.86 * krm - 2.41 * krm.powf(0.934) - 0.124 * crr).exp();
        let cog = (-0.0438 * flat).exp()
            * (-0.0344 * sa.powf(0.6413)).exp()
            * (-5.614 * cc.powf(0.7366)).exp();
        weather * ef * scf * k * cog
    }

    /// The library's mean loss over a field of `length` meters, kg/m².
    pub fn field_loss(length: f64) -> f64 {
        let x = x();
        let qmax = 109.8 * x;
        let s = 150.71 * x.powf(-0.3711);
        qmax * (1.0 - (-(length / s).powi(2)).exp()) / length
    }
}

/// The library's test surface and weather.
fn library_case<'a>() -> (Surface<'a>, Weather<'a>) {
    let mut surface = loam();
    surface.ridge_height = Field::Even(library::ROUGH.0);
    surface.ridge_spacing = Field::Even(library::ROUGH.1);
    surface.ridge_angle = Field::Even(library::ROUGH.2);
    surface.random_roughness = Field::Even(library::ROUGH.3);
    surface.residue_cover = Field::Even(library::CROP.0);
    surface.silhouette = Field::Even(library::CROP.1);
    surface.cover = Field::Even(library::CROP.2);
    let mut weather = Weather::new(library::U10, from(WEST), library::DAYS);
    weather.rain = library::RAIN;
    weather.rain_days = library::RAIN_DAYS;
    weather.temperature = library::TEMPERATURE;
    weather.solar = library::SOLAR;
    weather.roughness_length = Field::Even(library::Z0);
    (surface, weather)
}

#[test]
fn case_10_each_factor_is_the_ecology_librarys() {
    let (sand, silt, clay, om, caco3) = library::SOIL;
    let (rh, rs, angle, crr) = library::ROUGH;
    let (flat, sa, cc) = library::CROP;
    // Each against the number the equations give, to 1e-9.
    let to_two = wind::to_two_meters(library::Z0);
    assert!(close(to_two, 0.825_257_498_915_995_2, 1e-12));
    let u2 = library::U10 * to_two;
    assert!(close(
        wind::wind_value(u2, 5.0),
        87.306_004_934_673_34,
        1e-9
    ));
    assert_eq!(wind::wind_value(5.0, 5.0), 0.0);
    assert_eq!(wind::wind_value(3.0, 5.0), 0.0);
    let sw = wind::soil_wetness(
        library::RAIN,
        library::RAIN_DAYS,
        library::TEMPERATURE,
        library::SOLAR * library::DAYS,
        library::DAYS,
    );
    assert!(close(sw, 0.693_064_725_466_96, 1e-9));
    assert_eq!(wind::soil_wetness(0.0, 0.0, 18.0, 330.0, 15.0), 1.0);
    assert_eq!(wind::soil_wetness(200.0, 15.0, 18.0, 330.0, 15.0), 0.0);
    assert!(close(
        wind::erodible_fraction(sand, silt, clay, om, caco3),
        0.448_92,
        1e-9
    ));
    assert_eq!(wind::erodible_fraction(95.0, 3.0, 0.0, 0.0, 0.0), 1.0);
    assert!(close(
        wind::crust_factor(clay, om),
        0.272_461_746_370_809_5,
        1e-9
    ));
    assert_eq!(wind::crust_factor(4.9, 3.0), 1.0);
    assert!(close(
        wind::roughness_factor(rh, rs, angle, crr),
        0.427_046_943_771_780_76,
        1e-9
    ));
    assert_eq!(wind::roughness_factor(0.0, 0.0, 0.0, 0.0), 1.0);
    assert!(close(
        wind::crop_factor(flat, sa, cc),
        0.151_013_985_038_286_25,
        1e-9
    ));
    assert_eq!(wind::crop_factor(0.0, 0.0, 0.0), 1.0);
    let x = library::x();
    assert!(close(x, 0.894_012_369_701_923_3, 1e-12));
    let (qmax, s) = wind::transport_capacity(x);
    assert!(close(qmax, 98.162_558_193_271_18, 1e-9));
    assert!(close(s, 157.108_067_511_659_58, 1e-9));
    assert_eq!(wind::transport_capacity(0.0), (0.0, 0.0));
    assert!(close(
        wind::field_loss(x, 400.0),
        0.245_030_818_985_215_1,
        1e-9
    ));
    assert!(close(
        wind::field_loss(x, 400.0),
        library::field_loss(400.0),
        1e-9
    ));

    // And together, through the primitive: every cell of the library's field has its Qmax
    // and s.
    let (surface, weather) = library_case();
    let grid = Grid::new(5, 2, 80.0).unwrap();
    let (mut qmax_out, mut s_out) = (blank(&grid), blank(&grid));
    wind::factors(
        &grid,
        &surface,
        &weather,
        &Options::default(),
        WEST,
        &mut qmax_out,
        &mut s_out,
    )
    .unwrap();
    for cell in 0..grid.len() {
        assert!(close(qmax_out[cell], 109.8 * x, 1e-9), "{}", qmax_out[cell]);
        assert!(close(s_out[cell], 150.71 * x.powf(-0.3711), 1e-9));
    }
    // The ridges' angle to the wind can come from the heading they run along: ridges running
    // north to south are straight across a west wind (angle 0), and at 60 degrees to the
    // ridges' line a wind is 30 degrees off straight across.
    let mut ridged = surface;
    ridged.ridge_heading = Some(Field::Even(330.0));
    wind::factors(
        &grid,
        &ridged,
        &weather,
        &Options::default(),
        WEST,
        &mut qmax_out,
        &mut s_out,
    )
    .unwrap();
    assert!(close(qmax_out[0], 109.8 * x, 1e-9));
    ridged.ridge_heading = Some(Field::Even(0.0));
    wind::factors(
        &grid,
        &ridged,
        &weather,
        &Options::default(),
        WEST,
        &mut qmax_out,
        &mut s_out,
    )
    .unwrap();
    assert!(qmax_out[0] < 109.8 * x);
    wind::factors(
        &grid,
        &ridged,
        &weather,
        &Options::default(),
        NORTH,
        &mut qmax_out,
        &mut s_out,
    )
    .unwrap();
    assert!(qmax_out[0] > 109.8 * x);
}

#[test]
fn case_11_a_uniform_field_loses_what_the_library_says() {
    let (surface, weather) = library_case();
    // The library's field of 400 m, as 1, 4, 8 and 40 cells, and others.
    for (cells, dx) in [
        (1usize, 400.0),
        (4, 100.0),
        (8, 50.0),
        (40, 10.0),
        (25, 800.0),
        (3, 30.0),
    ] {
        let grid = Grid::new(cells, 3, dx).unwrap();
        let got = run(&grid, &surface, &weather, &Options::default());
        let length = cells as f64 * dx;
        let mean = got.balance.eroded / (length * 3.0 * dx);
        let want = library::field_loss(length);
        assert!(
            close(mean, want, 1e-9),
            "{cells} cells of {dx} m: {mean} and {want}"
        );
        // The mean of the cells' losses is the same number.
        let cells_mean: f64 = got.loss.iter().sum::<f64>() / grid.len() as f64;
        assert!(close(cells_mean, want, 1e-9));
    }
    // A 30-day step is two 15-day periods with the weather spread evenly: twice the loss.
    let grid = Grid::new(4, 1, 100.0).unwrap();
    let half = run(&grid, &surface, &weather, &Options::default());
    let mut month = weather;
    month.days = 30.0;
    month.rain = 2.0 * library::RAIN;
    month.rain_days = 2.0 * library::RAIN_DAYS;
    let whole = run(&grid, &surface, &month, &Options::default());
    assert!(close(
        whole.balance.eroded,
        2.0 * half.balance.eroded,
        1e-12
    ));
    // The coefficient of the evapotranspiration as printed makes this soil damp; ten times as
    // much (see `wind::ETP_COEFFICIENT`) nearly dries it, and more blows.
    let mut drier = weather;
    drier.evaporation_coefficient = 0.0162;
    let got = run(&grid, &surface, &drier, &Options::default());
    assert!(got.balance.eroded > 1.3 * half.balance.eroded);
}

#[test]
fn case_12_chepils_law_gives_garden_city_100_percent() {
    // Chepil, Siddoway and Armbrust (1962), p. 163: V = 13.5 mph and P-E = 29 at Garden City,
    // Kansas, the climate the factor is a percent of.
    let garden_city = wind::climatic_factor(13.5 / wind::MPH, 29.0);
    assert!((garden_city / 100.0 - 1.0).abs() < 0.01, "{garden_city}");
    assert!(close(
        garden_city,
        34.483 * 13.5f64.powi(3) / (29.0 * 29.0),
        1e-12
    ));
    // The factor falls with the square of the index.
    assert!(close(
        wind::climatic_factor(6.0, 58.0) / wind::climatic_factor(6.0, 29.0),
        0.25,
        1e-12
    ));

    // The library's case: a 30-day month of 6 m/s wind with an annual P-E of 40, I = 86 tons
    // per acre a year, bare ground.
    let grid = Grid::new(3, 2, 400.0).unwrap();
    let mut surface = loam();
    surface.erodibility_index = Some(Field::Even(86.0));
    let mut weather = Weather::new(6.0, [0.0, 0.0, 0.3, 0.0, 0.0, 0.0, 0.7, 0.0], 30.0);
    weather.pe_index = Some(40.0);
    let options = Options {
        law: Law::ChepilWeq,
        ..Options::default()
    };
    let got = run(&grid, &surface, &weather, &options);
    let c = 34.483 * (6.0 * 2.23694f64).powi(3) / (40.0 * 40.0);
    let want = 86.0 * c / 100.0 * 30.0 / 365.25 * 0.22417;
    for cell in 0..grid.len() {
        assert!(
            close(got.loss[cell], want, 1e-12),
            "{} and {want}",
            got.loss[cell]
        );
        assert_eq!(got.deposit[cell], 0.0);
    }
    // Nothing is carried between cells: all of it leaves, and the account balances.
    assert!(close(got.balance.eroded, want * 160_000.0 * 6.0, 1e-12));
    assert!(close(got.balance.left, got.balance.eroded, 1e-12));
    assert_balanced(&got.balance, "Chepil's law");
    // Cover and the ridge factor scale it; shelter cuts it by its cube.
    let mut half = surface;
    half.cover = Field::Even(0.5);
    half.ridge_factor = Some(Field::Even(0.5));
    let quarter = run(&grid, &half, &weather, &options);
    assert!(close(
        quarter.balance.eroded,
        got.balance.eroded / 4.0,
        1e-12
    ));
    let mut lee = surface;
    lee.shelter = Field::Even(0.2);
    let cut = run(&grid, &lee, &weather, &options);
    assert!(close(
        cut.balance.eroded,
        got.balance.eroded * 0.8f64.powi(3),
        1e-12
    ));
    // Thornthwaite's index from twelve months, as the library's test has it.
    let rain = [
        10.0, 15.0, 30.0, 50.0, 80.0, 90.0, 70.0, 60.0, 40.0, 30.0, 15.0, 5.0,
    ];
    let temp = [
        -2.0, 1.0, 6.0, 12.0, 18.0, 24.0, 27.0, 26.0, 21.0, 14.0, 6.0, 0.0,
    ];
    let want: f64 = rain
        .iter()
        .zip(temp)
        .map(|(p, t)| {
            let p_in = (p / 25.4f64).max(0.5);
            let t_f = (t * 1.8 + 32.0f64).max(28.4);
            115.0 * (p_in / (t_f - 10.0)).powf(10.0 / 9.0)
        })
        .sum();
    assert!(close(wind::thornthwaite_pe(&rain, &temp), want, 1e-12));
}

// ---- 13 to 15. Against the papers ---------------------------------------------------------------

#[test]
fn case_13_the_rweq_papers_printed_figures() {
    // Fryrear, Chen and Lester (2001) print no example with its inputs and its result, so
    // what can be checked is what they print about the equations.
    //
    // Equations 23 and 24, p. 274: Qmax = 109.8 x and s = 150.71 x^-0.3711.
    assert_eq!(wind::QMAX_FACTOR, 109.8);
    assert_eq!(wind::S_FACTOR, 150.71);
    assert_eq!(wind::S_EXPONENT, -0.3711);
    assert_eq!(wind::THRESHOLD_2M, 5.0);
    let (qmax, s) = wind::transport_capacity(1.0);
    assert!(close(qmax, 109.8, 1e-15) && close(s, 150.71, 1e-12));

    // Their figure 1 and the text of p. 274: a field whose "maximum transport mass is 180 kg
    // (m-width)-1" and whose maximum soil loss is 0.86 kg/m². Qmax = 180 is x = 180 / 109.8,
    // and so s = 125.45 m by equation 24.
    let x = 180.0 / 109.8;
    let (qmax, s) = wind::transport_capacity(x);
    assert!(close(qmax, 180.0, 1e-12));
    assert!((s - 125.452).abs() < 0.001, "{s}");
    // The transport levels off at 180 well inside the figure's 3,500 m.
    assert!(wind::transport_at(qmax, s, 1000.0) > 179.999);
    // The mean soil loss Q(L) / L (the paper's soil loss: transport over the upwind length)
    // peaks and then falls. Its peak by the printed equations is 0.916 kg/m² at 141 m: within
    // 7 percent of the printed 0.86, but not at the printed 86 m. The paper's text and its
    // equations disagree there; the figure is a check of shape and size, not a number to hit.
    let (mut best, mut at) = (0.0, 0.0);
    for meter in 1..3500 {
        let loss = wind::field_loss(x, meter as f64);
        if loss > best {
            (best, at) = (loss, meter as f64);
        }
    }
    assert!((best - 0.9157).abs() < 0.0005, "{best}");
    assert!((best / 0.86 - 1.0).abs() < 0.07);
    assert!((at - 141.0).abs() <= 1.0, "{at}");

    // P. 268: with more rain than the sun can evaporate the soil wetness is zero and nothing
    // erodes; with no rain it is 1.
    assert_eq!(wind::soil_wetness(60.0, 10.0, 15.0, 300.0, 15.0), 0.0);
    assert_eq!(wind::soil_wetness(0.0, 0.0, 15.0, 300.0, 15.0), 1.0);
    // P. 269: the crust factor is 1 where clay is under 5 percent.
    assert_eq!(wind::crust_factor(4.0, 2.0), 1.0);

    // Equation 19, p. 272: the wind left behind a barrier, PUV = 100 exp(-OD^0.423 DD^-1.098),
    // for an optical density of 28 to 100 percent, to 30 barrier heights.
    for (density, heights, want) in [
        (50.0, 5.0, 0.409_136_196_313_755_7),
        (50.0, 10.0, 0.658_686_532_438_336_4),
        (50.0, 30.0, 0.882_528_608_044_370_5),
        (28.0, 10.0, 0.721_300_799_046_795),
        (100.0, 10.0, 0.571_347_540_854_503),
    ] {
        assert!(close(wind::barrier_wind(density, heights), want, 1e-9));
    }
    // A denser barrier and a nearer one leave less wind.
    assert!(wind::barrier_wind(100.0, 10.0) < wind::barrier_wind(28.0, 10.0));
    assert!(wind::barrier_wind(50.0, 5.0) < wind::barrier_wind(50.0, 10.0));
}

/// Woodruff and Siddoway (1965), Table 1, p. 602: soil erodibility `I` in tons per acre for
/// the percent of dry soil fractions over 0.84 mm; a row for each ten, a column for each unit.
/// Read from the page for this test, apart from the table in the module.
const TABLE_1: [[f64; 10]; 8] = [
    [
        0.0, 310.0, 250.0, 220.0, 195.0, 180.0, 170.0, 160.0, 150.0, 140.0,
    ],
    [
        134.0, 131.0, 128.0, 125.0, 121.0, 117.0, 113.0, 109.0, 106.0, 102.0,
    ],
    [98.0, 95.0, 92.0, 90.0, 88.0, 86.0, 83.0, 81.0, 79.0, 76.0],
    [74.0, 72.0, 71.0, 69.0, 67.0, 65.0, 63.0, 62.0, 60.0, 58.0],
    [56.0, 54.0, 52.0, 51.0, 50.0, 48.0, 47.0, 45.0, 43.0, 41.0],
    [38.0, 36.0, 33.0, 31.0, 29.0, 27.0, 25.0, 24.0, 23.0, 22.0],
    [21.0, 20.0, 19.0, 18.0, 17.0, 16.0, 16.0, 15.0, 14.0, 13.0],
    [12.0, 11.0, 10.0, 8.0, 7.0, 6.0, 4.0, 3.0, 3.0, 2.0],
];

#[test]
fn case_14_the_weqs_erodibility_table_and_the_survey_groups() {
    for (tens, row) in TABLE_1.iter().enumerate() {
        for (units, &want) in row.iter().enumerate() {
            let percent = tens * 10 + units;
            if percent == 0 {
                // The table has no entry for 0 percent.
                continue;
            }
            assert_eq!(
                wind::weq_erodibility(percent as f64),
                want,
                "{percent} percent"
            );
        }
    }
    assert_eq!(wind::weq_erodibility(80.0), 2.0);
    // The paper's worked example, pp. 606-607: 25 percent is 86 tons per acre a year.
    assert_eq!(wind::weq_erodibility(25.0), 86.0);
    // Between rows it reads in a straight line; outside the table it takes the ends.
    assert_eq!(wind::weq_erodibility(24.5), 87.0);
    assert_eq!(wind::weq_erodibility(0.2), 310.0);
    assert_eq!(wind::weq_erodibility(95.0), 2.0);

    // The index the Natural Resources Conservation Service gives each wind erodibility group
    // (National Agronomy Manual, Part 502, October 2002, Table 502-2, p. 502-8; group 8 from
    // the state technical guides).
    for (group, want) in [
        ("1", 220.0),
        ("2", 134.0),
        ("3", 86.0),
        ("4", 86.0),
        ("4L", 86.0),
        ("5", 56.0),
        ("6", 48.0),
        ("7", 38.0),
        ("8", 0.0),
    ] {
        assert_eq!(wind::weg_index(group), Some(want), "group {group}");
    }
    assert_eq!(wind::weg_index("9"), None);
    assert_eq!(wind::weg_index(" 4l "), Some(86.0));
    // Each is Table 1 at the group's percent of dry aggregates over 0.84 mm, as the technical
    // guides list them: 3, 10, 25, 40, 45 and 50 percent; group 1 runs from 1 to 7 percent.
    for (group, percent) in [
        ("1", 3.0),
        ("2", 10.0),
        ("3", 25.0),
        ("5", 40.0),
        ("6", 45.0),
        ("7", 50.0),
    ] {
        assert_eq!(wind::weg_index(group), Some(wind::weq_erodibility(percent)));
    }
    assert_eq!(wind::weq_erodibility(1.0), 310.0);
    assert_eq!(wind::weq_erodibility(7.0), 160.0);
}

#[test]
fn case_15_past_the_critical_length_a_longer_field_loses_less_per_square_meter() {
    let x = library::x();
    let (qmax, s) = wind::transport_capacity(x);
    // The mean loss Q(L) / L rises with the field's length to a peak near 1.12 s (where
    // 2 t² exp(-t²) = 1 - exp(-t²), t = L / s) and falls from there.
    let mean = |length: f64| wind::field_loss(x, length);
    let peak = 1.120_906 * s;
    assert!(mean(0.5 * peak) < mean(peak) && mean(2.0 * peak) < mean(peak));
    assert!(mean(0.99 * peak) < mean(peak) && mean(1.01 * peak) < mean(peak));
    let mut before = mean(peak);
    for times in 2..40 {
        let here = mean(times as f64 * peak);
        assert!(here < before, "{times} times the peak length");
        before = here;
    }
    // Far past it the wind is full and the loss is Qmax / L: twice the field, half the loss.
    assert!(close(mean(40_000.0) / mean(20_000.0), 0.5, 1e-6));
    assert!(close(mean(20_000.0), qmax / 20_000.0, 1e-9));

    // The same in the module's cells: along a long field each cell's loss rises to the cell
    // where the curve is steepest (s / sqrt 2 downwind) and falls beyond it, and the mean over
    // the first n cells is the mean loss of a field n cells long.
    let (surface, weather) = library_case();
    let dx = 20.0;
    let n = 60;
    let grid = Grid::new(n, 1, dx).unwrap();
    let got = run(&grid, &surface, &weather, &Options::default());
    let steepest = (s / std::f64::consts::SQRT_2 / dx) as usize;
    assert!(steepest > 2 && steepest < n - 10, "{steepest}");
    for cell in 1..steepest {
        assert!(got.loss[cell] > got.loss[cell - 1], "cell {cell}");
    }
    let most = got.loss[steepest];
    for cell in steepest + 2..n {
        if got.loss[cell - 1] > 1e-9 * most {
            assert!(got.loss[cell] < got.loss[cell - 1], "cell {cell}");
        } else {
            // The wind is full: what is left to pick up is nothing, to rounding.
            assert!(got.loss[cell] <= 1e-9 * most, "cell {cell}");
        }
    }
    let mut sum = 0.0;
    for cell in 0..n {
        sum += got.loss[cell];
        let length = (cell + 1) as f64 * dx;
        assert!(
            close(sum / (cell + 1) as f64, mean(length), 1e-9),
            "{length} m"
        );
    }
    // The last cells of the field give almost nothing: the wind is full.
    assert!(got.loss[n - 1] < 1e-6 * got.loss[steepest]);
}

// ---- Further inputs -------------------------------------------------------------------------

#[test]
fn case_16_local_winds_ridges_by_heading_and_the_chepil_laws_limits() {
    let grid = Grid::new(8, 6, 60.0).unwrap();
    let len = grid.len();
    let weather = Weather::new(11.0, from(WEST), 10.0);
    let plain = run(&grid, &sand(), &weather, &Options::default());

    // A factor for each heading: twice the west wind on the north half of the world is a wind
    // of 22 m/s there, and the other headings' factors don't matter to a west wind.
    let north_half: Vec<f64> = (0..len)
        .map(|c| if c / 8 < 3 { 2.0 } else { 1.0 })
        .collect();
    let mut factors = [Field::Even(7.0); 8];
    factors[WEST] = Field::Varied(&north_half);
    let mut local = weather;
    local.heading_factor = Some(factors);
    let got = run(&grid, &sand(), &local, &Options::default());
    let fast = run(
        &grid,
        &sand(),
        &Weather::new(22.0, from(WEST), 10.0),
        &Options::default(),
    );
    for cell in 0..len {
        let want = if cell / 8 < 3 {
            fast.loss[cell]
        } else {
            plain.loss[cell]
        };
        assert_eq!(got.loss[cell].to_bits(), want.to_bits(), "cell {cell}");
    }
    assert_balanced(&got.balance, "a local wind field");

    // Ridges running north to south stand across a west wind and along a north wind: the same
    // ridges protect from the one and not from the other.
    let mut ridged = sand();
    ridged.ridge_height = Field::Even(6.0);
    ridged.ridge_spacing = Field::Even(40.0);
    ridged.ridge_heading = Some(Field::Even(0.0));
    let across = run(&grid, &ridged, &weather, &Options::default());
    let along = run(
        &grid,
        &ridged,
        &Weather::new(11.0, from(NORTH), 10.0),
        &Options::default(),
    );
    let smooth_north = run(
        &grid,
        &sand(),
        &Weather::new(11.0, from(NORTH), 10.0),
        &Options::default(),
    );
    assert!(across.balance.eroded < 0.5 * plain.balance.eroded);
    assert!(along.balance.eroded > 0.9 * smooth_north.balance.eroded);
    // Ridges far rougher than the paper's curve was fitted to protect no less than the
    // roughest it covers, and never raise the erosion.
    let least = wind::roughness_factor(20.0, 10.0, 0.0, 0.0);
    assert!((least - 0.0938).abs() < 0.0001, "{least}");
    assert_eq!(wind::roughness_factor(100.0, 1.0, 0.0, 0.0), least);
    // The curve's own least is at a ridge roughness near 18 (9 cm ridges 18 cm apart).
    let near = wind::roughness_factor(9.0, 18.0, 0.0, 0.0);
    assert!(near >= least && near - least < 1e-6, "{near}");
    assert!(wind::roughness_factor(5.0, 18.0, 0.0, 0.0) > 2.0 * least);

    // A supplied edge under a diagonal wind: every line starts with the fetch's transport.
    let options = Options {
        edge: Edge::Supply { fetch: 200.0 },
        ..Options::default()
    };
    let diagonal = Weather::new(11.0, from(NORTH_EAST), 10.0);
    let fed = run(&grid, &sand(), &diagonal, &options);
    assert!(fed.balance.entered > 0.0);
    assert_balanced(&fed.balance, "a supplied diagonal wind");
    let (mut qmax, mut s) = (blank(&grid), blank(&grid));
    wind::factors(
        &grid,
        &sand(),
        &diagonal,
        &options,
        NORTH_EAST,
        &mut qmax,
        &mut s,
    )
    .unwrap();
    let step = 60.0 * std::f64::consts::SQRT_2;
    let corner = grid.index(0, 7);
    assert!(close(
        fed.transport[corner],
        wind::transport_at(qmax[corner], s[corner], 200.0 + step),
        1e-12
    ));

    // The Chepil law with soil that runs out and dust: the account still balances, snow stops
    // it, and RWEQ's wetness plays no part.
    let mut surface = sand();
    surface.erodibility_index = Some(Field::Even(134.0));
    surface.fine_share = Field::Even(0.25);
    let chepil = Options {
        law: Law::ChepilWeq,
        ..Options::default()
    };
    let mut month = Weather::new(8.0, [0.25, 0.0, 0.25, 0.0, 0.25, 0.0, 0.25, 0.0], 30.0);
    month.pe_index = Some(25.0);
    let free = run(&grid, &surface, &month, &chepil);
    assert_balanced(&free.balance, "Chepil's law with dust");
    assert!(close(
        free.balance.suspended,
        0.25 * free.balance.eroded,
        1e-12
    ));
    let mut thin = surface;
    let wanted = free.loss[0];
    thin.available = Some(Field::Even(0.4 * wanted));
    let capped = run(&grid, &thin, &month, &chepil);
    assert!(close(capped.loss[0], 0.4 * wanted, 1e-12));
    assert!(close(
        capped.balance.capped,
        0.6 * free.balance.eroded,
        1e-9
    ));
    assert_balanced(&capped.balance, "Chepil's law with thin soil");
    let mut snowed = surface;
    snowed.snow = Field::Even(1.0);
    assert_eq!(run(&grid, &snowed, &month, &chepil).balance.eroded, 0.0);
    let mut wet = surface;
    wet.wetness = Some(Field::Even(0.0));
    assert_eq!(
        run(&grid, &wet, &month, &chepil).balance.eroded,
        free.balance.eroded
    );

    // Values over their range are taken as the top of it; absurd counts are refused.
    let mut crusted = sand();
    crusted.crust = Some(Field::Even(3.0));
    assert_eq!(
        run(&grid, &crusted, &weather, &Options::default())
            .balance
            .eroded,
        plain.balance.eroded
    );
    let refuse = |weather: &Weather, options: &Options| {
        wind::step(&grid, &sand(), weather, options, Outputs::default())
            .unwrap_err()
            .to_string()
    };
    let mut many = weather;
    many.bins = 1_000_000;
    assert!(refuse(&many, &Options::default()).contains("bins"));
    let tiny = Options {
        period_days: 1e-9,
        ..Options::default()
    };
    assert!(refuse(&weather, &tiny).contains("periods"));
    let mut sideways = sand();
    sideways.ridge_heading = Some(Field::Even(f64::NAN));
    assert!(
        wind::step(
            &grid,
            &sideways,
            &weather,
            &Options::default(),
            Outputs::default()
        )
        .is_err()
    );
}
