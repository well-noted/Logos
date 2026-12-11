//! The plain-NetLogo wind step (`landscape/nls/wind-erosion.nls`) against this crate's wind
//! module, to 1e-9 (level 2 of `landscape/primitives.toml`).
//!
//! `tools/landscape/wind_nls_check.py` runs the `.nls` in NetLogo 7.0.4 on a world built by
//! formula and records what it gives in `corpus/landscape/wind/wind-nls-recorded.csv`. This
//! test builds the same world by the same formulas, runs [`wind::step`] and compares. Record
//! the file again after changing the `.nls` or the world.

#![allow(clippy::needless_range_loop)]

mod common;

use common::{blank, corpus};
use logos_landscape::wind::{self, Edge, Options, Outputs, Rose, Surface, Weather};
use logos_landscape::{Field, Grid};

const WIDTH: usize = 12;
const HEIGHT: usize = 9;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()) + 1e-13
}

/// The recorded file's lines of one kind, each as its numbers.
fn recorded(kind: &str) -> Vec<Vec<f64>> {
    let path = corpus().join("wind/wind-nls-recorded.csv");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "{}: {e} (tools/landscape/wind_nls_check.py)",
            path.display()
        )
    });
    text.lines()
        .filter_map(|line| line.strip_prefix(kind)?.strip_prefix(','))
        .map(|rest| {
            rest.split(',')
                .map(|field| field.trim().parse().expect("a number"))
                .collect()
        })
        .collect()
}

#[test]
fn the_netlogo_code_gives_what_the_module_gives() {
    let grid = Grid::new(WIDTH, HEIGHT, 60.0).unwrap();
    let len = grid.len();
    // The world of tools/landscape/wind_nls_check.py, by column c and row r.
    let by = |f: &dyn Fn(usize, usize) -> f64| -> Vec<f64> {
        (0..len).map(|cell| f(cell % WIDTH, cell / WIDTH)).collect()
    };
    let hole = |c: usize, r: usize| c == 5 && r == 4;
    let sand = by(&|c, r| {
        if hole(c, r) {
            f64::NAN
        } else {
            (30 + 5 * (c % 7) + 2 * (r % 3)) as f64
        }
    });
    let silt = by(&|_, r| (20 + r % 5) as f64);
    let clay = by(&|c, r| (3 + (c + r) % 9) as f64);
    let organic = by(&|c, _| 0.5 + 0.25 * (c % 4) as f64);
    let cover = by(&|c, r| 0.06 * ((c * 3 + r * 5) % 10) as f64);
    let shelter = by(&|_, r| 0.05 * (r % 4) as f64);
    let clods = by(&|c, _| 0.5 * (c % 2) as f64);
    let fine = by(&|_, r| 0.1 + 0.05 * (r % 3) as f64);
    let available = by(&|c, r| {
        if (c + r) % 5 == 0 {
            f64::NAN
        } else {
            0.02 * (1 + c) as f64
        }
    });
    let mut surface = Surface::bare(&sand, &silt, &clay);
    surface.organic_matter = Field::Varied(&organic);
    surface.cover = Field::Varied(&cover);
    surface.shelter = Field::Varied(&shelter);
    surface.random_roughness = Field::Varied(&clods);
    surface.fine_share = Field::Varied(&fine);
    surface.available = Some(Field::Varied(&available));
    surface.ridge_height = Field::Even(4.0);
    surface.ridge_spacing = Field::Even(40.0);
    surface.ridge_heading = Some(Field::Even(0.0));
    let mut weather = Weather::new(9.0, [0.2, 0.0, 0.3, 0.1, 0.0, 0.0, 0.4, 0.0], 10.0);
    weather.bins = 6;
    weather.weibull_k = 2.0;
    weather.rain = 6.0;
    weather.rain_days = 2.0;
    weather.temperature = 12.0;
    weather.solar = 18.0;
    weather.roughness_length = Field::Even(0.002);
    let options = Options {
        edge: Edge::Supply { fetch: 150.0 },
        ..Options::default()
    };
    let (mut loss, mut deposit, mut dust) = (blank(&grid), blank(&grid), blank(&grid));
    let balance = wind::step(
        &grid,
        &surface,
        &weather,
        &options,
        Outputs {
            loss: Some(&mut loss),
            deposit: Some(&mut deposit),
            dust: Some(&mut dust),
            ..Outputs::default()
        },
    )
    .unwrap();

    // Every patch.
    let patches = recorded("patch");
    assert_eq!(patches.len(), len);
    let (mut moved, mut limited) = (0, 0);
    for row in &patches {
        let cell = row[0] as usize;
        if hole(cell % WIDTH, cell / WIDTH) {
            // NetLogo leaves the patch outside the world at 0; the module writes NODATA.
            assert_eq!((row[1], row[2], row[3]), (0.0, 0.0, 0.0));
            assert_eq!(loss[cell], grid.nodata);
            continue;
        }
        assert!(
            close(row[1], loss[cell]),
            "loss of patch {cell}: {} and {}",
            row[1],
            loss[cell]
        );
        assert!(
            close(row[2], deposit[cell]),
            "deposit of patch {cell}: {} and {}",
            row[2],
            deposit[cell]
        );
        assert!(close(row[3], dust[cell]), "dust of patch {cell}");
        moved += usize::from(loss[cell] > 0.0);
        limited += usize::from(available[cell].is_finite() && loss[cell] >= available[cell]);
    }
    // The world exercises both branches: soil that moved freely and soil that ran out.
    assert!(
        moved > 90 && limited > 20 && limited < moved,
        "{moved} {limited}"
    );

    // The account.
    let account = &recorded("account")[0];
    for (name, theirs, ours) in [
        ("entered", account[0], balance.entered),
        ("eroded", account[1], balance.eroded),
        ("suspended", account[2], balance.suspended),
        ("deposited", account[3], balance.deposited),
        ("left", account[4], balance.left),
        ("capped", account[5], balance.capped),
    ] {
        assert!(close(theirs, ours), "{name}: {theirs} and {ours}");
        assert!(ours > 0.0, "{name} is {ours}");
    }
    assert!(balance.residual().abs() <= 1e-12 * balance.eroded.max(balance.entered));

    // The helpers.
    let bins = &recorded("bins")[0];
    let ours = wind::weibull_bins(6, 2.0);
    assert_eq!(bins.len(), 6);
    for (a, b) in bins.iter().zip(&ours) {
        assert!(close(*a, *b), "a bin: {a} and {b}");
    }
    let rose = &recorded("rose")[0];
    let ours = Rose::from_directions(&[10.0, 200.0, 200.0, 355.0, 90.5])
        .unwrap()
        .0;
    for (a, b) in rose.iter().zip(&ours) {
        assert!(close(*a, *b), "a share of the rose: {a} and {b}");
    }
    let gamma = &recorded("gamma")[0];
    assert!(close(gamma[0], wind::gamma(2.5)) && close(gamma[1], wind::gamma(0.5)));
    let barrier = &recorded("barrier")[0];
    assert!(close(barrier[0], wind::barrier_wind(50.0, 10.0)));
    assert!(close(barrier[1], wind::shelter_cut(5.0, 0.5, 20.0)));
    assert!(close(barrier[2], wind::climatic_factor(6.0, 40.0)));
}

#[test]
fn the_check_model_includes_the_nls_that_is_in_the_repository() {
    let root = corpus().join("../..");
    let nls = std::fs::read_to_string(root.join("landscape/nls/wind-erosion.nls"))
        .expect("landscape/nls/wind-erosion.nls is in the repository");
    // Every reporter the specification's wind rows promise to the generated code is there.
    for name in [
        "landscape-wind-sweep",
        "landscape-wind-product",
        "landscape-wind-qmax",
        "landscape-wind-s",
        "landscape-wind-rose-from",
        "landscape-wind-bins",
    ] {
        assert!(nls.contains(&format!("to-report {name} [")), "no {name}");
    }
    let model = std::fs::read_to_string(corpus().join("wind/wind-nls-check.nlogox")).unwrap();
    assert!(model.contains("__includes [ \"../../../landscape/nls/wind-erosion.nls\" ]"));
}
