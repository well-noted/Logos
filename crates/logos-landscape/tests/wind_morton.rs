//! The wind module on real mixed ground: the 12-mile window of Morton County, Kansas, that the
//! Dust Bowl model on a real place uses (`examples/dustbowl-real-place/data`, made by
//! `crates/logos-geo/examples/dustbowl_morton.rs`). The chain along the wind is this module's
//! own extension of RWEQ, so this test checks that it behaves well on real mixed ground, and
//! compares the two laws on the same ground.
//!
//! Skips, saying so, where the example's data is not in the tree.

#![allow(clippy::needless_range_loop)]

mod common;

use common::{assert_no_nan, blank};
use logos_landscape::wind::{self, Law, Options, Outputs, Surface, Weather};
use logos_landscape::{Field, Grid};

const SIDE: usize = 48;
const QUARTER_MILE: f64 = 402.336;

/// The rows of a CSV file of the example's data, without its header; `None` if it isn't there.
fn table(name: &str) -> Option<Vec<Vec<f64>>> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/dustbowl-real-place/data")
        .join(name);
    let text = std::fs::read_to_string(path).ok()?;
    Some(
        text.lines()
            .skip(1)
            .filter(|line| !line.trim().is_empty())
            .map(|line| {
                line.split(',')
                    .map(|field| field.trim().parse().unwrap_or(f64::NAN))
                    .collect()
            })
            .collect(),
    )
}

/// A column of the patch table as a field of the grid, row by row from the north-west patch.
fn column(rows: &[Vec<f64>], at: usize) -> Vec<f64> {
    let mut out = vec![f64::NAN; SIDE * SIDE];
    for row in rows {
        let (px, py) = (row[0] as usize, row[1] as usize);
        out[(SIDE - 1 - py) * SIDE + px] = row[at];
    }
    out
}

#[test]
fn the_chain_behaves_on_morton_countys_ground() {
    let (Some(patches), Some(months)) =
        (table("morton-patches.csv"), table("morton-wind-months.csv"))
    else {
        println!("skipped: examples/dustbowl-real-place/data is not in this tree");
        return;
    };
    assert_eq!(patches.len(), SIDE * SIDE);
    let grid = Grid::new(SIDE, SIDE, QUARTER_MILE).unwrap();
    let len = grid.len();
    let quarter = column(&patches, 4);
    let index = column(&patches, 6);
    let depth = column(&patches, 8);
    let density = column(&patches, 9);
    let (sand, silt, clay, organic, carbonate) = (
        column(&patches, 11),
        column(&patches, 12),
        column(&patches, 13),
        column(&patches, 14),
        column(&patches, 15),
    );
    assert_no_nan(&sand, "the sand");
    // What a whole topsoil weighs, kg/m2: about 270.
    let mass: Vec<f64> = (0..len)
        .map(|i| depth[i] / 100.0 * density[i] * 1000.0)
        .collect();
    let mean_mass = mass.iter().sum::<f64>() / len as f64;
    assert!((200.0..400.0).contains(&mean_mass), "{mean_mass}");

    // April's wind at this place: its mean, the shape of its speeds, and its rose.
    let april = &months[3];
    let rose: [f64; 8] = std::array::from_fn(|k| april[3 + k]);
    let total: f64 = rose.iter().sum();
    let rose = rose.map(|share| share / total);
    let mut weather = Weather::new(april[1], rose, 30.0);
    weather.bins = 12;
    weather.weibull_k = april[2];
    weather.roughness_length = Field::Even(0.01);
    weather.pe_index = Some(25.0);

    // Three covers of the same ground: all plowed and bare; every other quarter section
    // plowed, the rest prairie; and all prairie.
    let checker: Vec<f64> = (0..len)
        .map(|i| {
            let q = quarter[i] as usize;
            if (q / 24 + q % 24).is_multiple_of(2) {
                0.0
            } else {
                0.9
            }
        })
        .collect();
    let mut results = Vec::new();
    for (name, cover) in [
        ("all plowed", vec![0.0; len]),
        ("half plowed", checker.clone()),
        ("all prairie", vec![0.9; len]),
    ] {
        let mut surface = Surface::bare(&sand, &silt, &clay);
        surface.organic_matter = Field::Varied(&organic);
        surface.caco3 = Field::Varied(&carbonate);
        surface.cover = Field::Varied(&cover);
        surface.available = Some(Field::Varied(&mass));
        surface.erodibility_index = Some(Field::Varied(&index));
        let (mut loss, mut deposit) = (blank(&grid), blank(&grid));
        let balance = wind::step(
            &grid,
            &surface,
            &weather,
            &Options::default(),
            Outputs {
                loss: Some(&mut loss),
                deposit: Some(&mut deposit),
                ..Outputs::default()
            },
        )
        .unwrap();
        // The account holds on real mixed ground, and nothing is NaN or negative.
        assert!(
            balance.residual().abs() <= 1e-12 * balance.eroded,
            "{name}: residual {} of {}",
            balance.residual(),
            balance.eroded
        );
        assert_no_nan(&loss, "the loss");
        assert!(loss.iter().chain(&deposit).all(|&v| v >= 0.0));
        // No patch lost more than its topsoil and what was laid on it.
        for i in 0..len {
            assert!(loss[i] <= mass[i] + deposit[i] + 1e-9, "{name}: patch {i}");
        }
        let chepil = wind::step(
            &grid,
            &surface,
            &weather,
            &Options {
                law: Law::ChepilWeq,
                ..Options::default()
            },
            Outputs::default(),
        )
        .unwrap();
        let area = len as f64 * QUARTER_MILE * QUARTER_MILE;
        println!(
            "{name}: RWEQ took {:.2} kg/m2 in April, laid down {:.2}, {:.2} left the window; \
             Chepil's law took {:.2} kg/m2",
            balance.eroded / area,
            balance.deposited / area,
            balance.left / area,
            chepil.eroded / area
        );
        results.push((balance, chepil, loss, deposit));
    }
    let (plowed, half, prairie) = (&results[0], &results[1], &results[2]);
    // Bare ground blows and prairie hardly does.
    assert!(plowed.0.eroded > 50.0 * prairie.0.eroded && half.0.eroded > 50.0 * prairie.0.eroded);
    // The mixed ground has MORE soil taken from it than the all-plowed ground, and less
    // carried out of the window. RWEQ's wind fills within a field's first few hundred meters
    // and then takes no more, so a plain plowed from edge to edge loses soil at its upwind
    // edges and where the soil changes, while every plowed quarter behind grass starts from an
    // emptied wind and fills it again. (With a share of the soil going into suspension the
    // wind never quite fills, and the plowed plain loses soil all the way across: the model's
    // suspension-share matters as much as anything here.)
    assert!(half.0.eroded > plowed.0.eroded);
    assert!(plowed.0.left > half.0.left);
    // On the mixed ground the prairie quarters catch what the plowed ones send: soil is laid
    // down on grass, and far more of what was taken stays in the window than on bare ground.
    let caught: f64 = (0..len)
        .filter(|&i| checker[i] > 0.0)
        .map(|i| half.3[i])
        .sum();
    let on_plowed: f64 = (0..len)
        .filter(|&i| checker[i] == 0.0)
        .map(|i| half.3[i])
        .sum();
    assert!(
        caught > 5.0 * on_plowed,
        "{caught} on grass, {on_plowed} on fields"
    );
    assert!(half.0.deposited / half.0.eroded > 0.5);
    assert!(plowed.0.deposited / plowed.0.eroded < half.0.deposited / half.0.eroded);
    // The plowed quarters of the mixed ground lose at least as much as the same quarters when
    // everything is plowed: each starts from an emptier wind.
    let plowed_loss = |loss: &[f64]| -> f64 {
        (0..len)
            .filter(|&i| checker[i] == 0.0)
            .map(|i| loss[i])
            .sum()
    };
    assert!(plowed_loss(&half.2) >= plowed_loss(&plowed.2));
    // The two laws are within two orders of magnitude of each other on bare ground: they are
    // different equations fitted to different fields, and neither is the truth.
    let ratio = plowed.0.eroded / plowed.1.eroded;
    assert!(
        (0.01..100.0).contains(&ratio),
        "RWEQ over Chepil is {ratio}"
    );
    // Chepil's law has no transport: a quarter's loss doesn't depend on its neighbors.
    assert!(wind::weg_index("3").is_some());
}
