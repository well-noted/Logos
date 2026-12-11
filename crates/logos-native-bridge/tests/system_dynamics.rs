//! Models with a System Dynamics diagram on the native engine, against NetLogo 7.0.4: the
//! procedures the diagram adds (`logos_experiment::sdm`) must give NetLogo's stocks, flows
//! and ticks, value for value. NetLogo's answers are in `tests/data/system_dynamics.json`.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test system_dynamics -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// A case: its name, the model's code, its diagram, the commands, and the reporters.
type Case = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
);

const SETUP: &str = "to setup
  clear-all
  system-dynamics-setup
end
to go
  system-dynamics-go
  system-dynamics-do-plot
end";

/// Growth from a cloud into a stock, at a rate a converter reads from a global.
const GROWTH: &str = r#"<systemDynamics dt="0.01">
    <stock name="stock" allowNegative="true" x="0" y="0">1</stock>
    <reservoir x="0" y="0"></reservoir>
    <rate name="inflow" bivalent="false" startFigure="1" endFigure="0">stock * growth-rate</rate>
    <converter name="growth-rate" x="0" y="0">speed / 10</converter>
    <binding startFigure="3" endFigure="2"></binding>
  </systemDynamics>"#;

/// Two stocks that feed on each other, kept from going below 0, with constants and a flow
/// between them.
const PREDATION: &str = r#"<systemDynamics dt="0.05">
    <stock name="prey" allowNegative="false" x="0" y="0">100</stock>
    <stock name="hunters" allowNegative="false" x="0" y="0">prey / 10</stock>
    <stock name="a-carcasses" allowNegative="true" x="0" y="0">0</stock>
    <reservoir x="0" y="0"></reservoir>
    <reservoir x="0" y="0"></reservoir>
    <rate name="prey-births" bivalent="false" startFigure="3" endFigure="0">prey * birth-rate</rate>
    <rate name="eaten" bivalent="false" startFigure="0" endFigure="2">prey * hunters * 0.002</rate>
    <rate name="hunter-births" bivalent="false" startFigure="4" endFigure="1">hunters * efficiency * prey * 0.002</rate>
    <rate name="hunter-deaths" bivalent="false" startFigure="1" endFigure="2">hunters * 0.3 ; old age</rate>
    <converter name="birth-rate" x="0" y="0">.4</converter>
    <converter name="efficiency" x="0" y="0">3.0E-1</converter>
  </systemDynamics>"#;

pub const CASES: &[Case] = &[
    (
        "growth",
        "globals [ speed ]\n",
        GROWTH,
        "setup set speed 3 repeat 50 [ go ]",
        &["stock", "ticks", "inflow", "growth-rate", "dt"],
    ),
    (
        "predation",
        "",
        PREDATION,
        "setup repeat 200 [ go ]",
        &[
            "(list prey hunters a-carcasses)",
            "ticks",
            "(list prey-births eaten hunter-births hunter-deaths)",
            "(list birth-rate efficiency)",
        ],
    ),
    (
        "predation-plot",
        "",
        PREDATION,
        "setup repeat 3 [ go ]",
        &["plot-pen-exists? \"prey\""],
    ),
];

/// A model with this code, a plot with a pen for each of the first stocks, and the diagram.
fn model(code: &str, diagram: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}{SETUP}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-16" height="439" showTickCounter="true" patchSize="13.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="16" updateMode="1" maxPxcor="16" minPxcor="-16"></view>
    <plot x="0" autoPlotX="true" yMax="10.0" autoPlotY="true" y="0" xMin="0.0" height="200" legend="true" xMax="10.0" yMin="0.0" width="200" display="stocks">
      <setup></setup>
      <update></update>
      <pen interval="1.0" mode="0" display="prey" color="-16777216" legend="true">
        <setup></setup>
        <update></update>
      </pen>
    </plot>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
  {diagram}
</model>
"#
    )
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/system_dynamics.json")
}

/// Each case's values, or the error of its commands.
fn answers(bridge: &Bridge) -> Json {
    let mut out = serde_json::Map::new();
    for (name, code, diagram, commands, reporters) in CASES {
        let opened = bridge.open_string(&model(code, diagram)).expect("open");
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
                observed["values"].clone()
            }
        };
        out.insert((*name).into(), answer);
        let _ = bridge.dispose(ws);
    }
    Json::Object(out)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/system_dynamics.json"]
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
fn system_dynamics_match_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    for (name, ..) in CASES {
        assert_eq!(got[name], want[name], "{name}");
    }
}
