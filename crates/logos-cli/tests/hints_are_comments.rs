//! The `; @view3d*` lines the Legend and labels panel writes (and the ones a model ships) are comments: a model gives the same
//! numbers with them and without them. This runs a model's world twice on the native engine, as it is and with every such line taken
//! out of the model file, and compares every patch grid (which the model's variables hold after setup and some steps). The lines
//! being comments, NetLogo reads the file the same way (it keeps them as comments), which a hand check in NetLogo 7.0.4 can confirm.
//! It is done for S'edav Va'aki's world, and for the Dust Bowl farm model of Morton County, which draws random numbers (so both runs
//! are given the same seed) and has its own reporters for the view to read.

use std::path::{Path, PathBuf};
use std::process::Command;

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (p, q) = (e.path(), to.join(e.file_name()));
        if p.is_dir() {
            // The recording and any export are not part of the model's numbers.
            if e.file_name() == "reference" || e.file_name() == "target" {
                continue;
            }
            copy_dir(&p, &q);
        } else {
            std::fs::copy(&p, &q).unwrap();
        }
    }
}

fn without_view_hints(text: &str) -> String {
    text.split_inclusive('\n')
        .filter(|line| {
            let t = line.trim_start();
            !(t.starts_with(';')
                && t.trim_start_matches(';')
                    .trim_start()
                    .starts_with("@logos:view3d"))
        })
        .collect()
}

fn export(model: &Path, out: &Path, steps: u32, vars: &str, seed: Option<i64>) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_logos"));
    cmd.args(["landscape", "export"]).arg(model).arg(out).args([
        "--steps",
        &steps.to_string(),
        "--vars",
        vars,
    ]);
    if let Some(seed) = seed {
        cmd.args(["--seed", &seed.to_string()]);
    }
    let run = cmd.output().expect("the logos program runs");
    assert!(
        run.status.success(),
        "the export failed: {}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
}

/// Runs `example`'s model (`model_file`) with its hint lines and without them, and compares the grids the second run wrote.
fn same_with_and_without_hints(
    example: &str,
    model_file: Option<&str>,
    steps: u32,
    vars: &str,
    seed: Option<i64>,
    least_grids: usize,
) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let src = root.join("examples").join(example);
    if !src.is_dir() {
        eprintln!("skipped: examples/{example} is not in this tree");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let with = tmp.path().join("with");
    let without = tmp.path().join("without");
    copy_dir(&src, &with);
    copy_dir(&src, &without);
    // Take every hint line out of the model file (and of its code source, which the build reads).
    let mut taken = 0;
    for dir in [&without, &without.join("src")] {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            let ext = p.extension().map(|x| x.to_string_lossy().into_owned());
            if p.is_file() && matches!(ext.as_deref(), Some("nlogox") | Some("nls")) {
                let text = std::fs::read_to_string(&p).unwrap();
                let bare = without_view_hints(&text);
                if bare != text {
                    taken += 1;
                }
                std::fs::write(&p, bare).unwrap();
            }
        }
    }
    assert!(taken > 0, "the model has hint lines to take out");
    let nlogox = |dir: &Path| match model_file {
        Some(name) => dir.join(name),
        None => std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|x| x == "nlogox"))
            .unwrap(),
    };
    assert!(
        !std::fs::read_to_string(nlogox(&without))
            .unwrap()
            .contains("@logos:view3d")
    );
    assert!(
        std::fs::read_to_string(nlogox(&with))
            .unwrap()
            .contains("@logos:view3d")
    );
    let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
    export(&nlogox(&with), &a, steps, vars, seed);
    export(&nlogox(&without), &b, steps, vars, seed);
    // The grids the model without hints has (the ones asked for by name): the model with hints has those and may have more (the
    // river's band, which only a hint names), and every one they share is the same.
    let mut grids: Vec<_> = std::fs::read_dir(b.join("grids"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .filter(|n| n.to_string_lossy().ends_with(".asc"))
        .collect();
    grids.sort();
    assert!(
        grids.len() >= least_grids,
        "the grids were written: {grids:?}"
    );
    for g in grids {
        assert_eq!(
            std::fs::read_to_string(a.join("grids").join(&g)).unwrap(),
            std::fs::read_to_string(b.join("grids").join(&g)).unwrap(),
            "{} differs with and without the hint lines",
            g.to_string_lossy()
        );
    }
}

#[test]
fn a_model_gives_the_same_numbers_with_and_without_its_view_hints() {
    same_with_and_without_hints(
        "sedav-vaaki-world",
        None,
        2,
        "elevation,accum,canal,canal-order,canal-flow,land-cover,reach,need,water",
        None,
        6,
    );
}

#[test]
fn the_dust_bowl_gives_the_same_numbers_with_and_without_its_view_hints() {
    // Two years of the 1930s: farms plow and retire fields, storms blow, soil moves. The same seed in both runs.
    same_with_and_without_hints(
        "dustbowl-real-place",
        Some("Dust-Bowl-real-place-native.nlogox"),
        24,
        "elevation,topsoil,soil-moisture,cover,drift,lost,land-kind",
        Some(1935),
        7,
    );
}
