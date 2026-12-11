//! The usual year of S'edav Va'aki (examples/sedav-vaaki-world/reference/usual-year) ships as fingerprints, not as a recording: the
//! model reads restricted data (its feature labels and the site window's relief, "local reading only"), so the recording's grids
//! cannot ship. `fingerprints.json` holds the model's hash, the settings, the derived counts and the SHA-256 of
//! each grid. Where the data is present, this test runs `logos landscape fingerprint ... --set river-flow=8` and compares it with
//! the shipped text, so a stale "usual year" still fails; where the data is absent it says so and skips. It also checks that no
//! recording or grid is shipped beside the fingerprints.

use std::path::{Path, PathBuf};
use std::process::Command;

fn text_of(p: &Path) -> String {
    std::fs::read_to_string(p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        .replace("\r\n", "\n")
}

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .flatten()
    {
        let p = e.path();
        if p.is_dir() {
            files_under(&p, out);
        } else {
            out.push(p);
        }
    }
}

#[test]
fn no_recording_or_grid_of_the_restricted_world_is_shipped() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let shipped = root.join("examples/sedav-vaaki-world/reference/usual-year");
    if !shipped.is_dir() {
        eprintln!("skipped: examples/sedav-vaaki-world is not in this tree");
        return;
    }
    let mut files = Vec::new();
    files_under(&shipped, &mut files);
    for f in &files {
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            name == "fingerprints.json" || name.ends_with(".dictionary.toml"),
            "{} is shipped beside the fingerprints: a recording or grid carries the restricted labels and relief and does not ship",
            f.display()
        );
    }
    assert!(
        shipped.join("fingerprints.json").is_file(),
        "fingerprints.json is missing"
    );
}

#[test]
fn the_usual_year_fingerprints_are_current() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let model = root.join("examples/sedav-vaaki-world");
    let shipped = model.join("reference/usual-year/fingerprints.json");
    // The restricted inputs: absent here means the fingerprints cannot be checked on this machine.
    for needed in ["data/relief/elevation.asc", "data/feature-labels.csv"] {
        if !model.join(needed).is_file() {
            eprintln!(
                "skipped: {needed} (restricted S'edav data, local reading only) is not in this tree, so the usual-year fingerprints cannot be replayed here"
            );
            return;
        }
    }
    let run = Command::new(env!("CARGO_BIN_EXE_logos"))
        .args(["landscape", "fingerprint"])
        .arg(&model)
        .args(["--steps", "1", "--set", "river-flow=8"])
        .output()
        .expect("the logos program runs");
    assert!(
        run.status.success(),
        "the fingerprint run failed: {}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let made = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert_eq!(
        made,
        text_of(&shipped),
        "fingerprints.json differs from a fresh run (the model, its data or its settings changed); make it again with: logos landscape fingerprint examples/sedav-vaaki-world --steps 1 --set river-flow=8 --out examples/sedav-vaaki-world/reference/usual-year/fingerprints.json"
    );
}
