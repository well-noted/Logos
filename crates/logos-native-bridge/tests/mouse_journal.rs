//! Clicks recorded and replayed through the protocol (`workspace.mouse`, `workspace.journal`): a forever button that lights a fire
//! where the view is clicked and waits for the button to come up (Heatwave's `light-by-click`), clicked from another thread while it
//! runs, then `go`; the journal made again in the same workspace gives the same iterations, the same mouse reads and the same world.
//! A look at the world between runs (a monitor) reads the mouse without counting the read.
//! A recording with `clicks` `"pulse"` draws a fading ring where the view was clicked, and only then.

use std::time::Duration;

use logos_bridge_client::Bridge;
use logos_bridge_client::protocol::{RunStreams, WorkspaceId};
use serde_json::{Value as Json, json};

const CODE: &str = "
globals [ lit ]
patches-own [ fire? ]
to setup clear-all set lit [] ask patches [ set fire? false ] reset-ticks end
to go
  ask patches with [ fire? ] [ ask neighbors4 [ if random 3 = 0 [ set fire? true set pcolor red ] ] ]
  tick
end
to light-by-click
  if mouse-down? [
    ask patch mouse-xcor mouse-ycor [ set fire? true set pcolor red ]
    set lit lput (list mouse-xcor mouse-ycor) lit
    display
    while [ mouse-down? ] [ ]
  ]
end
";

fn model() -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{CODE}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-8" height="439" showTickCounter="true" patchSize="8.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="8" updateMode="1" maxPxcor="8" minPxcor="-8"></view>
    <slider x="10" step="1.0" y="15" max="99.0" width="250" display="spread" height="50" min="0.0" direction="Horizontal" default="10.0" variable="spread"></slider>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn journal(bridge: &Bridge, ws: WorkspaceId, action: &str, extra: Json) -> Json {
    let mut p = json!({ "workspace": ws, "action": action });
    if let (Some(p), Some(e)) = (p.as_object_mut(), extra.as_object()) {
        p.extend(e.clone());
    }
    bridge
        .call("workspace.journal", p, Duration::from_secs(30))
        .unwrap()
}

fn mouse(bridge: &Bridge, ws: WorkspaceId, inside: bool, down: bool, x: f64, y: f64) {
    bridge
        .call(
            "workspace.mouse",
            json!({ "workspace": ws, "inside": inside, "down": down, "x": x, "y": y }),
            Duration::from_secs(5),
        )
        .unwrap();
}

/// Runs `source` `repeat` times (forever when `None`), waiting for its end.
fn run(bridge: &Bridge, ws: WorkspaceId, source: &str, repeat: Option<u64>) -> u64 {
    let run = bridge
        .run(ws, source, repeat, &RunStreams::default())
        .unwrap();
    bridge
        .wait_run_finished(ws, run, Duration::from_secs(60))
        .unwrap()
        .iterations
}

fn lit(bridge: &Bridge, ws: WorkspaceId) -> String {
    format!(
        "{:?}",
        bridge
            .observe(ws, &["lit", "count patches with [ fire? ]"])
            .unwrap()
            .values
    )
}

/// The steps as a replay must make them again: runs without their end and without the empty ones.
fn steps(j: &Json) -> Vec<Json> {
    j["steps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s.get("run").is_none() || s["iterations"].as_u64() != Some(0))
        .map(|s| {
            let mut s = s.clone();
            s.as_object_mut().unwrap().remove("end");
            s
        })
        .collect()
}

#[test]
fn clicks_during_a_forever_run_replay_exactly() {
    let bridge = logos_native_bridge::start().unwrap();
    let open = bridge.open_string(&model()).unwrap();
    assert!(open.compiled, "{:?}", open.errors);
    let ws = open.workspace;
    bridge.command(ws, "set spread 42").unwrap();

    journal(&bridge, ws, "start", json!({}));
    bridge.command(ws, "random-seed 2026").unwrap();
    bridge.command(ws, "setup").unwrap();
    // The forever button, clicked twice from this thread while it runs, then stopped.
    let run_id = bridge
        .run(ws, "light-by-click", None, &RunStreams::default())
        .unwrap();
    for (x, y) in [(2.3, -1.6), (-4.49, 3.2)] {
        std::thread::sleep(Duration::from_millis(40));
        mouse(&bridge, ws, true, false, x, y);
        mouse(&bridge, ws, true, true, x, y);
        std::thread::sleep(Duration::from_millis(60));
        mouse(&bridge, ws, true, false, x + 0.25, y);
        mouse(&bridge, ws, false, false, 99.0, 99.0);
    }
    std::thread::sleep(Duration::from_millis(40));
    bridge.stop(ws).unwrap();
    let clicked = bridge
        .wait_run_finished(ws, run_id, Duration::from_secs(60))
        .unwrap();
    assert!(clicked.iterations > 0);
    // A monitor between runs reads the mouse without counting it.
    let _ = bridge.observe(ws, &["mouse-down?", "mouse-xcor"]).unwrap();
    assert_eq!(run(&bridge, ws, "go", Some(6)), 6);
    let live_world = lit(&bridge, ws);
    assert!(
        live_world.contains("2.3") && live_world.contains("-4.49"),
        "both clicks lit a fire: {live_world}"
    );
    let recorded = journal(&bridge, ws, "take", json!({}));
    assert_eq!(recorded["globals"], json!([["spread", "42"]]));
    assert!(recorded["notes"].as_array().unwrap().is_empty());
    // Each click: a press and a release (the pointer left the view between them, but no read saw it).
    let presses = recorded["mouse"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e[1] == json!(true))
        .count();
    assert_eq!(presses, 2, "{}", recorded["mouse"]);

    // The same run again, in the same workspace, from the journal.
    bridge.command(ws, "set spread 0").unwrap();
    bridge.command(ws, "set spread 42").unwrap();
    journal(&bridge, ws, "start", json!({}));
    journal(&bridge, ws, "replay", json!({ "mouse": recorded["mouse"] }));
    for step in recorded["steps"].as_array().unwrap() {
        if let Some(c) = step["command"].as_str() {
            bridge.command(ws, c).unwrap();
        } else if let Some(r) = step["run"].as_str() {
            let n = step["iterations"].as_u64().unwrap();
            if n > 0 {
                assert_eq!(run(&bridge, ws, r, Some(n)), n);
            }
        }
    }
    let replayed = journal(&bridge, ws, "take", json!({}));
    journal(&bridge, ws, "endReplay", json!({}));
    assert_eq!(steps(&replayed), steps(&recorded));
    assert_eq!(replayed["mouse"], recorded["mouse"]);
    assert_eq!(replayed["mouseReads"], recorded["mouseReads"]);
    assert_eq!(
        replayed["end"], recorded["end"],
        "the same world at the end"
    );
    assert_eq!(lit(&bridge, ws), live_world);
}

#[test]
fn without_a_click_the_mouse_reports_what_headless_netlogo_does() {
    let bridge = logos_native_bridge::start().unwrap();
    let open = bridge.open_string(&model()).unwrap();
    let ws = open.workspace;
    let v = bridge
        .observe(
            ws,
            &["(list mouse-down? mouse-inside? mouse-xcor mouse-ycor)"],
        )
        .unwrap();
    assert_eq!(
        format!("{:?}", v.values[0]),
        format!(
            "{:?}",
            bridge
                .observe(ws, &["(list false false 0 0)"])
                .unwrap()
                .values[0]
        )
    );
    // Over the view, held: down and inside, where the pointer is; outside, up, and the last place inside.
    mouse(&bridge, ws, true, true, 1.5, -2.25);
    let inside = bridge
        .observe(
            ws,
            &["(list mouse-down? mouse-inside? mouse-xcor mouse-ycor)"],
        )
        .unwrap();
    mouse(&bridge, ws, false, true, 50.0, 50.0);
    let outside = bridge
        .observe(
            ws,
            &["(list mouse-down? mouse-inside? mouse-xcor mouse-ycor)"],
        )
        .unwrap();
    let want = bridge
        .observe(
            ws,
            &["(list true true 1.5 -2.25)", "(list false false 1.5 -2.25)"],
        )
        .unwrap();
    assert_eq!(
        format!("{:?}", inside.values[0]),
        format!("{:?}", want.values[0])
    );
    assert_eq!(
        format!("{:?}", outside.values[0]),
        format!("{:?}", want.values[1])
    );
}

/// A GIF's frames as whole RGBA pictures, each drawn over the one before, and the width.
fn gif_frames(path: &std::path::Path) -> (usize, Vec<Vec<u8>>) {
    let mut opts = gif::DecodeOptions::new();
    opts.set_color_output(gif::ColorOutput::RGBA);
    let mut d = opts
        .read_info(std::fs::File::open(path).expect("the file"))
        .expect("a GIF");
    let (w, h) = (d.width() as usize, d.height() as usize);
    let mut canvas = vec![0u8; w * h * 4];
    let mut frames = Vec::new();
    while let Some(f) = d.read_next_frame().expect("a frame") {
        for row in 0..f.height as usize {
            for col in 0..f.width as usize {
                let s = (row * f.width as usize + col) * 4;
                if f.buffer[s + 3] != 0 {
                    let o = ((f.top as usize + row) * w + f.left as usize + col) * 4;
                    canvas[o..o + 4].copy_from_slice(&f.buffer[s..s + 4]);
                }
            }
        }
        frames.push(canvas.clone());
    }
    (w, frames)
}

/// Records `frames` frames to a file ending in `ext`, with a click in the view after the
/// first, under the `clicks` setting; returns the file and the journal's end (the world's hash).
fn record_with_a_click(ext: &str, clicks: &str, frames: usize) -> (std::path::PathBuf, Json) {
    let bridge = logos_native_bridge::start().unwrap();
    let open = bridge.open_string(&model()).unwrap();
    let ws = open.workspace;
    journal(&bridge, ws, "start", json!({}));
    bridge.command(ws, "random-seed 11").unwrap();
    bridge.command(ws, "setup").unwrap();
    let path = std::env::temp_dir().join(format!(
        "logos-click-pulse-{}-{clicks}.{ext}",
        std::process::id()
    ));
    bridge
        .call(
            "workspace.recordStart",
            json!({ "workspace": ws, "path": path.to_string_lossy(), "clicks": clicks }),
            Duration::from_secs(30),
        )
        .unwrap();
    bridge.command(ws, "display").unwrap();
    mouse(&bridge, ws, true, true, -4.0, 4.0);
    mouse(&bridge, ws, true, false, -4.0, 4.0);
    bridge
        .command(ws, &format!("repeat {} [ go display ]", frames - 1))
        .unwrap();
    bridge
        .call(
            "workspace.recordStop",
            json!({ "workspace": ws }),
            Duration::from_secs(30),
        )
        .unwrap();
    let end = journal(&bridge, ws, "take", json!({}))["end"].clone();
    (path, end)
}

/// How a frame differs from the one without rings: the most any channel differs by, and how
/// far from (`cx`, `cy`) the farthest pixel that differs by more than `noise` is.
fn ring_difference(a: &[u8], b: &[u8], w: usize, cx: f64, cy: f64, noise: u8) -> (u8, f64) {
    let (mut most, mut reach) = (0u8, 0f64);
    for (i, (p, q)) in a.chunks(4).zip(b.chunks(4)).enumerate() {
        let d = p[..3]
            .iter()
            .zip(&q[..3])
            .map(|(x, y)| x.abs_diff(*y))
            .max()
            .unwrap();
        most = most.max(d);
        if d > noise {
            let (x, y) = ((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
            reach = reach.max(((x - cx).powi(2) + (y - cy).powi(2)).sqrt());
        }
    }
    (most, reach)
}

#[test]
fn a_recording_shows_a_fading_ring_where_the_view_was_clicked_only_when_asked() {
    let read = |clicks: &str| {
        let (path, end) = record_with_a_click("gif", clicks, 10);
        let (w, frames) = gif_frames(&path);
        let _ = std::fs::remove_file(&path);
        (w, frames, end)
    };
    let (w, pulse, pulse_end) = read("pulse");
    let (_, plain, plain_end) = read("invisible");
    assert_eq!(pulse_end, plain_end, "the run is the same with the rings");
    assert_eq!(pulse.len(), 10);
    // Nothing moves in this world, so without rings the ten frames are one picture, which the
    // GIF keeps once.
    assert_eq!(plain.len(), 1);
    // The click was at patch (-4, 4) of a 17-patch view.
    let side = w as f64 / 17.0;
    let (cx, cy) = ((-4.0 + 8.5) * side, (8.5 - 4.0) * side);
    let diffs: Vec<(u8, f64)> = pulse
        .iter()
        .map(|a| ring_difference(a, &plain[0], w, cx, cy, 0))
        .collect();
    assert_eq!(diffs[0].0, 0, "no ring before the click: {diffs:?}");
    // Rings last 0.8 seconds of a 10-frame-a-second recording: frames 1 to 8.
    for (k, &(most, reach)) in diffs.iter().enumerate().skip(1).take(8) {
        assert!(most > 0, "frame {k} shows the ring: {diffs:?}");
        assert!(
            reach < w as f64 * 0.1 + 4.0,
            "only around the click: {diffs:?}"
        );
    }
    assert!(diffs[1].0 > diffs[8].0 * 2, "it fades: {diffs:?}");
    assert!(diffs[8].1 > diffs[1].1, "it spreads: {diffs:?}");
    assert_eq!(diffs[9].0, 0, "gone after its time: {diffs:?}");
}

/// The same in an MP4, read back through Windows' own decoder. An MP4 plays at 25 frames a
/// second, so a ring lasts 20 frames there (the later ones faint).
#[cfg(all(windows, feature = "video"))]
#[test]
fn an_mp4_recording_shows_the_ring_too() {
    use logos_video::media::Movie;
    let read = |clicks: &str| {
        let (path, end) = record_with_a_click("mp4", clicks, 24);
        let mut movie = Movie::open(&path).expect("the MP4 opens");
        let frames: Vec<_> = (0..24)
            .map(|k| {
                assert!(movie.set_time((k as f64 + 0.5) / 25.0), "frame {k}");
                movie.frame().expect("a frame")
            })
            .collect();
        drop(movie);
        let _ = std::fs::remove_file(&path);
        (frames, end)
    };
    let (pulse, pulse_end) = read("pulse");
    let (plain, plain_end) = read("invisible");
    assert_eq!(pulse_end, plain_end, "the run is the same with the rings");
    let w = pulse[0].width as usize;
    // The view is 17 patches of 8 pixels; an encoder may pad the picture at the right and bottom.
    let (cx, cy) = ((-4.0 + 8.5) * 8.0, (8.5 - 4.0) * 8.0);
    // Compression changes pixels a little; a ring changes them a lot.
    let noise = 40;
    let diffs: Vec<(u8, f64)> = pulse
        .iter()
        .zip(&plain)
        .map(|(a, b)| ring_difference(&a.rgba, &b.rgba, w, cx, cy, noise))
        .collect();
    assert!(diffs[0].0 <= noise, "no ring before the click: {diffs:?}");
    for (k, &(most, reach)) in diffs.iter().enumerate().skip(1).take(10) {
        assert!(most > 80, "frame {k} shows the ring: {diffs:?}");
        assert!(
            reach < 136.0 * 0.1 + 6.0,
            "only around the click: {diffs:?}"
        );
    }
    assert!(diffs[22].0 <= noise, "gone after its time: {diffs:?}");
    assert!(diffs[23].0 <= noise, "gone after its time: {diffs:?}");
}

/// Without a view, the native engine's mouse reads give what NetLogo 7.0.4's headless
/// workspace gives, value for value: from the observer, a patch, a turtle and a command, as
/// the workspace runs them. Needs NetLogo 7.0.4 and the bridge jar (`LOGOS_BRIDGE_JAR`):
///
/// ```text
/// cargo test -p logos-native-bridge --test mouse_journal -- --ignored
/// ```
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn headless_mouse_reads_are_netlogos() {
    use logos_bridge_client::{BridgeConfig, find_netlogo_home};
    let home = find_netlogo_home("7.0.4").expect("NetLogo 7.0.4; set LOGOS_NETLOGO_HOME");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR").expect("LOGOS_BRIDGE_JAR");
    let netlogo = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar.into())).unwrap();
    let native = logos_native_bridge::start().unwrap();
    let reporters = [
        "(list mouse-down? mouse-inside? mouse-xcor mouse-ycor)",
        "[ (list mouse-down? mouse-inside? mouse-xcor mouse-ycor) ] of patch 3 -2",
        "[ (list mouse-xcor mouse-ycor) ] of turtle 0",
        "(word mouse-xcor \" \" mouse-ycor \" \" mouse-down? \" \" mouse-inside?)",
        "(list is-number? mouse-xcor is-boolean? mouse-down? (mouse-xcor = 0) (1 / (mouse-ycor + 1)))",
        "lit",
    ];
    let read = |b: &Bridge| {
        let ws = b.open_string(&model()).unwrap().workspace;
        b.command(ws, "random-seed 5 setup crt 1").unwrap();
        // A command, run as the workspace runs one, and code that waits on no click.
        b.command(ws, "set lit (list mouse-down? mouse-xcor mouse-ycor)")
            .unwrap();
        b.command(ws, "light-by-click").unwrap();
        format!("{:?}", b.observe(ws, &reporters).unwrap().values)
    };
    assert_eq!(read(&native), read(&netlogo));
}
