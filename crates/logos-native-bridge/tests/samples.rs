//! The `sample` and `sample-scala` extensions on the native engine, against NetLogo 7.0.4 with
//! the extensions it ships: their lists, their errors, and the turtles `create-red-turtles`
//! makes, with the commands it runs in them and the numbers those draw. NetLogo's answers are
//! in `tests/data/samples.json`.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test samples -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

const CODE: &str = "extensions [ sample sample-scala ]\nglobals [ g ]\n";

const DRAW: &str = "random 2147483647";

/// A case: its name, the commands, and the reporters.
type Case = (&'static str, &'static str, &'static [&'static str]);

const CASES: &[Case] = &[
    (
        "first-n-integers",
        "",
        &[
            "sample:first-n-integers 5",
            "sample:first-n-integers 0",
            "sample:first-n-integers 2.7",
            "sample:first-n-integers -0.5",
            "sample:first-n-integers -1",
            "sample-scala:first-n-integers 4",
            "sample-scala:first-n-integers 1.9",
            "sample-scala:first-n-integers -3",
        ],
    ),
    (
        "my-list",
        "",
        &[
            "sample:my-list 5 6",
            "(sample:my-list 6)",
            "(sample:my-list 5 \"a\" [1] true)",
            "(sample:my-list)",
            "(sample-scala:my-list 5 6)",
            "sample-scala:my-list 1 2 3",
            "(sample-scala:my-list)",
        ],
    ),
    (
        "create-red-turtles",
        "clear-all random-seed 3 crt 2 sample-scala:create-red-turtles 3",
        &[
            "[ (list who color heading xcor ycor size shape label hidden? breed) ] of turtles with [ who >= 2 ]",
            "count turtles",
            DRAW,
        ],
    ),
    (
        "create-red-turtles-commands",
        "clear-all set g [] random-seed 3 sample-scala:create-red-turtles 4 [ set size 2 set label random 100 set g lput who g ] crt 1",
        &[
            "map [ t -> [ (list who label size color) ] of t ] sort turtles",
            "g",
            DRAW,
        ],
    ),
    (
        "create-red-turtles-none",
        "clear-all random-seed 3 sample-scala:create-red-turtles 0 [ set g 5 ] sample-scala:create-red-turtles 1.8",
        &["count turtles", "g", DRAW],
    ),
];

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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/samples.json")
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error.
fn answers(bridge: &Bridge) -> Json {
    let mut answers = serde_json::Map::new();
    for (name, commands, reporters) in CASES {
        let opened = bridge.open_string(&model()).expect("open");
        assert!(
            opened.compiled,
            "the model doesn't compile: {:?}",
            opened.errors
        );
        let ws = opened.workspace;
        let ran = if commands.is_empty() {
            Ok(())
        } else {
            bridge.command_with_timeout(ws, commands, Duration::from_secs(120))
        };
        let answer = match ran {
            Err(e) => json!({ "error": e.to_string() }),
            Ok(()) => {
                let observed = bridge
                    .call(
                        "workspace.observe",
                        json!({ "workspace": ws, "reporters": reporters }),
                        Duration::from_secs(120),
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
        answers.insert((*name).into(), answer);
        let _ = bridge.dispose(ws);
    }
    Json::Object(answers)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/samples.json"]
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
fn samples_match_netlogo() {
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
        match (want[name].as_array(), got[name].as_array()) {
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
            _ => differ.push(format!(
                "{name}\n  NetLogo: {}\n  native:  {}",
                want[name], got[name]
            )),
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
