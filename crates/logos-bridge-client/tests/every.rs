//! `every` in a run of the bridge, against the same steps in one NetLogo command.
//!
//! Ignored by default: it needs NetLogo 7.0.4 and the bridge jar (`cd bridge && ./gradlew jar`).

use std::path::PathBuf;
use std::time::Duration;

use logos_bridge_client::protocol::{NlValue, RunEnd, RunStreams};
use logos_bridge_client::{Bridge, BridgeConfig, find_netlogo_home};

const NETLOGO_VERSION: &str = "7.0.4";

fn model(code: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="false">
  <code><![CDATA[{code}]]></code>
  <widgets>
    <view x="0" wrappingAllowedX="true" y="0" frameRate="30.0" minPycor="-5" height="110" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="true" width="110" tickCounterLabel="ticks" maxPycor="5" updateMode="1" maxPxcor="5" minPxcor="-5"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn spawn() -> Bridge {
    let home = find_netlogo_home(NETLOGO_VERSION).expect("NetLogo 7.0.4; set LOGOS_NETLOGO_HOME");
    let jar = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .join("bridge/build/libs/logos-bridge-0.0.0.jar");
    Bridge::spawn(&BridgeConfig::new(home, NETLOGO_VERSION, jar)).expect("bridge")
}

fn numbers(bridge: &Bridge, ws: logos_bridge_client::protocol::WorkspaceId) -> Vec<f64> {
    let r = bridge.observe(ws, &["x", "y"]).unwrap();
    r.values
        .iter()
        .map(|v| match v {
            Ok(NlValue::Number(n)) => *n,
            other => panic!("expected a number, got {other:?}"),
        })
        .collect()
}

/// A run is one job, as a forever button is in NetLogo's GUI: `every` runs its commands the
/// first time and then only once its seconds have passed, across the run's iterations, the same
/// as the steps repeated inside one command.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn every_keeps_its_time_across_the_iterations_of_a_run() {
    let step = "every 600 [ set x x + 1 ] set y y + 1";
    let bridge = spawn();
    let a = bridge
        .open_string(&model("globals [ x y ]"))
        .unwrap()
        .workspace;
    let b = bridge
        .open_string(&model("globals [ x y ]"))
        .unwrap()
        .workspace;
    let run = bridge
        .run(a, step, Some(5), &RunStreams::default())
        .unwrap();
    let done = bridge
        .wait_run_finished(a, run, Duration::from_secs(60))
        .unwrap();
    assert_eq!(done.reason, RunEnd::Completed);
    assert_eq!(done.iterations, 5);
    bridge.command(b, &format!("repeat 5 [ {step} ]")).unwrap();
    let (in_run, in_command) = (numbers(&bridge, a), numbers(&bridge, b));
    eprintln!("run: x y = {in_run:?}; one command: x y = {in_command:?}");
    assert_eq!(in_command, vec![1.0, 5.0]);
    assert_eq!(in_run, in_command);
    bridge.shutdown().unwrap();
}
