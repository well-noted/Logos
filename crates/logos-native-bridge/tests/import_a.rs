//! The `import-a` extension on the native engine (`prims/import_a.rs`), against NetLogo 7.0.4
//! with import-a 1.1.0 (a library extension NetLogo installs in the user's extensions folder):
//! a PNG bundled in the model as Base64 (`resource:get`) into the patches, as numbers and as
//! lists, and into the drawing (compared pixel by pixel as `export-world` writes it); the same
//! Base64 wrapped over lines, between spaces, without its padding and behind a `data:`
//! prefix; text that isn't Base64 or isn't an image; and a world file's text read back into
//! the world; and three images whose every pixel has its own color, which show which pixel each
//! patch takes as an image grows and shrinks (each matches).
//! (`import-a:drawing` of text that isn't an image isn't a case: NetLogo's job
//! thread fails on it, which ends the workspace.) NetLogo's answers are in
//! `tests/data/import_a.json` and its drawing in `tests/data/import_a/drawing.csv`.
//!
//! To record again (needs NetLogo 7.0.4 with import-a installed and the bridge jar;
//! `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test import_a -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// A case: its name, the commands, and the reporters.
type Case = (&'static str, &'static str, &'static [&'static str]);

const PCOLORS: &str = "map [ p -> [pcolor] of p ] sort patches";

const CODE: &str = r#"extensions [ import-a resource ]
globals [ g ]
to setup
  clear-all
  ask patches [ set pcolor gray ]
end
to-report pic
  report resource:get "pic"
end
to-report file-text [ name ]
  file-open name
  let text ""
  while [ not file-at-end? ] [ set text (word text file-read-line "\n") ]
  file-close
  report text
end"#;

const CASES: &[Case] = &[
    ("pcolors", "setup import-a:pcolors pic", &[PCOLORS]),
    ("pcolors-rgb", "setup import-a:pcolors-rgb pic", &[PCOLORS]),
    (
        "grows",
        "setup import-a:pcolors-rgb resource:get \"wide\"",
        &[PCOLORS],
    ),
    (
        "shrinks-a-little",
        "setup import-a:pcolors-rgb resource:get \"long\"",
        &[PCOLORS],
    ),
    (
        "shrinks",
        "setup import-a:pcolors-rgb resource:get \"big\"",
        &[PCOLORS],
    ),
    (
        "wrapped",
        "setup import-a:pcolors (word substring pic 0 20 \"\\n\" substring pic 20 length pic)",
        &[PCOLORS],
    ),
    (
        "data-prefix",
        "setup import-a:pcolors word \"data:image/png;base64,\" pic",
        &[PCOLORS],
    ),
    ("not-base64", "setup import-a:pcolors \"not base64!\"", &[]),
    ("not-an-image", "setup import-a:pcolors \"aGVsbG8=\"", &[]),
    (
        "no-padding",
        "setup import-a:pcolors substring pic 0 (length pic - 2)",
        &[PCOLORS],
    ),
    (
        "spaces",
        "setup import-a:pcolors (word \" \" pic \" \")",
        &[],
    ),
    (
        "data-text",
        "setup import-a:pcolors \"data:text/plain;base64,aGVsbG8=\"",
        &[],
    ),
    ("empty", "setup import-a:pcolors-rgb \"\"", &[]),
    (
        "drawing",
        "setup import-a:drawing pic",
        &[PCOLORS, "count turtles"],
    ),
    (
        "world",
        "setup set g 7 crt 3 [ set color red setxy 1 2 ] export-world \"OUT/world.csv\" \
         clear-all import-a:world file-text \"OUT/world.csv\"",
        &[
            "g",
            "count turtles",
            "[(list color xcor ycor)] of turtle 2",
            "[pcolor] of patch 0 0",
        ],
    ),
    (
        "world-not-a-world",
        "setup import-a:world \"hello\"",
        &["g"],
    ),
];

/// The cases whose answers differ from NetLogo's, with the reason; checked to still differ,
/// so a fix shows. None: the 40 by 20 image shrunk into 11 by 7 matches because the fit of
/// `prims/import_a.rs` follows NetLogo's footprint and its pixel for each patch.
const KNOWN: &[(&str, &str)] = &[];

/// The drawing case, written as `export-world` writes it.
const DRAWING: &str = "setup import-a:drawing pic export-world \"OUT/drawing.csv\"";

/// An 11 by 7 world with patches 4 pixels wide, and a 3 by 2 PNG with a transparent pixel.
fn model() -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{CODE}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-3" height="28" showTickCounter="true" patchSize="4.0" fontSize="10" wrappingAllowedY="true" width="44" tickCounterLabel="ticks" maxPycor="3" updateMode="1" maxPxcor="5" minPxcor="-5"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
  <resources>
    <resource name="pic" extension="png">{PIC}</resource>
    <resource name="wide" extension="png">{WIDE}</resource>
    <resource name="long" extension="png">{LONG}</resource>
    <resource name="big" extension="png">{BIG}</resource>
  </resources>
</model>
"#
    )
}

/// A 3 by 2 RGBA PNG: red, green, blue over yellow, transparent, half-transparent white.
const PIC: &str = include_str!("data/import_a/pic.b64");

/// Images whose every pixel has its own color (7 by 3, 13 by 3, 40 by 20), so each patch shows
/// which pixel it took.
const WIDE: &str = include_str!("data/import_a/wide.b64");
const LONG: &str = include_str!("data/import_a/long.b64");
const BIG: &str = include_str!("data/import_a/big.b64");

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/import_a.json")
}

fn recorded_drawing() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/import_a/drawing.csv")
}

/// A folder's path with forward slashes, for NetLogo code.
fn slashes(dir: &Path) -> String {
    dir.display().to_string().replace('\\', "/")
}

/// Each case's answers on a bridge (each reporter's value, or the commands' error), with
/// `out` as the folder files are written to; the drawing case's world file is left there.
fn answers(bridge: &Bridge, out: &Path) -> Json {
    std::fs::create_dir_all(out).unwrap();
    let dir = slashes(out);
    let mut answers = serde_json::Map::new();
    for (name, commands, reporters) in CASES {
        let opened = bridge.open_string(&model()).expect("open");
        assert!(opened.compiled, "{:?}", opened.errors);
        let ws = opened.workspace;
        let answer = match bridge.command_with_timeout(
            ws,
            &commands.replace("OUT", &dir),
            Duration::from_secs(60),
        ) {
            Err(e) => json!({ "error": e.to_string() }),
            Ok(()) => {
                let observed = bridge
                    .call(
                        "workspace.observe",
                        json!({ "workspace": ws, "reporters": reporters }),
                        Duration::from_secs(60),
                    )
                    .expect("observe");
                Json::Array(observed["values"].as_array().unwrap().clone())
            }
        };
        answers.insert((*name).into(), answer);
        let _ = bridge.dispose(ws);
    }
    let ws = bridge.open_string(&model()).expect("open").workspace;
    bridge
        .command_with_timeout(ws, &DRAWING.replace("OUT", &dir), Duration::from_secs(60))
        .expect(DRAWING);
    let _ = bridge.dispose(ws);
    Json::Object(answers)
}

fn netlogo() -> Bridge {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge")
}

fn scratch(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("logos-import-a-{name}-{}", std::process::id()))
}

#[test]
#[ignore = "needs NetLogo 7.0.4 with import-a and the bridge jar; writes tests/data/import_a.json and tests/data/import_a/drawing.csv"]
fn record() {
    let bridge = netlogo();
    let out = scratch("netlogo");
    let recorded = answers(&bridge, &out);
    let _ = bridge.shutdown();
    std::fs::write(
        data_file(),
        serde_json::to_string_pretty(&recorded).unwrap() + "\n",
    )
    .unwrap();
    std::fs::copy(out.join("drawing.csv"), recorded_drawing()).unwrap();
    let _ = std::fs::remove_dir_all(out);
}

/// A drawing in a world file: its width, height and RGBA pixels.
fn drawing(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    use base64::Engine;
    let text = std::fs::read_to_string(path).ok()?;
    let line = text
        .lines()
        .find(|l| l.starts_with("\"data:image/png;base64,"))?;
    let data = line
        .trim_matches('"')
        .strip_prefix("data:image/png;base64,")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    buffer.truncate(info.buffer_size());
    Some((info.width, info.height, buffer))
}

#[test]
fn import_a_matches_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let out = scratch("native");
    let got = answers(&bridge, &out);
    let _ = bridge.shutdown();
    let mut differ = Vec::new();
    for (name, _, _) in CASES {
        let known = KNOWN.iter().any(|(k, _)| k == name);
        if known {
            if want.get(name) == got.get(name) {
                differ.push(format!("{name}: now matches NetLogo; take it off KNOWN"));
            }
            continue;
        }
        if want.get(name) != got.get(name) {
            differ.push(format!(
                "{name}\n  NetLogo: {}\n  native:  {}",
                want.get(name).unwrap_or(&Json::Null),
                got.get(name).unwrap_or(&Json::Null)
            ));
        }
    }
    let netlogo = drawing(&recorded_drawing()).expect("NetLogo's drawing");
    let native = drawing(&out.join("drawing.csv")).expect("the native drawing");
    if netlogo != native {
        differ.push("drawing: the pixels differ".into());
    }
    let _ = std::fs::remove_dir_all(out);
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
