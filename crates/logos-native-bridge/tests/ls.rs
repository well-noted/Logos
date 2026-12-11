//! The `ls` (LevelSpace) extension on the native engine, against NetLogo 7.0.4 with its bundled
//! LevelSpace: a parent model makes child models from the files in `tests/data/ls/`, runs
//! commands and reporters in them with values passed both ways, names, closes and seeds them,
//! and the extension's errors. NetLogo's answers are in `tests/data/ls.json`.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test ls -- --ignored record`; `LS_CASES` (names
//! separated by commas) records only those cases.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

mod recorded_on_windows;

const DRAW: &str = "random 2147483647";

const CODE: &str = r#"extensions [ ls ]
globals [ ids ]

; A fresh world and LevelSpace, and `n` children of the test's child model.
to make [ n ]
  clear-all
  ls:reset
  random-seed 7
  ls:create-models n "DATA/child.nlogox"
end
"#;

/// A case: its name, the commands, and the reporters.
type Case = (&'static str, &'static str, &'static [&'static str]);

const CASES: &[Case] = &[
    (
        "create",
        "make 2",
        &[
            "ls:models",
            "ls:name-of 0",
            "ls:name-of ls:models",
            "ls:path-of 1",
            "ls:model-exists? 1",
            "ls:model-exists? 2",
            "ls:uses-level-space? 0",
            DRAW,
        ],
    ),
    (
        "ask-and-of",
        "make 2 ls:ask ls:models [ setup ] ls:ask 0 [ go go ]",
        &[
            "[ ticks ] ls:of 0",
            "[ ticks ] ls:of ls:models",
            "[ total-energy ] ls:of ls:models",
            "[ count turtles ] ls:of 1",
            "ls:report 0 [ g ]",
            "(ls:report 0 [ k -> scaled k ] 10)",
            DRAW,
        ],
    ),
    (
        "let",
        "make 1 ls:ask 0 [ setup ] ls:let n 3 ls:ask 0 [ create-turtles n ]",
        &["[ count turtles ] ls:of 0"],
    ),
    (
        "let-in-blocks",
        "make 1 ls:ask 0 [ setup ] ls:let n 2 repeat 2 [ ls:let m n * 10 ls:ask 0 [ set g g + m + n ] ]",
        &["[ g ] ls:of 0"],
    ),
    (
        "args",
        "make 1 ls:ask 0 [ setup ] (ls:ask 0 [ [a b] -> set g a + b ] 2 5)",
        &["[ g ] ls:of 0"],
    ),
    (
        "with",
        "make 3 ls:ask ls:models [ setup ] ls:ask 1 [ go ]",
        &["ls:models ls:with [ ticks > 0 ]"],
    ),
    (
        "with-not-boolean",
        "make 1 ls:ask 0 [ setup ]",
        &["ls:models ls:with [ ticks ]"],
    ),
    (
        "close",
        "make 3 ls:close 1",
        &["ls:models", "ls:model-exists? 1"],
    ),
    (
        "reset",
        "make 2 ls:reset ls:create-models 1 \"DATA/child.nlogox\"",
        &["ls:models"],
    ),
    (
        "set-name",
        "make 1 ls:set-name 0 \"first\"",
        &["ls:name-of 0"],
    ),
    (
        "assign",
        "make 2 ls:assign ls:models g 42",
        &["[ g ] ls:of ls:models"],
    ),
    (
        "random-seed",
        "make 2 ls:ask ls:models [ setup ] ls:random-seed 99 ls:ask ls:models [ create-turtles 1 [ set energy random 1000 ] ]",
        &[
            "[ [ energy ] of max-one-of turtles [ who ] ] ls:of ls:models",
            DRAW,
        ],
    ),
    ("random-seed-range", "make 1 ls:random-seed 2147483648", &[]),
    (
        "local-randomness",
        "make 1 ls:ask 0 [ setup ] with-local-randomness [ ls:ask 0 [ create-turtles 1 [ set energy random 1000 ] ] ] ls:ask 0 [ create-turtles 1 [ set energy random 1000 ] ]",
        &[
            "[ map [ t -> [ (list color heading energy) ] of t ] sort turtles with [ who >= 5 ] ] ls:of 0",
        ],
    ),
    ("no-model", "make 1 ls:ask 5 [ setup ]", &[]),
    ("child-runtime-error", "make 1 ls:ask 0 [ fail-here ]", &[]),
    (
        "child-compile-error",
        "make 1 ls:ask 0 [ nothing-here ]",
        &[],
    ),
    (
        "report-agents",
        "make 1 ls:ask 0 [ setup ]",
        &["[ one-of turtles ] ls:of 0", "[ (list 1 turtles) ] ls:of 0"],
    ),
    (
        "pass-agent",
        "make 1 create-turtles 1 (ls:ask 0 [ x -> set g x ] turtle 0)",
        &[],
    ),
    (
        "create-missing",
        "clear-all ls:reset ls:create-models 1 \"DATA/missing.nlogox\"",
        &[],
    ),
    (
        "create-broken",
        "clear-all ls:reset ls:create-models 1 \"DATA/broken.nlogox\"",
        &[],
    ),
    (
        "create-with-command",
        "clear-all ls:reset random-seed 7 set ids [] (ls:create-models 2 \"DATA/child.nlogox\" [ id -> set ids lput id ids ])",
        &["ids", "ls:models"],
    ),
    (
        "interactive",
        "clear-all ls:reset random-seed 7 ls:create-interactive-models 1 \"DATA/child.nlogox\" ls:show 0 ls:hide 0 ls:show-all 0 ls:hide-all 0",
        &["ls:models", DRAW],
    ),
    (
        "nested",
        "clear-all ls:reset random-seed 7 ls:create-models 1 \"DATA/nested.nlogox\" ls:ask 0 [ setup ]",
        &[
            "ls:uses-level-space? 0",
            "[ inner-draw ] ls:of 0",
            "[ g ] ls:of 0",
            DRAW,
        ],
    ),
    (
        "nested-seed",
        "clear-all ls:reset random-seed 7 ls:create-models 1 \"DATA/nested.nlogox\" ls:ask 0 [ setup ] ls:random-seed 5",
        &["[ inner-draw ] ls:of 0", "[ random 1000 ] ls:of 0", DRAW],
    ),
];

/// The folder of the child models, with forward slashes for NetLogo code.
fn fixtures() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/ls")
        .display()
        .to_string()
        .replace('\\', "/")
}

/// The answers with the fixtures' folder written as `DATA` (NetLogo on Windows writes paths
/// with backslashes, Java's `File`), separators after it as `/`, and line breaks as `\n`.
fn portable(answer: Json) -> Json {
    let data = fixtures();
    match answer {
        Json::String(s) => {
            let mut s = s
                .replace(&data.replace('/', "\\"), "DATA")
                .replace(&data, "DATA")
                .replace("\r\n", "\n");
            while let Some(at) = s.find("DATA\\") {
                s.replace_range(at..at + 5, "DATA/");
            }
            Json::String(s)
        }
        Json::Array(items) => Json::Array(items.into_iter().map(portable).collect()),
        Json::Object(map) => Json::Object(map.into_iter().map(|(k, v)| (k, portable(v))).collect()),
        other => other,
    }
}

fn model() -> String {
    // Only in the code: the file's `CDATA` has the letters too.
    let code = CODE.replace("DATA", &fixtures());
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}]]></code>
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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/ls.json")
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error.
fn answers(bridge: &Bridge) -> Json {
    let only = std::env::var("LS_CASES").ok();
    let mut answers = serde_json::Map::new();
    for (name, commands, reporters) in CASES {
        if only
            .as_ref()
            .is_some_and(|o| !o.split(',').any(|c| c == *name))
        {
            continue;
        }
        let opened = bridge.open_string(&model()).expect("open");
        assert!(
            opened.compiled,
            "the model doesn't compile: {:?}",
            opened.errors
        );
        let ws = opened.workspace;
        let commands = commands.replace("DATA", &fixtures());
        let answer = match bridge.command_with_timeout(ws, &commands, Duration::from_secs(120)) {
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
        answers.insert((*name).into(), portable(answer));
        let _ = bridge.dispose(ws);
    }
    Json::Object(answers)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/ls.json"]
fn record() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    let mut recorded = answers(&bridge);
    if std::env::var_os("LS_CASES").is_some()
        && let Ok(text) = std::fs::read_to_string(data_file())
    {
        let mut all: Json = serde_json::from_str(&text).unwrap();
        for (name, answer) in recorded.as_object().unwrap() {
            all[name] = answer.clone();
        }
        recorded = all;
    }
    std::fs::write(
        data_file(),
        serde_json::to_string_pretty(&recorded).unwrap() + "\n",
    )
    .unwrap();
    let _ = bridge.shutdown();
}

/// The cases whose answers differ from NetLogo's, with the reason; checked to still differ,
/// so a fix shows.
const KNOWN: &[(&str, &str)] = &[
    (
        "child-runtime-error",
        "NetLogo's message also names the expression that failed in the child's code and gives the child's call stack; the native engine's has the child's message only",
    ),
    (
        "child-compile-error",
        "a compile error in the native compiler's words (P9): NetLogo compiles the code block as an anonymous command given to its own primitive, the native engine as one given to `run`",
    ),
];

#[test]
fn ls_matches_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let want = recorded_on_windows::here(want, &["DATA"]);
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let mut differ = Vec::new();
    for (name, _, reporters) in CASES {
        let known = KNOWN.iter().any(|(n, _)| n == name);
        if (got[name] == want[name]) == !known {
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
