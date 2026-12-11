//! `every` across the iterations of one run gives the same counts on the native engine and on
//! NetLogo 7.0.4 through the bridge. A run is one job on both, as NetLogo's GUI forever button
//! is, so `every` runs its commands the first time and then only once its seconds have passed;
//! each press of a button (a command, a Step, a new run) is a new job, so it runs them again.
//!
//! The NetLogo half is ignored by default: it needs NetLogo 7.0.4 and the bridge jar.
//!
//! ```text
//! cd bridge && ./gradlew jar
//! cargo test -p logos-native-bridge --test every_engines -- --include-ignored
//! ```

use std::path::PathBuf;
use std::time::Duration;

use logos_bridge_client::protocol::{NlValue, RunEnd, RunStreams};
use logos_bridge_client::{Bridge, BridgeConfig, find_netlogo_home};

const NETLOGO_VERSION: &str = "7.0.4";

const CODE: &str = "globals [ x y z ] turtles-own [ n ]
to setup clear-all create-turtles 3 reset-ticks end
to go
  every 600 [ set x x + 1 ]
  ask turtles [ every 600 [ set n n + 1 ] ]
  set y y + 1
  tick
end
to once every 600 [ set z z + 1 ] end";

const REPORTERS: [&str; 4] = ["x", "y", "sum [ n ] of turtles", "ticks"];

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

fn numbers(bridge: &Bridge, ws: logos_bridge_client::protocol::WorkspaceId) -> Vec<f64> {
    let r = bridge.observe(ws, &REPORTERS).unwrap();
    r.values
        .iter()
        .map(|v| match v {
            Ok(NlValue::Number(n)) => *n,
            other => panic!("expected a number, got {other:?}"),
        })
        .collect()
}

/// `go` run 5 iterations as one run, then as `repeat 5 [ go ]` in one command.
fn counts(bridge: &Bridge) -> (Vec<f64>, Vec<f64>) {
    let a = bridge.open_string(&model(CODE)).unwrap().workspace;
    let b = bridge.open_string(&model(CODE)).unwrap().workspace;
    bridge.command(a, "setup").unwrap();
    bridge.command(b, "setup").unwrap();
    let run = bridge
        .run(a, "go", Some(5), &RunStreams::default())
        .unwrap();
    let done = bridge
        .wait_run_finished(a, run, Duration::from_secs(120))
        .unwrap();
    assert_eq!(done.reason, RunEnd::Completed);
    assert_eq!(done.iterations, 5);
    bridge.command(b, "repeat 5 [ go ]").unwrap();
    (numbers(bridge, a), numbers(bridge, b))
}

/// NetLogo 7.0.4's counts (headless `repeat 5 [ go ]`): the `every` in `go` runs once, and the
/// one inside `ask` runs at every step for each of the three turtles, because each `ask` is a
/// job of its own and `every` keeps its times per job.
const EXPECTED: [f64; 4] = [1.0, 5.0, 15.0, 5.0];

/// Each press is a new job, as in NetLogo 7.0.4's GUI (measured off screen with its own
/// buttons, 2026-11-15: three presses of a once button running `every 600 [ set z z + 1 ]`
/// gave z = 3): three once presses (commands), three Steps (runs of one iteration), and a
/// forever run of 2 paused and pressed again for 3 more, whose `every 600` in go runs once in
/// each of the two runs. Gives z, then x after the Steps, then x after the two runs.
fn presses(bridge: &Bridge) -> Vec<f64> {
    let ws = bridge.open_string(&model(CODE)).unwrap().workspace;
    bridge.command(ws, "setup").unwrap();
    for _ in 0..3 {
        bridge.command(ws, "once").unwrap();
    }
    let read = |r: &str| match &bridge.observe(ws, &[r]).unwrap().values[0] {
        Ok(NlValue::Number(n)) => *n,
        other => panic!("expected a number, got {other:?}"),
    };
    let run = |n: u64| {
        let id = bridge
            .run(ws, "go", Some(n), &RunStreams::default())
            .unwrap();
        let done = bridge
            .wait_run_finished(ws, id, Duration::from_secs(120))
            .unwrap();
        assert_eq!(done.reason, RunEnd::Completed);
    };
    let z = read("z");
    for _ in 0..3 {
        run(1);
    }
    let stepped = read("x");
    bridge.command(ws, "set x 0").unwrap();
    run(2);
    run(3);
    vec![z, stepped, read("x")]
}

const PRESSES: [f64; 3] = [3.0, 3.0, 2.0];

#[test]
fn every_keeps_its_time_across_a_native_run() {
    let bridge = logos_native_bridge::start().unwrap();
    let (run, command) = counts(&bridge);
    assert_eq!(command, EXPECTED);
    assert_eq!(run, command);
    assert_eq!(presses(&bridge), PRESSES);
    bridge.shutdown().unwrap();
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn every_counts_match_between_the_engines() {
    let native = logos_native_bridge::start().unwrap();
    let home = find_netlogo_home(NETLOGO_VERSION).expect("NetLogo 7.0.4; set LOGOS_NETLOGO_HOME");
    let jar = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .join("bridge/build/libs/logos-bridge-0.0.0.jar");
    let netlogo = Bridge::spawn(&BridgeConfig::new(home, NETLOGO_VERSION, jar)).expect("bridge");
    let (native_run, native_command) = counts(&native);
    let (netlogo_run, netlogo_command) = counts(&netlogo);
    eprintln!("native run {native_run:?}; NetLogo run {netlogo_run:?}");
    assert_eq!(netlogo_command, EXPECTED);
    assert_eq!(netlogo_run, netlogo_command);
    assert_eq!(native_run, netlogo_run);
    assert_eq!(native_command, netlogo_command);
    let (native_presses, netlogo_presses) = (presses(&native), presses(&netlogo));
    eprintln!("presses: native {native_presses:?}; NetLogo {netlogo_presses:?}");
    assert_eq!(netlogo_presses, PRESSES);
    assert_eq!(native_presses, netlogo_presses);
    native.shutdown().unwrap();
    netlogo.shutdown().unwrap();
}
