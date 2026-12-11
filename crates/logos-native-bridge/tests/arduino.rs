//! The `arduino` extension on the native engine, against NetLogo 7.0.4 on the same machine with no
//! Arduino attached: its lists, the serial ports the system has, the values and messages a
//! closed port has, and each error, from a port that isn't there to an input of the wrong
//! type. NetLogo's answers are in `tests/data/arduino.json`; what is written to a board and read
//! from it is checked with a pretend port in `crates/logos-engine-native/src/prims/arduino.rs`.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test arduino -- --ignored record`. Recorded on a machine whose
//! ports are COM3 and COM4 (Bluetooth), which no case opens; on another the ports may differ.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

const CODE: &str = "extensions [ arduino ]\nglobals [ g ]\n";

/// A case: its name, the commands, and the reporters. The inputs that fail are in `g`, as
/// NetLogo's compiler would find them in the code itself.
type Case = (&'static str, &'static str, &'static [&'static str]);

const CASES: &[Case] = &[
    (
        "lists",
        "",
        &[
            "arduino:primitives",
            "arduino:ports",
            "arduino:is-open?",
            "arduino:get \"BaudRate\"",
            "arduino:get \"baudrate\"",
            "arduino:get \"nothing\"",
            "arduino:debug-to-arduino",
            "arduino:debug-from-arduino",
        ],
    ),
    ("close-not-open", "arduino:close", &[]),
    ("write-string-not-open", "arduino:write-string \"hi\"", &[]),
    ("write-int-not-open", "arduino:write-int 300", &[]),
    ("write-byte-not-open", "arduino:write-byte 200", &[]),
    ("not-open-before-input", "arduino:write-int (1 / g)", &[]),
    ("open-missing", "arduino:open \"COM99\"", &[]),
    ("open-nonsense", "arduino:open \"not a port\"", &[]),
    ("open-empty", "arduino:open \"\"", &[]),
    (
        "after-failed-open",
        "carefully [ arduino:open \"COM99\" ] [ ]",
        &[
            "arduino:is-open?",
            "arduino:debug-to-arduino",
            "arduino:debug-from-arduino",
        ],
    ),
    ("open-not-a-string", "set g 5 arduino:open g", &[]),
    ("get-not-a-string", "set g 5 set g arduino:get g", &[]),
];

/// The cases that differ from NetLogo, checked to still differ. On the machine they were recorded
/// on, NetLogo's `arduino:open` stops the model's code with no error, for a port that is there
/// or not, and the workspace answers nothing after it (a reporter gives no value): its serial
/// library's native part (jssc 2.6) fails there, as the extension's notes warn it may on 64-bit
/// Windows. The engine gives the error the extension's source makes for a port that isn't
/// there, in the words of that library.
const KNOWN: &[&str] = &[
    "open-missing",
    "open-nonsense",
    "open-empty",
    "after-failed-open",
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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/arduino.json")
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
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/arduino.json"]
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
fn arduino_matches_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let mut got = answers(&bridge);
    let mut want = want;
    // The serial ports are the computer's own, so only that both are a list of port names is
    // checked.
    for side in [&mut got, &mut want] {
        if let Some(ports) = side["lists"].get_mut(1) {
            assert!(ports["ok"].is_array(), "arduino:ports answered {ports}");
            *ports = json!({ "ok": [] });
        }
    }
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
