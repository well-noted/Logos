//! The observer's perspective (`watch`, `follow`, `ride`, `reset-perspective` and `subject`)
//! on the native engine against NetLogo 7.0.4: what `subject` reports after the subject dies,
//! after `clear-all` and `clear-turtles`, and what errors `follow` and `ride` give. NetLogo's
//! answers are in `tests/data/perspective.json` and the native engine's must be the same. How
//! the view looks under each perspective is compared in `tests/view.rs`.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test --release -p logos-native-bridge --test perspective -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// A case: its name, the commands, and the reporters observed afterwards.
type Case = (&'static str, &'static str, &'static [&'static str]);

const SUBJECT: &str = "(word subject)";

pub const CASES: &[Case] = &[
    ("none", "crt 2", &[SUBJECT]),
    ("follow", "crt 2 follow turtle 1", &[SUBJECT]),
    ("ride", "crt 2 ride turtle 1", &[SUBJECT]),
    ("watch-patch", "watch patch 1 2", &[SUBJECT]),
    (
        "watch-link",
        "crt 2 ask turtle 0 [ create-link-with turtle 1 ] watch link 0 1",
        &[SUBJECT],
    ),
    ("follow-me", "crt 2 ask turtle 0 [ follow-me ]", &[SUBJECT]),
    ("ride-me", "crt 2 ask turtle 1 [ ride-me ]", &[SUBJECT]),
    ("watch-me", "ask patch 0 1 [ watch-me ]", &[SUBJECT]),
    (
        "reset",
        "crt 2 watch turtle 0 reset-perspective",
        &[SUBJECT],
    ),
    (
        "follow-died",
        "crt 2 follow turtle 1 ask turtle 1 [ die ]",
        &[SUBJECT],
    ),
    (
        "watch-link-died",
        "crt 2 ask turtle 0 [ create-link-with turtle 1 ] watch link 0 1 ask turtle 1 [ die ]",
        &[SUBJECT],
    ),
    (
        "follow-clear-all",
        "crt 2 follow turtle 1 clear-all crt 3",
        &[SUBJECT],
    ),
    ("watch-clear-all", "watch patch 1 1 clear-all", &[SUBJECT]),
    (
        "follow-clear-turtles",
        "crt 2 follow turtle 1 clear-turtles crt 3",
        &[SUBJECT],
    ),
    (
        "watch-clear-patches",
        "watch patch 1 1 clear-patches",
        &[SUBJECT],
    ),
    (
        "follow-then-watch",
        "crt 2 follow turtle 1 watch turtle 0",
        &[SUBJECT],
    ),
    ("follow-patch", "let a patch 0 0 follow a", &[SUBJECT]),
    (
        "watch-link-made-again",
        "crt 2 ask turtle 0 [ create-link-with turtle 1 ] watch link 0 1 ask link 0 1 [ die ] ask turtle 0 [ create-link-with turtle 1 ]",
        &[SUBJECT],
    ),
    (
        "watch-clear-links",
        "crt 2 ask turtle 0 [ create-link-with turtle 1 ] watch link 0 1 clear-links ask turtle 0 [ create-link-with turtle 1 ]",
        &[SUBJECT],
    ),
    (
        "watch-link-clear-turtles",
        "crt 2 ask turtle 0 [ create-link-with turtle 1 ] watch link 0 1 clear-turtles crt 2 ask turtle 0 [ create-link-with turtle 1 ]",
        &[SUBJECT],
    ),
    (
        "watch-patch-clear-turtles",
        "watch patch 1 1 clear-turtles",
        &[SUBJECT],
    ),
    (
        "follow-clear-links",
        "crt 2 follow turtle 1 clear-links",
        &[SUBJECT],
    ),
    (
        "ride-me-die",
        "crt 2 ask turtle 1 [ ride-me die ]",
        &[SUBJECT],
    ),
    (
        "follow-resize-world",
        "crt 2 follow turtle 1 resize-world -5 5 -5 5 crt 3",
        &[SUBJECT],
    ),
    (
        "watch-patch-resize-world",
        "watch patch 1 1 resize-world -5 5 -5 5",
        &[SUBJECT],
    ),
    ("ride-nobody", "ride nobody", &[SUBJECT]),
    ("watch-nobody", "watch nobody", &[SUBJECT]),
];

/// A small model: a 21 by 21 world that wraps.
fn model() -> String {
    r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-10" height="252" showTickCounter="true" patchSize="12.0" fontSize="10" wrappingAllowedY="true" width="252" tickCounterLabel="ticks" maxPycor="10" updateMode="1" maxPxcor="10" minPxcor="-10"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    .to_owned()
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/perspective.json")
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error.
fn answers(bridge: &Bridge) -> Json {
    let mut out = serde_json::Map::new();
    for (name, commands, reporters) in CASES {
        let opened = bridge.open_string(&model()).expect("open");
        assert!(opened.compiled, "{:?}", opened.errors);
        let ws = opened.workspace;
        let answer = match bridge.command_with_timeout(ws, commands, Duration::from_secs(60)) {
            Err(e) => json!({ "error": e.to_string() }),
            Ok(()) => {
                let observed = bridge
                    .call(
                        "workspace.observe",
                        json!({ "workspace": ws, "reporters": reporters }),
                        Duration::from_secs(60),
                    )
                    .expect("observe");
                let values: Vec<Json> = observed["values"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| match v.get("error") {
                        Some(e) => json!({ "error": e["message"] }),
                        None => v.clone(),
                    })
                    .collect();
                Json::Array(values)
            }
        };
        out.insert((*name).into(), answer);
        let _ = bridge.dispose(ws);
    }
    Json::Object(out)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/perspective.json"]
fn record() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    let recorded = answers(&bridge);
    std::fs::write(
        data_file(),
        serde_json::to_string_pretty(&recorded).unwrap() + "\n",
    )
    .unwrap();
    let _ = bridge.shutdown();
}

#[test]
fn perspective_matches_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let differ: Vec<String> = CASES
        .iter()
        .filter(|(name, _, _)| got[name] != want[name])
        .map(|(name, commands, _)| {
            format!(
                "{name}: {commands}\n  NetLogo: {}\n  native:  {}",
                want[name], got[name]
            )
        })
        .collect();
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
