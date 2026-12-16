//! The run recorder (`src/recorder.rs`, `workspace.recordStart` and `workspace.recordStop`):
//! what its frames hold, and that recording changes nothing a model can see.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::Bridge;
use logos_bridge_client::protocol::{RunStreams, WorkspaceId};
use serde_json::{Value as Json, json};

const T: Duration = Duration::from_secs(60);

fn model(code: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-5" height="44" showTickCounter="true" patchSize="4.0" fontSize="10" wrappingAllowedY="true" width="44" minPxcor="-5" maxPycor="5" maxPxcor="5"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn open_code(bridge: &Bridge, code: &str) -> WorkspaceId {
    let open = bridge.open_string(&model(code)).expect("open");
    assert!(open.compiled, "{:?}", open.errors);
    open.workspace
}

fn out_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("logos-recorder-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn start(bridge: &Bridge, ws: WorkspaceId, mut params: Json) -> Json {
    params["workspace"] = json!(ws);
    bridge.call("workspace.recordStart", params, T).unwrap()
}

fn stop(bridge: &Bridge, ws: WorkspaceId) -> Json {
    bridge
        .call("workspace.recordStop", json!({ "workspace": ws }), T)
        .unwrap()
}

/// A GIF's frames as whole pictures (RGBA): each frame drawn over the one before, where it
/// isn't transparent, as a viewer shows them; with the width and each frame's delay.
struct Gif {
    width: usize,
    frames: Vec<Vec<u8>>,
    delays: Vec<u16>,
}

impl Gif {
    fn read(path: &Path) -> Gif {
        let mut opts = gif::DecodeOptions::new();
        opts.set_color_output(gif::ColorOutput::RGBA);
        let mut d = opts
            .read_info(std::fs::File::open(path).expect("the file"))
            .expect("a GIF");
        let (w, h) = (d.width() as usize, d.height() as usize);
        let mut canvas = vec![0u8; w * h * 4];
        let (mut frames, mut delays) = (Vec::new(), Vec::new());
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
            delays.push(f.delay);
        }
        Gif {
            width: w,
            frames,
            delays,
        }
    }

    fn pixel(&self, frame: usize, x: usize, y: usize) -> [u8; 3] {
        let o = (y * self.width + x) * 4;
        let p = &self.frames[frame][o..o + 3];
        [p[0], p[1], p[2]]
    }
}

const BLACK: [u8; 3] = [0, 0, 0];

/// An 11 by 11 world of 4-pixel patches: patch (x, y)'s middle pixel.
fn at(x: i32, y: i32) -> (usize, usize) {
    (((x + 5) * 4 + 2) as usize, ((5 - y) * 4 + 2) as usize)
}

const STATES: &str = "
    to setup clear-all create-turtles 1 [ setxy 0 0 set size 3 ] reset-ticks end
    to go
      ask patches [ set pcolor black ]
      ask patch 2 2 [ set pcolor green ]
      display
      ask patch -2 -2 [ set pcolor blue ]
      display
      ask patches [ set pcolor black ]
      tick
    end";

#[test]
fn every_display_is_a_frame_and_the_state_between_them_is_in_it() {
    let dir = out_dir("states");
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open_code(&bridge, STATES);
    bridge.command(ws, "setup").unwrap();
    let file = dir.join("display.gif");
    start(&bridge, ws, json!({ "path": file }));
    bridge.command(ws, "go").unwrap();
    let done = stop(&bridge, ws);
    assert_eq!(done["error"], Json::Null, "{done}");
    assert_eq!(done["frames"], 2, "{done}");
    assert_eq!(done["truncated"], Json::Null);
    let gif = Gif::read(&file);
    assert_eq!(gif.frames.len(), 2);
    let (gx, gy) = at(2, 2);
    let (bx, by) = at(-2, -2);
    // At the first display only the green patch is drawn; at the second both.
    assert_ne!(gif.pixel(0, gx, gy), BLACK);
    assert_eq!(gif.pixel(0, bx, by), BLACK);
    assert_ne!(gif.pixel(1, gx, gy), BLACK);
    assert_ne!(gif.pixel(1, bx, by), BLACK);

    // A recorder that took only the end of each tick (every tick, no display) sees none of
    // it: the end of the tick is all black. The tick frame comes after the displays here.
    let ws = open_code(&bridge, STATES);
    bridge.command(ws, "setup").unwrap();
    let file = dir.join("ticks.gif");
    start(&bridge, ws, json!({ "path": file, "everyTicks": 1 }));
    bridge.command(ws, "go").unwrap();
    let done = stop(&bridge, ws);
    assert_eq!(done["frames"], 3, "{done}");
    let gif = Gif::read(&file);
    assert_eq!(gif.frames.len(), 3);
    assert_eq!(gif.pixel(2, gx, gy), BLACK);
    assert_eq!(gif.pixel(2, bx, by), BLACK);
    assert_ne!(gif.pixel(1, bx, by), BLACK);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_run_takes_its_final_state_and_a_display_inside_a_run_without_streams_is_a_frame() {
    let dir = out_dir("run");
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open_code(&bridge, STATES);
    bridge.command(ws, "setup").unwrap();
    let file = dir.join("run.gif");
    // Display only: the displays of three iterations, then the final state of the run.
    start(&bridge, ws, json!({ "path": file }));
    let run = bridge
        .run(ws, "go", Some(3), &RunStreams::default())
        .unwrap();
    bridge.wait_run_finished(ws, run, T).unwrap();
    let done = stop(&bridge, ws);
    // 6 displays, and the final state, which is the last tick's: black like the world is.
    assert_eq!(done["frames"], 7, "{done}");
    let gif = Gif::read(&file);
    let (gx, gy) = at(2, 2);
    assert_ne!(gif.pixel(0, gx, gy), BLACK);
    assert_eq!(gif.frames.last().unwrap()[..3], [0, 0, 0]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Streaks drawn only between the first and last `display` of a procedure, as the Dust Bowl
/// model's blow-dust shows them (there the app draws them from the patch variables; here the
/// turtles' pens draw them in the drawing layer): the frames hold them, the end of the tick,
/// where they are gone, doesn't.
const STREAKS: &str = "
    to setup clear-all create-turtles 6 [ setxy -4 (who - 3) set heading 90 set color red set size 0.5 ] reset-ticks end
    to blow
      display
      repeat 3 [
        ask turtles [ pen-down fd 2 pen-up ]
        display
      ]
      clear-drawing
      ask turtles [ setxy -4 (who - 3) ]
    end
    to go blow tick end";

#[test]
fn streaks_between_displays_are_in_the_frames() {
    let dir = out_dir("streaks");
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open_code(&bridge, STREAKS);
    bridge.command(ws, "setup").unwrap();
    let file = dir.join("streaks.gif");
    start(&bridge, ws, json!({ "path": file, "everyTicks": 1 }));
    bridge.command(ws, "go").unwrap();
    let done = stop(&bridge, ws);
    // The first display, three with streaks, and the end of the tick.
    assert_eq!(done["frames"], 5, "{done}");
    let gif = Gif::read(&file);
    // The line from (-4, y) 2 patches east lies over the pixels between x = -3 and x = -2
    // (turtles are at -4, 4 pixels wide, so far from there).
    let streak = at(-2, -2);
    let count = |f: usize| {
        (0..gif.width)
            .flat_map(|x| (0..gif.width).map(move |y| (x, y)))
            .filter(|&(x, y)| gif.pixel(f, x, y) == [215, 50, 41])
            .count()
    };
    assert_eq!(gif.pixel(0, streak.0, streak.1), BLACK);
    let red: Vec<usize> = (0..5).map(count).collect();
    // No streak at the first display, more at each next, none at the end of the tick.
    assert!(
        red[1] > red[0] && red[2] > red[1] && red[3] > red[2],
        "{red:?}"
    );
    assert!(red[4] < red[3], "{red:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn limits_are_reported_and_an_mp4_is_written_by_extension() {
    let dir = out_dir("limits");
    let bridge = logos_native_bridge::start().unwrap();
    let code = "to setup clear-all create-turtles 3 end
        to go repeat 10 [ ask turtles [ rt random 360 fd 1 ] display ] end";
    let ws = open_code(&bridge, code);
    bridge.command(ws, "setup").unwrap();
    let file = dir.join("capped.gif");
    start(&bridge, ws, json!({ "path": file, "maxFrames": 4 }));
    bridge.command(ws, "random-seed 1 go").unwrap();
    let done = stop(&bridge, ws);
    assert_eq!(done["frames"], 4, "{done}");
    assert_eq!(done["framesDropped"], 6, "{done}");
    assert_eq!(done["truncated"], "frameCap");
    assert_eq!(done["sizeWarning"], false);
    Gif::read(&file);

    // The size of the picture: half as wide and high.
    let file = dir.join("half.gif");
    start(
        &bridge,
        ws,
        json!({ "path": file, "scale": 0.5, "fps": 25 }),
    );
    bridge.command(ws, "go").unwrap();
    let done = stop(&bridge, ws);
    assert_eq!(
        (done["width"].as_u64(), done["height"].as_u64()),
        (Some(22), Some(22))
    );
    let gif = Gif::read(&file);
    assert!(gif.delays.iter().all(|d| d % 4 == 0), "{:?}", gif.delays);

    let file = dir.join("movie.mp4");
    start(&bridge, ws, json!({ "path": file, "maxFrames": 5 }));
    bridge.command(ws, "go").unwrap();
    let done = stop(&bridge, ws);
    assert_eq!(done["frames"], 5, "{done}");
    assert_eq!(done["truncated"], "frameCap");
    let bytes = std::fs::read(&file).unwrap();
    assert_eq!(&bytes[4..8], b"ftyp");

    // Refusals.
    let bad = bridge.call(
        "workspace.recordStart",
        json!({ "workspace": ws, "path": dir.join("no").join("x.gif") }),
        T,
    );
    assert!(bad.is_err());
    let bad = bridge.call("workspace.recordStop", json!({ "workspace": ws }), T);
    assert!(bad.is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Display inside a procedure the JIT compiles (called often enough to be hot) is still a
/// call to the host every time.
#[test]
fn display_stays_a_real_call_in_hot_code() {
    let dir = out_dir("hot");
    let bridge = logos_native_bridge::start().unwrap();
    let code = "globals [ n ]
        to setup clear-all create-turtles 4 set n 0 end
        to bump ask turtles [ set heading heading + 1 ] set n n + 1 display end
        to go repeat 1500 [ bump ] end";
    for jit in [false, true] {
        let ws = open_code(&bridge, code);
        bridge
            .call(
                "workspace.engineOptions",
                json!({ "workspace": ws, "jit": jit }),
                T,
            )
            .unwrap();
        bridge.command(ws, "setup").unwrap();
        start(
            &bridge,
            ws,
            json!({ "path": dir.join("hot.gif"), "maxFrames": 10 }),
        );
        bridge.command(ws, "go").unwrap();
        let done = stop(&bridge, ws);
        let total = done["frames"].as_u64().unwrap() + done["framesDropped"].as_u64().unwrap();
        assert_eq!(total, 1500, "jit {jit}: {done}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// --- Equality: recording changes nothing ------------------------------------------------

const WALK: &str = "globals [ total ]
    turtles-own [ energy ]
    to setup clear-all random-seed 11 create-turtles 30 [ setxy random-xcor random-ycor set energy random 10 pen-down ]
      ask patches [ set pcolor random 140 ] reset-ticks end
    to wiggle ask turtles [ rt random 360 fd random-float 2 set energy energy + random 3 ] display end
    to go repeat 3 [ wiggle ] ask n-of 5 patches [ set pcolor random 140 ] set total total + random 100
      stamp-some tick end
    to stamp-some ask one-of turtles [ stamp ] if ticks mod 7 = 0 [ clear-drawing ] end";

const CHEM: &str = "patches-own [ chem ]
    to setup clear-all random-seed 5 ask patches [ set chem random-float 10 ]
      create-turtles 10 [ pen-down setxy random-xcor random-ycor ] reset-ticks end
    to go diffuse chem 0.3 ask patches [ set chem chem * 0.95 set pcolor scale-color green chem 0 10 ]
      ask turtles [ rt random-normal 0 30 fd 1 set chem chem + 5 ] tick end";

fn fire() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/conformance-models/Sample Models/Earth Science/Fire.nlogox");
    std::fs::read_to_string(path).expect("Fire")
}

const REPORTERS: [&str; 5] = [
    "count turtles",
    "sum [ pxcor * pcolor ] of patches",
    "ticks",
    "random 1000000",
    "random-float 1",
];

/// The same seeded run, once recording (a frame at each display and tick) and once not: the
/// numbers, the world file (which has the random state and the drawing) and the next random
/// numbers are the same.
fn equal_with_and_without_recording(name: &str, text: &str, jit: bool, by_run: bool) {
    let dir = out_dir(name);
    let bridge = logos_native_bridge::start().unwrap();
    let mut out = Vec::new();
    for recording in [true, false] {
        let open = bridge.open_string(text).expect("open");
        assert!(open.compiled, "{:?}", open.errors);
        let ws = open.workspace;
        bridge
            .call(
                "workspace.engineOptions",
                json!({ "workspace": ws, "jit": jit }),
                T,
            )
            .unwrap();
        if recording {
            start(
                &bridge,
                ws,
                json!({ "path": dir.join(format!("{name}.gif")), "everyTicks": 1, "scale": 0.5 }),
            );
        }
        bridge.command(ws, "random-seed 42 setup").unwrap();
        if by_run {
            let run = bridge
                .run(ws, "go", Some(30), &RunStreams::default())
                .unwrap();
            bridge.wait_run_finished(ws, run, T).unwrap();
        } else {
            bridge.command(ws, "repeat 30 [ go ]").unwrap();
        }
        let world = dir.join(format!("world-{recording}.csv"));
        bridge
            .call(
                "workspace.exportWorld",
                json!({ "workspace": ws, "path": world }),
                T,
            )
            .unwrap();
        let text = std::fs::read_to_string(&world).unwrap();
        let observed = bridge.observe(ws, &REPORTERS).unwrap();
        out.push((
            logos_native_bridge::world_hash::without_date(&text),
            format!("{:?}", observed.values),
        ));
        if recording {
            let done = stop(&bridge, ws);
            assert_eq!(done["error"], Json::Null, "{done}");
            assert!(
                done["frames"].as_u64().unwrap() >= if by_run { 30 } else { 1 },
                "{done}"
            );
        }
    }
    assert_eq!(out[0].1, out[1].1, "{name} jit {jit}: the numbers differ");
    assert!(
        out[0].0 == out[1].0,
        "{name} jit {jit}: the world files differ"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn recording_changes_nothing_a_model_can_see() {
    let fire = fire();
    for jit in [false, true] {
        for by_run in [false, true] {
            equal_with_and_without_recording("walk", &model(WALK), jit, by_run);
            equal_with_and_without_recording("chem", &model(CHEM), jit, by_run);
            equal_with_and_without_recording("fire", &fire, jit, by_run);
        }
    }
}

// --- Further cases -------------------------------------------------------------------

use logos_bridge_client::protocol::{DataFrame, SnapshotSpec, StreamRate};

/// The view the workspace has now, as a stream's frame has it.
fn view_now(bridge: &Bridge, ws: WorkspaceId) -> Vec<u8> {
    // Frames the run's stream sent are still queued.
    while bridge.next_data_frame(Duration::from_millis(100)).is_some() {}
    bridge
        .command_and_snapshot(
            ws,
            "",
            SnapshotSpec {
                view: true,
                agents: false,
            },
            T,
        )
        .unwrap();
    for _ in 0..50 {
        if let Some(DataFrame::View(v)) = bridge.next_data_frame(Duration::from_millis(200)) {
            return v.rgba;
        }
    }
    panic!("no view frame");
}

const PENS: &str = "to setup clear-all create-turtles 3 [ pd set size 2 ] reset-ticks end
    to go ask turtles [ rt random 360 fd 1 if random 10 = 0 [ stamp ] ] display
      if ticks mod 9 = 8 [ clear-drawing ] tick end";

/// Recording takes nothing from the world's drawing: with a view stream attached, the view
/// the workspace has after the run and the world file (with the drawing) are the same.
#[test]
fn recording_leaves_the_worlds_drawing_alone() {
    let dir = out_dir("pens");
    let bridge = logos_native_bridge::start().unwrap();
    let mut seen = Vec::new();
    for recording in [true, false] {
        let ws = open_code(&bridge, PENS);
        bridge.command(ws, "random-seed 5 setup").unwrap();
        if recording {
            start(
                &bridge,
                ws,
                json!({ "path": dir.join("pens.gif"), "everyTicks": 1 }),
            );
        }
        let streams = RunStreams {
            view: Some(StreamRate::new(1000.0)),
            ..RunStreams::default()
        };
        let run = bridge.run(ws, "go", Some(40), &streams).unwrap();
        bridge.wait_run_finished(ws, run, T).unwrap();
        let world = dir.join(format!("world-{recording}.csv"));
        bridge
            .call(
                "workspace.exportWorld",
                json!({ "workspace": ws, "path": world }),
                T,
            )
            .unwrap();
        let text = std::fs::read_to_string(&world).unwrap();
        seen.push((
            logos_native_bridge::world_hash::without_date(&text),
            view_now(&bridge, ws),
        ));
        if recording {
            let done = stop(&bridge, ws);
            assert_eq!(done["error"], Json::Null, "{done}");
            // The pen trails and stamps are in the frames: some frame has pixels that are
            // neither the plain patches' black nor a turtle's color alone.
            let gif = Gif::read(&dir.join("pens.gif"));
            let colors = |f: usize| {
                let mut seen = std::collections::BTreeSet::new();
                for p in gif.frames[f].chunks(4) {
                    seen.insert([p[0], p[1], p[2]]);
                }
                seen.len()
            };
            assert!(colors(gif.frames.len() - 1) > 2);
        }
    }
    assert!(seen[0].0 == seen[1].0, "the world files differ");
    assert!(seen[0].1 == seen[1].1, "the views differ");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Frames at the end of ticks come again after ticks start over (`setup`).
#[test]
fn tick_frames_come_again_after_the_ticks_start_over() {
    let dir = out_dir("again");
    let bridge = logos_native_bridge::start().unwrap();
    let code = "to setup clear-all create-turtles 2 reset-ticks end
        to go ask turtles [ rt random 360 fd 1 ] tick end";
    let ws = open_code(&bridge, code);
    start(
        &bridge,
        ws,
        json!({ "path": dir.join("again.gif"), "everyTicks": 5, "fps": 20 }),
    );
    let go = |n: u64| {
        let run = bridge
            .run(ws, "go", Some(n), &RunStreams::default())
            .unwrap();
        bridge.wait_run_finished(ws, run, T).unwrap();
    };
    bridge.command(ws, "setup").unwrap();
    go(50);
    bridge.command(ws, "setup").unwrap();
    go(20);
    let done = stop(&bridge, ws);
    // setup (ticks 0), ticks 5, 10 .. 50; setup again (ticks went back), 5, 10, 15, 20.
    assert_eq!(done["frames"], 1 + 10 + 1 + 4, "{done}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The end of a run is its last state, with no tick counter too.
#[test]
fn the_last_frame_of_a_tickless_run_is_the_world_at_its_end() {
    let dir = out_dir("tickless");
    let bridge = logos_native_bridge::start().unwrap();
    let code =
        "to setup clear-all create-turtles 4 [ setxy random-xcor random-ycor set size 2 ] end
        to go ask turtles [ rt random 360 fd 1 ] end";
    let ws = open_code(&bridge, code);
    bridge.command(ws, "random-seed 9 setup").unwrap();
    let file = dir.join("tickless.gif");
    start(&bridge, ws, json!({ "path": file, "everyTicks": 5 }));
    let run = bridge
        .run(ws, "go", Some(7), &RunStreams::default())
        .unwrap();
    bridge.wait_run_finished(ws, run, T).unwrap();
    let after = view_now(&bridge, ws);
    let done = stop(&bridge, ws);
    // Iterations 1 and 6, and the end of the run.
    assert_eq!(done["frames"], 3, "{done}");
    let gif = Gif::read(&file);
    assert!(
        gif.frames.last().unwrap() == &after,
        "the last frame isn't the last state"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bad_record_requests_are_refused_and_the_model_file_is_safe() {
    let dir = out_dir("refused");
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open_code(&bridge, "to setup clear-all end");
    let model = dir.join("model.nlogox");
    std::fs::write(&model, "the model").unwrap();
    let refused = |params: Json| {
        let mut params = params;
        params["workspace"] = json!(ws);
        let r = bridge.call("workspace.recordStart", params.clone(), T);
        assert!(r.is_err(), "{params} was accepted");
    };
    refused(json!({ "path": model }));
    refused(json!({ "path": dir.join("a.png") }));
    refused(json!({ "path": dir.join("noext") }));
    refused(json!({ "path": 5 }));
    for bad in [
        json!({ "maxBytes": 0 }),
        json!({ "fps": 0 }),
        json!({ "fps": 1000 }),
        json!({ "fps": "10" }),
        json!({ "everyTicks": "5" }),
        json!({ "everyTicks": 0 }),
        json!({ "maxFrames": 1.5 }),
        json!({ "maxFrames": 0 }),
        json!({ "scale": 2 }),
        json!({ "scale": 0 }),
    ] {
        let mut p = bad;
        p["path"] = json!(dir.join("ok.gif"));
        refused(p);
    }
    assert_eq!(std::fs::read_to_string(&model).unwrap(), "the model");
    assert!(!dir.join("ok.gif").exists());
    // And nothing is recording.
    assert!(
        bridge
            .call("workspace.recordStop", json!({ "workspace": ws }), T)
            .is_err()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A workspace disposed while it records still leaves a GIF with its frames.
#[test]
fn a_recording_is_a_file_when_the_workspace_is_disposed() {
    let dir = out_dir("dispose");
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open_code(&bridge, STATES);
    bridge.command(ws, "setup").unwrap();
    let file = dir.join("disposed.gif");
    start(&bridge, ws, json!({ "path": file }));
    bridge.command(ws, "go").unwrap();
    bridge
        .call("workspace.dispose", json!({ "workspace": ws }), T)
        .unwrap();
    let mut frames = 0;
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(100));
        let ok = std::panic::catch_unwind(|| Gif::read(&file).frames.len());
        if let Ok(n) = ok
            && n == 2
        {
            frames = n;
            break;
        }
    }
    assert_eq!(frames, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

// --- PNG files and more cases ---------------------------------------------------------------------

fn read_png(path: &Path) -> Vec<u8> {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    buf.truncate(info.buffer_size());
    buf
}

/// With no view stream, a recording has the pen's lines.
#[test]
fn pen_lines_are_in_a_recording_with_no_stream() {
    let dir = out_dir("nostream");
    let bridge = logos_native_bridge::start().unwrap();
    let code =
        "to setup clear-all reset-ticks create-turtles 1 [ pd setxy -4 0 set heading 90 ] end
        to go ask turtles [ fd 8 ] tick end";
    let ws = open_code(&bridge, code);
    bridge.command(ws, "setup").unwrap();
    let file = dir.join("line.gif");
    start(&bridge, ws, json!({ "path": file, "everyTicks": 1 }));
    bridge.command(ws, "go").unwrap();
    let done = stop(&bridge, ws);
    assert_eq!(done["frames"], 1, "{done}");
    let gif = Gif::read(&file);
    let (x, _) = at(-1, 0);
    assert!((18..26).any(|y| gif.pixel(0, x, y) != BLACK), "no line");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A path as the inside of a NetLogo string literal, where a backslash starts an escape.
fn nl_string(path: &Path) -> String {
    path.display().to_string().replace('\\', "\\\\")
}

/// What changes the drawing besides a pen moving (`clear-drawing`, `clear-all`,
/// `import-drawing`) leaves the recorder's picture the same as `export-view`'s.
#[test]
fn drawing_that_is_cleared_or_imported_is_as_export_view_has_it() {
    let dir = out_dir("mutators");
    let image = dir.join("in.png");
    let mut rgba = vec![0u8; 44 * 44 * 4];
    for (i, p) in rgba.chunks_mut(4).enumerate() {
        let x = i % 44;
        p.copy_from_slice(&[40, 90 + x as u8, 200, 255]);
    }
    logos_native_bridge::render::write_png(&image, 44, 44, &rgba).unwrap();
    let view = dir.join("view.png");
    let code = format!(
        "to setup clear-all create-turtles 1 [ pd set size 0.1 setxy -3 -3 set heading 90 ] end
        to draw ask turtles [ pd fd 4 rt 90 ] end
        to m-clear clear-drawing end
        to m-all clear-all create-turtles 1 [ pd set size 0.1 setxy 3 3 set heading 270 ] end
        to m-import import-drawing \"{}\" end
        to shot export-view \"{}\" end",
        nl_string(&image),
        nl_string(&view)
    );
    let bridge = logos_native_bridge::start().unwrap();
    for mutate in ["m-clear", "m-all", "m-import"] {
        let ws = open_code(&bridge, &code);
        let file = dir.join(format!("{mutate}.gif"));
        start(&bridge, ws, json!({ "path": file }));
        bridge.command(ws, "setup draw display").unwrap();
        bridge.command(ws, mutate).unwrap();
        bridge.command(ws, "draw display shot").unwrap();
        let done = stop(&bridge, ws);
        assert_eq!(done["frames"], 2, "{mutate}: {done}");
        let gif = Gif::read(&file);
        assert!(
            read_png(&view) == gif.frames[1],
            "{mutate}: the recorded frame isn't export-view's"
        );
        assert_ne!(gif.frames[0], gif.frames[1]);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A view that changes size part way isn't recorded after it, and nothing breaks.
#[test]
fn a_resized_view_ends_the_pictures_not_the_run() {
    let dir = out_dir("resized");
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open_code(
        &bridge,
        "to setup clear-all create-turtles 1 [ pd ] end
         to go ask turtles [ fd 1 ] display end
         to grow resize-world -6 6 -6 6 end",
    );
    let file = dir.join("resized.gif");
    start(&bridge, ws, json!({ "path": file }));
    bridge.command(ws, "setup go").unwrap();
    bridge.command(ws, "grow go go").unwrap();
    let done = stop(&bridge, ws);
    assert_eq!(done["error"], Json::Null, "{done}");
    assert_eq!(done["frames"], 1, "{done}");
    assert_eq!(done["framesSkippedResized"], 2, "{done}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A run that stops with an error part way through an iteration still has its last state.
#[test]
fn a_run_that_ends_in_an_error_still_gets_its_last_frame() {
    let dir = out_dir("errors");
    let bridge = logos_native_bridge::start().unwrap();
    let code = "to setup clear-all create-turtles 3 [ set size 2 setxy random-xcor random-ycor ] reset-ticks end
        to go ask turtles [ fd 1 ] tick if ticks = 3 [ ask turtles [ fd 2 ] error \"boom\" ] end";
    let ws = open_code(&bridge, code);
    bridge.command(ws, "random-seed 4 setup").unwrap();
    let file = dir.join("err.gif");
    start(&bridge, ws, json!({ "path": file, "everyTicks": 1 }));
    let run = bridge
        .run(ws, "go", Some(10), &RunStreams::default())
        .unwrap();
    let finished = bridge.wait_run_finished(ws, run, T).unwrap();
    assert_eq!(format!("{:?}", finished.reason), "Error");
    let done = stop(&bridge, ws);
    let after = view_now(&bridge, ws);
    // Ticks 1 and 2 at the end of their iterations, the last state after the error: the
    // iteration of tick 3 moved the turtles again before it failed.
    assert_eq!(done["frames"], 3, "{done}");
    let gif = Gif::read(&file);
    assert!(gif.frames.last().unwrap() == &after);
    let _ = std::fs::remove_dir_all(&dir);
}

fn headless(code: &str) -> logos_engine_native::Model {
    use logos_engine_native::{Interface, Model, Topology};
    let language = std::sync::Arc::new(
        logos_syntax::Language::from_table(&logos_syntax::builtin::table()).unwrap(),
    );
    let interface = Interface {
        globals: Vec::new(),
        plots: Vec::new(),
    };
    let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
    Model::new(language, &[code], &interface, topology, 0).unwrap()
}

/// `attach` takes nothing from a host that keeps the drawing already, and gives back what it
/// asked for.
#[test]
fn attach_does_not_replace_a_drawing_a_stream_keeps() {
    use logos_native_bridge::recorder::{attach, detach};
    let code = "to draw crt 1 [ pd fd 5 ] end
        to long ask turtles [ repeat 10000 [ fd 1 ] ] end";
    // A stream keeps the drawing.
    let mut model = headless(code);
    model.world_mut().record_drawing(true);
    model.run("draw").unwrap();
    let before = model.world().pending_drawing().len();
    assert!(before > 0);
    let turned_on = attach(&mut model, Default::default());
    assert!(!turned_on);
    assert_eq!(model.world().pending_drawing().len(), before);
    detach(&mut model, turned_on);
    assert!(model.world().drawing_kept());
    // Nothing does: the recorder asks, and gives it back.
    let mut model = headless(code);
    let turned_on = attach(&mut model, Default::default());
    assert!(turned_on);
    model.run("draw").unwrap();
    assert!(!model.world().pending_drawing().is_empty());
    detach(&mut model, turned_on);
    model.run("long").unwrap();
    assert!(model.world().pending_drawing().is_empty());
}

/// The real Dust Bowl model (`LOGOS_DUSTBOWL_MODEL` names its `.nlogox`, with its
/// `dustbowl-data` beside it; `LOGOS_DUSTBOWL_OUT` a folder for the pictures): seed 1935 to
/// month 70, the month of 6 dust days, with and without recording the last month's displays.
/// Run with `--ignored`.
#[test]
#[ignore = "needs the Dust Bowl model"]
fn dust_bowl_month_70_is_the_same_recorded() {
    let Ok(model) = std::env::var("LOGOS_DUSTBOWL_MODEL") else {
        panic!("LOGOS_DUSTBOWL_MODEL names the model");
    };
    let out = PathBuf::from(
        std::env::var("LOGOS_DUSTBOWL_OUT")
            .unwrap_or_else(|_| out_dir("dust").display().to_string()),
    );
    std::fs::create_dir_all(&out).unwrap();
    let bridge = logos_native_bridge::start().unwrap();
    let metrics = [
        "dust-days-this-month",
        "count homesteads",
        "count patches with [ land-use = \"field\" ]",
        "sum [ topsoil ] of patches",
        "sum [ drift ] of patches",
        "random-float 1",
    ];
    let mut seen = Vec::new();
    for recording in [true, false] {
        let ws = bridge.open(&model).expect("open").workspace;
        bridge
            .command_with_timeout(ws, "set show-wind? true random-seed 1935 setup", T * 10)
            .unwrap();
        bridge
            .command_with_timeout(ws, "repeat 69 [ go ]", T * 20)
            .unwrap();
        if recording {
            start(
                &bridge,
                ws,
                json!({ "path": out.join("month70.gif"), "fps": 10 }),
            );
        }
        bridge.command_with_timeout(ws, "go", T * 10).unwrap();
        let values = bridge.observe(ws, &metrics).unwrap();
        println!("recording {recording}: {:?}", values.values);
        seen.push(format!("{:?}", values.values));
        if recording {
            let done = stop(&bridge, ws);
            println!("{done}");
        }
    }
    assert_eq!(seen[0], seen[1]);
    let gif = Gif::read(&out.join("month70.gif"));
    println!("frames in the file: {}", gif.frames.len());
    let side = gif.width;
    let height = gif.frames[0].len() / 4 / side;
    for (name, i) in [
        ("first", 0),
        ("middle", gif.frames.len() / 2),
        ("last", gif.frames.len() - 1),
    ] {
        logos_native_bridge::render::write_png(
            &out.join(format!("frame-{name}.png")),
            side as u32,
            height as u32,
            &gif.frames[i],
        )
        .unwrap();
    }
}

// --- Overlays ------------------------------------------------------------------

const WIND: &str = "globals [ on? ]
    patches-own [ wx wy ]
    ; @view-overlay wind vector wx wy max=1 speed=6 particles=1 color=#ff0000 show=on?
    to setup clear-all set on? true ask patches [ set wx 1 set wy 0 ] reset-ticks end
    to go display tick end";

/// Pixels that are streaks of the overlay above: red over the black view, in any strength.
fn red_pixels(gif: &Gif, frame: usize) -> usize {
    gif.frames[frame]
        .chunks(4)
        .filter(|p| p[0] > 0 && p[1] == 0 && p[2] == 0)
        .count()
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

fn record_wind(bridge: &Bridge, file: &Path, setup: &str) -> Gif {
    let ws = open_code(bridge, WIND);
    bridge.command(ws, setup).unwrap();
    start(bridge, ws, json!({ "path": file, "fps": 10 }));
    bridge.command(ws, "repeat 3 [ go ]").unwrap();
    let done = stop(bridge, ws);
    assert_eq!(done["error"], Json::Null, "{done}");
    assert_eq!(done["frames"], 3, "{done}");
    Gif::read(file)
}

#[test]
fn overlay_streaks_are_in_the_frames_only_while_shown_and_are_the_same_every_time() {
    let dir = out_dir("overlay");
    let bridge = logos_native_bridge::start().unwrap();
    let a = record_wind(&bridge, &dir.join("a.gif"), "setup");
    let b = record_wind(&bridge, &dir.join("b.gif"), "setup");
    // Streaks are drawn at every display: 121 particles of 4000 at most, a streak of about
    // 7 pixels each, over a view of 44 by 44 pixels.
    for f in 0..3 {
        let n = red_pixels(&a, f);
        assert!(n > 100, "frame {f}: {n} red pixels");
    }
    // The particles move between frames.
    assert_ne!(a.frames[0], a.frames[1]);
    // The same run, the same pictures, byte for byte, and the same file.
    assert_eq!(a.frames, b.frames);
    assert_eq!(
        std::fs::read(dir.join("a.gif")).unwrap(),
        std::fs::read(dir.join("b.gif")).unwrap()
    );
    // The pictures are what the spec says (the golden: streaks of `overlay_draw.rs` for this
    // field, the seed of the name `wind`, a frame every tenth of a second).
    let golden: Vec<u64> = a.frames.iter().map(|f| fnv(f)).collect();
    println!("golden {golden:?}");
    assert_eq!(golden, GOLDEN, "the streaks changed");
    // `show=on?` false: nothing is drawn, and the pictures are the plain view.
    let off = record_wind(&bridge, &dir.join("off.gif"), "setup set on? false");
    // (Frames that are the same make one in the file.)
    for f in 0..off.frames.len() {
        assert_eq!(red_pixels(&off, f), 0);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

const GOLDEN: [u64; 3] = [
    13_061_639_456_448_676_406,
    15_507_126_317_003_918_852,
    16_991_230_676_489_951_448,
];

const OVERLAID: &str = "globals [ total ]
    patches-own [ wx wy ]
    ; @view-overlay wind vector wx wy speed=4 particles=2 color=white show=blowing?
    turtles-own [ energy ]
    to setup clear-all random-seed 3 create-turtles 12 [ setxy random-xcor random-ycor pen-down ] reset-ticks end
    to-report blowing? report any? turtles with [ xcor > 0 ] end
    to wind-up ask patches [ set wx random-float 2 - 1 set wy random-float 2 - 1 ] display end
    to go wind-up ask turtles [ rt random 360 fd 1 ] set total total + random 10 display tick end";

#[test]
fn overlays_change_nothing_a_model_can_see() {
    for jit in [false, true] {
        for by_run in [false, true] {
            equal_with_and_without_recording("overlaid", &model(OVERLAID), jit, by_run);
        }
    }
}
