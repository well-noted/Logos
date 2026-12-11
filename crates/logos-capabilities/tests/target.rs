//! `model.check_target`: a model checked against the result it should
//! reproduce, reporting a match or the first difference rather than only that it runs.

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
  </widgets>
  <info></info>
</model>"#
    )
}

/// Deterministic: three farms whose debt grows by one a step, until step 5.
const CODE: &str = "breed [ farms farm ]\nfarms-own [ debt ]\n\
to setup\n  clear-all\n  create-farms 3 [ set debt 0 ]\n  reset-ticks\nend\n\
to go\n  ask farms [ set debt debt + 1 ]\n  tick\n  if ticks >= 5 [ stop ]\nend\n\
to-report state\n  report ifelse-value sum [ debt ] of farms > 6 [ \"indebted\" ] [ \"solvent\" ]\nend\n";

fn layer(dir: &std::path::Path, run_freely: bool) -> (Layer, u64) {
    std::fs::write(dir.join("m.nlogox"), model(CODE)).unwrap();
    let layer = Layer::new(Box::new(DiskHost::new(Box::new(Env))));
    let s = layer.open_session(Actor::Assistant, Channel::App, Some(dir.to_path_buf()));
    layer.set_permissions(
        s,
        Permissions {
            run_freely,
            ..Permissions::default()
        },
    );
    (layer, s)
}

fn check(mut params: Value) -> Value {
    let dir = tempfile::tempdir().unwrap();
    let (layer, s) = layer(dir.path(), true);
    params["model"] = json!("m.nlogox");
    let r = call(&layer, s, "model.check_target", params);
    // The model's file is unchanged and nothing else was written.
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    r
}

#[test]
fn a_model_that_reproduces_the_target_matches() {
    let r = check(json!({
        "target": "Debt table: total debt 3, 6 and 9 after steps 1 to 3; indebted from step 3",
        "checks": [
            { "reporter": "sum [ debt ] of farms", "at": [0, 1, 2, 3], "expect": [0, 3, 6, 9] },
            { "reporter": "state", "at": [2, 3], "expect": ["solvent", "indebted"] },
            { "reporter": "mean [ debt ] of farms", "at": [1, 2, 3, 4], "trend": "rising", "min": 0, "max": 4 },
            { "reporter": "count farms", "at": [0, 5], "expect": [3], "trend": "steady" }
        ]
    }));
    assert_eq!(r["matched"], true, "{r:#}");
    assert_eq!(r["stepsRun"], 5);
    assert_eq!(r["checks"][1]["got"], json!(["solvent", "indebted"]));
    assert!(
        r["summary"]
            .as_str()
            .unwrap()
            .starts_with("Matches the target: all 4 checks pass"),
        "{r:#}"
    );
}

#[test]
fn a_difference_is_reported_with_the_values() {
    let r = check(json!({
        "target": "Figure 3: total debt 10 after step 3",
        "checks": [
            { "reporter": "sum [ debt ] of farms", "at": [3], "expect": [10], "tolerance": 0.5 },
            { "reporter": "mean [ debt ] of farms", "at": [1, 2, 3], "trend": "falling" }
        ]
    }));
    assert_eq!(r["matched"], false, "{r:#}");
    assert_eq!(
        r["checks"][0]["difference"],
        "sum [ debt ] of farms at step 3 is 9, the target says 10"
    );
    assert_eq!(r["checks"][0]["expected"], "10 (within 0.5)");
    assert!(
        r["checks"][1]["difference"]
            .as_str()
            .unwrap()
            .contains("isn't falling over steps [1, 2, 3]: 1, 2, 3"),
        "{r:#}"
    );
    assert_eq!(
        r["summary"],
        "Doesn't match the target (Figure 3: total debt 10 after step 3): sum [ debt ] of farms at step 3 is 9, the target says 10 (2 of 2 checks differ)"
    );
}

#[test]
fn a_step_the_model_never_reaches_is_a_difference() {
    let r = check(json!({
        "target": "Debt keeps growing to step 8",
        "checks": [ { "reporter": "sum [ debt ] of farms", "at": [8], "expect": [24] } ]
    }));
    assert_eq!(r["matched"], false);
    assert_eq!(r["stopped"], true);
    assert_eq!(
        r["checks"][0]["difference"],
        "sum [ debt ] of farms at step 8 wasn't read: the model stopped after 5 steps"
    );
}

#[test]
fn a_check_with_nothing_to_compare_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (layer, s) = layer(dir.path(), true);
    let e = layer
        .call(
            s,
            "model.check_target",
            json!({ "target": "t", "model": "m.nlogox", "checks": [ { "reporter": "count farms", "at": [1] } ] }),
        )
        .unwrap_err();
    assert!(e.message.contains("nothing to compare"), "{e:?}");
}

/// A check is a run: it goes ahead when the chat runs freely and asks first when it doesn't.
#[test]
fn the_check_is_a_run() {
    let dir = tempfile::tempdir().unwrap();
    let (layer, _) = layer(dir.path(), false);
    let info = layer
        .table()
        .into_iter()
        .find(|i| i.name == "model.check_target")
        .unwrap();
    assert_eq!(info.categories, [logos_capabilities::Category::Run]);
}
