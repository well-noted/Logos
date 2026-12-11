//! `logos analyze`: the analysis capabilities from the command line.

use std::io::Write;
use std::process::{Command, Stdio};

fn logos(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_logos"))
        .args(args)
        .output()
        .unwrap()
}

fn json(out: &std::process::Output) -> serde_json::Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn an_analysis_prints_its_result_as_json() {
    let out = logos(&[
        "analyze",
        "inequality",
        "--json",
        r#"{"values": [1, 3, 2, 6], "groups": [0, 0, 1, 1]}"#,
    ]);
    let r = json(&out);
    assert!((r["theil"].as_f64().unwrap() - 0.187445).abs() < 1e-6);
    assert!((r["decomposition"]["between"].as_f64().unwrap() - 0.056633).abs() < 1e-6);
}

#[test]
fn the_name_may_be_written_with_a_dash_or_its_capability_name() {
    let p = r#"{"ranges": [[0, 10], [2, 6]], "bins": [[0, 5], [5, 10]]}"#;
    for name in ["aoristic", "analysis.aoristic"] {
        assert_eq!(
            json(&logos(&["analyze", name, "--json", p]))["sums"],
            serde_json::json!([1.25, 0.75])
        );
    }
    let p = r#"{"width": 3, "height": 3, "values": [0, 1, 2, 3, 4, 5, 6, 7, 8]}"#;
    let r = json(&logos(&["analyze", "morans-i", "--json", p]));
    assert!((r["i"].as_f64().unwrap() - 0.5).abs() < 1e-12);
}

#[test]
fn parameters_come_from_a_file_or_standard_input() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("p.json");
    std::fs::write(&file, r#"{"assemblages": [[10, 0], [0, 10]]}"#).unwrap();
    let r = json(&logos(&[
        "analyze",
        "brainerd_robinson",
        "--file",
        file.to_str().unwrap(),
    ]));
    assert_eq!(r["matrix"][0][1], 0.0);

    let mut child = Command::new(env!("CARGO_BIN_EXE_logos"))
        .args(["analyze", "brainerd_robinson", "--file", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(br#"{"assemblages": [[1, 1], [1, 1]]}"#)
        .unwrap();
    let r = json(&child.wait_with_output().unwrap());
    assert_eq!(r["matrix"][0][1], 200.0);
}

#[test]
fn a_bad_call_fails_with_a_message() {
    let out = logos(&["analyze", "inequality", "--json", r#"{"values": [0, 0]}"#]);
    assert!(!out.status.success());
    assert!(!String::from_utf8_lossy(&out.stderr).trim().is_empty());
    let out = logos(&["analyze", "nonsense", "--json", "{}"]);
    assert!(!out.status.success());
    let out = logos(&["analyze", "inequality"]);
    assert!(!out.status.success());
}

#[test]
fn list_names_every_analysis_and_help_mentions_the_command() {
    let out = logos(&["analyze", "--list"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    for name in [
        "morans_i",
        "ripley",
        "inequality",
        "aoristic",
        "power_spectrum",
        "dfa",
        "brainerd_robinson",
        "brainerd_robinson_network",
        "sum_calibration",
        "paired_comparison",
    ] {
        assert!(text.contains(name), "{name} missing from {text}");
    }
    let help = String::from_utf8_lossy(&logos(&["help"]).stdout).into_owned();
    assert!(help.contains("logos analyze"), "{help}");
}
