//! The `gogo` extension on the native engine, against NetLogo 7.0.4 on the same machine with no GoGo
//! Board attached: its lists, the board counted, the reads (all 0), the commands with nowhere to
//! go, `gogo:init`, the old version's primitives, and each error. NetLogo's answers are in
//! `tests/data/gogo.json`; the reports the engine writes are checked in
//! `crates/logos-engine-native/src/prims/gogo.rs`.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test gogo -- --ignored record`. NetLogo starts a Java
//! process for the board in each case that reads or writes.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

const CODE: &str = "extensions [ gogo ]\nglobals [ g ]\n";

/// A case: its name, the commands, and the reporters. The inputs that fail are in `g`, as
/// NetLogo's compiler would find them in the code itself.
type Case = (&'static str, &'static str, &'static [&'static str]);

const CASES: &[Case] = &[
    ("lists", "", &["gogo:primitives", "gogo:howmany-gogos"]),
    (
        "reads",
        "",
        &[
            "gogo:read-sensors",
            "gogo:read-sensor 1",
            "gogo:read-sensor 8",
            "gogo:read-sensor 2.9",
            "gogo:read-all",
        ],
    ),
    ("read-sensor-high", "set g gogo:read-sensor 9", &[]),
    ("read-sensor-low", "set g gogo:read-sensor 0", &[]),
    (
        "writes",
        "gogo:beep gogo:led 1 gogo:led 0 \
         gogo:talk-to-output-ports [\"a\" \"B\" 5 [1] true] gogo:set-output-port-power 50 \
         gogo:output-port-on gogo:output-port-off gogo:output-port-clockwise \
         gogo:output-port-counterclockwise gogo:talk-to-servos [\"c\" \"D\"] gogo:set-servo 20 \
         gogo:send-bytes [1 2 300 -1] gogo:send-bytes n-values 70 [1]",
        &["gogo:read-sensors"],
    ),
    ("init-gogo", "gogo:init \"gogo\"", &["gogo:read-sensors"]),
    ("init-twice", "gogo:init \"gogo\" gogo:init \"gogo\"", &[]),
    ("init-after-use", "gogo:beep gogo:init \"gogo\"", &[]),
    ("init-unknown", "gogo:init \"gogo7\"", &[]),
    ("init-gogo6", "gogo:init \"gogo6\"", &[]),
    ("empty-port-name", "gogo:talk-to-output-ports [\"\"]", &[]),
    ("send-text", "gogo:send-bytes [\"a\"]", &[]),
    (
        "old-commands",
        "gogo:open \"COM1\" gogo:led-on gogo:close",
        &[],
    ),
    ("old-reporter", "set g gogo:ports", &[]),
    (
        "old-reporter-word",
        "set g (word \"[\" gogo:ping \"]\")",
        &["g"],
    ),
];

/// The cases that differ from NetLogo, checked to still differ. Two fail in the extension with
/// a Java exception it doesn't catch, which NetLogo reports as an internal error, where the
/// engine gives the extension's runtime error with the same words: a port named by an empty
/// string, and a byte that isn't a number. The old version's reporters report Java's null in
/// NetLogo, which the engine has no value for: they fail, saying they are the old version's.
const KNOWN: &[&str] = &[
    "empty-port-name",
    "send-text",
    "old-reporter",
    "old-reporter-word",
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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/gogo.json")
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
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/gogo.json"]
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
fn gogo_matches_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let mut differ = Vec::new();
    for (name, _, reporters) in CASES {
        let known = KNOWN.contains(name);
        if (got[name] == want[name]) != known {
            continue;
        }
        if known {
            differ.push(format!("{name}: now matches NetLogo; take it out of KNOWN"));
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
