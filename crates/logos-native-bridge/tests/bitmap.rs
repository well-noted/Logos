//! The `bitmap` extension on the native engine, against NetLogo 7.0.4 with its bundled
//! extension: images read from each kind of file and from Base64, their sizes, average colors
//! and pixels, scaled, made gray, split into channels and differenced, written and read
//! again, drawn into the drawing and taken from the view, and the extension's errors. An
//! image's pixels are read by resizing the world to the image and copying it onto the patches
//! (the model's `pixels`). The PNG bytes `bitmap:to-base64` writes are the engine's own, so
//! they are compared by the pixels they hold. NetLogo's answers are in `tests/data/bitmap.json`.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test bitmap -- --ignored record`; `BITMAP_CASES` (names
//! separated by commas) records only those cases.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

mod recorded_on_windows;

const CODE: &str = r#"extensions [ bitmap ]
globals [ img img2 ]

; An image's pixels: the world resized to the image, and the image's colors onto the patches,
; a list of red, green and blue each (0 where a pixel is transparent).
to-report pixels [ i ]
  resize-world 0 (bitmap:width i - 1) (1 - bitmap:height i) 0
  bitmap:copy-to-pcolors i false
  report map [ p -> [ pcolor ] of p ] sort patches
end

; An image read from the test's folder.
to-report picture [ name ]
  report bitmap:import (word "DATA/" name)
end
"#;

/// A case: its name, the commands, and the reporters.
type Case = (&'static str, &'static str, &'static [&'static str]);

/// What every image read from a file reports.
const READ: &[&str] = &[
    "img",
    "bitmap:width img",
    "bitmap:height img",
    "bitmap:average-color img",
    "pixels img",
];

const CASES: &[Case] = &[
    ("png", "set img picture \"blocks.png\"", READ),
    ("png-alpha", "set img picture \"alpha.png\"", READ),
    ("png-gray", "set img picture \"gray.png\"", READ),
    ("png-gray-larger", "set img picture \"gray-same.png\"", READ),
    ("png-row", "set img picture \"wide.png\"", READ),
    ("jpeg", "set img picture \"blocks.jpg\"", READ),
    ("jpeg-gray", "set img picture \"jpeg/gray.jpg\"", READ),
    ("gif", "set img picture \"blocks.gif\"", READ),
    ("bmp", "set img picture \"blocks.bmp\"", READ),
    (
        "scaled",
        "set img picture \"same.png\"",
        &[
            "map [ s -> (list bitmap:width s bitmap:height s) ] (list bitmap:scaled img 22 14 bitmap:scaled img 5 3 bitmap:scaled img 11 21 bitmap:scaled img 1 1 bitmap:scaled img 7.5 3.2 bitmap:scaled img 100 70)",
            "pixels bitmap:scaled img 22 14",
            "pixels bitmap:scaled img 5 3",
            "pixels bitmap:scaled img 11 21",
            "pixels bitmap:scaled img 1 1",
            "pixels bitmap:scaled img 7.5 3.2",
        ],
    ),
    (
        "scaled-kinds",
        "",
        &[
            "pixels bitmap:scaled picture \"gray-same.png\" 22 14",
            "pixels bitmap:scaled picture \"alpha.png\" 7 5",
            "pixels bitmap:scaled picture \"blocks.jpg\" 9 5",
            "pixels bitmap:scaled picture \"blocks.gif\" 9 5",
            "pixels bitmap:scaled picture \"wide.png\" 3 2",
        ],
    ),
    (
        "grayscale",
        "",
        &[
            "pixels bitmap:to-grayscale picture \"same.png\"",
            "pixels bitmap:to-grayscale picture \"alpha.png\"",
            "pixels bitmap:to-grayscale picture \"gray.png\"",
            "pixels bitmap:to-grayscale picture \"blocks.jpg\"",
            "bitmap:average-color bitmap:to-grayscale picture \"blocks.gif\"",
        ],
    ),
    (
        "channel",
        "set img picture \"same.png\"",
        &[
            "pixels bitmap:channel img 0",
            "pixels bitmap:channel img 1",
            "pixels bitmap:channel img 2",
            "pixels bitmap:channel img 3",
            "pixels bitmap:channel picture \"alpha.png\" 0",
            "pixels bitmap:channel picture \"alpha.png\" 2",
            "pixels bitmap:channel picture \"gray-same.png\" 1",
            "pixels bitmap:channel img 2.9",
            "bitmap:channel img 4",
            "bitmap:channel img -1",
        ],
    ),
    (
        "difference",
        "",
        &[
            "pixels bitmap:difference-rgb picture \"same.png\" picture \"gray-same.png\"",
            "pixels bitmap:difference-rgb picture \"alpha.png\" picture \"alpha.png\"",
            "pixels bitmap:difference-rgb picture \"blocks.png\" picture \"blocks.jpg\"",
            "bitmap:difference-rgb picture \"same.png\" picture \"blocks.png\"",
        ],
    ),
    (
        "base64",
        "set img picture \"same.png\"",
        &[
            "substring bitmap:to-base64 img 0 22",
            "pixels bitmap:from-base64 bitmap:to-base64 img",
            "pixels bitmap:from-base64 substring bitmap:to-base64 img 22 length bitmap:to-base64 img",
            "pixels bitmap:from-base64 bitmap:to-base64 picture \"gray.png\"",
            "pixels bitmap:from-base64 bitmap:to-base64 picture \"alpha.png\"",
            "pixels bitmap:from-base64 \"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAADUlEQVR4nGP4zwAE/wEHAAH/4iOeWQAAAABJRU5ErkJggg==\"",
            "bitmap:from-base64 \"a,b,c\"",
        ],
    ),
    // NetLogo's error is an internal one, which the bridge gives as the commands' error.
    (
        "base64-invalid",
        "set img bitmap:from-base64 \"data:image/png;base64,!!\"",
        &[],
    ),
    (
        "export",
        "bitmap:export picture \"same.png\" \"TMP/same.png\" bitmap:export picture \"gray.png\" \"TMP/gray.png\" bitmap:export picture \"alpha.png\" \"TMP/alpha.png\"",
        &[
            "pixels bitmap:import \"TMP/same.png\"",
            "pixels bitmap:import \"TMP/gray.png\"",
            "pixels bitmap:import \"TMP/alpha.png\"",
        ],
    ),
    (
        "drawing-and-view",
        "clear-all bitmap:copy-to-drawing picture \"same.png\" 3 4 bitmap:copy-to-drawing picture \"alpha.png\" 20 20 bitmap:copy-to-drawing picture \"gray.png\" 30 1 set img bitmap:from-view",
        &["bitmap:width img", "bitmap:height img", "pixels img"],
    ),
    (
        "pcolors",
        "clear-all bitmap:copy-to-pcolors picture \"same.png\" true",
        &[
            "map [ p -> [ pcolor ] of p ] sort patches with [ pcolor != 0 ]",
            "count patches with [ pcolor != 0 ]",
        ],
    ),
    // Every gray value of a gray picture (read as sRGB) and 4,096 colors made gray (in linear
    // light): the byte-for-byte check of the engine's gamma arithmetic against Java's.
    (
        "gamma",
        "",
        &[
            "pixels picture \"ramp-gray.png\"",
            "pixels bitmap:to-grayscale picture \"ramp-gray.png\"",
            "pixels picture \"ramp-rgb.png\"",
            "pixels bitmap:to-grayscale picture \"ramp-rgb.png\"",
            "bitmap:average-color bitmap:to-grayscale picture \"ramp-rgb.png\"",
        ],
    ),
    (
        "errors",
        "",
        &[
            "bitmap:width 5",
            "bitmap:height \"x\"",
            "bitmap:average-color [1 2]",
            "picture \"missing.png\"",
        ],
    ),
];

/// The folder of the images, with forward slashes for NetLogo code.
fn fixtures() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/images")
        .display()
        .to_string()
        .replace('\\', "/")
}

/// A folder of the test's own for the files it writes, empty.
fn scratch() -> String {
    let dir = std::env::temp_dir().join("logos-bitmap-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.display().to_string().replace('\\', "/")
}

/// The answers with the folders written as `DATA` and `TMP`, as either system writes them.
fn portable(answer: Json, tmp: &str) -> Json {
    let data = fixtures();
    match answer {
        Json::String(s) => Json::String(
            s.replace(&data.replace('/', "\\"), "DATA")
                .replace(&data, "DATA")
                .replace(&tmp.replace('/', "\\"), "TMP")
                .replace(tmp, "TMP"),
        ),
        Json::Array(items) => Json::Array(items.into_iter().map(|i| portable(i, tmp)).collect()),
        Json::Object(map) => Json::Object(
            map.into_iter()
                .map(|(k, v)| (k, portable(v, tmp)))
                .collect(),
        ),
        other => other,
    }
}

fn model() -> String {
    // Only in the code: the file's `CDATA` has the letters too.
    let code = CODE.replace("DATA", &fixtures());
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-16" height="33" showTickCounter="true" patchSize="1.0" fontSize="10" wrappingAllowedY="true" width="33" tickCounterLabel="ticks" maxPycor="16" updateMode="1" maxPxcor="16" minPxcor="-16"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/bitmap.json")
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error.
fn answers(bridge: &Bridge) -> Json {
    let only = std::env::var("BITMAP_CASES").ok();
    let tmp = scratch();
    let mut answers = serde_json::Map::new();
    for (name, commands, reporters) in CASES {
        if only
            .as_ref()
            .is_some_and(|o| !o.split(',').any(|c| c == *name))
        {
            continue;
        }
        let opened = bridge.open_string(&model()).expect("open");
        assert!(
            opened.compiled,
            "the model doesn't compile: {:?}",
            opened.errors
        );
        let ws = opened.workspace;
        let commands = commands.replace("DATA", &fixtures()).replace("TMP", &tmp);
        let reporters: Vec<String> = reporters
            .iter()
            .map(|r| r.replace("DATA", &fixtures()).replace("TMP", &tmp))
            .collect();
        let ran = if commands.is_empty() {
            Ok(())
        } else {
            bridge.command_with_timeout(ws, &commands, Duration::from_secs(120))
        };
        let answer = match ran {
            Err(e) => json!({ "error": e.to_string() }),
            Ok(()) => {
                let observed = bridge
                    .call(
                        "workspace.observe",
                        json!({ "workspace": ws, "reporters": reporters }),
                        Duration::from_secs(120),
                    )
                    .expect("observe");
                let values: Vec<Json> = observed["values"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| match v.get("error") {
                        Some(e) => json!({ "error": e["message"] }),
                        None => v.clone(),
                    })
                    .collect();
                Json::Array(values)
            }
        };
        answers.insert((*name).into(), portable(answer, &tmp));
        let _ = bridge.dispose(ws);
    }
    Json::Object(answers)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/bitmap.json"]
fn record() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    let mut recorded = answers(&bridge);
    if std::env::var_os("BITMAP_CASES").is_some()
        && let Ok(text) = std::fs::read_to_string(data_file())
    {
        let mut all: Json = serde_json::from_str(&text).unwrap();
        for (name, answer) in recorded.as_object().unwrap() {
            all[name] = answer.clone();
        }
        recorded = all;
    }
    std::fs::write(
        data_file(),
        serde_json::to_string_pretty(&recorded).unwrap() + "\n",
    )
    .unwrap();
    let _ = bridge.shutdown();
}

/// The cases whose answers differ from NetLogo's, with the reason; checked to still differ,
/// so a fix shows.
const KNOWN: &[(&str, &str)] = &[(
    "base64-invalid",
    "a character Base64 doesn't have: NetLogo's Java decoder throws an exception the extension doesn't catch, an internal error (code 1099); the native engine gives its message as a runtime error",
)];

#[test]
fn bitmap_matches_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let want = recorded_on_windows::here(want, &["DATA", "TMP"]);
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let mut differ = Vec::new();
    for (name, _, reporters) in CASES {
        let known = KNOWN.iter().any(|(n, _)| n == name);
        if (got[name] == want[name]) == !known {
            continue;
        }
        if known {
            differ.push(format!("{name}: now matches NetLogo; take it out of KNOWN"));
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
