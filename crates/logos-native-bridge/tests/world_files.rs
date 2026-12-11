//! World files on the native engine (`prims/world_file.rs`), against NetLogo 7.0.4.
//!
//! `import-world`: NetLogo builds a world and exports it (`tests/data/world-files/built.csv`);
//! each case then imports a file into a fresh model and observes the world. NetLogo's answers
//! are in `tests/data/world-files.json` and the native engine's must be the same. `old.csv` is a
//! world file in the form NetLogo 3.1 wrote, as Pac-Man's levels are.
//!
//! `export-world`, `export-plot`, `export-all-plots` and `export-output`: the native engine
//! builds the same world and must write NetLogo's `built.csv`; a second model, with plots and
//! an output area, writes the four files NetLogo wrote (`tests/data/world-export`), and its
//! world file read back and written again must be NetLogo's `rich-again.csv`. Only the date and
//! time in a file, and its lines' ends, may differ.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test world_files -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

mod recorded_on_windows;

const DRAW: &str = "random 2147483647";

const CODE: &str = "breed [ cats cat ]
breed [ dogs dog ]
undirected-link-breed [ ropes rope ]
directed-link-breed [ arrows arrow ]
globals [ g-num g-str g-list g-agent g-set g-patch g-tset g-pset g-lset g-link g-dead g-all ]
turtles-own [ energy ]
cats-own [ whiskers friend ]
patches-own [ food ]
links-own [ weight ]
to build
  clear-all
  random-seed 11
  ask patches [ set food pxcor * 2 + pycor set pcolor food mod 140 ]
  create-cats 3 [ setxy random-xcor random-ycor set whiskers who * 10 set energy 5 set label \"c\" ]
  create-dogs 2 [ set heading 45 set color red set energy 7.5 ]
  create-turtles 1 [ set hidden? true set size 2 set pen-size 3 set label-color 15 ]
  ask cat 0 [ create-rope-with dog 3 [ set weight 2 set color blue ] set friend dog 4 ]
  ask cat 1 [ create-rope-with cat 2 [ set weight 0.5 ] ] ask cat 1 [ create-rope-with dog 4 ]
  ask dog 4 [ create-arrow-to turtle 5 [ set weight -1 ] ]
  set g-dead cat 2
  ask cat 2 [ die ]
  set g-num 3.25
  set g-str \"hello \\\"q\\\"\"
  set g-list [ 1 [ 2 \"x\" ] true ]
  set g-agent turtle 4
  set g-set cats
  set g-patch patch 1 -2
  set g-tset (turtle-set cat 0 dog 4 turtle 5)
  set g-pset (patch-set patch 0 0 patch 1 -2)
  set g-lset (link-set rope 0 3 arrow 4 5)
  set g-link rope 1 4
  set g-all patches
  watch dog 3
  reset-ticks tick tick
  repeat 3 [ let r random 100 ]
end";

/// What a case observes after the import.
const REPORTERS: &[&str] = &[
    "count turtles",
    "(list count cats count dogs count links count ropes)",
    "map [ t -> [(list who breed xcor ycor heading color shape label label-color hidden? size pen-size pen-mode energy)] of t ] sort turtles",
    "map [ t -> [whiskers] of t ] sort cats",
    "map [ l -> [(list [who] of end1 [who] of end2 breed weight color)] of l ] sort links",
    "sum [food] of patches",
    "(list [food] of patch 3 4 [pcolor] of patch -2 5)",
    "(list g-num g-str g-list g-agent [who] of g-agent g-patch)",
    "sort [who] of g-set",
    "map [ t -> [friend] of t ] sort cats",
    "map [ t -> [who] of t ] sort g-tset",
    "(list map [ p -> [(list pxcor pycor)] of p ] sort g-pset count g-lset g-link g-dead count g-all)",
    "map [ l -> [is-directed-link? self] of l ] sort links",
    "subject",
    "g-num",
    "ticks",
    DRAW,
];

/// A case: its name, and the commands run after the model is opened.
type Case = (&'static str, &'static str);

const CASES: &[Case] = &[
    ("built", "import-world \"FILES/built.csv\""),
    ("built-twice", "build import-world \"FILES/built.csv\""),
    (
        "next-who",
        "import-world \"FILES/built.csv\" crt 1 [ set g-num who ]",
    ),
    ("old", "import-world \"FILES/old.csv\""),
    ("old-after-build", "build import-world \"FILES/old.csv\""),
    (
        "old-next-who",
        "import-world \"FILES/old.csv\" crt 1 [ set g-num who ]",
    ),
    ("missing-file", "import-world \"FILES/nothing-here.csv\""),
];

fn files() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/world-files")
}

/// A model with the code and a 21 by 21 world that wraps.
fn model() -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{CODE}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-10" height="256" showTickCounter="true" patchSize="12.0" fontSize="10" wrappingAllowedY="true" width="256" tickCounterLabel="ticks" maxPycor="10" updateMode="1" maxPxcor="10" minPxcor="-10"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn with_files(commands: &str) -> String {
    let dir = files().display().to_string().replace('\\', "/");
    commands.replace("FILES", &dir)
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/world-files.json")
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error.
fn answers(bridge: &Bridge) -> Json {
    let mut out = serde_json::Map::new();
    for (name, commands) in CASES {
        let ws = bridge.open_string(&model()).expect("open").workspace;
        let answer =
            match bridge.command_with_timeout(ws, &with_files(commands), Duration::from_secs(60)) {
                Err(e) => {
                    // The path as given, or with Windows' separators.
                    let dir = files().display().to_string();
                    let message = e
                        .to_string()
                        .replace(&dir.replace('/', "\\"), "FILES")
                        .replace(&dir.replace('\\', "/"), "FILES");
                    json!({ "error": message })
                }
                Ok(()) => {
                    let observed = bridge
                        .call(
                            "workspace.observe",
                            json!({ "workspace": ws, "reporters": REPORTERS }),
                            Duration::from_secs(60),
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
        out.insert((*name).into(), answer);
        let _ = bridge.dispose(ws);
    }
    Json::Object(out)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/world-files/built.csv, tests/data/world-files.json and tests/data/world-export"]
fn record() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    // NetLogo's own export of the built world.
    let ws = bridge.open_string(&model()).expect("open").workspace;
    bridge
        .command_with_timeout(
            ws,
            &with_files("build export-world \"FILES/built.csv\""),
            Duration::from_secs(60),
        )
        .expect("export");
    let _ = bridge.dispose(ws);
    let recorded = answers(&bridge);
    std::fs::write(
        data_file(),
        serde_json::to_string_pretty(&recorded).unwrap() + "\n",
    )
    .unwrap();
    // The second model's files, and its world file read back and written again.
    std::fs::create_dir_all(export_files()).unwrap();
    let dir = slashes(&export_files());
    for (commands, what) in [
        (EXPORT, "export"),
        (REIMPORT, "import"),
        (REIMPORT_PLAIN, "import"),
    ] {
        let ws = bridge.open_string(&rich_model()).expect("open").workspace;
        bridge
            .command_with_timeout(
                ws,
                &commands.replace("FROM", &dir).replace("FILES", &dir),
                Duration::from_secs(60),
            )
            .expect(what);
        let _ = bridge.dispose(ws);
    }
    let _ = bridge.shutdown();
}

/// A second model, for what the export primitives write: two breeds that own a variable of the
/// same name, links made out of who order, agentsets made out of who order, an anonymous
/// reporter, small and large numbers, text with escapes, a line in the drawing, an output area
/// and three plots: one with a bar pen, a histogram, a temporary pen and a new x range, one
/// that auto-plots only along x and has a point drawn with the pen up, and one with no points.
const RICH_CODE: &str = "breed [ dogs dog ]
breed [ cats cat ]
dogs-own [ bark fur ]
cats-own [ fur ]
turtles-own [ age ]
globals [ g-tset g-lset g-lset2 g-pset g-anon g-small g-big g-text g-neg ]
to build
  build-plain
  set-current-plot \"Counts\"
  create-temporary-plot-pen \"temp\"
  set-plot-pen-color blue
  plot 7
  set-current-plot \"Empty\"
end
to build-plain
  clear-all
  random-seed 5
  create-cats 3 [ set fur who * 1.5 ]
  create-dogs 1 [ set bark \"woof\" set fur 2 ]
  create-turtles 2 [ set color 15.5 set age 3 ]
  ask turtle 4 [ create-link-with turtle 5 ]
  ask cat 0 [ create-link-with cat 2 ]
  set g-tset (turtle-set turtle 4 cat 0 cat 2)
  set g-lset links
  set g-lset2 (link-set link 4 5 link 0 2)
  set g-pset (patch-set patch 2 1 patch 0 0)
  set g-anon [ x -> x + 1 ]
  set g-small 0.00001
  set g-big 1.5e20
  set g-text \"tab\\there\\nnew \\\\ end\"
  set g-neg -0.5
  ask cat 0 [ pen-down fd 3 ]
  output-print \"hello\"
  output-write [ 1 \"two\" ]
  output-show 3
  set-current-plot \"Counts\"
  set-plot-x-range 0 20
  set-current-plot-pen \"cats\"
  plot 1 plot 3 plotxy 5 2
  set-current-plot-pen \"hist\"
  histogram [ 1 1 2 3 3 3 ]
  set-current-plot \"Mixed\"
  plot 1 plot-pen-up plot 30 plot-pen-down plot 2
  set-current-plot \"Empty\"
end";

/// The second model, with an 11 by 11 world, an output area and three plots.
fn rich_model() -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{RICH_CODE}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-5" height="139" showTickCounter="true" patchSize="12.0" fontSize="10" wrappingAllowedY="true" width="139" tickCounterLabel="ticks" maxPycor="5" updateMode="1" maxPxcor="5" minPxcor="-5"></view>
    <output x="5" y="160" height="60" fontSize="12" width="300"></output>
    <plot x="5" autoPlotX="true" yMax="10.0" autoPlotY="true" yAxis="count" y="230" xMin="0.0" height="200" legend="true" xMax="10.0" yMin="0.0" width="300" xAxis="time" display="Counts">
      <setup></setup>
      <update></update>
      <pen interval="1.0" mode="0" display="cats" color="-2674135" legend="true">
        <setup></setup>
        <update></update>
      </pen>
      <pen interval="1.0" mode="1" display="hist" color="-10899396" legend="false">
        <setup></setup>
        <update></update>
      </pen>
    </plot>
    <plot x="5" autoPlotX="true" yMax="10.0" autoPlotY="false" yAxis="" y="440" xMin="0.0" height="200" legend="false" xMax="2.0" yMin="0.0" width="300" xAxis="" display="Mixed">
      <setup></setup>
      <update></update>
      <pen interval="1.0" mode="2" display="p" color="-16777216" legend="true">
        <setup></setup>
        <update></update>
      </pen>
    </plot>
    <plot x="5" autoPlotX="false" yMax="50.0" autoPlotY="true" yAxis="" y="650" xMin="-10.0" height="200" legend="false" xMax="10.0" yMin="-50.0" width="300" xAxis="" display="Empty">
      <setup></setup>
      <update></update>
      <pen interval="1.0" mode="0" display="default" color="-16777216" legend="true">
        <setup></setup>
        <update></update>
      </pen>
    </plot>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

/// The files the second model writes, the commands that write them, and the commands that read
/// its world file back (from FROM) into a fresh model and write it again.
const EXPORTS: &[&str] = &[
    "rich.csv",
    "rich-plot.csv",
    "rich-plots.csv",
    "rich-output.txt",
    "plain.csv",
];
const EXPORT: &str = "build export-world \"FILES/rich.csv\" \
    export-plot \"Counts\" \"FILES/rich-plot.csv\" \
    export-all-plots \"FILES/rich-plots.csv\" export-output \"FILES/rich-output.txt\" \
    build-plain export-world \"FILES/plain.csv\"";
const REIMPORT: &str = "import-world \"FROM/rich.csv\" export-world \"FILES/rich-again.csv\"";
const REIMPORT_PLAIN: &str =
    "import-world \"FROM/plain.csv\" export-world \"FILES/plain-again.csv\"";

fn export_files() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/world-export")
}

/// A folder's path with forward slashes, for NetLogo code.
fn slashes(dir: &Path) -> String {
    dir.display().to_string().replace('\\', "/")
}

/// The start of a world file's drawing: a PNG in base 64 follows.
const PNG: &str = "\"data:image/png;base64,";

/// A file's text with its lines' ends as `\n`, a line that is only a date and time
/// (`"10/27/2026 05:22:35:203 -0700"`, the third line of NetLogo's files) as "DATE", and the
/// drawing's PNG as "PNG" (compared by [`drawing_difference`], as no two encoders write the
/// same bytes).
fn comparable(text: &str) -> String {
    text.replace("\r\n", "\n")
        .split('\n')
        .map(|l| {
            let b = l.as_bytes();
            if l.len() == 31 && b[0] == b'"' && b[3] == b'/' && b[6] == b'/' {
                "\"DATE\""
            } else if l.starts_with(PNG) {
                "\"PNG\""
            } else {
                l
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The drawing in a world file's text: its width, height and RGBA pixels.
fn drawing(text: &str) -> Option<(u32, u32, Vec<u8>)> {
    use base64::Engine;
    let line = text.lines().find(|l| l.starts_with(PNG))?;
    let data = line.strip_prefix(PNG)?.trim_end_matches('"');
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    (info.color_type == png::ColorType::Rgba).then(|| {
        (
            info.width,
            info.height,
            buffer[..info.buffer_size()].to_vec(),
        )
    })
}

/// How two files' drawings differ: their sizes, or the share of pixels that differ by more
/// than 48 in a channel, which may be at most 2% (as in `tests/view.rs`).
fn drawing_difference(name: &str, want: &str, got: &str) -> Option<String> {
    let (want, got) = (drawing(want), drawing(got));
    let (Some((ww, wh, w)), Some((gw, gh, g))) = (want, got) else {
        return None;
    };
    if (ww, wh) != (gw, gh) {
        return Some(format!(
            "{name}: the drawing is {gw} by {gh}, not {ww} by {wh}"
        ));
    }
    let differ = w
        .chunks(4)
        .zip(g.chunks(4))
        .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 48))
        .count();
    let share = differ as f64 / f64::from(ww * wh);
    (share > 0.02).then(|| {
        format!(
            "{name}: {:.2}% of the drawing's pixels differ",
            share * 100.0
        )
    })
}

/// The first line where two files differ, with a few lines around it, or how their drawings
/// differ.
fn difference(want: &Path, got: &Path) -> Option<String> {
    let read = |path: &Path| {
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    let (want_text, got_text) = (read(want), read(got));
    let name = want.file_name().unwrap().to_string_lossy().into_owned();
    let (w, g) = (comparable(&want_text), comparable(&got_text));
    if w == g {
        return drawing_difference(&name, &want_text, &got_text);
    }
    let (wl, gl): (Vec<&str>, Vec<&str>) = (w.split('\n').collect(), g.split('\n').collect());
    let i = (0..wl.len().max(gl.len()))
        .find(|&i| wl.get(i) != gl.get(i))
        .unwrap_or(0);
    let around = |lines: &[&str]| {
        lines[i.saturating_sub(2).min(lines.len())..(i + 3).min(lines.len())].join("\n    ")
    };
    Some(format!(
        "{name} differs at line {}:\n  NetLogo:\n    {}\n  native:\n    {}",
        i + 1,
        around(&wl),
        around(&gl)
    ))
}

#[test]
fn exports_match_netlogo() {
    let out = std::env::temp_dir().join(format!("logos-world-files-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let dir = slashes(&out);
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let mut differ = Vec::new();
    // The first model's world.
    let ws = bridge.open_string(&model()).expect("open").workspace;
    bridge
        .command_with_timeout(
            ws,
            &format!("build export-world \"{dir}/built.csv\""),
            Duration::from_secs(60),
        )
        .expect("export");
    let _ = bridge.dispose(ws);
    differ.extend(difference(
        &files().join("built.csv"),
        &out.join("built.csv"),
    ));
    // The second model's files, and NetLogo's world file read back and written again.
    let from = slashes(&export_files());
    for commands in [EXPORT, REIMPORT, REIMPORT_PLAIN] {
        let ws = bridge.open_string(&rich_model()).expect("open").workspace;
        bridge
            .command_with_timeout(
                ws,
                &commands.replace("FROM", &from).replace("FILES", &dir),
                Duration::from_secs(60),
            )
            .expect(commands);
        let _ = bridge.dispose(ws);
    }
    for name in EXPORTS.iter().chain(&["rich-again.csv", "plain-again.csv"]) {
        differ.extend(difference(&export_files().join(name), &out.join(name)));
    }
    let _ = std::fs::remove_dir_all(&out);
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

#[test]
fn imports_match_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let want = recorded_on_windows::here(want, &["FILES"]);
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let mut differ = Vec::new();
    for (name, _) in CASES {
        if got[name] == want[name] {
            continue;
        }
        let (w, g) = (&want[name], &got[name]);
        match (w.as_array(), g.as_array()) {
            (Some(w), Some(g)) => {
                for (i, r) in REPORTERS.iter().enumerate() {
                    if w.get(i) != g.get(i) {
                        differ.push(format!(
                            "{name}: {r}\n  NetLogo: {}\n  native:  {}",
                            w.get(i).unwrap_or(&Json::Null),
                            g.get(i).unwrap_or(&Json::Null)
                        ));
                    }
                }
            }
            _ => differ.push(format!("{name}\n  NetLogo: {w}\n  native:  {g}")),
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
