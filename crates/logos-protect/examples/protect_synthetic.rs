//! A worked example on synthetic data (`examples/synthetic`: invented points and people).
//!
//! `cargo run -p logos-protect --example protect_synthetic` makes two derivatives of
//! `sites.csv` in a temporary folder and prints them:
//!
//! 1. `sites.dictionary.toml`: labels pseudonymized, x/y coarsened to the centre of their
//!    10 km cell, the surveyor dropped; one row per point, class `public`.
//! 2. `sites-by-cell.dictionary.toml`: one row per 10 km cell with the summed sherds and a
//!    count, the cell with only 2 points suppressed (counted in the derived dictionary).
//!
//! The pseudonym key is made in the temporary folder, so each run gives other pseudonyms;
//! in a project it is `data/private/pseudonym.key` and stays the same.

use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/synthetic");
    let work = tempfile::tempdir()?;
    let key = work.path().join("data/private/pseudonym.key");
    for (dictionary, out) in [
        ("sites.dictionary.toml", "points"),
        ("sites-by-cell.dictionary.toml", "cells"),
    ] {
        let out_dir = work.path().join(out);
        let written = logos_protect::protect_file(
            &here.join("sites.csv"),
            &here.join(dictionary),
            &out_dir,
            Some(&key),
            "2026-12-01",
        )?;
        println!("== {dictionary} -> {}", written.data.display());
        print!("{}", std::fs::read_to_string(&written.data)?);
        println!("-- {}", written.dictionary.display());
        print!("{}", std::fs::read_to_string(&written.dictionary)?);
        println!();
    }
    Ok(())
}
