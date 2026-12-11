//! The `rnd` extension on the native engine (`prims/rnd.rs`), against NetLogo 7.0.4: each case
//! is commands and reporters observed afterwards; NetLogo's answers are in
//! `tests/data/rnd.json` and the native engine's must be the same. The draws matter here, so
//! the results are kept in globals by the commands, and [`DRAW`] shows where the generator was
//! left (an observed reporter runs on a copy of the generator).
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test rnd -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// A case: its name, the commands, and the reporters (the model's code is [`CODE`]).
type Case = (&'static str, &'static str, &'static [&'static str]);

const DRAW: &str = "random 2147483647";

const CODE: &str = "extensions [ rnd ]
globals [ r1 r2 r3 r4 ]
turtles-own [ w ]
to make [ n ]
  clear-all
  random-seed 7
  crt n [ set w who mod 4 ]
end
to-report whos [ s ]
  report map [ t -> [who] of t ] s
end";

pub const CASES: &[Case] = &[
    (
        "one-of",
        "make 10 set r1 [who] of rnd:weighted-one-of turtles [ w ] \
         set r2 [who] of rnd:weighted-one-of turtles [ w ]",
        &["r1", "r2", DRAW],
    ),
    (
        "one-of-many",
        "make 20 set r1 [] repeat 60 [ set r1 lput [who] of rnd:weighted-one-of turtles [ w ] r1 ]",
        &["r1", DRAW],
    ),
    (
        "one-of-one-agent",
        "make 1 set r1 [who] of rnd:weighted-one-of turtles [ w + 1 ]",
        &["r1", DRAW],
    ),
    (
        "one-of-empty",
        "make 3 set r1 rnd:weighted-one-of no-turtles [ w ]",
        &["r1", DRAW],
    ),
    (
        "one-of-all-zero",
        "make 8 set r1 [] repeat 10 [ set r1 lput [who] of rnd:weighted-one-of turtles [ 0 ] r1 ]",
        &["r1", DRAW],
    ),
    (
        "weights-draw",
        "make 6 set r1 [who] of rnd:weighted-one-of turtles [ 1 + random 5 ]",
        &["r1", DRAW],
    ),
    (
        "n-of",
        "make 20 set r1 rnd:weighted-n-of 5 turtles [ w ]",
        &["sort [who] of r1", "[who] of r1", "count r1", DRAW],
    ),
    (
        "n-of-all",
        "make 7 set r1 rnd:weighted-n-of 7 turtles [ w ]",
        &["sort [who] of r1", "[who] of r1", DRAW],
    ),
    (
        "n-of-zero",
        "make 5 set r1 rnd:weighted-n-of 0 turtles [ w ]",
        &["count r1", DRAW],
    ),
    (
        "n-of-patches",
        "make 0 set r1 rnd:weighted-n-of 6 patches [ pxcor + 16 ]",
        &[
            "sort [list pxcor pycor] of r1",
            "[list pxcor pycor] of r1",
            DRAW,
        ],
    ),
    (
        "n-of-with-repeats",
        "make 10 set r1 whos rnd:weighted-n-of-with-repeats 15 turtles [ w ]",
        &["r1", DRAW],
    ),
    (
        "lists",
        "make 0 set r1 rnd:weighted-one-of-list [ 1 2 3 4 5 6 7 ] [ x -> x ] \
         set r2 rnd:weighted-n-of-list 4 n-values 12 [ i -> i ] [ x -> x mod 3 ] \
         set r3 rnd:weighted-n-of-list-with-repeats 8 [ \"a\" \"b\" \"c\" ] [ x -> 1 ] \
         set r4 rnd:weighted-n-of-list 3 [ 1 2 3 ] [ x -> 0 ]",
        &["r1", "r2", "r3", "r4", DRAW],
    ),
    (
        "lists-small",
        "make 0 set r1 rnd:weighted-n-of-list 2 [ 10 20 30 40 ] [ x -> x ] \
         set r2 rnd:weighted-n-of-list 3 [ 10 20 30 40 ] [ x -> 50 - x ] \
         set r3 rnd:weighted-n-of-list 5 [ 1 2 3 4 5 ] [ x -> x ]",
        &["r1", "r2", "r3", DRAW],
    ),
    (
        "lists-large",
        "make 0 set r1 rnd:weighted-n-of-list 10 n-values 40 [ i -> i ] [ x -> x + 1 ] \
         set r2 rnd:weighted-n-of-list 30 n-values 100 [ i -> i ] [ x -> x mod 7 ] \
         set r3 rnd:weighted-n-of-list 60 n-values 64 [ i -> i ] [ x -> 1 ]",
        &["r1", "r2", "r3", DRAW],
    ),
    (
        "lists-skewed",
        "make 0 set r1 rnd:weighted-n-of-list 6 n-values 7 [ i -> i ] \
         [ x -> ifelse-value x = 0 [ 1000000 ] [ 1 ] ] \
         set r2 rnd:weighted-n-of-list 20 n-values 30 [ i -> i ] \
         [ x -> ifelse-value x < 3 [ 100000 ] [ 1 ] ] \
         set r3 rnd:weighted-n-of-list 4 [ 1 2 3 4 ] [ x -> ifelse-value x = 2 [ 1e9 ] [ 1 ] ]",
        &["r1", "r2", "r3", DRAW],
    ),
    (
        "lists-repeats",
        "make 0 set r1 rnd:weighted-n-of-list-with-repeats 12 n-values 9 [ i -> i ] [ x -> x ] \
         set r2 rnd:weighted-n-of-list-with-repeats 5 [ 1 2 ] [ x -> 0 ] \
         set r3 rnd:weighted-n-of-list-with-repeats 0 [] [ x -> 1 ] \
         set r4 rnd:weighted-n-of-list 2.7 [ 1 2 3 ] [ x -> 1 ]",
        &["r1", "r2", "r3", "r4", DRAW],
    ),
    (
        "error-empty-list",
        "make 0 let y rnd:weighted-one-of-list [] [ x -> 1 ]",
        &[],
    ),
    (
        "error-too-many",
        "make 5 let x rnd:weighted-n-of 6 turtles [ w ]",
        &[],
    ),
    (
        "error-too-many-list",
        "make 0 let y rnd:weighted-n-of-list 2 [ 1 ] [ x -> 1 ]",
        &[],
    ),
    (
        "error-repeats-empty",
        "make 0 let y rnd:weighted-n-of-with-repeats 3 no-turtles [ w ]",
        &[],
    ),
    (
        "error-negative-size",
        "make 3 let x rnd:weighted-n-of -1 turtles [ w ]",
        &[],
    ),
    (
        "error-negative-weight",
        "make 0 let y rnd:weighted-one-of-list [ 1 2 ] [ x -> 0 - x ]",
        &[],
    ),
    (
        "error-not-a-number",
        "make 0 let y rnd:weighted-one-of-list [ 1 2 ] [ x -> \"heavy\" ]",
        &[],
    ),
    (
        "error-agent-weight",
        "make 3 ask turtles [ set w \"heavy\" ] let y rnd:weighted-one-of turtles [ w ]",
        &[],
    ),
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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/rnd.json")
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
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/rnd.json"]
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
fn rnd_matches_netlogo() {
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
