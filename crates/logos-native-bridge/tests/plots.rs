//! Plots on the native bridge against NetLogo 7.0.4: small programs that use the plot
//! primitives run on both, and every plot with all its points (`workspace.plots`) must be the
//! same: ranges, pens, colors, modes, intervals and points. NetLogo's answers are recorded in
//! `tests/data/plots.json`.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test plots -- --ignored record_netlogo_plots`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// Each program's name and commands; each runs in a model of its own.
const PROGRAMS: &[(&str, &str)] = &[
    (
        "grow",
        "set-current-plot \"p\" set-current-plot-pen \"a\" \
         plot 5 plot 20 plot -3 plotxy 15 2 plot 7 plotxy -4 130",
    ),
    (
        "histogram",
        "set-current-plot \"p\" set-current-plot-pen \"b\" set-plot-pen-mode 1 \
         set-plot-x-range 0 10 set-histogram-num-bars 5 \
         histogram [ 1 1 2 3 5 8 9.9 10 -1 \"x\" 4.999 ]",
    ),
    (
        "histogram-grow",
        "set-current-plot \"p\" set-current-plot-pen \"b\" \
         histogram n-values 300 [ i -> i mod 7 ]",
    ),
    (
        "reset",
        "set-current-plot \"p\" set-current-plot-pen \"a\" plot 1 plot 2 plot-pen-reset plot 3 \
         set-plot-pen-color 15 plot-pen-up plot 4 plot-pen-down plot 5",
    ),
    (
        "temporary",
        "set-current-plot \"p\" create-temporary-plot-pen \"t\" plot 1 plot 2 \
         set-current-plot-pen \"a\" plot 9 create-temporary-plot-pen \"u\" plot 4",
    ),
    (
        "clear",
        "set-current-plot \"p\" create-temporary-plot-pen \"t\" plot 1 \
         set-current-plot-pen \"a\" set-plot-pen-interval 3 plot 50 plot 60 \
         set-plot-x-range -5 5 clear-plot",
    ),
    (
        "fixed",
        "set-current-plot \"q\" plot 100 plot -100 plotxy 500 3",
    ),
    (
        "interval",
        "set-current-plot \"p\" set-current-plot-pen \"a\" set-plot-pen-interval 0.5 \
         plot 1 plot 2 plot 3 plotxy 10 1 plot 4",
    ),
    (
        "colors",
        "set-current-plot \"p\" set-current-plot-pen \"a\" set-plot-pen-color [ 255 0 0 ] plot 1 \
         set-plot-pen-color 55 plot 2 set-plot-pen-color 9.9 plot 3",
    ),
    (
        "ranges",
        "set-current-plot \"p\" set-plot-y-range -2 3 auto-plot-off set-current-plot-pen \"a\" \
         plot 50 auto-plot-on plot 60 auto-plot-x-off plotxy 500 1 auto-plot-y-off plot 1000",
    ),
    (
        "all",
        "set-current-plot \"p\" plot 1 set-current-plot \"q\" plot 2 clear-all-plots",
    ),
    ("ticks", "reset-ticks tick tick"),
    ("initial", ""),
    ("after-setup-plots", "setup-plots"),
    (
        "no-pen",
        "set-current-plot \"p\" set-current-plot-pen \"zz\"",
    ),
    ("no-plot", "set-current-plot \"nope\""),
    ("bad-range", "set-current-plot \"p\" set-plot-x-range 5 1"),
    (
        "temporary-clash",
        "set-current-plot \"p\" create-temporary-plot-pen \"a\"",
    ),
    // An error in a pen's code at tick 7: NetLogo goes on with the other plots and with the
    // commands that ticked.
    (
        "plot-code-error",
        "reset-ticks tick-advance 6 tick set-current-plot \"p\" plot 9",
    ),
    (
        "pen-case",
        "set-current-plot \"P\" set-current-plot-pen \"A\" plot 3",
    ),
];

/// A model with two plots: `p` (auto-plot on, two pens) and `q` (auto-plot off, one pen),
/// and a plot whose update code plots the ticks.
pub fn model() -> String {
    r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-5" height="439" showTickCounter="true" patchSize="4.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="5" updateMode="1" maxPxcor="5" minPxcor="-5"></view>
    <plot x="5" autoPlotX="true" yMax="10.0" autoPlotY="true" yAxis="y" y="300" xMin="0.0" height="200" legend="true" xMax="10.0" yMin="0.0" width="300" xAxis="x" display="p">
      <setup></setup>
      <update></update>
      <pen interval="1.0" mode="0" display="a" color="-16777216" legend="true">
        <setup></setup>
        <update></update>
      </pen>
      <pen interval="2.0" mode="1" display="b" color="-2674135" legend="false">
        <setup></setup>
        <update></update>
      </pen>
    </plot>
    <plot x="5" autoPlotX="false" yMax="50.0" autoPlotY="false" yAxis="" y="500" xMin="-10.0" height="200" legend="false" xMax="10.0" yMin="-50.0" width="300" xAxis="" display="q">
      <setup></setup>
      <update></update>
      <pen interval="1.0" mode="2" display="c" color="-13345367" legend="true">
        <setup></setup>
        <update>if ticks = 7 [ plot item 5 [ 1 2 ] ]</update>
      </pen>
    </plot>
    <plot x="5" autoPlotX="true" yMax="1.0" autoPlotY="true" yAxis="" y="700" xMin="0.0" height="200" legend="false" xMax="1.0" yMin="0.0" width="300" xAxis="" display="r">
      <setup>set-plot-y-range 0 2</setup>
      <update>plotxy ticks ticks * ticks</update>
      <pen interval="1.0" mode="0" display="default" color="-16777216" legend="true">
        <setup></setup>
        <update></update>
      </pen>
    </plot>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    .to_owned()
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/plots.json")
}

/// Every plot after each program, on a bridge.
fn plots_from(bridge: &Bridge) -> Json {
    let mut out = serde_json::Map::new();
    for (name, program) in PROGRAMS {
        let ws = bridge.open_string(&model()).expect("open").workspace;
        if let Err(e) = bridge.command_with_timeout(ws, program, Duration::from_secs(60)) {
            out.insert((*name).into(), json!({ "error": e.to_string() }));
            continue;
        }
        let plots = bridge
            .call(
                "workspace.plots",
                json!({ "workspace": ws }),
                Duration::from_secs(60),
            )
            .expect("plots");
        let observed = bridge
            .call(
                "workspace.observe",
                json!({ "workspace": ws, "reporters": [
                    "(list plot-name plot-x-min plot-x-max plot-y-min plot-y-max autoplot? autoplotx? autoploty? plot-pen-exists? \"a\" plot-pen-exists? \"t\")"
                ] }),
                Duration::from_secs(60),
            )
            .expect("observe");
        out.insert(
            (*name).into(),
            json!({ "plots": plots["plots"], "reporters": observed["values"][0] }),
        );
        let _ = bridge.dispose(ws);
    }
    Json::Object(out)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/plots.json"]
fn record_netlogo_plots() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    let recorded = plots_from(&bridge);
    std::fs::write(
        data_file(),
        serde_json::to_string_pretty(&recorded).unwrap() + "\n",
    )
    .unwrap();
    let _ = bridge.shutdown();
}

#[test]
fn plots_match_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = plots_from(&bridge);
    let mut differ = Vec::new();
    for (name, _) in PROGRAMS {
        if got[name] != want[name] {
            differ.push(format!(
                "{name}:\n  NetLogo: {}\n  native:  {}",
                want[name], got[name]
            ));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

/// After `workspace.plots`, a run sends each plot's new points as `run.plots`, and the points
/// sent add up to what `workspace.plots` gives at the end.
#[test]
fn a_run_sends_the_new_points() {
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let ws = bridge.open_string(&model()).expect("open").workspace;
    bridge.command(ws, "reset-ticks").unwrap();
    let start = bridge.plots(ws).expect("plots");
    let r = start.plots.iter().find(|p| p.name == "r").unwrap();
    assert_eq!(r.pens[0].points.len(), 1);
    let run = bridge
        .run(
            ws,
            "tick",
            Some(5),
            &logos_bridge_client::protocol::RunStreams::default(),
        )
        .unwrap();
    let finished = bridge
        .wait_run_finished(ws, run, Duration::from_secs(30))
        .unwrap();
    assert_eq!(finished.iterations, 5);
    let mut points = r.pens[0].points.len();
    let mut ranges = None;
    while let Some(n) = bridge.try_notification() {
        if n.method != "run.plots" {
            continue;
        }
        assert_eq!(n.params["run"].as_u64(), Some(run));
        for plot in n.params["plots"].as_array().unwrap() {
            assert_eq!(plot["name"], "r", "only r changes: {plot}");
            for pen in plot["pens"].as_array().unwrap() {
                assert_eq!(pen["reset"], false);
                points += pen["points"].as_array().unwrap().len();
            }
            ranges = Some((plot["xMax"].as_f64(), plot["yMax"].as_f64()));
        }
    }
    let end = bridge.plots(ws).expect("plots");
    let r = end.plots.iter().find(|p| p.name == "r").unwrap();
    assert_eq!(points, r.pens[0].points.len());
    assert_eq!(points, 6);
    assert_eq!(ranges, Some((Some(r.x_max), Some(r.y_max))));
}
