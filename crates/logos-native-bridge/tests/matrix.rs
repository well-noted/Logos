//! The `matrix` extension on the native engine (`prims/matrix.rs`), against NetLogo 7.0.4: each
//! case is commands and reporters observed afterwards; NetLogo's answers are in
//! `tests/data/matrix.json` and the native engine's must be the same, to the last bit, the
//! numbers from a decomposition (an inverse, a solution, eigenvalues, a regression) too.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test matrix -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// A case: its name, the commands, and the reporters (the model's code is [`CODE`]).
type Case = (&'static str, &'static str, &'static [&'static str]);

const CODE: &str = "extensions [ matrix ]
globals [ m a b ]
to make
  clear-all
  set m matrix:from-row-list [ [ 1 2 3 ] [ 4 5 6 ] ]
  set a matrix:from-row-list [ [ 2 -1 0 ] [ -1 2 -1 ] [ 0 -1 2 ] ]
  set b matrix:from-row-list [ [ 1 2 ] [ 3 4 ] ]
end";

const CASES: &[Case] = &[
    (
        "make",
        "make",
        &[
            "(word m)",
            "matrix:pretty-print-text m",
            "matrix:pretty-print-text matrix:from-row-list [ [ 1.5 -2 ] [ 300 0.25 ] ]",
            "matrix:dimensions m",
            "matrix:get m 1 2",
            "matrix:get-row m 0",
            "matrix:get-column m 1",
            "matrix:to-row-list m",
            "matrix:to-column-list m",
            "matrix:to-row-list matrix:from-column-list [ [ 1 2 ] [ 3 4 ] [ 5 6 ] ]",
            "matrix:to-row-list matrix:make-constant 2 3 7",
            "matrix:to-row-list matrix:make-identity 3",
            "matrix:to-row-list matrix:transpose m",
            "matrix:to-row-list matrix:submatrix m 0 1 2 3",
            "matrix:to-row-list matrix:copy m",
            "m = matrix:copy m",
            "m = m",
            "matrix:trace b",
            "(word matrix:from-row-list [ [ 0.1 -2.5E-7 ] [ 1E20 3 ] ])",
        ],
    ),
    (
        "change",
        "make matrix:set m 1 2 10 matrix:set-row m 0 [ 7 8 9 ] matrix:swap-columns m 0 2 \
         matrix:set-column b 1 [ 5 6 ] matrix:swap-rows b 0 1",
        &[
            "matrix:to-row-list m",
            "matrix:to-row-list b",
            "matrix:to-row-list matrix:set-and-report m 0 0 -1",
            "matrix:get m 0 0",
        ],
    ),
    (
        "arithmetic",
        "make",
        &[
            "matrix:to-row-list matrix:times m matrix:transpose m",
            "matrix:to-row-list (matrix:times b b b)",
            "matrix:to-row-list (matrix:times 2 b)",
            "matrix:to-row-list (matrix:times b 0.5)",
            "matrix:to-row-list matrix:times-scalar b 3",
            "matrix:to-row-list b matrix:* b",
            "matrix:to-row-list (b matrix:* b)",
            "matrix:to-row-list (2 matrix:* b)",
            "matrix:to-row-list matrix:plus b b",
            "matrix:to-row-list (matrix:plus b 1 b)",
            "matrix:to-row-list matrix:plus-scalar b 0.5",
            "matrix:to-row-list (b matrix:+ b matrix:* b)",
            "matrix:to-row-list (b matrix:+ 1)",
            "matrix:to-row-list matrix:minus b b",
            "matrix:to-row-list (matrix:minus b 1)",
            "matrix:to-row-list (matrix:minus 10 b)",
            "matrix:to-row-list (b matrix:- b matrix:- b)",
            "matrix:to-row-list (1 matrix:- b)",
            "matrix:to-row-list matrix:times-element-wise b b",
            "matrix:to-row-list (matrix:times-element-wise b 2 b)",
        ],
    ),
    (
        "linear",
        "make",
        &[
            "matrix:to-row-list matrix:inverse a",
            "matrix:to-row-list matrix:inverse b",
            "matrix:det a",
            "matrix:det b",
            "matrix:det matrix:from-row-list [ [ 1 2 ] [ 2 4 ] ]",
            "matrix:to-row-list matrix:solve matrix:from-row-list [ [ 1 3 ] [ 7 -4 ] ] matrix:from-row-list [ [ 10 ] [ 20 ] ]",
            "matrix:to-row-list matrix:solve matrix:from-row-list [ [ 1 1 ] [ 1 2 ] [ 1 3 ] ] matrix:from-row-list [ [ 1 ] [ 2 ] [ 2 ] ]",
            "matrix:rank a",
            "matrix:rank m",
            "matrix:rank matrix:from-row-list [ [ 1 2 ] [ 2 4 ] ]",
        ],
    ),
    (
        "eigen",
        "make",
        &[
            "matrix:real-eigenvalues a",
            "matrix:imaginary-eigenvalues a",
            "matrix:to-row-list matrix:eigenvectors a",
            "matrix:real-eigenvalues b",
            "matrix:to-row-list matrix:eigenvectors b",
            "matrix:real-eigenvalues matrix:from-row-list [ [ 0 -1 ] [ 1 0 ] ]",
            "matrix:imaginary-eigenvalues matrix:from-row-list [ [ 0 -1 ] [ 1 0 ] ]",
            "matrix:to-row-list matrix:eigenvectors matrix:from-row-list [ [ 0 -1 ] [ 1 0 ] ]",
            "matrix:real-eigenvalues matrix:from-row-list [ [ 4 1 2 ] [ 0 3 1 ] [ 1 0 2 ] ]",
            "matrix:imaginary-eigenvalues matrix:from-row-list [ [ 4 1 2 ] [ 0 3 1 ] [ 1 0 2 ] ]",
        ],
    ),
    (
        "statistics",
        "make",
        &[
            "matrix:forecast-linear-growth [ 20 25 28 32 35 39 ]",
            "matrix:forecast-compound-growth [ 20 25 28 32 35 39 ]",
            "matrix:forecast-continuous-growth [ 20 25 28 32 35 39 ]",
            "matrix:regress matrix:from-column-list (list [ 2 4 5 8 10 ] [ 3 4 3 7 8 ] [ 2 3 5 8 9 ])",
            "matrix:regress matrix:from-column-list (list [ 1 2 3 ] [ 1 2 3 ])",
        ],
    ),
    (
        "map",
        "make",
        &[
            "matrix:to-row-list matrix:map sqrt b",
            "matrix:to-row-list (matrix:map + b b)",
            "matrix:to-row-list matrix:map [ x -> x * 10 ] m",
        ],
    ),
    (
        "errors",
        "make",
        &[
            "matrix:get m 5 5",
            "matrix:get m -1 0",
            "matrix:to-row-list matrix:times m m",
            "matrix:to-row-list matrix:plus m b",
            "matrix:to-row-list matrix:inverse matrix:from-row-list [ [ 1 2 ] [ 2 4 ] ]",
            "matrix:to-row-list matrix:inverse m",
            "matrix:det m",
            "matrix:from-row-list [ [ 1 2 ] [ 3 ] ]",
            "matrix:from-row-list [ ]",
            "matrix:from-row-list [ [ 1 \"a\" ] ]",
            "matrix:forecast-compound-growth [ 1 0 2 ]",
            "matrix:to-row-list matrix:submatrix m 0 0 3 1",
            "matrix:make-identity 0",
            "matrix:get-row m 2",
        ],
    ),
    ("error-set-row", "make matrix:set-row m 0 [ 1 2 ]", &[]),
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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/matrix.json")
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
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/matrix.json"]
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
fn matrix_matches_netlogo() {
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
                    let (w, g) = (
                        w.get(i).unwrap_or(&Json::Null),
                        g.get(i).unwrap_or(&Json::Null),
                    );
                    if w != g {
                        differ.push(format!("{name}: {r}\n  NetLogo: {w}\n  native:  {g}"));
                    }
                }
            }
            _ => differ.push(format!("{name}\n  NetLogo: {w}\n  native:  {g}")),
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
