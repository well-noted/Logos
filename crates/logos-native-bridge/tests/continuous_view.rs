//! A view stream with `update` `"continuous"` sends frames part way through an iteration, at the
//! turns of the code's loops, as NetLogo's continuous view updates redraw while a procedure
//! runs; `"iteration"` and `"ticks"` send none there. The frames change nothing in the run.

use std::time::Duration;

use logos_bridge_client::Bridge;
use logos_bridge_client::protocol::{
    DataFrame, NlValue, RunEnd, RunStreams, SnapshotSpec, StreamRate, StreamUpdate, WorkspaceId,
};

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

/// One call to `walk` is one long iteration: the turtles move 150 times, with no `display` and
/// no tick until its end.
const WALK: &str = "
globals [ steps ]
to setup clear-all random-seed 11 create-turtles 6 [ setxy random-xcor random-ycor ] set steps 0 reset-ticks end
to walk
  repeat 150 [
    ask turtles [ rt random 40 fd 0.2 ]
    set steps steps + 1
    wait 0.003
  ]
  tick
end";

const RESULT: &str = "(list steps [ (list xcor ycor heading) ] of turtles random 1000000)";

struct Walked {
    /// View frames sent during the run, first and last included.
    views: u64,
    /// `steps` as an observation asked during the iteration saw it.
    seen: f64,
    /// [`RESULT`] after the run.
    result: String,
}

fn walk(update: StreamUpdate) -> Walked {
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open(&bridge, WALK);
    bridge.command(ws, "setup").unwrap();
    let streams = RunStreams {
        view: Some(StreamRate {
            update,
            ..StreamRate::new(60.0)
        }),
        agents: None,
        observe: None,
    };
    let run = bridge.run(ws, "walk", Some(1), &streams).expect("run");
    std::thread::sleep(Duration::from_millis(100));
    let during = bridge.observe(ws, &["steps"]).unwrap();
    let Ok(NlValue::Number(seen)) = during.values[0] else {
        panic!("steps: {:?}", during.values[0]);
    };
    let finished = bridge
        .wait_run_finished(ws, run, Duration::from_secs(30))
        .unwrap();
    assert_eq!(finished.reason, RunEnd::Completed);
    let mut views = 0u64;
    while let Some(frame) = bridge.try_data_frame() {
        if let DataFrame::View(v) = frame {
            assert_eq!(v.sequence, views, "view frames are numbered in order");
            views += 1;
        }
    }
    let result = bridge.observe(ws, &[RESULT]).unwrap();
    Walked {
        views,
        seen,
        result: format!("{:?}", result.values),
    }
}

#[test]
fn a_continuous_view_draws_part_way_through_an_iteration_and_the_others_do_not() {
    let continuous = walk(StreamUpdate::Continuous);
    let iteration = walk(StreamUpdate::Iteration);
    let ticks = walk(StreamUpdate::Ticks);
    // About 0.45 s of walking at up to 60 frames a second: many frames, and an observation
    // answered part way, where the turtles are.
    assert!(
        continuous.views > 5,
        "continuous: {} frames",
        continuous.views
    );
    assert!(
        continuous.seen > 0.0 && continuous.seen < 150.0,
        "continuous: an observation saw steps {}",
        continuous.seen
    );
    // The first frame and the last only, and observations wait for the end of the iteration.
    for (name, other) in [("iteration", &iteration), ("ticks", &ticks)] {
        assert_eq!(other.views, 2, "{name}: frames");
        assert_eq!(other.seen, 150.0, "{name}: steps seen");
    }
    // The run is the same in every mode.
    assert_eq!(continuous.result, iteration.result);
    assert_eq!(ticks.result, iteration.result);
}

/// `walk` as one command, as a once button runs it: with `continuousFps`, view frames while it
/// runs (snapshot frames, run 0) and an observation answered part way; without, the snapshot
/// after it alone. The commands do the same either way.
fn walk_command(fps: Option<f64>) -> Walked {
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open(&bridge, WALK);
    bridge.command(ws, "setup").unwrap();
    let snapshot = SnapshotSpec {
        view: true,
        agents: false,
    };
    let seen = std::thread::scope(|scope| {
        let walking = scope.spawn(|| {
            bridge
                .command_with_frames(ws, "walk", snapshot, fps, Duration::from_secs(30))
                .unwrap();
        });
        std::thread::sleep(Duration::from_millis(100));
        let during = bridge.observe(ws, &["steps"]).unwrap();
        walking.join().unwrap();
        match during.values[0] {
            Ok(NlValue::Number(n)) => n,
            ref other => panic!("steps: {other:?}"),
        }
    });
    let mut views = 0u64;
    while let Some(frame) = bridge.try_data_frame() {
        if let DataFrame::View(v) = frame {
            assert_eq!(v.run, 0, "snapshot frames");
            assert_eq!(v.sequence, views, "view frames are numbered in order");
            views += 1;
        }
    }
    let result = bridge.observe(ws, &[RESULT]).unwrap();
    Walked {
        views,
        seen,
        result: format!("{:?}", result.values),
    }
}

#[test]
fn a_long_command_draws_part_way_in_the_continuous_view_only() {
    let continuous = walk_command(Some(60.0));
    let plain = walk_command(None);
    assert!(
        continuous.views > 5,
        "continuous: {} frames",
        continuous.views
    );
    assert!(
        continuous.seen > 0.0 && continuous.seen < 150.0,
        "continuous: an observation saw steps {}",
        continuous.seen
    );
    assert_eq!(plain.views, 1, "the snapshot after the commands");
    assert_eq!(plain.seen, 150.0, "the observation waits for the commands");
    assert_eq!(continuous.result, plain.result);
}
