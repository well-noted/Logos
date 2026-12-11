//! The `palette` extension on the native engine (`prims/palette.rs`), against NetLogo 7.0.4:
//! each case is commands and reporters observed afterwards; NetLogo's answers are in
//! `tests/data/palette.json` and the native engine's must be the same. The `schemes` case
//! records every ColorBrewer scheme NetLogo's extension has, which the engine's table
//! (`crates/logos-engine-native/src/prims/schemes.txt`) is made from.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test palette -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// A case: its name, the commands, and the reporters (the model's code is [`CODE`]).
type Case = (&'static str, &'static str, &'static [&'static str]);

const CODE: &str = "extensions [ palette ]
globals [ g1 g2 ]
to make
  clear-all
  crt 3 [ set color item who (list 15 [ 10 200 50 ] [ 255 0 0 100 ]) ]
  ask patch 0 0 [ set pcolor 55 ]
  ask patch 1 0 [ set pcolor [ 0 0 255 ] ]
end
to-report each-color [ f ]
  report map f (list 15 9.9 0 139.5 -5 145 [ 10 200 50 ] [ 255 0 0 100 ] [ 0 0 0 ] [ 128 128 128 ] [ 255 255 255 0 ] [ 12.5 3 250.7 ])
end
to-report gradient [ colors n hi ]
  report map [ i -> palette:scale-gradient colors i 0 hi ] range n
end
to-report gradient-hsb [ colors n hi ]
  report map [ i -> palette:scale-gradient-hsb colors i 0 hi ] range n
end
to-report all-schemes [ kind names ]
  let out []
  foreach names [ pair ->
    foreach range (last pair - 2) [ i ->
      let n i + 3
      set out lput (list kind (first pair) n palette:scheme-colors kind (first pair) n) out
    ]
  ]
  report out
end";

pub const CASES: &[Case] = &[
    (
        "components-of",
        "",
        &[
            "each-color [ c -> palette:alpha-of c ]",
            "each-color [ c -> palette:transparency-of c ]",
            "each-color [ c -> palette:hue-of c ]",
            "each-color [ c -> palette:saturation-of c ]",
            "each-color [ c -> palette:brightness-of c ]",
            "each-color [ c -> palette:r-of c ]",
            "each-color [ c -> palette:g-of c ]",
            "each-color [ c -> palette:b-of c ]",
        ],
    ),
    (
        "with",
        "",
        &[
            "each-color [ c -> c palette:with-hue 100 ]",
            "each-color [ c -> c palette:with-saturation 50 ]",
            "each-color [ c -> c palette:with-brightness 50 ]",
            "each-color [ c -> c palette:with-alpha 100 ]",
            "each-color [ c -> c palette:with-transparency 30 ]",
            "each-color [ c -> c palette:with-r 50 ]",
            "each-color [ c -> c palette:with-g 0 ]",
            "each-color [ c -> c palette:with-b 255 ]",
            "map [ h -> red palette:with-hue h ] [ 0 359.9 360 400 -30 12.5 ]",
            "map [ s -> red palette:with-saturation s ] [ 0 100 150 -10 33.3 ]",
            "map [ b -> red palette:with-brightness b ] [ 0 100 120 -1 66.6 ]",
            "map [ a -> red palette:with-alpha a ] [ 0 255 12.5 ]",
            "map [ t -> red palette:with-transparency t ] [ 0 100 12.5 ]",
            "map [ v -> red palette:with-r v ] [ 0 255 12.5 ]",
            "red palette:with-alpha 300",
            "red palette:with-alpha -1",
            "red palette:with-transparency 101",
            "red palette:with-transparency -1",
            "red palette:with-r 256",
            "red palette:with-g -1",
            "[ 1 2 ] palette:with-hue 3",
            "[ 300 0 0 ] palette:with-hue 3",
            "palette:hue-of [ 1 2 ]",
            "palette:alpha-of [ 0 0 0 300 ]",
        ],
    ),
    (
        "agents",
        "make \
         ask turtle 0 [ palette:set-hue 200 ] \
         ask turtle 1 [ palette:set-saturation 30 ] \
         ask turtle 2 [ palette:set-brightness 70 ] \
         ask patch 0 0 [ palette:set-hue 100 ] \
         ask patch 1 0 [ palette:set-brightness 20 ] \
         ask turtle 1 [ palette:set-transparency 25 ] \
         crt 6 [ set color 45 ] \
         ask turtle 3 [ palette:set-r 7 ] \
         ask turtle 4 [ palette:set-g 8 ] \
         ask turtle 5 [ palette:set-b 9 ] \
         ask turtle 6 [ palette:set-alpha 255 ] \
         ask turtle 7 [ palette:set-transparency 0 ] \
         ask turtle 8 [ set color [ 12.5 3 250.7 100.9 ] ]",
        &[
            "[color] of turtle 0",
            "[color] of turtle 1",
            "[color] of turtle 2",
            "[pcolor] of patch 0 0",
            "[pcolor] of patch 1 0",
            "map [ t -> [color] of t ] sort turtles",
            "[(list palette:alpha palette:transparency palette:hue palette:saturation palette:brightness palette:r palette:g palette:b)] of turtle 1",
            "[(list palette:alpha palette:transparency palette:hue palette:saturation palette:brightness palette:r palette:g palette:b)] of patch 1 0",
            "[(list palette:alpha palette:hue)] of turtle 2",
            "[(list palette:alpha palette:transparency palette:hue palette:saturation palette:brightness palette:r palette:g palette:b)] of turtle 8",
            "(list palette:alpha-of [ 0 0 0 12.5 ] palette:transparency-of [ 0 0 0 12.5 ])",
        ],
    ),
    (
        "agent-errors",
        "make ask turtle 0 [ palette:set-alpha 300 ]",
        &[],
    ),
    (
        "patch-alpha",
        "make ask patch 0 0 [ palette:set-alpha 100 ]",
        &[],
    ),
    (
        "patch-transparency",
        "make ask patch 0 0 [ palette:set-transparency 10 ]",
        &[],
    ),
    (
        "link-colors",
        "make ask turtle 0 [ create-link-with turtle 1 [ set color 25 ] ] \
         ask link 0 1 [ palette:set-saturation 40 palette:set-alpha 77 ]",
        &["[color] of link 0 1", "[palette:hue] of link 0 1"],
    ),
    (
        "gradients",
        "",
        &[
            "gradient [ [ 0 0 0 ] [ 255 255 255 ] ] 256 255",
            "gradient [ [ 255 255 255 ] [ 0 0 0 ] ] 256 255",
            "gradient [ [ 10 200 50 ] [ 240 30 121 ] ] 256 255",
            "gradient [ [ 0 0 0 ] [ 255 0 0 ] [ 0 0 255 ] ] 512 511",
            "gradient [ 15 [ 0 0 255 100 ] 55 85 ] 40 39",
            "map [ v -> palette:scale-gradient [ red blue ] v 10 0 ] [ -5 0 2.5 5 7.5 10 20 ]",
            "map [ v -> palette:scale-gradient [ red blue ] v 0 10 ] [ -5 0 2.5 5 7.5 10 20 ]",
            "palette:scale-gradient [ red blue ] 5 5 5",
            "palette:scale-gradient [ red blue ] 7 5 5",
            "gradient-hsb [ [ 0 100 100 ] [ 240 100 100 ] ] 256 255",
            "gradient-hsb [ [ 200 50 50 ] [ 100 60 70 ] [ 0 0 100 ] ] 64 63",
            "palette:scale-gradient [ [ 300 0 0 ] [ 0 0 0 ] ] 1 0 2",
            "palette:scale-gradient [ [ 1 2 ] [ 0 0 0 ] ] 1 0 2",
            "palette:scale-gradient [ [ 0 0 0 ] ] 1 0 2",
        ],
    ),
    (
        "schemes",
        "",
        &[
            "all-schemes \"Sequential\" map [ nm -> list nm 9 ] [ \"Blues\" \"BuGn\" \"BuPu\" \"GnBu\" \"Greens\" \"Greys\" \"OrRd\" \"Oranges\" \"PuBu\" \"PuBuGn\" \"PuRd\" \"Purples\" \"RdPu\" \"Reds\" \"YlGn\" \"YlGnBu\" \"YlOrBr\" \"YlOrRd\" ]",
            "all-schemes \"Divergent\" map [ nm -> list nm 11 ] [ \"BrBG\" \"PRGn\" \"PiYG\" \"PuOr\" \"RdBu\" \"RdGy\" \"RdYlBu\" \"RdYlGn\" \"Spectral\" ]",
            "all-schemes \"Qualitative\" [ [ \"Accent\" 8 ] [ \"Dark2\" 8 ] [ \"Paired\" 12 ] [ \"Pastel1\" 9 ] [ \"Pastel2\" 8 ] [ \"Set1\" 9 ] [ \"Set2\" 8 ] [ \"Set3\" 12 ] ]",
            "palette:scheme-colors \"Sequential\" \"Blues\" 2",
            "palette:scheme-colors \"Sequential\" \"Nope\" 3",
            "palette:scheme-colors \"Nope\" \"Blues\" 3",
            "palette:scheme-colors \"Divergent\" \"Spectral\" 3.7",
        ],
    ),
    (
        "scale-scheme",
        "",
        &[
            "map [ i -> palette:scale-scheme \"Divergent\" \"Spectral\" 5 i 0 100 ] range 101",
            "map [ i -> palette:scale-scheme \"Divergent\" \"Spectral\" 5 i 100 0 ] range 101",
            "map [ i -> palette:scale-scheme \"Qualitative\" \"Set1\" 9 i 0 8 ] [ -1 0 0.5 1 3 7.9 8 9 ]",
            "palette:scale-scheme \"Sequential\" \"Reds\" 3 5 5 5",
            "palette:scale-scheme \"Sequential\" \"Reds\" 30 1 0 2",
        ],
    ),
];

/// A model with the code and a 33 by 33 world that wraps.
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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/palette.json")
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error.
fn answers(bridge: &Bridge) -> Json {
    let mut out = serde_json::Map::new();
    for (name, commands, reporters) in CASES {
        let ws = bridge.open_string(&model()).expect("open").workspace;
        let ran = if commands.is_empty() {
            Ok(())
        } else {
            bridge.command_with_timeout(ws, commands, Duration::from_secs(60))
        };
        let answer = match ran {
            Err(e) => json!({ "error": e.to_string() }),
            Ok(()) => {
                let observed = bridge
                    .call(
                        "workspace.observe",
                        json!({ "workspace": ws, "reporters": reporters }),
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
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/palette.json"]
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
fn palette_matches_netlogo() {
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
        let (w, g) = (&want[name], &got[name]);
        match (w.as_array(), g.as_array()) {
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
            _ => differ.push(format!("{name}\n  NetLogo: {w}\n  native:  {g}")),
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
