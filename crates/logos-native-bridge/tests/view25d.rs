//! The `view2.5d` extension on the native engine, against NetLogo 7.0.4 run headless, as the
//! bridge runs it, where the extension keeps its windows by title and draws none, as the engine
//! does: the windows counted, opened, replaced and removed, their observers and z scales, each
//! primitive on a title of no window, and the errors. NetLogo's answers are in
//! `tests/data/view25d.json`. NetLogo keeps the windows for its whole process, so each case
//! first removes them all.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test view25d -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

const CODE: &str = "extensions [ view2.5d ]\nglobals [ g ]\n";

/// What each case runs first: no windows.
const RESET: &str = "view2.5d:remove-all-patch-views view2.5d:remove-all-turtle-views ";

/// A case: its name, the commands, and the reporters. The inputs that fail are in `g`, as
/// NetLogo's compiler would find them in the code itself.
type Case = (&'static str, &'static str, &'static [&'static str]);

const CASES: &[Case] = &[
    (
        "empty",
        "",
        &[
            "view2.5d:count-windows",
            "view2.5d:get-z-scale \"none\"",
            "view2.5d:get-observer-distance \"none\"",
        ],
    ),
    (
        "empty-angles",
        "",
        &[
            "view2.5d:get-observer-angles \"none\"",
            "view2.5d:get-observer-xy-focus \"none\"",
        ],
    ),
    (
        "patch-view",
        "view2.5d:patch-view \"heights\" [ [p] -> [pxcor] of p ]",
        &["view2.5d:count-windows"],
    ),
    (
        "patch-view-empty-title",
        "view2.5d:patch-view \"  \" [ [p] -> 1 ]",
        &[],
    ),
    (
        "turtle-view",
        "crt 3 view2.5d:turtle-view \"t\" turtles [ [t] -> [who] of t ]",
        &[
            "view2.5d:count-windows",
            "view2.5d:get-z-scale \"t\"",
            "view2.5d:get-observer-distance \"t\"",
        ],
    ),
    (
        "turtle-view-angles",
        "crt 3 view2.5d:turtle-view \"t\" turtles [ [t] -> [who] of t ]",
        &[
            "view2.5d:get-observer-angles \"t\"",
            "view2.5d:get-observer-xy-focus \"t\"",
        ],
    ),
    (
        "turtle-view-trimmed",
        "crt 1 view2.5d:turtle-view \" t \" turtles [ [t] -> 1 ]",
        &["view2.5d:get-z-scale \"t\"", "view2.5d:get-z-scale \" t \""],
    ),
    (
        "turtle-view-setters",
        "crt 3 view2.5d:turtle-view \"t\" turtles [ [t] -> [who] of t ] \
         view2.5d:set-z-scale \"t\" 3 view2.5d:set-observer-angles \"t\" 30 40 \
         view2.5d:set-observer-distance \"t\" 50 view2.5d:set-observer-xy-focus \"t\" 2 3 \
         view2.5d:set-turtle-stem-thickness \"t\" 0.5 \
         view2.5d:set-turtle-stem-color \"t\" [ [t] -> red ] \
         view2.5d:show-links-xyz \"t\" view2.5d:show-links-xy-plane \"t\" \
         view2.5d:update-turtle-view \"t\" turtles with [ who > 0 ] view2.5d:update-all-patch-views",
        &[
            "view2.5d:get-z-scale \"t\"",
            "view2.5d:get-observer-distance \"t\"",
        ],
    ),
    (
        "replaced-and-removed",
        "crt 2 view2.5d:turtle-view \"t\" turtles [ [t] -> 1 ] \
         view2.5d:turtle-view \"t\" turtles [ [t] -> 2 ] \
         view2.5d:turtle-view \"u\" turtles [ [t] -> 2 ] set g view2.5d:count-windows \
         view2.5d:remove-turtle-view \"t\" view2.5d:remove-patch-view \"u\"",
        &["g", "view2.5d:count-windows"],
    ),
    (
        "turtle-view-bad-reporter",
        "crt 2 view2.5d:turtle-view \"t\" turtles [ [t] -> 1 / ([who] of t - [who] of t) ]",
        &[],
    ),
    (
        "turtle-view-bad-reporter-count",
        "crt 2 carefully [ view2.5d:turtle-view \"t\" turtles \
         [ [t] -> 1 / ([who] of t - [who] of t) ] ] [ ]",
        &["view2.5d:count-windows"],
    ),
    (
        "turtle-view-empty-title",
        "view2.5d:turtle-view \"\" turtles [ [t] -> 1 ]",
        &[],
    ),
    ("update-missing", "view2.5d:update-patch-view \"nope\"", &[]),
    (
        "update-turtle-missing",
        "view2.5d:update-turtle-view \"nope\" turtles",
        &[],
    ),
    (
        "distance-low",
        "view2.5d:set-observer-distance \"none\" 0.5",
        &[],
    ),
    (
        "on-no-window",
        "view2.5d:set-z-scale \"none\" 2 view2.5d:set-observer-angles \"none\" 1 2 \
         view2.5d:set-observer-xy-focus \"none\" 1 2 view2.5d:decorate-patch-view \"none\" \
         view2.5d:undecorate-patch-view \"none\" view2.5d:remove-patch-view \"none\" \
         view2.5d:remove-turtle-view \"none\" view2.5d:set-turtle-stem-color \"none\" [ [t] -> red ] \
         view2.5d:set-turtle-stem-thickness \"none\" 2 view2.5d:show-links-xyz \"none\"",
        &["view2.5d:count-windows"],
    ),
];

/// The cases that differ from NetLogo, checked to still differ. NetLogo run headless fails on
/// opening a patch view, as it looks for its own window's world there, where the engine opens
/// it as NetLogo's window does. And the extension reports an observer's angles and focus as a
/// list of one item, Java's array of the two numbers (which the bridge shows as `<double[]>`),
/// where the engine reports the list of the two numbers, as its documentation describes.
const KNOWN: &[&str] = &["patch-view", "empty-angles", "turtle-view-angles"];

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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/view25d.json")
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error.
fn answers(bridge: &Bridge) -> Json {
    let mut answers = serde_json::Map::new();
    for (name, commands, reporters) in CASES {
        let opened = bridge.open_string(&model()).expect("open");
        assert!(
            opened.compiled,
            "the model doesn't compile: {:?}",
            opened.errors
        );
        let ws = opened.workspace;
        let ran = bridge.command_with_timeout(
            ws,
            &format!("{RESET}{commands}"),
            Duration::from_secs(120),
        );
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
        answers.insert((*name).into(), answer);
        let _ = bridge.dispose(ws);
    }
    Json::Object(answers)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/view25d.json"]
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
fn view25d_matches_netlogo() {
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
