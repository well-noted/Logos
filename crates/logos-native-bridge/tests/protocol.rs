//! The native bridge through the same client the app uses (`logos_bridge_client::Bridge`):
//! the protocol's methods, notifications and frames on the native engine, no NetLogo needed.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use logos_bridge_client::protocol::{
    DataFrame, NlValue, ObserveStream, RunEnd, RunStreams, SnapshotSpec, StreamRate, WorkspaceId,
};
use logos_bridge_client::{Bridge, ClientError};
use logos_native_bridge::server::FIRST_WORKSPACE;

fn fire() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/conformance-models/Sample Models/Earth Science/Fire.nlogox")
}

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

fn number(v: &Result<NlValue, logos_bridge_client::protocol::RpcError>) -> f64 {
    match v {
        Ok(NlValue::Number(n)) => *n,
        other => panic!("not a number: {other:?}"),
    }
}

fn rpc_code(e: ClientError) -> (i64, String, serde_json::Value) {
    match e {
        ClientError::Rpc(e) => (e.code, e.message, e.data.unwrap_or_default()),
        other => panic!("not an error response: {other}"),
    }
}

#[test]
fn fire_runs_as_it_does_on_the_engine() {
    let bridge = logos_native_bridge::start().expect("start");
    assert!(bridge.is_in_process());
    assert!(
        bridge
            .hello()
            .bridge_version
            .starts_with("logos-native-bridge")
    );
    let open = bridge.open(fire()).expect("open");
    assert!(open.compiled, "{:?}", open.errors);
    assert!(open.workspace.0 >= FIRST_WORKSPACE);
    let ws = open.workspace;
    bridge
        .command_and_snapshot(
            ws,
            "random-seed 42 setup",
            SnapshotSpec {
                view: true,
                agents: true,
            },
            Duration::from_secs(30),
        )
        .expect("setup");
    let mut view = None;
    let mut agents = None;
    let deadline = Instant::now() + Duration::from_secs(5);
    while (view.is_none() || agents.is_none()) && Instant::now() < deadline {
        match bridge.next_data_frame(Duration::from_millis(200)) {
            Some(DataFrame::View(v)) => view = Some(v),
            Some(DataFrame::Agents(a)) => agents = Some(a),
            None => {}
        }
    }
    let view = view.expect("a view frame");
    let agents = agents.expect("an agent frame");
    assert_eq!((view.run, view.sequence), (0, 0));
    // Fire's world is 251 by 251 patches of 2 pixels.
    assert_eq!((view.width, view.height), (502, 502));
    assert_eq!(agents.patch_rgba.len(), 251 * 251 * 4);
    let run = bridge
        .run(ws, "go", Some(10), &RunStreams::default())
        .expect("run");
    let finished = bridge
        .wait_run_finished(ws, run, Duration::from_secs(60))
        .expect("finished");
    assert_eq!(finished.reason, RunEnd::Completed);
    assert_eq!((finished.iterations, finished.ticks), (10, Some(10.0)));
    let observed = bridge
        .observe(ws, &["burned-trees", "count fires"])
        .expect("observe");
    assert_eq!(observed.ticks, Some(10.0));

    // The same model on the engine directly gives the same numbers.
    let language = logos_experiment::native::find_primitive_table(&fire())
        .language()
        .unwrap();
    let want = std::thread::Builder::new()
        .stack_size(512 << 20)
        .spawn(move || {
            let mut m = logos_experiment::native::open_model(&language, &fire(), 0).unwrap();
            m.run("random-seed 42 setup").unwrap();
            for _ in 0..10 {
                m.run("go").unwrap();
            }
            let mut n = |r: &str| match m.report(r).unwrap() {
                logos_engine_native::Value::Number(n) => n,
                other => panic!("{other:?}"),
            };
            (n("burned-trees"), n("count fires"))
        })
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(
        (number(&observed.values[0]), number(&observed.values[1])),
        want
    );
    bridge.dispose(ws).expect("dispose");
    assert!(matches!(
        bridge.command(ws, "show 1").map_err(rpc_code),
        Err((1003, _, _))
    ));
    bridge.shutdown().expect("shutdown");
}

fn open_code(bridge: &Bridge, code: &str) -> WorkspaceId {
    let open = bridge.open_string(&model(code)).expect("open");
    assert!(open.compiled, "{:?}", open.errors);
    open.workspace
}

#[test]
fn output_comes_before_the_response_and_says_where_it_goes() {
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open_code(&bridge, "");
    bridge
        .command(ws, "print \"hi\" output-show 2 type 3")
        .expect("command");
    let mut seen = Vec::new();
    while let Some(n) = bridge.try_notification() {
        if n.method == "workspace.output" {
            seen.push((
                n.params["text"].as_str().unwrap().to_owned(),
                n.params["outputArea"].as_bool().unwrap(),
            ));
        }
    }
    assert_eq!(
        seen,
        [
            ("hi\n".to_owned(), false),
            ("observer: 2\n".to_owned(), true),
            ("3".to_owned(), false)
        ]
    );
}

#[test]
fn errors_have_netlogo_codes_and_positions() {
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open_code(&bridge, "to go tick end");
    // A compile error, with its place in the text as typed (UTF-16 units).
    let (code, message, data) = rpc_code(bridge.command(ws, "show 1 + foo").unwrap_err());
    assert_eq!(code, 1001);
    assert!(message.contains("FOO"), "{message}");
    assert_eq!(
        (data["span"]["start"].as_u64(), data["span"]["end"].as_u64()),
        (Some(9), Some(12))
    );
    // `1 / 0` is folded when the code compiles, so NetLogo refuses it as a compile error.
    let (code, message, _) = rpc_code(bridge.command(ws, "show 1 / 0").unwrap_err());
    assert_eq!((code, message.as_str()), (1001, "Division by zero."));
    // A runtime error, in NetLogo's words.
    let (code, message, _) = rpc_code(bridge.command(ws, "show 1 / (random 1)").unwrap_err());
    assert_eq!((code, message.as_str()), (1002, "Division by zero."));
    // A run that fails ends with the error.
    let run = bridge
        .run(ws, "go", None, &RunStreams::default())
        .expect("run");
    let finished = bridge
        .wait_run_finished(ws, run, Duration::from_secs(10))
        .unwrap();
    assert_eq!(finished.reason, RunEnd::Error);
    assert_eq!(finished.iterations, 0);
    let error = finished.error.expect("the error");
    assert_eq!(error["code"].as_i64(), Some(1002));
    assert!(
        error["message"].as_str().unwrap().contains("RESET-TICKS"),
        "{error}"
    );
    // A model whose code doesn't compile still opens, with the error and its place.
    let open = bridge
        .open_string(&model("to setup\n  crt 1 [ fd foo ]\nend"))
        .unwrap();
    assert!(!open.compiled);
    let first = &open.errors[0];
    assert!(first.message.contains("FOO"), "{}", first.message);
    assert_eq!((first.span.start, first.span.end), (22, 25));
}

#[test]
fn a_forever_run_answers_between_iterations_and_stops() {
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open_code(
        &bridge,
        "globals [ g ]\nto setup reset-ticks end\nto go set g g + 1 tick end",
    );
    bridge.command(ws, "setup").unwrap();
    let streams = RunStreams {
        view: Some(StreamRate::new(1000.0)),
        agents: None,
        observe: Some(ObserveStream {
            reporters: vec!["g".into()],
            every_ticks: 1,
        }),
    };
    let run = bridge.run(ws, "go", None, &streams).expect("run");
    // Commands and reporters are answered between iterations.
    std::thread::sleep(Duration::from_millis(50));
    bridge
        .command(ws, "set g 1000000")
        .expect("command during the run");
    let seen = bridge.observe(ws, &["g >= 1000000"]).unwrap();
    assert!(matches!(seen.values[0], Ok(NlValue::Boolean(true))));
    // Other requests are refused while it runs.
    let (code, _, data) = rpc_code(bridge.recompile(ws, "", true, None).unwrap_err());
    assert_eq!((code, data["run"].as_u64()), (1005, Some(run)));
    bridge.stop(ws).unwrap();
    let finished = bridge
        .wait_run_finished(ws, run, Duration::from_secs(10))
        .unwrap();
    assert_eq!(finished.reason, RunEnd::Halted);
    assert!(finished.iterations > 0);
    let mut observed = 0;
    while let Some(n) = bridge.try_notification() {
        observed += usize::from(n.method == "run.observed");
    }
    assert!(observed > 0);
    let mut frames = 0;
    while let Some(DataFrame::View(v)) = bridge.try_data_frame() {
        assert_eq!(v.run as u64, run);
        frames += 1;
    }
    assert!(frames >= 2, "the first and the last frames: {frames}");
}

/// A `display` inside an iteration sends a frame of the run's streams and answers the
/// observations that wait, so a client sees and reads the world part way through a step.
#[test]
fn a_display_inside_an_iteration_sends_frames_and_answers_observations() {
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open_code(
        &bridge,
        "globals [ blowing? drawn ]
to setup clear-all set blowing? false reset-ticks end
         to go set blowing? true repeat 150 [ set drawn drawn + 1 display wait 0.004 ]
         set blowing? false tick end",
    );
    bridge.command(ws, "setup").unwrap();
    let streams = RunStreams {
        view: Some(StreamRate::new(1000.0)),
        agents: Some(StreamRate::new(1000.0)),
        observe: None,
    };
    let run = bridge.run(ws, "go", Some(1), &streams).expect("run");
    // Asked during the one iteration: answered at a display, where the storm blows. An answer
    // from before the iteration began (nothing drawn yet) is asked again.
    let mut asked = 0;
    let (during, drawn) = loop {
        std::thread::sleep(Duration::from_millis(20));
        let during = bridge.observe(ws, &["blowing?", "drawn"]).unwrap();
        let Ok(NlValue::Number(drawn)) = during.values[1] else {
            panic!("drawn: {:?}", during.values[1]);
        };
        asked += 1;
        if drawn > 0.0 || asked >= 500 {
            break (during, drawn);
        }
    };
    assert!(matches!(during.values[0], Ok(NlValue::Boolean(true))));
    assert!(drawn > 0.0 && drawn < 150.0, "drawn {drawn}");
    let finished = bridge
        .wait_run_finished(ws, run, Duration::from_secs(30))
        .unwrap();
    assert_eq!(finished.reason, RunEnd::Completed);
    // The first frame, one at each display, and the last: far more than an iteration's two.
    let (mut views, mut agents) = (0u64, 0u64);
    while let Some(frame) = bridge.try_data_frame() {
        match frame {
            DataFrame::View(v) => {
                assert_eq!(v.sequence, views, "view frames are numbered in order");
                views += 1;
            }
            DataFrame::Agents(a) => {
                assert_eq!(a.sequence, agents, "agent frames are numbered in order");
                agents += 1;
            }
        }
    }
    assert!(views > 100, "view frames {views}");
    assert!(agents > 100, "agent frames {agents}");
    // After the iteration an observation reads the end state as before.
    let after = bridge.observe(ws, &["blowing?", "drawn"]).unwrap();
    assert!(matches!(after.values[0], Ok(NlValue::Boolean(false))));
    assert!(matches!(after.values[1], Ok(NlValue::Number(n)) if n == 150.0));
}

/// Frames and observations at a display leave the model's random numbers alone, and a command
/// that came during an iteration still runs after it, before any observation behind it.
#[test]
fn display_frames_do_not_change_the_run() {
    let code = "globals [ total mark ]
        to setup clear-all random-seed 7 create-turtles 20 reset-ticks end
        to go repeat 5 [ ask turtles [ rt random 360 fd 1 ]
        set total total + random 1000 display ] tick end";
    let reporters = [
        "total",
        "ticks",
        "sum [ xcor ] of turtles",
        "random 1000000",
    ];
    let bridge = logos_native_bridge::start().unwrap();
    let a = open_code(&bridge, code);
    let b = open_code(&bridge, code);
    bridge.command(a, "setup").unwrap();
    bridge.command(b, "setup").unwrap();
    let streams = RunStreams {
        view: Some(StreamRate::new(1000.0)),
        agents: Some(StreamRate::new(1000.0)),
        observe: None,
    };
    let run = bridge.run(a, "go", Some(20), &streams).expect("run");
    // Observations with random numbers of their own, some answered at a display.
    for _ in 0..20 {
        bridge.observe(a, &["random 100"]).unwrap();
    }
    // A command waits for the iteration to end, and the observation after it sees it.
    bridge.command(a, "set mark ticks").unwrap();
    let seen = bridge.observe(a, &["mark = ticks"]).unwrap();
    assert!(matches!(seen.values[0], Ok(NlValue::Boolean(true))));
    bridge
        .wait_run_finished(a, run, Duration::from_secs(30))
        .unwrap();
    bridge.command(b, "repeat 20 [ go ]").unwrap();
    let ran = bridge.observe(a, &reporters).unwrap();
    let stepped = bridge.observe(b, &reporters).unwrap();
    assert_eq!(format!("{:?}", ran.values), format!("{:?}", stepped.values));
}

#[test]
fn a_stop_condition_ends_the_run() {
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open_code(&bridge, "to setup reset-ticks end\nto go tick end");
    bridge.command(ws, "setup").unwrap();
    let options = logos_bridge_client::protocol::RunOptions {
        stop_when: Some("ticks = 7".into()),
        ..Default::default()
    };
    let run = bridge
        .run_with(ws, "go", None, &RunStreams::default(), &options)
        .unwrap();
    let finished = bridge
        .wait_run_finished(ws, run, Duration::from_secs(10))
        .unwrap();
    assert_eq!(
        (finished.reason, finished.ticks),
        (RunEnd::Condition, Some(7.0))
    );
}

#[test]
fn apply_keeps_the_world_when_the_declarations_stay() {
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open_code(&bridge, "globals [ g ]\nto setup set g 5 crt 3 end");
    bridge.command(ws, "setup").unwrap();
    let same = bridge
        .recompile(
            ws,
            "globals [ g ]\nto setup set g 6 end\nto twice set g g * 2 end",
            false,
            None,
        )
        .unwrap();
    assert!(same.applied && !same.world_cleared);
    bridge.command(ws, "twice").unwrap();
    let seen = bridge.observe(ws, &["g", "count turtles"]).unwrap();
    assert_eq!(
        (number(&seen.values[0]), number(&seen.values[1])),
        (10.0, 3.0)
    );
    // A dry run says what a new declaration list would lose.
    let dry = bridge.recompile(ws, "to setup end", true, None).unwrap();
    assert!(!dry.applied);
    assert_eq!(dry.losses.len(), 1);
    assert_eq!(
        (dry.losses[0].kind.as_str(), dry.losses[0].name.as_str()),
        ("global", "G")
    );
    // A compile error leaves the code as it was.
    let (code, _, _) = rpc_code(
        bridge
            .recompile(ws, "to setup fd foo end", false, None)
            .unwrap_err(),
    );
    assert_eq!(code, 1001);
    bridge.command(ws, "twice").unwrap();
}

#[test]
fn dispose_halts_a_long_command() {
    let bridge = std::sync::Arc::new(logos_native_bridge::start().unwrap());
    let ws = open_code(&bridge, "");
    let waiting = {
        let bridge = std::sync::Arc::clone(&bridge);
        std::thread::spawn(move || bridge.command(ws, "wait 60"))
    };
    std::thread::sleep(Duration::from_millis(200));
    let start = Instant::now();
    bridge.dispose(ws).expect("dispose");
    let result = waiting.join().unwrap();
    assert!(start.elapsed() < Duration::from_secs(5));
    let (code, message, _) = rpc_code(result.unwrap_err());
    assert_eq!((code, message.as_str()), (1002, "The model was halted."));
}

#[test]
fn the_engine_answers_its_own_methods() {
    let bridge = logos_native_bridge::start().unwrap();
    let table = bridge.primitives(&[]).expect("primitives");
    assert!(table.primitives.iter().any(|p| p.name == "fd"));
    // The bundled extensions' tables are there; a third-party extension's isn't.
    assert!(bridge.primitives(&["nw"]).is_ok());
    assert!(bridge.primitives(&["bspace"]).is_err());
    let (code, _, _) = rpc_code(
        bridge
            .call(
                "no.such.method",
                serde_json::json!({}),
                Duration::from_secs(5),
            )
            .unwrap_err(),
    );
    assert_eq!(code, -32601);
}

#[test]
fn export_view_writes_the_view() {
    let dir = std::env::temp_dir().join(format!("logos-native-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("m.nlogox");
    std::fs::write(&file, model("to setup crt 3 [ pd fd 2 ] end")).unwrap();
    let bridge = logos_native_bridge::start().unwrap();
    let ws = bridge.open(&file).expect("open").workspace;
    bridge
        .command(ws, "setup export-view \"view.png\"")
        .expect("export-view");
    // Found in the model's folder, the size of the view: 11 patches of 4 pixels.
    let bytes = std::fs::read(dir.join("view.png")).expect("the picture");
    assert_eq!(&bytes[1..4], b"PNG");
    let size = (
        u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
        u32::from_be_bytes(bytes[20..24].try_into().unwrap()),
    );
    assert_eq!(size, (44, 44));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Without `workspace.userDialogs`, as on the command line: `user-message` prints, and the
/// questions fail with an error that says they need the app.
#[test]
fn questions_to_the_user_fail_headless() {
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open_code(&bridge, "globals [ a ]");
    bridge
        .command(ws, "user-message (word \"done \" 2)")
        .expect("user-message");
    let mut printed = String::new();
    while let Some(n) = bridge.try_notification() {
        if n.method == "workspace.output" {
            printed += n.params["text"].as_str().unwrap();
        }
    }
    assert_eq!(printed, "done 2\n");
    for question in [
        "set a user-input \"name?\"",
        "set a user-yes-or-no? \"ok?\"",
        "set a user-one-of \"which?\" [1 2]",
        "set a user-file",
        "set a user-new-file",
        "set a user-directory",
    ] {
        let (code, message, _) = rpc_code(bridge.command(ws, question).unwrap_err());
        assert_eq!(code, 1002, "{question}");
        assert!(
            message.contains("needs the Logos app"),
            "{question}: {message}"
        );
    }
}

/// With `workspace.sound` on, as in the app, the `sound` extension plays through the system's
/// audio output when it has one (`audio`), and `sound:__synth-dump` lists the synthesizer's
/// channels; off, as on the command line, there is no synthesizer, as in NetLogo run headless.
/// Nothing is played.
#[test]
fn sound_plays_when_asked_for() {
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open_code(&bridge, "extensions [ sound ]");
    let dump = || {
        let observed = bridge
            .call(
                "workspace.observe",
                serde_json::json!({ "workspace": ws, "reporters": ["sound:__synth-dump"] }),
                Duration::from_secs(10),
            )
            .expect("observe");
        observed["values"][0]["ok"].as_str().unwrap().to_string()
    };
    assert_eq!(dump(), "");
    let sound = |on: bool| {
        bridge
            .call(
                "workspace.sound",
                serde_json::json!({ "workspace": ws, "on": on }),
                Duration::from_secs(30),
            )
            .expect("workspace.sound")
    };
    let audio = sound(true)["audio"].as_bool().unwrap();
    let channels = dump();
    assert_eq!(channels.lines().count(), if audio { 16 } else { 0 });
    if audio {
        assert!(
            channels.starts_with("0\t0. ACOUSTIC GRAND PIANO\n"),
            "{channels}"
        );
    }
    assert_eq!(sound(false)["audio"], false);
    assert_eq!(dump(), "");
}

/// With `workspace.video` on, as in the app, the `vid` extension lists the system's cameras and
/// opens movies through its media framework (Media Foundation, on Windows): a movie the
/// recorder saved opens again, and its picture is the view it recorded, to within the color
/// lost to the movie's halved color resolution. Off, as on the command line, there are no
/// cameras, as in NetLogo run headless. No camera is opened.
#[test]
fn video_opens_movies_when_asked_for() {
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open_code(&bridge, "extensions [ vid bitmap ] globals [ g ]");
    let observe = |reporters: &[&str]| {
        let observed = bridge
            .call(
                "workspace.observe",
                serde_json::json!({ "workspace": ws, "reporters": reporters }),
                Duration::from_secs(30),
            )
            .expect("observe");
        observed["values"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["ok"].clone())
            .collect::<Vec<_>>()
    };
    let video = |on: bool| {
        bridge
            .call(
                "workspace.video",
                serde_json::json!({ "workspace": ws, "on": on }),
                Duration::from_secs(30),
            )
            .expect("workspace.video")
    };
    assert_eq!(observe(&["vid:camera-names"])[0], serde_json::json!([]));
    let media = video(true)["media"].as_bool().unwrap();
    assert_eq!(
        media,
        cfg!(windows),
        "movies and cameras are read on Windows"
    );
    let names = observe(&["vid:camera-names"])[0].clone();
    assert!(
        names.as_array().unwrap().iter().all(|n| n.is_string()),
        "{names}"
    );
    if media {
        let dir = std::env::temp_dir().join(format!("logos-video-protocol-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let movie = dir.join("view").display().to_string().replace('\\', "/");
        bridge
            .command(
                ws,
                &format!(
                    "ask patches [ set pcolor red ] (vid:start-recorder 96 96) vid:record-view \
                     vid:save-recording \"{movie}\" vid:movie-open \"{movie}.mp4\" \
                     set g vid:capture-image"
                ),
            )
            .expect("record and open");
        let values = observe(&[
            "vid:status",
            "(list bitmap:width g bitmap:height g)",
            "bitmap:average-color g",
            "extract-rgb red",
        ]);
        assert_eq!(values[0], "stopped");
        assert_eq!(values[1], serde_json::json!([96.0, 96.0]));
        let got = values[2].as_array().unwrap();
        let want = values[3].as_array().unwrap();
        for c in 0..3 {
            let (g, w) = (got[c].as_f64().unwrap(), want[c].as_f64().unwrap());
            assert!((g - w).abs() <= 4.0, "{got:?} for {want:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    assert_eq!(video(false)["media"], false);
    assert_eq!(observe(&["vid:camera-names"])[0], serde_json::json!([]));
}

/// With `workspace.userDialogs` on, as in the app: each question is a `workspace.userRequest`
/// and the code waits for its `workspace.userReply`; Halt halts the code.
#[test]
fn questions_to_the_user_wait_for_the_reply() {
    let bridge = std::sync::Arc::new(logos_native_bridge::start().unwrap());
    let ws = open_code(&bridge, "globals [ a b c d f ]");
    bridge
        .call(
            "workspace.userDialogs",
            serde_json::json!({ "workspace": ws, "on": true }),
            Duration::from_secs(10),
        )
        .expect("userDialogs");
    let asking = {
        let bridge = std::sync::Arc::clone(&bridge);
        std::thread::spawn(move || {
            bridge.command(
                ws,
                "user-message \"hello\" set a user-input 42 set b user-yes-or-no? \"ok?\" \
                 set c user-one-of \"pick\" [\"x\" 7 [1 2]] set d user-file set f user-directory",
            )
        })
    };
    // Each answer, by the kind of question it answers.
    let answers = [
        ("message", "hello", serde_json::Value::Null),
        ("input", "42", serde_json::json!("typed")),
        ("yesOrNo", "ok?", serde_json::json!(true)),
        ("oneOf", "pick", serde_json::json!(2)),
        ("file", "", serde_json::Value::Null),
        ("directory", "", serde_json::json!("C:/models")),
    ];
    for (kind, prompt, answer) in answers {
        let n = loop {
            let n = bridge
                .next_notification(Duration::from_secs(10))
                .expect("a question");
            if n.method == "workspace.userRequest" {
                break n;
            }
        };
        assert_eq!(n.params["kind"], kind);
        assert_eq!(n.params["prompt"], prompt);
        if kind == "oneOf" {
            assert_eq!(n.params["choices"], serde_json::json!(["x", "7", "[1 2]"]));
        }
        bridge
            .call(
                "workspace.userReply",
                serde_json::json!({
                    "workspace": ws, "request": n.params["request"], "answer": answer,
                }),
                Duration::from_secs(10),
            )
            .expect("reply");
    }
    asking.join().unwrap().expect("the command");
    let seen = bridge
        .observe(ws, &["a", "b", "c", "d", "f"])
        .expect("observe");
    let shown: Vec<String> = seen
        .values
        .iter()
        .map(|v| format!("{:?}", v.as_ref().unwrap()))
        .collect();
    assert_eq!(
        shown,
        [
            "String(\"typed\")",
            "Boolean(true)",
            "List([Number(1.0), Number(2.0)])",
            "Boolean(false)",
            "String(\"C:/models\")"
        ]
    );
    // Halt halts the code that asked.
    let asking = {
        let bridge = std::sync::Arc::clone(&bridge);
        std::thread::spawn(move || bridge.command(ws, "set a user-input \"again?\" set b 0"))
    };
    let n = loop {
        let n = bridge
            .next_notification(Duration::from_secs(10))
            .expect("a question");
        if n.method == "workspace.userRequest" {
            break n;
        }
    };
    bridge
        .call(
            "workspace.userReply",
            serde_json::json!({ "workspace": ws, "request": n.params["request"], "halt": true }),
            Duration::from_secs(10),
        )
        .expect("reply");
    let (code, message, _) = rpc_code(asking.join().unwrap().unwrap_err());
    assert_eq!((code, message.as_str()), (1002, "The model was halted."));
}

/// Parallel mode in a workspace's runs (`workspace.engineOptions`): the exact mode gives the
/// same results as without it, a note says what it does, and the report says what it did.
#[test]
fn parallel_mode_runs_in_a_workspace_and_says_what_it_does() {
    let bridge = logos_native_bridge::start().unwrap();
    let fire = std::fs::read_to_string(fire()).unwrap();
    let run = |parallel: &str| {
        let ws = bridge.open_string(&fire).expect("open").workspace;
        let set = bridge
            .call(
                "workspace.engineOptions",
                serde_json::json!({ "workspace": ws, "parallel": parallel, "gpu": false }),
                Duration::from_secs(30),
            )
            .expect("engineOptions");
        bridge
            .command(ws, "random-seed 7 setup repeat 20 [ go ]")
            .expect("run");
        let seen = bridge
            .observe(ws, &["ticks", "count turtles", "sum [pcolor] of patches"])
            .expect("observe");
        let report = bridge
            .call(
                "workspace.engineReport",
                serde_json::json!({ "workspace": ws }),
                Duration::from_secs(30),
            )
            .expect("engineReport");
        let values: Vec<f64> = seen.values.iter().map(number).collect();
        (set, values, report)
    };
    let (set, exact, report) = run("exact");
    assert!(
        set["notes"][0]
            .as_str()
            .unwrap()
            .starts_with("Parallel mode (exact)"),
        "{set}"
    );
    assert!(
        report["parallel"]["independentAsks"].as_u64().is_some(),
        "{report}"
    );
    let (set, off, report) = run("off");
    assert_eq!(set["notes"], serde_json::json!([]));
    assert!(report["parallel"].is_null(), "{report}");
    assert_eq!(exact, off);
}

/// NetLogo's reporter input bug in a workspace (`workspace.engineOptions`): on unless asked
/// off, and then a note says so.
#[test]
fn netlogos_reporter_input_bug_can_be_turned_off_in_a_workspace() {
    let bridge = logos_native_bridge::start().unwrap();
    let fire = std::fs::read_to_string(fire()).unwrap();
    let ws = bridge.open_string(&fire).expect("open").workspace;
    let seen = || {
        bridge
            .command(
                ws,
                "if true [ let n 5 ] ask patch 0 0 [ set pcolor first map [ [n] -> n ] [7] ]",
            )
            .expect("run");
        let seen = bridge
            .observe(ws, &["[pcolor] of patch 0 0"])
            .expect("observe");
        number(&seen.values[0])
    };
    let set = |on: bool| {
        bridge
            .call(
                "workspace.engineOptions",
                serde_json::json!({ "workspace": ws, "netlogoLetQuirk": on }),
                Duration::from_secs(30),
            )
            .expect("engineOptions")
    };
    assert_eq!(seen(), 5.0);
    let note = set(false)["notes"].to_string();
    assert!(note.contains("reporter input bug is off"), "{note}");
    assert_eq!(seen(), 7.0);
    assert!(!set(true)["notes"].to_string().contains("reporter input"));
    assert_eq!(seen(), 5.0);
}

/// Machine code in a workspace's runs (`workspace.engineOptions`): a note says it is on, or
/// why it is off, when that isn't what a model gets unasked; the results are the same either
/// way, and the report says what was made.
#[test]
fn machine_code_is_asked_for_in_a_workspace_and_says_what_it_did() {
    let bridge = logos_native_bridge::start().unwrap();
    let fire = std::fs::read_to_string(fire()).unwrap();
    let run = |jit: Option<bool>| {
        let ws = bridge.open_string(&fire).expect("open").workspace;
        let options = match jit {
            Some(jit) => serde_json::json!({ "workspace": ws, "jit": jit }),
            None => serde_json::json!({ "workspace": ws }),
        };
        let set = bridge
            .call("workspace.engineOptions", options, Duration::from_secs(30))
            .expect("engineOptions");
        bridge
            .command(ws, "random-seed 7 setup repeat 40 [ go ]")
            .expect("run");
        let seen = bridge
            .observe(ws, &["ticks", "count turtles", "sum [pcolor] of patches"])
            .expect("observe");
        let report = bridge
            .call(
                "workspace.engineReport",
                serde_json::json!({ "workspace": ws }),
                Duration::from_secs(30),
            )
            .expect("engineReport");
        let values: Vec<f64> = seen.values.iter().map(number).collect();
        (set, values, report)
    };
    // Whether a model that isn't told has machine code (on some machines, in a build with it).
    let by_default = logos_engine_native::Model::jit_default();
    let (set, on, report) = run(Some(true));
    if by_default {
        // Asked for what it has anyway: nothing to say.
        assert_eq!(set["notes"], serde_json::json!([]));
        assert!(report["jit"]["functions"].as_u64().is_some(), "{report}");
    } else {
        let note = set["notes"][0].as_str().expect("a note about machine code");
        assert!(note.starts_with("Machine code"), "{set}");
        if note.starts_with("Machine code is off") {
            // Without the feature, the closures, or a processor it knows, it says why.
            assert!(report["jit"].is_null(), "{report}");
        } else {
            assert!(report["jit"]["functions"].as_u64().is_some(), "{report}");
        }
    }
    let (set, off, report) = run(Some(false));
    if by_default {
        let note = set["notes"][0].as_str().expect("a note that it is off");
        assert!(
            note.starts_with("Machine code is off for this model"),
            "{set}"
        );
    } else {
        assert_eq!(set["notes"], serde_json::json!([]));
    }
    assert!(report["jit"].is_null(), "{report}");
    assert_eq!(on, off);
    // Not told: the engine's default, with nothing to say.
    let (set, unsaid, report) = run(None);
    assert_eq!(set["notes"], serde_json::json!([]));
    assert_eq!(report["jit"].is_null(), !by_default, "{report}");
    assert_eq!(unsaid, on);
}

/// The primitive table says which primitives the native engine runs, with the bundled
/// extensions' tables, and refuses an extension NetLogo doesn't bundle.
#[test]
fn the_primitive_table_marks_what_runs_natively() {
    let bridge = logos_native_bridge::start().unwrap();
    let table = bridge
        .call(
            "engine.primitives",
            serde_json::json!({ "extensions": ["nw", "vid"] }),
            Duration::from_secs(30),
        )
        .expect("primitives");
    let native = |name: &str| {
        table["primitives"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name)
            .map(|p| p["native"].clone())
    };
    assert_eq!(native("fd"), Some(serde_json::json!(true)));
    assert_eq!(native("hubnet-reset"), Some(serde_json::json!(true)));
    assert_eq!(
        native("__hubnet-create-client"),
        Some(serde_json::json!(false))
    );
    assert_eq!(native("nw:path-to"), Some(serde_json::json!(true)));
    assert_eq!(native("vid:capture-image"), Some(serde_json::json!(true)));
    assert_eq!(native("table:make"), None);
    let (code, message, _) = rpc_code(
        bridge
            .call(
                "engine.primitives",
                serde_json::json!({ "extensions": ["bspace"] }),
                Duration::from_secs(30),
            )
            .unwrap_err(),
    );
    assert_eq!(code, -32602, "{message}");
    assert!(message.contains("bspace"), "{message}");
}

/// Watch the flow's pause (`workspace.flowPause`): the model waits after a line that
/// starts with the marker, once the line has been sent, and not after other lines; a stop
/// ends a pause at once and the stopped iteration pauses no more; 0 ends one too.
#[test]
fn a_marker_line_pauses_the_model_and_other_lines_dont() {
    const MARK: &str = "@logos-flow ";
    let bridge = std::sync::Arc::new(logos_native_bridge::start().unwrap());
    let ws = open_code(
        &bridge,
        "to mark print \"@logos-flow proc:GO [0]\" end\n\
         to go mark mark tick end",
    );
    let pause = |seconds: f64| {
        bridge
            .call(
                "workspace.flowPause",
                serde_json::json!({ "workspace": ws, "seconds": seconds, "mark": MARK }),
                Duration::from_secs(10),
            )
            .expect("flowPause");
    };
    let timed = |source: &str| {
        let t = Instant::now();
        bridge.command(ws, source).expect("command");
        t.elapsed()
    };
    pause(0.4);
    let marked = timed("mark mark");
    assert!(
        marked >= Duration::from_millis(750) && marked < Duration::from_secs(3),
        "two markers took {marked:?}"
    );
    let n = bridge
        .next_notification(Duration::from_secs(5))
        .expect("the line");
    assert_eq!(n.method, "workspace.output");
    assert_eq!(n.params["text"], "@logos-flow proc:GO [0]\n");
    let other = timed("print \"hello\" show 1 type \"@logos\" print \"\"");
    assert!(
        other < Duration::from_millis(300),
        "other lines took {other:?}"
    );
    pause(0.0);
    let off = timed("mark mark");
    assert!(
        off < Duration::from_millis(300),
        "with the pause off: {off:?}"
    );
    let bad = bridge
        .call(
            "workspace.flowPause",
            serde_json::json!({ "workspace": ws, "seconds": -1, "mark": MARK }),
            Duration::from_secs(10),
        )
        .unwrap_err();
    assert_eq!(rpc_code(bad).0, -32602);

    // A stop during a run: the pause ends and the iteration's second marker doesn't wait.
    bridge.command(ws, "reset-ticks").unwrap();
    while bridge.try_notification().is_some() {}
    pause(30.0);
    let run = bridge
        .run(ws, "go", None, &RunStreams::default())
        .expect("run");
    let n = bridge
        .next_notification(Duration::from_secs(10))
        .expect("the first marker");
    assert_eq!(n.method, "workspace.output");
    let t = Instant::now();
    bridge.stop(ws).unwrap();
    let finished = bridge
        .wait_run_finished(ws, run, Duration::from_secs(10))
        .expect("finished");
    assert_eq!(finished.reason, RunEnd::Halted);
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());

    // After the run, pauses work again; setting 0 ends one at once (stopping the watch).
    let waiting = {
        let bridge = std::sync::Arc::clone(&bridge);
        std::thread::spawn(move || bridge.command(ws, "go"))
    };
    std::thread::sleep(Duration::from_millis(300));
    let t = Instant::now();
    pause(0.0);
    waiting.join().unwrap().expect("go");
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
}

/// NaN (a raster cell outside the data, `gis:apply-raster`) goes out as `{"display": "NaN"}`,
/// the way the NetLogo bridge writes it, and the client reads it back as a number (the observe
/// of a list holding NaN must be answered).
#[test]
fn nan_in_observed_lists_comes_back_as_a_number() {
    let bridge = logos_native_bridge::start().unwrap();
    let ws = open_code(&bridge, "extensions [ gis ] patches-own [ elev ]");
    bridge
        .command(
            ws,
            "gis:set-world-envelope [-16 16 -16 16] \
             gis:apply-raster (gis:create-raster 2 2 (list -16 0 -16 0)) elev",
        )
        .expect("command");
    let observed = bridge
        .call(
            "workspace.observe",
            serde_json::json!({ "workspace": ws, "reporters": [
                "[elev] of patch 0 0", "[elev] of patch -5 -5", "[elev] of patches"] }),
            Duration::from_secs(10),
        )
        .expect("observe");
    let values = &observed["values"];
    assert_eq!(values[0]["ok"], serde_json::json!({ "display": "NaN" }));
    assert_eq!(values[1]["ok"], serde_json::json!(0.0));
    let all = values[2]["ok"].as_array().expect("a list");
    assert_eq!(all.len(), 121);
    assert!(all.contains(&serde_json::json!({ "display": "NaN" })));
    match NlValue::from_json(&values[0]["ok"]).unwrap() {
        NlValue::Number(n) => assert!(n.is_nan()),
        other => panic!("{other:?}"),
    }
}
