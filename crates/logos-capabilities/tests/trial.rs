//! `model.try_run`: setup, go and each other button in a world of the trial's own, with the
//! step that failed and NetLogo's message, and the monitors read at the end.

use logos_capabilities::{Actor, Channel, DiskHost, Layer, Permissions};
use serde_json::{Value, json};

mod common;
use common::*;

fn model(code: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" minPxcor="-5" maxPxcor="5" minPycor="-5" maxPycor="5" wrappingAllowedX="true" wrappingAllowedY="true"></view>
    <button x="0" y="110" height="40" disableUntilTicks="false" forever="false" kind="Observer" width="90">setup</button>
    <button x="100" y="110" height="40" disableUntilTicks="false" forever="true" kind="Observer" width="90">go</button>
    <button x="200" y="110" height="40" disableUntilTicks="false" forever="false" kind="Observer" width="90" display="Storm">storm</button>
    <monitor x="0" precision="17" y="160" height="60" fontSize="11" width="100">count farms</monitor>
    <monitor x="100" precision="17" y="160" height="60" fontSize="11" width="100">broke?</monitor>
  </widgets>
  <info></info>
</model>"#
    )
}

const CODE: &str = "breed [ farms farm ]\nfarms-own [ debt ]\npatches-own [ topsoil ]\n\
to setup\n  clear-all\n  ask patches [ set topsoil 1 ]\n  create-farms 3 [ set debt 0 ]\n  reset-ticks\nend\n\
to go\n  ask farms [ set debt debt + 1 ]\n  tick\n  if ticks >= 5 [ stop ]\nend\n\
to storm\n  ask patches [ set topsoil topsoil / (count farms - 3) ]\nend\n\
to-report broke?\n  report debt > 2\nend\n";

fn try_run(dir: &std::path::Path, params: Value) -> Value {
    let layer = Layer::new(Box::new(DiskHost::new(Box::new(Env))));
    let s = layer.open_session(
        Actor::Client("test".into()),
        Channel::Api,
        Some(dir.to_path_buf()),
    );
    // Runs ask first unless the user lets them run freely.
    layer.set_permissions(
        s,
        Permissions {
            run_freely: true,
            ..Permissions::default()
        },
    );
    call(&layer, s, "model.try_run", params)
}

#[test]
fn each_step_says_whether_it_ran_and_what_failed() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("m.nlogox"), model(CODE)).unwrap();
    let t = try_run(
        dir.path(),
        json!({ "model": "m.nlogox", "reporters": ["sum [ debt ] of farms"] }),
    );
    assert_eq!(t["ran"], false, "{t:#}");
    let steps = t["steps"].as_array().unwrap();
    let names: Vec<&str> = steps.iter().map(|s| s["step"].as_str().unwrap()).collect();
    assert_eq!(names, ["setup", "go", "button Storm"], "{t:#}");
    assert_eq!(steps[0].get("error"), None);
    // Go stops itself at tick 5, before its 10 times.
    assert_eq!(steps[1]["iterations"], 5);
    assert_eq!(steps[1]["stopped"], true);
    assert_eq!(steps[1]["ticks"], 5.0);
    // The Storm button divides by zero.
    let storm = steps[2]["error"].as_str().unwrap();
    assert!(storm.to_lowercase().contains("division by zero"), "{storm}");
    // A monitor of a farm reporter fails as the observer runs it; the others report.
    let reported = t["reported"].as_array().unwrap();
    assert_eq!(reported[0]["reporter"], "count farms");
    assert_eq!(reported[0]["value"], "3");
    assert!(reported[1]["error"].is_string(), "{t:#}");
    assert_eq!(reported[2]["value"], "15");
    // The model's file is unchanged and nothing else was written.
    let files: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
    assert_eq!(files.len(), 1);
}

#[test]
fn code_that_does_not_compile_fails_to_build() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("m.nlogox"),
        model("to setup\n  clear-all\n  fd foo\nend\n"),
    )
    .unwrap();
    let t = try_run(dir.path(), json!({ "model": "m.nlogox", "go": 3 }));
    assert_eq!(t["ran"], false);
    assert_eq!(t["steps"][0]["step"], "build", "{t:#}");
    assert!(t["steps"][0]["error"].is_string());
}
