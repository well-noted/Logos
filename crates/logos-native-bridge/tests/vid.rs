//! The `vid` extension on the native engine, against NetLogo 7.0.4 run headless, as the
//! bridge runs it: there NetLogo finds no camera and opens no movie, as the native engine does
//! without a video host, so what is compared is each primitive's errors and states, and the
//! recorder: its states, and each saved movie's size and number of frames, read from the MP4
//! file (NetLogo's is compressed by jcodec, the engine's by Windows' encoder or not at all, so
//! the bytes differ). NetLogo's
//! answers are in `tests/data/vid.json`. Movies and cameras through a host are checked in
//! `crates/logos-engine-native/tests/vid.rs` and `tests/protocol.rs`.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test vid -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

const CODE: &str = "extensions [ vid ]\nglobals [ g ]\n";

/// A case: its name, the commands, and the reporters. `TMP` is a folder of the test's own;
/// `MOVIE name` is a reporter of the size and frames of the movie `TMP/name`.
type Case = (&'static str, &'static str, &'static [&'static str]);

const CASES: &[Case] = &[
    (
        "lists",
        "",
        &["vid:camera-names", "vid:status", "vid:recorder-status"],
    ),
    ("camera-open", "vid:camera-open", &[]),
    (
        "camera-open-named",
        "(vid:camera-open \"Some Camera\")",
        &[],
    ),
    ("camera-select", "vid:camera-select", &[]),
    ("movie-open-missing", "vid:movie-open \"TMP/none.mp4\"", &[]),
    (
        "movie-open-remote",
        "vid:movie-open-remote \"http://localhost:1/x.mp4\"",
        &[],
    ),
    ("movie-select", "vid:movie-select", &["vid:status"]),
    ("start-none", "vid:start", &[]),
    ("stop-and-close-none", "vid:stop vid:close", &["vid:status"]),
    ("capture-none", "set g vid:capture-image", &[]),
    ("capture-sized-none", "set g (vid:capture-image 10 10)", &[]),
    ("set-time-none", "vid:set-time 1", &[]),
    (
        "player",
        "vid:show-player vid:hide-player (vid:show-player 100 80) vid:hide-player vid:hide-player",
        &["vid:status"],
    ),
    ("player-bad-size", "(vid:show-player 0 100)", &[]),
    ("player-one-input", "(vid:show-player 100)", &[]),
    ("record-view-not-started", "vid:record-view", &[]),
    ("record-source-not-started", "vid:record-source", &[]),
    ("record-interface-not-started", "vid:record-interface", &[]),
    ("save-not-started", "vid:save-recording \"TMP/x\"", &[]),
    ("start-twice", "vid:start-recorder vid:start-recorder", &[]),
    ("start-bad-size", "(vid:start-recorder 0 10)", &[]),
    (
        "start-bad-size-status",
        "carefully [ (vid:start-recorder 10 -1) ] [ ]",
        &["vid:recorder-status"],
    ),
    (
        "record-interface",
        "vid:start-recorder vid:record-interface",
        &[],
    ),
    (
        "record-source-none",
        "vid:start-recorder vid:record-source",
        &[],
    ),
    (
        "no-frames",
        "vid:start-recorder vid:save-recording \"TMP/empty\"",
        &[],
    ),
    (
        "no-frames-status",
        "vid:start-recorder carefully [ vid:save-recording \"TMP/empty\" ] [ ]",
        &["vid:recorder-status", "file-exists? \"TMP/empty.mp4\""],
    ),
    (
        "no-directory",
        "vid:start-recorder vid:record-view vid:save-recording \"TMP/no/such/x\"",
        &[],
    ),
    (
        "no-directory-status",
        "vid:start-recorder vid:record-view carefully [ vid:save-recording \"TMP/no/such/x\" ] [ ]",
        &["vid:recorder-status"],
    ),
    (
        "record-and-save",
        "crt 5 [ fd 3 ] vid:start-recorder vid:record-view ask turtles [ fd 2 ] vid:record-view \
         vid:record-view vid:save-recording \"TMP/movie\"",
        &[
            "vid:recorder-status",
            "file-exists? \"TMP/movie.mp4\"",
            "MOVIE movie.mp4",
        ],
    ),
    (
        "save-with-suffix",
        "vid:start-recorder vid:record-view vid:save-recording \"TMP/suffix.mp4\"",
        &[
            "file-exists? \"TMP/suffix.mp4\"",
            "file-exists? \"TMP/suffix.mp4.mp4\"",
            "MOVIE suffix.mp4",
        ],
    ),
    (
        "sized",
        "(vid:start-recorder 101 51) vid:record-view vid:record-view vid:save-recording \"TMP/sized\"",
        &["MOVIE sized.mp4"],
    ),
    (
        "size-kept",
        "(vid:start-recorder 64 48) (vid:start-recorder 10 10)",
        &[],
    ),
    (
        "reset",
        "vid:start-recorder vid:record-view vid:reset-recorder",
        &["vid:recorder-status"],
    ),
    (
        "reset-then-save",
        "vid:start-recorder vid:record-view vid:reset-recorder vid:save-recording \"TMP/reset\"",
        &[],
    ),
];

fn model() -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{CODE}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-16" height="231" showTickCounter="true" patchSize="7.0" fontSize="10" wrappingAllowedY="true" width="231" tickCounterLabel="ticks" maxPycor="16" updateMode="1" maxPxcor="16" minPxcor="-16"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/vid.json")
}

/// A folder of the test's own, empty.
fn scratch() -> String {
    let dir = std::env::temp_dir().join("logos-vid-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.display().to_string().replace('\\', "/")
}

/// The contents of the first box of type `kind` in an MP4 file, looked for in the boxes that
/// hold others.
fn find_box<'a>(data: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    let mut at = 0;
    while at + 8 <= data.len() {
        let size = u32::from_be_bytes(data[at..at + 4].try_into().ok()?) as usize;
        let name = &data[at + 4..at + 8];
        let (head, size) = match size {
            1 => (
                16,
                u64::from_be_bytes(data.get(at + 8..at + 16)?.try_into().ok()?) as usize,
            ),
            0 => (8, data.len() - at),
            s => (8, s),
        };
        let body = data.get(at + head..at + size)?;
        if name == kind {
            return Some(body);
        }
        if matches!(name, b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl")
            && let Some(found) = find_box(body, kind)
        {
            return Some(found);
        }
        at += size.max(8);
    }
    None
}

/// A movie's width, height and number of frames, from its track header and sample sizes.
fn movie(path: &Path) -> Json {
    let Ok(data) = std::fs::read(path) else {
        return json!("no file");
    };
    let size = find_box(&data, b"tkhd").map(|t| {
        let at = if t[0] == 1 { 88 } else { 76 };
        let read = |i: usize| u32::from_be_bytes(t[i..i + 4].try_into().unwrap()) >> 16;
        (read(at), read(at + 4))
    });
    let frames = find_box(&data, b"stsz").map(|s| u32::from_be_bytes(s[8..12].try_into().unwrap()));
    match (size, frames) {
        (Some((w, h)), Some(n)) => json!({ "width": w, "height": h, "frames": n }),
        _ => json!("not a movie"),
    }
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error,
/// with the test's folder written as `TMP`.
fn answers(bridge: &Bridge) -> Json {
    let tmp = scratch();
    let mut answers = serde_json::Map::new();
    for (name, commands, reporters) in CASES {
        let opened = bridge.open_string(&model()).expect("open");
        assert!(
            opened.compiled,
            "the model doesn't compile: {:?}",
            opened.errors
        );
        let ws = opened.workspace;
        let commands = commands.replace("TMP", &tmp);
        let ran = if commands.is_empty() {
            Ok(())
        } else {
            bridge.command_with_timeout(ws, &commands, Duration::from_secs(120))
        };
        let answer = match ran {
            Err(e) => json!({ "error": e.to_string() }),
            Ok(()) => {
                let netlogo: Vec<String> = reporters
                    .iter()
                    .filter(|r| !r.starts_with("MOVIE "))
                    .map(|r| r.replace("TMP", &tmp))
                    .collect();
                let observed = bridge
                    .call(
                        "workspace.observe",
                        json!({ "workspace": ws, "reporters": netlogo }),
                        Duration::from_secs(120),
                    )
                    .expect("observe");
                let mut values = observed["values"].as_array().unwrap().iter();
                let values: Vec<Json> = reporters
                    .iter()
                    .map(|r| match r.strip_prefix("MOVIE ") {
                        Some(file) => movie(&Path::new(&tmp).join(file)),
                        None => {
                            let v = values.next().unwrap();
                            match v.get("error") {
                                Some(e) => json!({ "error": e["message"] }),
                                None => v.clone(),
                            }
                        }
                    })
                    .collect();
                Json::Array(values)
            }
        };
        let answer = serde_json::to_string(&answer)
            .unwrap()
            .replace(&tmp.replace('/', "\\\\"), "TMP")
            .replace(&tmp, "TMP");
        answers.insert((*name).into(), serde_json::from_str(&answer).unwrap());
        let _ = bridge.dispose(ws);
    }
    Json::Object(answers)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/vid.json"]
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
fn vid_matches_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let mut differ = Vec::new();
    for (name, _, reporters) in CASES {
        if got[name] == want[name] {
            continue;
        }
        match (want[name].as_array(), got[name].as_array()) {
            (Some(w), Some(g)) => {
                for (i, r) in reporters.iter().enumerate() {
                    if w.get(i) != g.get(i) {
                        differ.push(format!(
                            "{name}: {r}\n  NetLogo: {}\n  native:  {}",
                            w.get(i).unwrap_or(&Json::Null),
                            g.get(i).unwrap_or(&Json::Null)
                        ));
                    }
                }
            }
            _ => differ.push(format!(
                "{name}\n  NetLogo: {}\n  native:  {}",
                want[name], got[name]
            )),
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

/// What ffprobe says of a movie's video stream: its codec, size, frame rate and frames.
fn ffprobe(path: &Path) -> Option<Json> {
    let out = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-count_frames",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=codec_name,width,height,r_frame_rate,nb_read_frames",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .ok()?;
    let probe: Json = serde_json::from_slice(&out.stdout).ok()?;
    Some(probe["streams"][0].clone())
}

/// the same 50 frames recorded by NetLogo 7.0.4 (jcodec) and the native engine (Windows'
/// encoder, through the native bridge's `media`): both H.264 of the same size, frames and frame
/// rate by ffprobe, and of sizes alike (not byte for byte).
#[test]
#[ignore = "needs NetLogo 7.0.4, the bridge jar, ffprobe, and Windows' H.264 encoder"]
fn a_recording_is_like_netlogos() {
    let tmp = scratch();
    let commands = |name: &str| {
        format!(
            "random-seed 1 crt 20 [ fd 5 ] vid:start-recorder \
             repeat 50 [ ask turtles [ rt 10 fd 1 ] ask patches [ set pcolor (pxcor + ticks) mod 140 ] tick vid:record-view ] \
             vid:save-recording \"{tmp}/{name}\""
        )
    };
    let record = |bridge: &Bridge, name: &str| {
        let opened = bridge.open_string(&model()).expect("open");
        bridge
            .command_with_timeout(
                opened.workspace,
                &format!("reset-ticks {}", commands(name)),
                Duration::from_secs(300),
            )
            .expect("record");
        let _ = bridge.dispose(opened.workspace);
        let path = Path::new(&tmp).join(format!("{name}.mp4"));
        let bytes = std::fs::metadata(&path).expect("the movie").len();
        (ffprobe(&path).expect("ffprobe reads it"), bytes)
    };
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let netlogo = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    let (want, want_bytes) = record(&netlogo, "netlogo");
    let _ = netlogo.shutdown();
    let native = logos_native_bridge::start().expect("the native bridge");
    let (got, got_bytes) = record(&native, "native");
    println!("NetLogo: {want} {want_bytes} bytes\nnative:  {got} {got_bytes} bytes");
    assert_eq!(got, want);
    assert!(
        got_bytes < 5 * want_bytes,
        "the native engine's is {got_bytes} bytes, NetLogo's {want_bytes}"
    );
}
