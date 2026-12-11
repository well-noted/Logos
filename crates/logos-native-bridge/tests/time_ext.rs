//! The `time` extension's discrete event schedule on the native engine (`prims/time_ext.rs`),
//! against NetLogo 7.0.4: each case is commands and reporters observed afterwards; NetLogo's
//! answers are in `tests/data/time_ext.json` and the native engine's must be the same. The
//! events write to `trail` what ran and at which tick.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test time_ext -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// A case: its name, the commands, and the reporters (the model's code is [`CODE`]).
type Case = (&'static str, &'static str, &'static [&'static str]);

const DRAW: &str = "random 2147483647";

const CODE: &str = "extensions [ time ]
globals [ trail ]
to make
  clear-all
  set trail []
  reset-ticks
  crt 4
end
to note [ x ]
  set trail lput (list x ticks) trail
end";

pub const CASES: &[Case] = &[
    (
        "order",
        "make \
         time:schedule-event \"observer\" [ -> note \"a\" ] 3 \
         time:schedule-event turtle 1 [ -> note (word \"t\" who) ] 1.5 \
         time:schedule-event \"observer\" [ -> note \"b\" ] 3 \
         time:schedule-event turtles [ -> note who ] 2 \
         time:schedule-event \"observer\" [ -> note \"c\" ] 2 \
         time:go-until 2.5",
        &["trail", "ticks", "time:size-of-schedule"],
    ),
    (
        "until-later",
        "make time:schedule-event \"observer\" [ -> note \"a\" ] 1 time:go-until 10",
        &["trail", "ticks"],
    ),
    (
        "until-earlier",
        "make tick-advance 5 time:go-until 2",
        &["trail", "ticks"],
    ),
    (
        "go",
        "make time:schedule-event \"observer\" [ -> note \"a\" ] 7 \
         time:schedule-event \"observer\" [ -> note \"b\" ] 4 time:go",
        &["trail", "ticks", "time:size-of-schedule"],
    ),
    (
        "repeating",
        "make time:schedule-repeating-event \"observer\" [ -> note \"r\" ] 1 2.5 \
         time:schedule-event \"observer\" [ -> note \"x\" ] 3.5 time:go-until 9",
        &["trail", "ticks", "time:size-of-schedule"],
    ),
    (
        "repeating-tie",
        "make time:schedule-repeating-event \"observer\" [ -> note \"r\" ] 1 1 \
         time:schedule-event \"observer\" [ -> note \"x\" ] 2 time:go-until 3",
        &["trail", "ticks"],
    ),
    (
        "shuffled",
        "make random-seed 3 time:schedule-event-shuffled turtles [ -> note who ] 1 \
         time:schedule-repeating-event-shuffled turtles [ -> note who + 10 ] 2 2 \
         time:go-until 4",
        &["trail", DRAW],
    ),
    (
        "nested",
        "make time:schedule-event \"observer\" [ -> note \"a\" \
         time:schedule-event \"observer\" [ -> note \"c\" ] ticks + 1 ] 1 \
         time:schedule-event \"observer\" [ -> note \"b\" ] 1 time:go-until 3",
        &["trail", "ticks"],
    ),
    (
        "dead",
        "make time:schedule-event turtle 2 [ -> note who ] 1 ask turtle 2 [ die ] \
         time:schedule-event turtles [ -> note who ] 1.5 time:go-until 2",
        &["trail", "ticks"],
    ),
    (
        "live-agentset",
        "make time:schedule-event turtles [ -> note who ] 1 crt 1 time:go-until 1",
        &["trail"],
    ),
    (
        "clear",
        "make time:schedule-event \"observer\" [ -> note \"a\" ] 1 \
         time:schedule-event \"observer\" [ -> note \"b\" ] 2 time:clear-schedule \
         time:schedule-event \"observer\" [ -> note \"c\" ] 1 time:go-until 3",
        &["trail", "time:size-of-schedule"],
    ),
    (
        "clear-all",
        "make time:schedule-event \"observer\" [ -> note \"a\" ] 1 clear-all",
        &["time:size-of-schedule"],
    ),
    (
        "self",
        "make ask turtle 3 [ time:schedule-event self [ -> note (list who xcor) ] ticks + 2 ] \
         time:go-until ticks + 2",
        &["trail", "ticks"],
    ),
    (
        "behind",
        "make time:schedule-event \"observer\" [ -> note \"p\" ] 0.5 \
         time:schedule-event \"observer\" [ -> note \"q\" ] 0.7 tick time:go-until ticks",
        &["trail", "ticks"],
    ),
    (
        "error-past",
        "make tick-advance 5 time:schedule-event \"observer\" [ -> note \"a\" ] 3",
        &[],
    ),
    (
        "error-runner",
        "make time:schedule-event 5 [ -> note \"a\" ] 3",
        &[],
    ),
    (
        "error-interval",
        "make time:schedule-repeating-event \"observer\" [ -> note \"a\" ] 3 0",
        &[],
    ),
    (
        "no-ticks",
        "clear-all set trail [] time:schedule-event \"observer\" [ -> note \"a\" ] 3 \
         time:schedule-event \"observer\" [ -> note \"b\" ] -1",
        &["time:size-of-schedule"],
    ),
    (
        "go-no-ticks",
        "make time:schedule-event \"observer\" [ -> note \"a\" ] 3 clear-ticks time:go-until 4",
        &["trail", "ticks"],
    ),
    (
        "go-no-ticks-no-events",
        "make clear-ticks time:go-until 4",
        &["ticks"],
    ),
    (
        "error-before-minus-one",
        "clear-all set trail [] time:schedule-event \"observer\" [ -> note \"a\" ] -2",
        &[],
    ),
    (
        "error-runner-shuffled",
        "make time:schedule-event-shuffled 5 [ -> note \"a\" ] 3",
        &[],
    ),
    (
        "error-runner-repeat",
        "make time:schedule-repeating-event 5 [ -> note \"a\" ] 3 1",
        &[],
    ),
    (
        "error-tick-not-number",
        "make time:schedule-event \"observer\" [ -> note \"a\" ] \"soon\"",
        &[],
    ),
    (
        "show-schedule",
        "make \
         time:schedule-event \"observer\" [ -> note \"a\" ] 3 \
         time:schedule-event turtle 1 [ -> note who ] 1.5 \
         time:schedule-event turtles with [ who < 2 ] [ -> note who * 10 ] 2 \
         time:schedule-event-shuffled turtles with [ who > 1 ] [ -> note who ] 2 \
         time:schedule-repeating-event \"observer\" [ -> note \"r\" ] 2.5 1",
        &["time:show-schedule", "time:size-of-schedule"],
    ),
    (
        "show-schedule-after-go",
        "make time:schedule-repeating-event \"observer\" [ -> note \"r\" ] 1 2 time:go-until 4",
        &["time:show-schedule", "trail"],
    ),
    ("show-empty-schedule", "make", &["time:show-schedule"]),
];

/// A model with the code and a 33 by 33 world that wraps.
fn model() -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{CODE}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-16" height="439" showTickCounter="true" patchSize="13.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="16" updateMode="1" maxPxcor="16" minPxcor="-16"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/time_ext.json")
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error.
fn answers(bridge: &Bridge) -> Json {
    let mut out = serde_json::Map::new();
    for (name, commands, reporters) in CASES {
        let ws = bridge.open_string(&model()).expect("open").workspace;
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
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/time_ext.json"]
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
fn time_schedule_matches_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let mut differ = Vec::new();
    for (name, _, reporters) in CASES {
        if got[name] == want[name] {
            continue;
        }
        let (w, g) = (&want[name], &got[name]);
        match (w.as_array(), g.as_array()) {
            (Some(w), Some(g)) => {
                for (i, r) in reporters.iter().enumerate() {
                    if w.get(i) != g.get(i) {
                        differ.push(format!(
                            "{name}: {r}\n  NetLogo: {}\n  native:  {}",
                            w.get(i).unwrap_or(&Json::Null),
                            g.get(i).unwrap_or(&Json::Null)
                        ));
                    }
                }
            }
            _ => differ.push(format!("{name}\n  NetLogo: {w}\n  native:  {g}")),
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
