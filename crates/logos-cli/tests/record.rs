//! `logos record`: argument errors, a model the native engine can't
//! run, a recording of a model that draws in the middle of a procedure, and the rule that
//! recording never changes a run (same seed, same numbers and next random number, with and
//! without recording), on the native engine and on NetLogo. The NetLogo tests need NetLogo
//! 7.0.4 and the bridge jar (`LOGOS_BRIDGE_JAR`), and are ignored by default.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use logos_bridge_client::protocol::{RunOptions, RunStreams};
use serde_json::json;

fn logos(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_logos"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// A small model whose `go` draws a picture in the middle (`display`) and changes the view
/// again before the tick ends. Its view has every attribute NetLogo needs to open it.
const MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ total ]
to setup
  clear-all
  create-turtles 20 [ setxy random-xcor random-ycor set color red ]
  reset-ticks
end
to go
  ask turtles [ fd random-float 2 rt random 40 ]
  display
  ask patches [ set pcolor scale-color blue (count turtles-here) 0 3 ]
  set total sum [ xcor ] of turtles
  tick
end]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" fontSize="10" frameRate="30.0" showTickCounter="true" tickCounterLabel="ticks" updateMode="0" minPxcor="-9" maxPxcor="9" minPycor="-9" maxPycor="9" wrappingAllowedX="true" wrappingAllowedY="true"></view>
  </widgets>
  <info></info>
</model>"#;

fn small_model(dir: &Path) -> PathBuf {
    let path = dir.join("Small.nlogox");
    std::fs::write(&path, MODEL).unwrap();
    path
}

fn corpus(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/conformance-models/Sample Models")
        .join(name)
}

#[test]
fn bad_arguments_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let model = small_model(dir.path());
    let m = model.to_str().unwrap();
    let gif = dir.path().join("o.gif");
    let g = gif.to_str().unwrap();

    let (ok, _, e) = logos(&["record", m]);
    assert!(!ok && e.contains("usage"), "{e}");
    let (ok, _, e) = logos(&["record", m, g]);
    assert!(!ok && e.contains("--steps"), "{e}");
    let (ok, _, e) = logos(&["record", m, "out.png", "--steps", "3"]);
    assert!(!ok && e.contains(".gif or .mp4"), "{e}");
    let (ok, _, e) = logos(&["record", m, g, "--steps", "x"]);
    assert!(!ok && e.contains("--steps needs a number"), "{e}");
    let (ok, _, e) = logos(&["record", m, g, "--steps", "3", "--every", "often"]);
    assert!(!ok && e.contains("display or ticks=N"), "{e}");
    let (ok, _, e) = logos(&["record", m, g, "--steps", "3", "--scale", "2"]);
    assert!(!ok && e.contains("--scale"), "{e}");
    let (ok, _, e) = logos(&["record", m, g, "--steps", "3", "--set", "x"]);
    assert!(!ok && e.contains("VAR=VALUE"), "{e}");
    let (ok, _, e) = logos(&["record", m, g, "--steps", "3", "--engine", "java"]);
    assert!(!ok && e.contains("netlogo or native"), "{e}");
    let (ok, _, e) = logos(&["record", m, g, "--steps", "3", "--bogus"]);
    assert!(!ok && e.contains("unknown option"), "{e}");
    let (ok, _, e) = logos(&["record", "nope.nlogox", g, "--steps", "3"]);
    assert!(!ok && e.contains("isn't there"), "{e}");
    let (ok, _, e) = logos(&["record", m, "/no/such/folder/o.gif", "--steps", "3"]);
    assert!(!ok && e.contains("isn't there"), "{e}");
    assert!(!gif.exists());
    let (ok, out, _) = logos(&["record", "--help"]);
    assert!(ok && out.contains("--set show-wind?=true"), "{out}");
    let (_, out, _) = logos(&["help"]);
    assert!(out.contains("logos record MODEL"), "{out}");
}

#[test]
fn a_model_the_native_engine_cannot_run_is_refused_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Broken.nlogox");
    std::fs::write(
        &path,
        MODEL.replace("to go\n", "to go\n  this-is-not-a-primitive\n"),
    )
    .unwrap();
    let gif = dir.path().join("o.gif");
    let (ok, _, e) = logos(&[
        "record",
        path.to_str().unwrap(),
        gif.to_str().unwrap(),
        "--steps",
        "2",
    ]);
    assert!(
        !ok && e.contains("the native engine can't run this model")
            && e.contains("--engine netlogo"),
        "{e}"
    );
}

#[test]
fn records_a_gif_with_a_frame_for_each_display() {
    let dir = tempfile::tempdir().unwrap();
    let model = small_model(dir.path());
    let gif = dir.path().join("o.gif");
    let (ok, out, e) = logos(&[
        "record",
        model.to_str().unwrap(),
        gif.to_str().unwrap(),
        "--seed",
        "7",
        "--steps",
        "6",
        "--report",
        "ticks",
    ]);
    assert!(ok, "{e}");
    assert!(
        out.contains("ticks = ") && out.contains("recorded "),
        "{out}"
    );
    // Six `display`s and the final state.
    assert!(out.contains("(7 frames, 95x95"), "{out}");
    let bytes = std::fs::read(&gif).unwrap();
    assert!(bytes.starts_with(b"GIF89a"), "not a GIF");
}

#[test]
fn stops_at_a_condition() {
    let dir = tempfile::tempdir().unwrap();
    let model = small_model(dir.path());
    let gif = dir.path().join("o.gif");
    let (ok, out, e) = logos(&[
        "record",
        model.to_str().unwrap(),
        gif.to_str().unwrap(),
        "--seed",
        "7",
        "--until",
        "ticks >= 3",
    ]);
    assert!(ok, "{e}");
    assert!(out.contains("after 3 steps"), "{out}");
}

/// The values a run ends with, with or without a recording of it.
fn ended_with(model: &Path, steps: u64, reporters: &[&str], record: bool) -> Vec<String> {
    let bridge = logos_native_bridge::start().unwrap();
    let ws = bridge.open(model).unwrap().workspace;
    let t = Duration::from_secs(600);
    bridge.command(ws, "random-seed 4242").unwrap();
    let dir = tempfile::tempdir().unwrap();
    if record {
        let path = dir.path().join("eq.gif");
        bridge
            .call(
                "workspace.recordStart",
                json!({ "workspace": ws, "path": path.display().to_string() }),
                t,
            )
            .unwrap();
    }
    bridge.command(ws, "setup").unwrap();
    let run = bridge
        .run_with(
            ws,
            "go",
            Some(steps),
            &RunStreams::default(),
            &RunOptions::default(),
        )
        .unwrap();
    bridge.wait_run_finished(ws, run, t).unwrap();
    if record {
        let s = bridge
            .call("workspace.recordStop", json!({ "workspace": ws }), t)
            .unwrap();
        assert!(s["frames"].as_u64().unwrap() >= 1, "{s}");
        assert!(s["error"].is_null(), "{s}");
    }
    let mut all: Vec<&str> = reporters.to_vec();
    // Last, so that it also shows where the generator stands.
    all.push("random-float 1");
    bridge
        .observe(ws, &all)
        .unwrap()
        .values
        .into_iter()
        .map(|v| v.unwrap().to_json().to_string())
        .collect()
}

#[test]
fn recording_changes_nothing_in_a_run() {
    let dir = tempfile::tempdir().unwrap();
    let cases: Vec<(PathBuf, u64, Vec<&str>)> = vec![
        (
            small_model(dir.path()),
            30,
            vec!["total", "count turtles", "sum [ pcolor ] of patches"],
        ),
        (
            corpus("Biology/Wolf Sheep Predation.nlogox"),
            60,
            vec![
                "count sheep",
                "count wolves",
                "sum [ countdown ] of patches",
            ],
        ),
        (
            corpus("Social Science/Segregation.nlogox"),
            25,
            vec!["count turtles", "sum [ xcor ] of turtles"],
        ),
    ];
    for (model, steps, reporters) in cases {
        let off = ended_with(&model, steps, &reporters, false);
        let on = ended_with(&model, steps, &reporters, true);
        assert_eq!(off, on, "{}", model.display());
    }
}

/// The `name = value` lines a run on NetLogo ends with, not recorded: `setup` and `steps`
/// times `go` after `random-seed seed`, as `logos record` runs them.
fn netlogo_ended_with(model: &Path, seed: i64, steps: u64, reporters: &[&str]) -> Vec<String> {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = logos_bridge_client::find_bridge_jar().expect("the bridge jar");
    let bridge = logos_bridge_client::Bridge::spawn(&logos_bridge_client::BridgeConfig::new(
        home, "7.0.4", jar,
    ))
    .unwrap();
    let ws = bridge.open(model).unwrap().workspace;
    let t = Duration::from_secs(600);
    bridge.command(ws, &format!("random-seed {seed}")).unwrap();
    bridge.command(ws, "setup").unwrap();
    let run = bridge
        .run_with(
            ws,
            "go",
            Some(steps),
            &RunStreams::default(),
            &RunOptions::default(),
        )
        .unwrap();
    bridge.wait_run_finished(ws, run, t).unwrap();
    let seen = bridge.observe(ws, reporters).unwrap();
    let lines = reporters
        .iter()
        .zip(seen.values)
        .map(|(name, v)| format!("{name} = {}", v.unwrap().to_json()))
        .collect();
    let _ = bridge.shutdown();
    lines
}

/// The lines `logos record` printed for its `--report`s.
fn reported(out: &str) -> Vec<String> {
    out.lines()
        .filter(|l| l.contains(" = "))
        .map(str::to_owned)
        .collect()
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar (LOGOS_BRIDGE_JAR)"]
fn records_a_netlogo_run_without_changing_it() {
    let dir = tempfile::tempdir().unwrap();
    let cases: Vec<(PathBuf, u64, Vec<&str>, &str)> = vec![
        (
            small_model(dir.path()),
            6,
            vec![
                "ticks",
                "total",
                "sum [ pcolor ] of patches",
                "random-float 1",
            ],
            // Six `display`s and the final state.
            "(7 frames, 95x95",
        ),
        (
            corpus("Biology/Wolf Sheep Predation.nlogox"),
            40,
            vec!["count sheep", "count wolves", "random-float 1"],
            // No `display`: only the final state.
            "(1 frames, ",
        ),
    ];
    for (model, steps, reporters, frames) in cases {
        let gif = dir.path().join("netlogo.gif");
        let mut args = vec![
            "record".to_owned(),
            model.display().to_string(),
            gif.display().to_string(),
            "--engine".into(),
            "netlogo".into(),
            "--seed".into(),
            "7".into(),
            "--steps".into(),
            steps.to_string(),
        ];
        for r in &reporters {
            args.extend(["--report".to_owned(), (*r).to_owned()]);
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let (ok, out, e) = logos(&args);
        assert!(ok, "{e}");
        assert!(out.contains(frames), "{out}");
        assert!(
            std::fs::read(&gif).unwrap().starts_with(b"GIF89a"),
            "not a GIF"
        );
        assert_eq!(
            reported(&out),
            netlogo_ended_with(&model, 7, steps, &reporters),
            "{}",
            model.display()
        );
    }
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar (LOGOS_BRIDGE_JAR)"]
fn records_a_netlogo_run_to_an_mp4_every_few_ticks_until_a_condition() {
    let dir = tempfile::tempdir().unwrap();
    let model = small_model(dir.path());
    let mp4 = dir.path().join("o.mp4");
    let (ok, out, e) = logos(&[
        "record",
        model.to_str().unwrap(),
        mp4.to_str().unwrap(),
        "--engine",
        "netlogo",
        "--seed",
        "7",
        "--until",
        "ticks >= 4",
        "--every",
        "ticks=2",
        "--max-frames",
        "3",
    ]);
    assert!(ok, "{e}");
    assert!(out.contains("after 4 steps"), "{out}");
    // Four `display`s, two more every other tick and the final state, cut at three.
    assert!(
        out.contains("(3 frames, ") && out.contains("truncated: frameCap"),
        "{out}"
    );
    assert!(mp4.is_file());
}
