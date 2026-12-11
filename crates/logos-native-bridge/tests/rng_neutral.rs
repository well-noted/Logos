//! Monitors and plots don't change a run's random numbers, on either engine: a model run with
//! reporters that draw from the generator observed every tick (as the app's monitors are),
//! and with a plot whose pens draw, leaves the generator where the same run without them
//! leaves it, as NetLogo 7.0.4's own window does. The native engine is checked always; NetLogo
//! (through the bridge jar) with `--ignored`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::protocol::{ObserveStream, RunEnd, RunStreams};
use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

const CODE: &str = "turtles-own [ x ]
to setup
  clear-all
  random-seed 17
  crt 40 [ setxy random-xcor random-ycor set x random 100 ]
  reset-ticks
end
to go
  ask turtles [ rt random 90 fd 1 set x x + random 3 ]
  if random 10 = 0 [ ask one-of turtles [ hatch 1 ] ]
  tick
end";

/// Reporters that draw from the generator when run (the order of `of`, `one-of`, `sort-on`
/// ties, `n-of`, `random`), as a monitor or a plot pen might.
const DRAWING: &[&str] = &[
    "sum [ x * who ] of turtles",
    "[ who ] of one-of turtles",
    "length sort-on [ x mod 2 ] turtles",
    "count n-of 5 turtles",
    "random 100",
];

/// The model, with a plot whose pens draw when `plot` is true.
fn model(plot: bool) -> String {
    let plots = if plot {
        r#"<plot x="5" autoPlotX="true" yMax="10.0" autoPlotY="true" yAxis="" y="300" xMin="0.0" height="200" legend="false" xMax="10.0" yMin="0.0" width="300" xAxis="" display="p">
      <setup>plot [ x ] of one-of turtles</setup>
      <update>plot mean [ x ] of n-of 3 turtles</update>
      <pen interval="1.0" mode="0" display="a" color="-16777216" legend="true">
        <setup></setup>
        <update>plot sum [ x * who ] of turtles</update>
      </pen>
      <pen interval="1.0" mode="0" display="b" color="-2674135" legend="true">
        <setup></setup>
        <update>plot random 50</update>
      </pen>
    </plot>"#
    } else {
        ""
    };
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{CODE}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-16" height="439" showTickCounter="true" patchSize="13.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="16" updateMode="1" maxPxcor="16" minPxcor="-16"></view>
    {plots}
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

/// Setup and 50 ticks as one run, observing `watched` every tick, then where the generator is
/// and the world's numbers.
fn probe(bridge: &Bridge, plot: bool, watched: &[&str]) -> Json {
    probe_with(bridge, plot, watched, "setup")
}

/// [`probe`] with other setup commands.
fn probe_with(bridge: &Bridge, plot: bool, watched: &[&str], setup: &str) -> Json {
    let ws = bridge.open_string(&model(plot)).expect("open").workspace;
    bridge.command(ws, setup).expect("setup");
    let streams = RunStreams {
        view: None,
        agents: None,
        observe: (!watched.is_empty()).then(|| ObserveStream {
            reporters: watched.iter().map(|s| (*s).to_owned()).collect(),
            every_ticks: 1,
        }),
    };
    let run = bridge.run(ws, "go", Some(50), &streams).expect("run");
    let done = bridge
        .wait_run_finished(ws, run, Duration::from_secs(300))
        .expect("finished");
    assert_eq!(done.reason, RunEnd::Completed);
    // Monitors read between iterations too: as many observations again, with draws.
    for _ in 0..10 {
        bridge.observe(ws, watched).expect("observe");
    }
    let probe = bridge
        .call(
            "workspace.observe",
            json!({ "workspace": ws, "reporters": ["count turtles", "sum [ x ] of turtles", "sum [ xcor ] of turtles"] }),
            Duration::from_secs(60),
        )
        .expect("observe");
    // The generator itself, read by a command so the draw is the model's own.
    bridge
        .command(ws, "ask turtle 0 [ set x random 2147483647 ]")
        .expect("draw");
    let draw = bridge
        .call(
            "workspace.observe",
            json!({ "workspace": ws, "reporters": ["[ x ] of turtle 0"] }),
            Duration::from_secs(60),
        )
        .expect("observe");
    let _ = bridge.dispose(ws);
    json!({ "world": probe["values"], "next draw": draw["values"] })
}

fn neutral(bridge: &Bridge) {
    let plain = probe(bridge, false, &[]);
    let watched = probe(bridge, false, DRAWING);
    assert_eq!(
        plain, watched,
        "observing reporters that draw changed the run"
    );
    let plotted = probe(bridge, true, &[]);
    assert_eq!(plain, plotted, "plot pens that draw changed the run");
    let both = probe(bridge, true, DRAWING);
    assert_eq!(
        plain, both,
        "plots and observations together changed the run"
    );
    // The probe sees a single draw more in the model's own code: it would see a monitor's.
    let one_more = probe_with(bridge, false, &[], "setup let r random 2");
    assert_ne!(plain, one_more, "the probe doesn't see one draw");
}

#[test]
fn monitors_and_plots_leave_the_native_engines_random_numbers_alone() {
    let bridge = logos_native_bridge::start().expect("the native bridge");
    neutral(&bridge);
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn monitors_and_plots_leave_netlogos_random_numbers_alone() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    neutral(&bridge);
    let _ = bridge.shutdown();
}
