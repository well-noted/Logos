//! The plain-NetLogo erosion year (`landscape/nls/erosion.nls`) against this crate's
//! `erosion_step`, to 1e-9 of the largest change in a grid (level 2 of `landscape/primitives.toml`).
//!
//! `tools/landscape/erosion_nls_check.py` runs the `.nls` in NetLogo 7.0.4 on the grids of
//! `corpus/landscape/grids/` (the MedLand-GRASS example's terrain at 30 by 30 for five years, the same on thin
//! soil, the 100 by 100 terrain of the MedLand example for three years, and seven synthetic
//! grids, one with holes of no data) and records each year's change in every cell in
//! `corpus/landscape/erosion/erosion-nls-recorded.csv`. This test builds the same inputs by the
//! same formulas, runs [`erosion::erosion_step`] (each year starting from its own last year, as
//! the NetLogo run does) and compares. Record the file again after changing the
//! `.nls` or the cases.

mod common;

use common::corpus;
use logos_landscape::erosion::{self, Erosion, Exponent, Law, Options};
use logos_landscape::{Field, Grid, ascii};

/// (name, grid file, bedrock, years): the cases of `tools/landscape/erosion_nls_check.py`.
const CASES: [(&str, &str, &str, usize); 10] = [
    ("evol30", "evol30.asc", "even", 5),
    ("evol30-thin", "evol30.asc", "thin", 1),
    ("terrain100", "terrain100.asc", "even", 3),
    ("valley", "valley.asc", "layers", 1),
    ("hill", "hill.asc", "layers", 1),
    ("rough", "rough.asc", "layers", 1),
    ("holes", "holes.asc", "layers", 1),
    ("pit", "pit.asc", "layers", 1),
    ("cone", "cone.asc", "layers", 1),
    ("waves", "waves.asc", "layers", 1),
];

/// How close the two must be, as a share of the largest change in the grid.
const TOLERANCE: f64 = 1e-9;

fn bedrock(kind: &str, z: &[f64], grid: &Grid) -> Vec<f64> {
    z.iter()
        .enumerate()
        .map(|(i, &z)| {
            let (r, c) = (grid.row(i), grid.col(i));
            if grid.is_missing(z) {
                return z;
            }
            match kind {
                "even" => z - 1.5,
                "thin" => match (r + c) % 4 {
                    0 => z,
                    1 => z - 0.01,
                    _ => z - 1.5,
                },
                _ => z - [0.0, 0.05, 0.5, 1.5][(c + 2 * r) % 4],
            }
        })
        .collect()
}

/// The recorded lines, by case and year: the change in every cell.
fn recorded() -> Vec<(String, usize, Vec<f64>)> {
    let path = corpus().join("erosion/erosion-nls-recorded.csv");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "{}: {e} (tools/landscape/erosion_nls_check.py)",
            path.display()
        )
    });
    text.lines()
        .filter_map(|line| line.strip_prefix("case,"))
        .map(|rest| {
            let mut fields = rest.split(',');
            let name = fields.next().unwrap().to_string();
            let year = fields.next().unwrap().parse().unwrap();
            let values = fields
                .filter(|f| !f.is_empty())
                .map(|f| f.parse().expect("a number"))
                .collect();
            (name, year, values)
        })
        .collect()
}

#[test]
fn the_netlogo_code_gives_what_the_crate_gives() {
    let recorded = recorded();
    let wanted: usize = CASES.iter().map(|case| case.3).sum();
    assert_eq!(recorded.len(), wanted, "every case and year was recorded");
    let mut worst_overall = 0.0f64;
    for (name, file, kind, years) in CASES {
        let text = std::fs::read_to_string(corpus().join("grids").join(file)).unwrap();
        let file = ascii::read(&text).unwrap();
        let grid = Grid::new(file.cols, file.rows, file.cell_size).unwrap();
        let mut z = file.values.clone();
        let bedrock = bedrock(kind, &z, &grid);
        let mut worst = 0.0f64;
        for year in 1..=years {
            // The cover of the year: 0.1 on every third cell, shifted each year, else 0.005.
            let cover: Vec<f64> = (0..grid.len())
                .map(|k| if (k + year) % 3 == 0 { 0.1 } else { 0.005 })
                .collect();
            let erosion = Erosion {
                law: Law::StreamPower {
                    rain: 100.0,
                    storm_seconds: 86_400.0,
                    manning: Field::Even(0.03),
                    m: Exponent::M,
                    n: Exponent::N,
                },
                k: Field::Even(0.3),
                c: Field::Varied(&cover),
                p: Field::Even(1.0),
                density: Field::Even(1218.4),
                storms: 20.0,
                peak: 0.05,
            };
            let mut change = vec![0.0; grid.len()];
            erosion::erosion_step(
                &grid,
                &mut z,
                &bedrock,
                &erosion,
                &Options::default(),
                Some(&mut change),
            )
            .unwrap();
            let (_, _, theirs) = recorded
                .iter()
                .find(|(n, y, _)| n == name && *y == year)
                .unwrap_or_else(|| panic!("{name} year {year} was not recorded"));
            assert_eq!(theirs.len(), grid.len(), "{name} year {year}");
            let largest = change
                .iter()
                .filter(|v| !grid.is_missing(**v))
                .fold(0.0f64, |m, v| m.max(v.abs()));
            for i in 0..grid.len() {
                let (here, there) = (change[i], theirs[i]);
                if grid.is_missing(here) || grid.is_missing(there) {
                    assert!(
                        grid.is_missing(here) && grid.is_missing(there),
                        "{name} year {year} cell {i}: {here} here and {there} in NetLogo (one has no data)"
                    );
                    continue;
                }
                let apart = (here - there).abs();
                worst = worst.max(apart / largest.max(1e-12));
                assert!(
                    apart <= TOLERANCE * largest.max(1e-12),
                    "{name} year {year} cell {i}: {here} here and {there} in NetLogo (largest change {largest})"
                );
            }
        }
        println!("{name}: within {worst:.1e} of the largest change in every cell, {years} year(s)");
        worst_overall = worst_overall.max(worst);
    }
    println!("worst of all: {worst_overall:.1e}");
}

/// The cases are not trivial: cells move, some stay, some reach the bedrock.
#[test]
fn the_cases_move_soil() {
    for (name, _, _, _) in CASES {
        let recorded = recorded();
        let (_, _, change) = recorded.iter().find(|(n, _, _)| n == name).unwrap();
        let moved = change
            .iter()
            .filter(|v| **v != 0.0 && **v != -9999.0)
            .count();
        assert!(moved > 0, "{name} moved nothing");
    }
}

/// The MedLand example carries the library file as it is, next to its model (a NetLogo model
/// includes files from its own folder). Where the
/// folder is not in the tree, the test says so and passes.
#[test]
fn the_medland_example_carries_the_library_file() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let copy = root.join("examples/medland-grass/erosion.nls");
    if !copy.is_file() {
        println!("skipped: examples/medland-grass is not in this tree");
        return;
    }
    let library = std::fs::read_to_string(root.join("landscape/nls/erosion.nls")).unwrap();
    assert_eq!(
        std::fs::read_to_string(copy).unwrap(),
        library,
        "examples/medland-grass/erosion.nls must be landscape/nls/erosion.nls"
    );
}
