//! `import-pcolors`, `import-pcolors-rgb` and `import-drawing` on the native engine
//! (`prims/images.rs`), against NetLogo 7.0.4. Each case imports one of the small images in
//! `tests/data/images` (made for these tests: BMP, GIF, JPEG and PNG, one with transparent and
//! half-transparent pixels, two gray, one wide, two the world's own size) into an 11 by 7 world
//! whose patches are gray, and observes every patch's color; a drawing is compared pixel by
//! pixel as `export-world` writes it (`tests/data/images/drawings`). The JPEGs of
//! `tests/data/images/jpeg` (each kind Java's decoder reads, `prims/jpeg.rs`) are imported into
//! a world of their own size, so the patches show the decoded pixels. NetLogo's answers are in
//! `tests/data/images.json`.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test images -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

mod recorded_on_windows;

/// A case: its name, the commands, and the reporters.
type Case = (&'static str, &'static str, &'static [&'static str]);

const PCOLORS: &str = "map [ p -> [pcolor] of p ] sort patches";

/// The cases whose answers differ from NetLogo's, with the reason; checked to still differ,
/// so a fix shows.
const KNOWN: &[(&str, &str)] = &[(
    "jpeg-icc-srgb",
    "a JPEG with a color profile: Java converts its colors through the profile to its own sRGB      with its color management (LittleCMS), even an sRGB profile, which moves a few pixels by      a unit; the native engine doesn't (proposal P7)",
)];

const CODE: &str = "to setup
  clear-all
  ask patches [ set pcolor 5 ]
end";

const CASES: &[Case] = &[
    (
        "pcolors-png",
        "setup import-pcolors \"FILES/blocks.png\"",
        &[PCOLORS],
    ),
    (
        "pcolors-bmp",
        "setup import-pcolors \"FILES/blocks.bmp\"",
        &[PCOLORS],
    ),
    (
        "pcolors-gif",
        "setup import-pcolors \"FILES/blocks.gif\"",
        &[PCOLORS],
    ),
    (
        "pcolors-jpg",
        "setup import-pcolors \"FILES/blocks.jpg\"",
        &[PCOLORS],
    ),
    (
        "pcolors-alpha",
        "setup import-pcolors \"FILES/alpha.png\"",
        &[PCOLORS],
    ),
    (
        "pcolors-gray",
        "setup import-pcolors \"FILES/gray.png\"",
        &[PCOLORS],
    ),
    (
        "pcolors-wide",
        "setup import-pcolors \"FILES/wide.png\"",
        &[PCOLORS],
    ),
    (
        "pcolors-same",
        "setup import-pcolors \"FILES/same.png\"",
        &[PCOLORS],
    ),
    (
        "pcolors-rgb-png",
        "setup import-pcolors-rgb \"FILES/blocks.png\"",
        &[PCOLORS],
    ),
    (
        "pcolors-rgb-alpha",
        "setup import-pcolors-rgb \"FILES/alpha.png\"",
        &[PCOLORS],
    ),
    (
        "pcolors-rgb-gray",
        "setup import-pcolors-rgb \"FILES/gray.png\"",
        &[PCOLORS],
    ),
    (
        "pcolors-rgb-same",
        "setup import-pcolors-rgb \"FILES/same.png\"",
        &[PCOLORS],
    ),
    (
        "pcolors-rgb-gray-same",
        "setup import-pcolors-rgb \"FILES/gray-same.png\"",
        &[PCOLORS],
    ),
    (
        "pcolors-missing",
        "setup import-pcolors \"FILES/nothing.png\"",
        &[],
    ),
    (
        "pcolors-not-an-image",
        "setup import-pcolors \"FILES/not-an-image.txt\"",
        &[],
    ),
    (
        "drawing-missing",
        "setup import-drawing \"FILES/nothing.png\"",
        &[],
    ),
    (
        "drawing-not-an-image",
        "setup import-drawing \"FILES/not-an-image.txt\"",
        &[],
    ),
    // JPEGs at the world's own size, so the patches show the decoded pixels as they are.
    (
        "jpeg-420",
        "setup resize-world 0 32 0 23 import-pcolors-rgb \"FILES/jpeg/c420.jpg\"",
        &[PCOLORS],
    ),
    (
        "jpeg-422",
        "setup resize-world 0 32 0 23 import-pcolors-rgb \"FILES/jpeg/c422.jpg\"",
        &[PCOLORS],
    ),
    (
        "jpeg-444",
        "setup resize-world 0 32 0 23 import-pcolors-rgb \"FILES/jpeg/c444.jpg\"",
        &[PCOLORS],
    ),
    (
        "jpeg-q100",
        "setup resize-world 0 32 0 23 import-pcolors-rgb \"FILES/jpeg/q100.jpg\"",
        &[PCOLORS],
    ),
    (
        "jpeg-progressive",
        "setup resize-world 0 32 0 23 import-pcolors-rgb \"FILES/jpeg/progressive.jpg\"",
        &[PCOLORS],
    ),
    (
        "jpeg-progressive-444",
        "setup resize-world 0 32 0 23 import-pcolors-rgb \"FILES/jpeg/progressive444.jpg\"",
        &[PCOLORS],
    ),
    (
        "jpeg-restart",
        "setup resize-world 0 32 0 23 import-pcolors-rgb \"FILES/jpeg/restart.jpg\"",
        &[PCOLORS],
    ),
    (
        "jpeg-optimized",
        "setup resize-world 0 32 0 23 import-pcolors-rgb \"FILES/jpeg/optimized.jpg\"",
        &[PCOLORS],
    ),
    (
        "jpeg-gray",
        "setup resize-world 0 32 0 23 import-pcolors-rgb \"FILES/jpeg/gray.jpg\"",
        &[PCOLORS],
    ),
    (
        "jpeg-gray-progressive",
        "setup resize-world 0 32 0 23 import-pcolors-rgb \"FILES/jpeg/gray-progressive.jpg\"",
        &[PCOLORS],
    ),
    (
        "jpeg-gray-colors",
        "setup resize-world 0 32 0 23 import-pcolors \"FILES/jpeg/gray.jpg\"",
        &[PCOLORS],
    ),
    (
        "jpeg-odd",
        "setup resize-world 0 12 0 8 import-pcolors-rgb \"FILES/jpeg/odd.jpg\"",
        &[PCOLORS],
    ),
    (
        "jpeg-narrow",
        "setup resize-world 0 3 0 23 import-pcolors-rgb \"FILES/jpeg/narrow.jpg\"",
        &[PCOLORS],
    ),
    (
        "jpeg-flat",
        "setup resize-world 0 32 0 2 import-pcolors-rgb \"FILES/jpeg/flat.jpg\"",
        &[PCOLORS],
    ),
    (
        "jpeg-icc-srgb",
        "setup resize-world 0 39 0 29 import-pcolors-rgb \"FILES/jpeg/icc-srgb.jpg\"",
        &[PCOLORS],
    ),
    (
        "jpeg-cmyk",
        "setup resize-world 0 32 0 23 import-pcolors-rgb \"FILES/jpeg/cmyk.jpg\"",
        &[PCOLORS],
    ),
];

/// The drawings: the commands, and the world file they write.
const DRAWINGS: &[(&str, &str)] = &[
    (
        "setup import-drawing \"FILES/blocks.png\" export-world \"OUT/blocks.csv\"",
        "blocks.csv",
    ),
    (
        "setup import-drawing \"FILES/alpha.png\" export-world \"OUT/alpha.csv\"",
        "alpha.csv",
    ),
    (
        "setup import-drawing \"FILES/wide.png\" import-drawing \"FILES/alpha.png\" \
         export-world \"OUT/twice.csv\"",
        "twice.csv",
    ),
    (
        "setup import-drawing \"FILES/gray.png\" export-world \"OUT/gray.csv\"",
        "gray.csv",
    ),
];

/// An 11 by 7 world with patches 4 pixels wide.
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
</model>
"#
    )
}

fn files() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/images")
}

fn drawings() -> PathBuf {
    files().join("drawings")
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/images.json")
}

/// A folder's path with forward slashes, for NetLogo code.
fn slashes(dir: &Path) -> String {
    dir.display().to_string().replace('\\', "/")
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error
/// (with the images' folder as FILES); and the drawings, written to `out`.
fn answers(bridge: &Bridge, out: &Path) -> Json {
    let dir = slashes(&files());
    let back = files().display().to_string().replace('/', "\\");
    let mut answers = serde_json::Map::new();
    for (name, commands, reporters) in CASES {
        let ws = bridge.open_string(&model()).expect("open").workspace;
        let answer = match bridge.command_with_timeout(
            ws,
            &commands.replace("FILES", &dir),
            Duration::from_secs(60),
        ) {
            Err(e) => {
                json!({ "error": e.to_string().replace(&back, "FILES").replace(&dir, "FILES") })
            }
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
    std::fs::create_dir_all(out).unwrap();
    for (commands, _) in DRAWINGS {
        let ws = bridge.open_string(&model()).expect("open").workspace;
        bridge
            .command_with_timeout(
                ws,
                &commands
                    .replace("FILES", &dir)
                    .replace("OUT", &slashes(out)),
                Duration::from_secs(60),
            )
            .expect(commands);
        let _ = bridge.dispose(ws);
    }
    Json::Object(answers)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/images.json and tests/data/images/drawings"]
fn record() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    let recorded = answers(&bridge, &drawings());
    std::fs::write(
        data_file(),
        serde_json::to_string_pretty(&recorded).unwrap() + "\n",
    )
    .unwrap();
    let _ = bridge.shutdown();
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
    Some((
        info.width,
        info.height,
        buffer[..info.buffer_size()].to_vec(),
    ))
}

/// How two answers differ, patch by patch: for a list of patch colors, the patches whose
/// colors differ.
fn differences(name: &str, want: &Json, got: &Json) -> Vec<String> {
    let (Some(w), Some(g)) = (
        want.pointer("/0/ok").and_then(Json::as_array),
        got.pointer("/0/ok").and_then(Json::as_array),
    ) else {
        return if want == got {
            Vec::new()
        } else {
            vec![format!("{name}\n  NetLogo: {want}\n  native:  {got}")]
        };
    };
    w.iter()
        .zip(g)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| format!("{name}: patch {i}: NetLogo {a}, native {b}"))
        .collect()
}

#[test]
fn images_match_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let want = recorded_on_windows::here(want, &["FILES"]);
    let out = std::env::temp_dir().join(format!("logos-images-{}", std::process::id()));
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge, &out);
    let mut differ = Vec::new();
    for (name, _, _) in CASES {
        if KNOWN.iter().any(|(k, _)| k == name) {
            if want[name] == got[name] {
                differ.push(format!("{name}: now matches NetLogo; take it out of KNOWN"));
            }
            continue;
        }
        differ.extend(differences(name, &want[name], &got[name]));
    }
    for (_, file) in DRAWINGS {
        let (w, g) = (drawing(&drawings().join(file)), drawing(&out.join(file)));
        match (w, g) {
            (Some((ww, wh, w)), Some((gw, gh, g))) if (ww, wh) == (gw, gh) => {
                let off: Vec<String> = w
                    .chunks(4)
                    .zip(g.chunks(4))
                    .enumerate()
                    .filter(|(_, (a, b))| a != b)
                    .map(|(i, (a, b))| {
                        format!(
                            "({}, {}): NetLogo {a:?}, native {b:?}",
                            i as u32 % ww,
                            i as u32 / ww
                        )
                    })
                    .collect();
                if !off.is_empty() {
                    differ.push(format!(
                        "{file}: {} of {} pixels differ: {}",
                        off.len(),
                        ww * wh,
                        off.join("; ")
                    ));
                }
            }
            (w, g) => differ.push(format!(
                "{file}: NetLogo's drawing {:?}, native {:?}",
                w.map(|d| (d.0, d.1)),
                g.map(|d| (d.0, d.1))
            )),
        }
    }
    let _ = std::fs::remove_dir_all(&out);
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
