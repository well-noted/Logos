//! `logos compare-engines`: on Fire it passes; with `random-float` changed on
//! purpose in the program its tests build (the native engine's `test-hooks` feature, turned on
//! by `LOGOS_TEST_SKEW_RANDOM_FLOAT`) it fails, with a non-zero exit code.

use std::path::{Path, PathBuf};
use std::process::Command;

fn logos(args: &[&str], skew: bool) -> (bool, String, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_logos"));
    c.args(args);
    if skew {
        c.env("LOGOS_TEST_SKEW_RANDOM_FLOAT", "1");
    } else {
        c.env_remove("LOGOS_TEST_SKEW_RANDOM_FLOAT");
    }
    let out = c.output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// The corpus's Fire with an experiment that runs to the model's own `stop`.
fn fire(dir: &Path) -> PathBuf {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/conformance-models/Sample Models/Earth Science/Fire.nlogox");
    let text = std::fs::read_to_string(corpus).expect("the corpus's Fire");
    let experiment = "<experiments><experiment name=\"burn\" repetitions=\"1\" \
        sequentialRunOrder=\"true\" runMetricsEveryStep=\"false\"><setup>setup</setup><go>go</go>\
        <metrics><metric>burned-trees</metric><metric>initial-trees</metric></metrics>\
        </experiment></experiments>\n</model>";
    let path = dir.join("Fire.nlogox");
    std::fs::write(&path, text.replace("</model>", experiment)).unwrap();
    path
}

#[test]
fn bad_arguments_are_refused() {
    let (ok, _, stderr) = logos(&["compare-engines", "Fire.nlogox"], false);
    assert!(
        !ok && stderr.contains("needs MODEL and EXPERIMENT"),
        "{stderr}"
    );
    let (ok, _, stderr) = logos(&["compare-engines", "m.nlogox", "e", "--seeds", "2"], false);
    assert!(!ok && stderr.contains("at least 5"), "{stderr}");
    let (ok, stdout, _) = logos(&["help"], false);
    assert!(
        ok && stdout.contains("logos compare-engines MODEL EXPERIMENT"),
        "{stdout}"
    );
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn compare_engines_passes_on_fire_and_fails_with_a_changed_primitive() {
    let dir = tempfile::tempdir().unwrap();
    let model = fire(dir.path());
    let report = dir.path().join("report.json");
    let args = [
        "compare-engines",
        model.to_str().unwrap(),
        "burn",
        "--seeds",
        "20",
        "--report",
        report.to_str().unwrap(),
    ];
    let (ok, stdout, stderr) = logos(&args, false);
    println!("{stdout}");
    assert!(ok, "{stdout}\n{stderr}");
    assert!(stdout.contains("The engines agree"), "{stdout}");
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    assert_eq!(json["same"], true);
    assert_eq!(json["seeds"].as_array().unwrap().len(), 20);

    let (ok, stdout, stderr) = logos(&args, true);
    println!("{stdout}");
    assert!(!ok, "the changed engine passed: {stdout}");
    assert!(stdout.contains("The engines differ"), "{stdout}");
    assert!(
        stderr.contains("differ between NetLogo and the native engine"),
        "{stderr}"
    );
}
