//! `nw`'s shortest paths where two or more paths are as short, on the native engine against
//! NetLogo 7.0.4 with `nw` 4.1.1: small networks with tied paths, each asked at twenty seeds on
//! a fresh network, asked again on the same network, and asked one way and back. A path is
//! reported with a draw from the generator after it (`random 1000`), which shows that the
//! extension drew as many random numbers as NetLogo's. NetLogo's answers are in
//! `tests/data/nw_ties.json` and the native engine's must be the same, apart from the ties
//! along directed links and the ties by weight in [`KNOWN`].
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test --release -p logos-native-bridge --test nw_ties -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// The networks, and reporters that ask for their paths. `fresh` builds the network and asks
/// once at a seed; `again` asks `n` times in a row on one network; `and-back` asks from `a` to
/// `b`, from `b` to `a`, then from `a` to `b` again.
const CODE: &str = "extensions [ nw ]
directed-link-breed [ arrows arrow ]
links-own [ weight ]
; 0-1, 0-2, 1-3, 2-3: two paths from 0 to 3.
to diamond
  clear-all
  crt 4
  ask turtle 0 [ create-link-with turtle 1 create-link-with turtle 2 ]
  ask turtle 3 [ create-link-with turtle 1 create-link-with turtle 2 ]
  ask links [ set weight 1 ]
end
; The same links, made in the other order.
to diamond-reversed
  clear-all
  crt 4
  ask turtle 3 [ create-link-with turtle 2 create-link-with turtle 1 ]
  ask turtle 0 [ create-link-with turtle 2 create-link-with turtle 1 ]
  ask links [ set weight 1 ]
end
; A 3 by 3 grid, 0 to 8 row by row: six paths from corner to corner.
to grid
  clear-all
  crt 9
  foreach range 9 [ i ->
    if i mod 3 < 2 [ ask turtle i [ create-link-with turtle (i + 1) ] ]
    if i < 6 [ ask turtle i [ create-link-with turtle (i + 3) ] ]
  ]
  ask links [ set weight 1 ]
end
; Three paths from 0 to 4 through 1, 2 and 3, and a longer one through 5 and 6.
to fan
  clear-all
  crt 7
  ask turtle 0 [ create-link-with turtle 2 create-link-with turtle 3 create-link-with turtle 1 create-link-with turtle 5 ]
  ask turtle 4 [ create-link-with turtle 3 create-link-with turtle 1 create-link-with turtle 2 ]
  ask turtle 5 [ create-link-with turtle 6 ]
  ask turtle 6 [ create-link-with turtle 4 ]
  ask links [ set weight 1 ]
end
; Directed: 0 to 1, 2 and 3, each of them to 4, 4 to 0.
to arrows-fan
  clear-all
  crt 5
  ask turtle 0 [ create-arrows-to (turtle-set turtle 1 turtle 2 turtle 3) ]
  ask (turtle-set turtle 1 turtle 2 turtle 3) [ create-arrow-to turtle 4 ]
  ask turtle 4 [ create-arrow-to turtle 0 ]
  ask links [ set weight 1 ]
end
; The same without the link from 4 back to 0, and with the links to 4 made one by one.
to arrows-plain
  clear-all
  crt 5
  ask turtle 0 [ create-arrow-to turtle 1 create-arrow-to turtle 2 create-arrow-to turtle 3 ]
  ask turtle 1 [ create-arrow-to turtle 4 ]
  ask turtle 2 [ create-arrow-to turtle 4 ]
  ask turtle 3 [ create-arrow-to turtle 4 ]
  ask links [ set weight 1 ]
end
; Weighted ties: from 0 to 3 straight (2), through 1 (1 + 1) and through 2 (0.5 + 1.5); the
; path through 4 and 5 is as short by links as through 1 but heavier.
to weights
  clear-all
  crt 6
  ask turtle 0 [ create-link-with turtle 1 [ set weight 1 ] ]
  ask turtle 1 [ create-link-with turtle 3 [ set weight 1 ] ]
  ask turtle 0 [ create-link-with turtle 2 [ set weight 0.5 ] ]
  ask turtle 2 [ create-link-with turtle 3 [ set weight 1.5 ] ]
  ask turtle 0 [ create-link-with turtle 3 [ set weight 2 ] ]
  ask turtle 0 [ create-link-with turtle 4 [ set weight 2 ] ]
  ask turtle 4 [ create-link-with turtle 5 [ set weight 2 ] ]
  ask turtle 5 [ create-link-with turtle 3 [ set weight 2 ] ]
end
to-report path-of [ kind a b ]
  if kind = \"turtles\" [ report [ map [ t -> [who] of t ] nw:turtles-on-path-to turtle b ] of turtle a ]
  if kind = \"links\" [ report [ map [ l -> [ (list [who] of end1 [who] of end2) ] of l ] nw:path-to turtle b ] of turtle a ]
  if kind = \"weighted-turtles\" [ report [ map [ t -> [who] of t ] nw:turtles-on-weighted-path-to turtle b \"weight\" ] of turtle a ]
  report [ map [ l -> [ (list [who] of end1 [who] of end2) ] of l ] nw:weighted-path-to turtle b \"weight\" ] of turtle a
end
to-report fresh [ network n kind a b ]
  report map [ s -> fresh-at network s kind a b ] range n
end
to-report fresh-at [ network s kind a b ]
  run network
  random-seed s
  let p path-of kind a b
  report (list p random 1000)
end
to-report again [ network n kind a b ]
  run network
  random-seed 1
  report n-values n [ (list (path-of kind a b) random 1000) ]
end
to-report and-back [ network kind a b ]
  run network
  random-seed 1
  let p1 path-of kind a b
  let p2 path-of kind b a
  let p3 path-of kind a b
  report (list p1 p2 p3 random 1000)
end";

/// A case: its name and its reporters, observed after `clear-all`.
type Case = (&'static str, &'static [&'static str]);

pub const CASES: &[Case] = &[
    (
        "diamond",
        &[
            "fresh \"diamond\" 20 \"turtles\" 0 3",
            "fresh \"diamond\" 20 \"links\" 0 3",
            "fresh \"diamond\" 20 \"turtles\" 3 0",
            "fresh \"diamond\" 20 \"turtles\" 1 2",
            "again \"diamond\" 6 \"turtles\" 0 3",
            "and-back \"diamond\" \"turtles\" 0 3",
        ],
    ),
    (
        "diamond-reversed",
        &[
            "fresh \"diamond-reversed\" 20 \"turtles\" 0 3",
            "fresh \"diamond-reversed\" 20 \"links\" 0 3",
            "again \"diamond-reversed\" 6 \"links\" 0 3",
        ],
    ),
    (
        "grid",
        &[
            "fresh \"grid\" 20 \"turtles\" 0 8",
            "fresh \"grid\" 20 \"turtles\" 8 0",
            "fresh \"grid\" 20 \"links\" 2 6",
            "again \"grid\" 6 \"turtles\" 0 8",
            "and-back \"grid\" \"turtles\" 0 8",
            "and-back \"grid\" \"links\" 2 6",
        ],
    ),
    (
        "fan",
        &[
            "fresh \"fan\" 20 \"turtles\" 0 4",
            "fresh \"fan\" 20 \"links\" 4 0",
            "again \"fan\" 6 \"turtles\" 0 4",
            "and-back \"fan\" \"links\" 0 4",
        ],
    ),
    (
        "directed",
        &[
            "fresh \"arrows-fan\" 20 \"turtles\" 0 4",
            "fresh \"arrows-fan\" 20 \"links\" 0 4",
            "fresh \"arrows-fan\" 20 \"turtles\" 1 2",
            "again \"arrows-fan\" 6 \"turtles\" 0 4",
            "and-back \"arrows-fan\" \"turtles\" 0 4",
            "fresh \"arrows-plain\" 20 \"turtles\" 0 4",
            "fresh \"arrows-plain\" 20 \"turtles\" 4 0",
        ],
    ),
    (
        "weighted",
        &[
            "fresh \"weights\" 20 \"weighted-turtles\" 0 3",
            "fresh \"weights\" 20 \"weighted-links\" 3 0",
            "again \"weights\" 6 \"weighted-turtles\" 0 3",
            "and-back \"weights\" \"weighted-links\" 0 3",
            "fresh \"weights\" 20 \"turtles\" 0 3",
        ],
    ),
    (
        "weighted-grid",
        &[
            "fresh \"grid\" 20 \"weighted-turtles\" 0 8",
            "fresh \"grid\" 20 \"weighted-links\" 8 0",
            "again \"grid\" 6 \"weighted-turtles\" 0 8",
            "and-back \"grid\" \"weighted-turtles\" 0 8",
        ],
    ),
];

/// A model with the case's code and a small world.
fn model() -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{CODE}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-5" height="143" showTickCounter="true" patchSize="13.0" fontSize="10" wrappingAllowedY="true" width="143" tickCounterLabel="ticks" maxPycor="5" updateMode="1" maxPxcor="5" minPxcor="-5"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/nw_ties.json")
}

/// Each case's answers on a bridge: each reporter's value or error.
fn answers(bridge: &Bridge) -> Json {
    let mut out = serde_json::Map::new();
    for (name, reporters) in CASES {
        let opened = bridge.open_string(&model()).expect("open");
        assert!(opened.compiled, "{:?}", opened.errors);
        let ws = opened.workspace;
        bridge
            .command_with_timeout(ws, "clear-all", Duration::from_secs(60))
            .expect("clear-all");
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
        out.insert((*name).into(), Json::Array(values));
        let _ = bridge.dispose(ws);
    }
    Json::Object(out)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/nw_ties.json"]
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

/// Why tied paths along directed links may differ from NetLogo's.
const DIRECTED: &str = "NetLogo picks among tied paths along directed links in an order other than the one it uses on undirected links; no rule that fits both was found from these recordings, so the path chosen may differ (the number of draws is the same)";

/// Why tied paths by weight may differ from NetLogo's.
const WEIGHTED: &str = "NetLogo picks among paths of equal weight in an order no rule found from these recordings gives, so the path chosen may differ (the number of draws is the same)";

/// The reporters whose answers differ from NetLogo's, with the reason; checked to still
/// differ, so a fix shows.
const KNOWN: &[(&str, &str)] = &[
    ("fresh \"arrows-fan\" 20 \"turtles\" 0 4", DIRECTED),
    ("fresh \"arrows-fan\" 20 \"links\" 0 4", DIRECTED),
    ("again \"arrows-fan\" 6 \"turtles\" 0 4", DIRECTED),
    ("and-back \"arrows-fan\" \"turtles\" 0 4", DIRECTED),
    ("fresh \"arrows-plain\" 20 \"turtles\" 0 4", DIRECTED),
    ("fresh \"weights\" 20 \"weighted-turtles\" 0 3", WEIGHTED),
    ("again \"weights\" 6 \"weighted-turtles\" 0 3", WEIGHTED),
    ("and-back \"weights\" \"weighted-links\" 0 3", WEIGHTED),
    ("fresh \"grid\" 20 \"weighted-turtles\" 0 8", WEIGHTED),
    ("fresh \"grid\" 20 \"weighted-links\" 8 0", WEIGHTED),
    ("again \"grid\" 6 \"weighted-turtles\" 0 8", WEIGHTED),
    ("and-back \"grid\" \"weighted-turtles\" 0 8", WEIGHTED),
];

#[test]
fn tied_paths_match_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    // `LOGOS_NW_TIES_OUT=file` writes the native engine's answers there, to compare by hand.
    if let Some(out) = std::env::var_os("LOGOS_NW_TIES_OUT") {
        std::fs::write(out, serde_json::to_string_pretty(&got).unwrap()).unwrap();
    }
    let mut differ = Vec::new();
    for (name, reporters) in CASES {
        for (i, r) in reporters.iter().enumerate() {
            let (w, g) = (&want[name][i], &got[name][i]);
            let known = KNOWN.iter().any(|(k, _)| k == r);
            if (w == g) == !known {
                continue;
            }
            if known {
                differ.push(format!(
                    "{name}: {r}: now matches NetLogo; take it out of KNOWN"
                ));
            } else {
                differ.push(format!("{name}: {r}\n  NetLogo: {w}\n  native:  {g}"));
            }
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
