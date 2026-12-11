//! The `sound` extension on the native engine, against NetLogo 7.0.4 run headless, as the
//! bridge runs it: there NetLogo opens no synthesizer, so its notes and drums sound nowhere
//! and `sound:__synth-dump` is empty, as the native engine is without a player; what is
//! compared is the names, the errors, and which input each primitive takes first. NetLogo's
//! answers are in `tests/data/sound.json`. What the engine gives a player is checked in
//! `crates/logos-engine-native/tests/sound.rs`.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test sound -- --ignored record`. NetLogo plays the
//! test's sound file, which is silent.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

const CODE: &str = "extensions [ sound ]\nglobals [ g ]\n";

/// A case: its name, the commands, and the reporters. `TMP` is a folder of the test's own,
/// with `silent.wav` in it. The inputs that fail are in `g` (0, or a number where a string is
/// wanted), as NetLogo's compiler would find them in the code itself: they show the order
/// in which each primitive takes its inputs and checks its names.
type Case = (&'static str, &'static str, &'static [&'static str]);

const CASES: &[Case] = &[
    (
        "names",
        "",
        &[
            "sound:instruments",
            "sound:drums",
            "length sound:instruments",
            "length sound:drums",
            "sound:__synth-dump",
        ],
    ),
    (
        "notes",
        "sound:play-note \"Acoustic Grand Piano\" 60 64 0.1 \
         sound:play-note \"trumpet\" 200 300 -1 \
         sound:start-note \"VIOLIN\" 60 64 sound:stop-note \"violin\" 60 \
         sound:stop-instrument \"violin\" sound:stop-instrument \"cello\" sound:stop-music \
         sound:play-note-later 0.2 \"cello\" 48 64 0.5 \
         sound:play-note-later -1 \"cello\" 48 64 0.5 \
         sound:play-note \"Orchestra Hit\" -5 -5 0",
        &["sound:__synth-dump"],
    ),
    (
        "drums",
        "sound:play-drum \"cowbell\" 64 sound:play-drum \"ACOUSTIC BASS DRUM\" 127 \
         sound:play-drum \"open hi hat\" 0 sound:play-drum \"Open Triangle\" 1000",
        &["sound:__synth-dump"],
    ),
    ("no-instrument", "sound:play-note \"kazoo\" 60 64 1", &[]),
    (
        "no-instrument-start",
        "sound:start-note \"stra\u{df}e\" 60 64",
        &[],
    ),
    ("no-instrument-stop", "sound:stop-note \"\" 60", &[]),
    (
        "no-instrument-stop-all",
        "sound:stop-instrument \"piano\"",
        &[],
    ),
    (
        "no-instrument-later",
        "sound:play-note-later 1 \"nope\" 60 64 1",
        &[],
    ),
    ("no-drum", "sound:play-drum \"gong\" 64", &[]),
    (
        "instrument-before-numbers",
        "sound:play-note \"nope\" (1 / g) 64 1",
        &[],
    ),
    (
        "numbers-after-instrument",
        "sound:play-note \"violin\" (1 / g) 64 1",
        &[],
    ),
    (
        "delay-before-instrument",
        "sound:play-note-later (1 / g) \"nope\" 60 64 1",
        &[],
    ),
    (
        "drum-before-velocity",
        "sound:play-drum \"gong\" (1 / g)",
        &[],
    ),
    ("not-a-string", "sound:play-note 5 60 64 1", &[]),
    (
        "not-a-string-when-run",
        "set g 5 sound:play-note g 60 64 1",
        &[],
    ),
    (
        "missing-files",
        "sound:play-sound \"TMP/no such file.wav\" \
         sound:play-sound-later \"TMP/no such file.wav\" 0.1 \
         sound:play-sound-and-wait \"TMP/no such file.wav\" \
         sound:loop-sound \"TMP/no such file.wav\" sound:stop-sound sound:stop-sound",
        &["sound:__synth-dump"],
    ),
    (
        "relative-file",
        "sound:play-sound \"no such file.wav\"",
        &[],
    ),
    (
        "not-a-sound",
        "sound:play-sound-and-wait \"TMP/not a sound.wav\" sound:play-sound \"TMP\"",
        &[],
    ),
    (
        "silent-file",
        "sound:play-sound \"TMP/silent.wav\" sound:play-sound-later \"TMP/silent.wav\" -2 \
         sound:loop-sound \"TMP/silent.wav\" sound:stop-sound",
        &["sound:__synth-dump"],
    ),
];

/// The cases that differ from NetLogo, checked to still differ: none (a number where a string is
/// wanted is NetLogo's compile error, and the native engine's too).
const KNOWN: &[&str] = &[];

fn model() -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{CODE}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-16" height="439" showTickCounter="true" patchSize="13.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="16" updateMode="1" maxPxcor="16" minPxcor="-16"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/sound.json")
}

/// A folder of the test's own, with a silent sound (a tenth of a second, 16-bit mono at 8000
/// hertz) and a file that isn't a sound.
fn scratch() -> String {
    let dir = std::env::temp_dir().join("logos-sound-test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let data = vec![0u8; 1600];
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    for (value, bytes) in [
        (16u32, 4),
        (1, 2),
        (1, 2),
        (8000, 4),
        (16000, 4),
        (2, 2),
        (16, 2),
    ] {
        wav.extend_from_slice(&value.to_le_bytes()[..bytes]);
    }
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
    wav.extend_from_slice(&data);
    std::fs::write(dir.join("silent.wav"), wav).unwrap();
    std::fs::write(dir.join("not a sound.wav"), "not a sound").unwrap();
    dir.display().to_string().replace('\\', "/")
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
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/sound.json"]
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
fn sound_matches_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let mut differ = Vec::new();
    for (name, _, reporters) in CASES {
        let known = KNOWN.contains(name);
        if (got[name] == want[name]) != known {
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
