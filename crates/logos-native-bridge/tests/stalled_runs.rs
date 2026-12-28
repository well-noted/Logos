//! A forever button that never ticks still has its monitors looked at (`run.observed`): after
//! an iteration that ran `display`, and every so often in any case, as NetLogo's monitors
//! update. The looks change nothing in the run.

use std::time::{Duration, Instant};

use logos_bridge_client::Bridge;
use logos_bridge_client::protocol::{
    NlValue, ObserveResult, ObserveStream, RunStreams, WorkspaceId,
};
use serde_json::json;

/// A model with this code and nothing but a view.
fn model(code: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-5" height="439" showTickCounter="true" patchSize="4.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="5" updateMode="1" maxPxcor="5" minPxcor="-5"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn open(bridge: &Bridge, code: &str) -> WorkspaceId {
    let open = bridge.open_string(&model(code)).unwrap();
    assert!(open.compiled, "{:?}", open.errors);
    open.workspace
}

fn watching(reporter: &str) -> RunStreams {
    RunStreams {
        view: None,
        agents: None,
        observe: Some(ObserveStream {
            reporters: vec![reporter.into()],
            every_ticks: 1,
        }),
    }
}

/// The values of the `run.observed` notifications that have come.
fn looks(bridge: &Bridge) -> Vec<NlValue> {
    let mut out = Vec::new();
    while let Some(n) = bridge.try_notification() {
        if n.method == "run.observed" {
            let r = ObserveResult::from_json(&n.params).unwrap();
            out.push(r.values[0].clone().unwrap());
        }
    }
    out
}

const CLICKS: &str = "
globals [ chosen ]
to setup clear-all set chosen 0 reset-ticks end
to pick
  if mouse-down? [
    set chosen round mouse-xcor
    while [ mouse-down? ] [ ]
  ]
end
to pick-and-show
  if mouse-down? [
    set chosen round mouse-xcor
    display
    while [ mouse-down? ] [ ]
  ]
end";

/// Clicks at `x` while `source` runs forever, and waits for a look that shows `chosen` as
/// `x`, while the run goes on.
fn click_shows(source: &str) {
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open(&bridge, CLICKS);
    bridge.command(ws, "setup").unwrap();
    let run = bridge.run(ws, source, None, &watching("chosen")).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    for down in [true, false] {
        bridge
            .call(
                "workspace.mouse",
                json!({ "workspace": ws, "inside": true, "down": down, "x": 3.2, "y": 0.0 }),
                Duration::from_secs(5),
            )
            .unwrap();
        std::thread::sleep(Duration::from_millis(30));
    }
    let until = Instant::now() + Duration::from_secs(5);
    let mut seen = Vec::new();
    while Instant::now() < until && !seen.contains(&NlValue::Number(3.0)) {
        std::thread::sleep(Duration::from_millis(20));
        seen.extend(looks(&bridge));
    }
    assert!(
        seen.contains(&NlValue::Number(3.0)),
        "{source}: the click shows while the run goes on: {seen:?}"
    );
    bridge.stop(ws).unwrap();
    bridge
        .wait_run_finished(ws, run, Duration::from_secs(10))
        .unwrap();
}

#[test]
fn a_forever_click_handler_that_never_ticks_has_its_monitors_looked_at() {
    click_shows("pick");
}

#[test]
fn a_display_in_a_handler_that_never_ticks_has_its_monitors_looked_at() {
    click_shows("pick-and-show");
}

/// The same 100 iterations of code that draws random numbers and never ticks, with a monitor
/// that draws them too, looked at often and not at all: the same numbers.
#[test]
fn looks_at_a_run_that_never_ticks_change_nothing_in_it() {
    let code = "
globals [ xs ]
to setup clear-all set xs [] reset-ticks end
to step set xs lput random 1000 xs wait 0.01 if length xs mod 7 = 0 [ display ] end";
    let run = |streams: RunStreams| {
        let bridge = logos_native_bridge::start().unwrap();
        let ws = open(&bridge, code);
        bridge.command(ws, "random-seed 31 setup").unwrap();
        let run = bridge.run(ws, "step", Some(100), &streams).unwrap();
        bridge
            .wait_run_finished(ws, run, Duration::from_secs(30))
            .unwrap();
        let xs = format!("{:?}", bridge.observe(ws, &["xs"]).unwrap().values);
        (xs, looks(&bridge).len())
    };
    let (watched, looked) = run(watching("one-of [ 1 2 3 ] + random 5"));
    let (plain, _) = run(RunStreams::default());
    assert!(looked >= 3, "the run was looked at: {looked}");
    assert_eq!(watched, plain);
}
