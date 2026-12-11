//! The `nw` extension on the native engine (`crates/logos-nw`), against NetLogo 7.0.4 with
//! `nw` 4.1.1: each case is a small network, commands, and reporters observed afterwards;
//! NetLogo's answers are in `tests/data/nw.json` and the native engine's must be the same. A
//! reporter that ends with a draw from the generator (`random 2147483647`) shows that the
//! extension drew as many random numbers as NetLogo's.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test nw -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// A case: its name, the commands, and the reporters (the model's code is [`CODE`]).
type Case = (&'static str, &'static str, &'static [&'static str]);

const DRAW: &str = "random 2147483647";

/// Eight turtles: 0 linked with 1, 2 and 3; 1 with 2; 3 with 4; 4 with 5; 2 with 5; and 6
/// with 7 apart. Each link weighs 1 to 5.
const CODE: &str = "extensions [ nw ]
directed-link-breed [ arrows arrow ]
links-own [ weight ]
arrows-own [ strength ]
globals [ g ]
to make
  clear-all
  random-seed 9
  crt 8
  ask turtle 0 [ create-links-with (turtle-set turtle 1 turtle 2 turtle 3) ]
  ask turtle 1 [ create-link-with turtle 2 ]
  ask turtle 3 [ create-link-with turtle 4 ]
  ask turtle 4 [ create-link-with turtle 5 ]
  ask turtle 2 [ create-link-with turtle 5 ]
  ask turtle 6 [ create-link-with turtle 7 ]
  ask links [ set weight 1 + random 5 ]
end
to make-arrows
  clear-all
  random-seed 4
  crt 6
  ask turtle 0 [ create-arrows-to (turtle-set turtle 1 turtle 2) ]
  ask turtle 1 [ create-arrow-to turtle 3 ]
  ask turtle 2 [ create-arrow-to turtle 3 ]
  ask turtle 3 [ create-arrow-to turtle 4 ]
  ask turtle 4 [ create-arrow-to turtle 0 ]
  ask arrows [ set strength 1 + random 3 ]
end";

/// Each link by its ends' who numbers, in link order.
const LINKS: &str = "map [ l -> [(list [who] of end1 [who] of end2)] of l ] sort links";
/// Each turtle's color, heading and size, in who order.
const TURTLES: &str = "map [ t -> [(list color heading size)] of t ] sort turtles";
/// Each turtle's label, in who order: with a random number drawn in the order the turtles ran
/// the commands, it shows that order.
const LABELS: &str = "map [ t -> [label] of t ] sort turtles";
/// Each community of `g` by its turtles' who numbers, in the list's order.
const COMMUNITIES: &str = "map [ c -> sort [who] of c ] g";

pub const CASES: &[Case] = &[
    (
        "context",
        "make",
        &[
            "nw:get-context",
            "map sort nw:get-context",
            "[sort [who] of nw:turtles-in-radius 1] of turtle 0",
        ],
    ),
    (
        "set-context",
        "make nw:set-context turtles with [ who < 6 ] links with [ weight > 1 ]",
        &[
            "map [ s -> count s ] nw:get-context",
            "[sort [who] of nw:turtles-in-radius 2] of turtle 0",
        ],
    ),
    (
        "with-context",
        "make nw:with-context turtles with [ who < 3 ] links [ set g [sort [who] of nw:turtles-in-radius 5] of turtle 0 ]",
        &["g", "nw:get-context"],
    ),
    (
        "radius",
        "make",
        &[
            "[sort [who] of nw:turtles-in-radius 1] of turtle 0",
            "[sort [who] of nw:turtles-in-radius 2] of turtle 0",
            "[sort [who] of nw:turtles-in-radius 1.5] of turtle 4",
            "[sort [who] of nw:turtles-in-reverse-radius 1] of turtle 5",
            DRAW,
        ],
    ),
    (
        "directed-radius",
        "make-arrows",
        &[
            "[sort [who] of nw:turtles-in-radius 1] of turtle 0",
            "[sort [who] of nw:turtles-in-radius 2] of turtle 3",
            "[sort [who] of nw:turtles-in-reverse-radius 1] of turtle 3",
            "[sort [who] of nw:turtles-in-reverse-radius 2] of turtle 0",
        ],
    ),
    (
        "distance",
        "make",
        &[
            "[nw:distance-to turtle 5] of turtle 0",
            "[nw:distance-to turtle 7] of turtle 0",
            "[nw:distance-to turtle 0] of turtle 0",
            "[nw:weighted-distance-to turtle 5 \"weight\"] of turtle 0",
            "[nw:weighted-distance-to turtle 4 \"weight\"] of turtle 1",
            DRAW,
        ],
    ),
    (
        "paths",
        "make",
        &[
            "[nw:turtles-on-path-to turtle 4] of turtle 0",
            "[nw:path-to turtle 4] of turtle 0",
            "[nw:turtles-on-path-to turtle 5] of turtle 0",
            "[nw:path-to turtle 7] of turtle 0",
            "[nw:turtles-on-weighted-path-to turtle 5 \"weight\"] of turtle 1",
            "[nw:weighted-path-to turtle 3 \"weight\"] of turtle 5",
            DRAW,
        ],
    ),
    (
        "path-draws",
        "make let p [nw:path-to turtle 4] of turtle 0 let q [nw:turtles-on-path-to turtle 5] of turtle 1",
        &[DRAW],
    ),
    (
        "directed-paths",
        "make-arrows",
        &[
            "[nw:turtles-on-path-to turtle 0] of turtle 1",
            "[nw:distance-to turtle 1] of turtle 3",
            "[nw:turtles-on-weighted-path-to turtle 3 \"strength\"] of turtle 0",
            "nw:mean-path-length",
        ],
    ),
    (
        "mean-path-length",
        "make nw:set-context turtles with [ who < 6 ] links",
        &[
            "nw:mean-path-length",
            "nw:mean-weighted-path-length \"weight\"",
        ],
    ),
    (
        "mean-path-length-apart",
        "make",
        &[
            "nw:mean-path-length",
            "nw:mean-weighted-path-length \"weight\"",
        ],
    ),
    (
        "components",
        "make crt 1",
        &[
            "map [ s -> sort [who] of s ] nw:weak-component-clusters",
            DRAW,
        ],
    ),
    (
        "bicomponents",
        "make",
        &[
            "sort map [ s -> (word sort [who] of s) ] nw:bicomponent-clusters",
            DRAW,
        ],
    ),
    // The order of the cliques and of the biconnected components is that of Java's identity
    // hashes in NetLogo (its turtles define no hash), so it changes from run to run there:
    // compared as sorted lists, with the draws.
    (
        "cliques",
        "make",
        &[
            "sort map [ s -> (word sort [who] of s) ] nw:maximal-cliques",
            "sort map [ s -> (word sort [who] of s) ] nw:biggest-maximal-cliques",
            DRAW,
        ],
    ),
    // NetLogo's PageRank adds in an order of hashes too, so its last digits vary from run to
    // run: compared to 12 places.
    (
        "page-rank",
        "clear-all random-seed 1 nw:generate-star turtles links 6",
        &["map [ t -> [precision nw:page-rank 12] of t ] sort turtles"],
    ),
    (
        "page-rank-lattice",
        "clear-all random-seed 1 nw:generate-lattice-2d turtles links 3 3 false crt 1",
        &["map [ t -> [precision nw:page-rank 12] of t ] sort turtles"],
    ),
    (
        "page-rank-context",
        "make nw:set-context turtles links with [ weight > 2 ]",
        &["map [ t -> [precision nw:page-rank 12] of t ] sort turtles"],
    ),
    (
        "centrality",
        "make",
        &[
            "map [ t -> [nw:betweenness-centrality] of t ] sort turtles",
            "map [ l -> [nw:betweenness-centrality] of l ] sort links",
            "map [ t -> [nw:eigenvector-centrality] of t ] sort turtles",
            "map [ t -> [nw:closeness-centrality] of t ] sort turtles",
            "map [ t -> [nw:weighted-closeness-centrality \"weight\"] of t ] sort turtles",
            "map [ t -> [precision nw:page-rank 12] of t ] sort turtles",
            "map [ t -> [nw:clustering-coefficient] of t ] sort turtles",
            DRAW,
        ],
    ),
    (
        "directed-centrality",
        "make-arrows",
        &[
            "map [ t -> [nw:betweenness-centrality] of t ] sort turtles",
            "map [ t -> [nw:eigenvector-centrality] of t ] sort turtles",
            "map [ t -> [nw:closeness-centrality] of t ] sort turtles",
            "map [ t -> [precision nw:page-rank 12] of t ] sort turtles",
            "map [ t -> [nw:clustering-coefficient] of t ] sort turtles",
        ],
    ),
    (
        "modularity",
        "make",
        &[
            "nw:modularity (list (turtle-set turtle 0 turtle 1 turtle 2) (turtles with [ who > 2 ]))",
            "nw:modularity (list turtles)",
        ],
    ),
    (
        "ring",
        "clear-all random-seed 3 nw:generate-ring turtles links 5 [ set size 2 ]",
        &[LINKS, TURTLES, DRAW],
    ),
    (
        "star",
        "clear-all random-seed 3 nw:generate-star turtles links 5",
        &[LINKS, TURTLES, DRAW],
    ),
    (
        "wheel",
        "clear-all random-seed 3 nw:generate-wheel turtles links 6",
        &[LINKS, DRAW],
    ),
    (
        "wheel-inward",
        "clear-all random-seed 3 nw:generate-wheel-inward turtles arrows 5",
        &[LINKS, DRAW],
    ),
    (
        "wheel-outward",
        "clear-all random-seed 3 nw:generate-wheel-outward turtles arrows 5",
        &[LINKS, DRAW],
    ),
    (
        "lattice",
        "clear-all random-seed 3 nw:generate-lattice-2d turtles links 3 4 false",
        &[LINKS, TURTLES, DRAW],
    ),
    (
        "lattice-wrap",
        "clear-all random-seed 3 nw:generate-lattice-2d turtles links 3 3 true",
        &[LINKS, DRAW],
    ),
    (
        "random",
        "clear-all random-seed 3 nw:generate-random turtles links 8 0.3",
        &[LINKS, TURTLES, DRAW],
    ),
    (
        "random-directed",
        "clear-all random-seed 3 nw:generate-random turtles arrows 6 0.4",
        &[LINKS, DRAW],
    ),
    (
        "preferential",
        "clear-all random-seed 3 nw:generate-preferential-attachment turtles links 9 2 [ set size 3 ]",
        &[LINKS, TURTLES, DRAW],
    ),
    (
        "watts-strogatz",
        "clear-all random-seed 3 nw:generate-watts-strogatz turtles links 10 2 0.3",
        &[LINKS, TURTLES, DRAW],
    ),
    (
        "generator-errors",
        "clear-all nw:generate-ring turtles links 2",
        &[],
    ),
    // The lattices and small worlds below number their library's vertices on from the
    // lattices above, as the extension does through a NetLogo session.
    (
        "lattice-asked",
        "clear-all random-seed 3 nw:generate-lattice-2d turtles links 3 3 false [ set label random 100 ]",
        &[LABELS, DRAW],
    ),
    (
        "lattice-errors",
        "clear-all nw:generate-lattice-2d turtles links 1 3 false",
        &[],
    ),
    (
        "small-world",
        "clear-all random-seed 5 nw:generate-small-world turtles links 4 5 2.0 false",
        &[LINKS, TURTLES, DRAW],
    ),
    (
        "small-world-torus",
        "clear-all random-seed 6 nw:generate-small-world turtles links 5 5 1.5 true [ set size 2 ]",
        &[LINKS, TURTLES, DRAW],
    ),
    (
        "small-world-arrows",
        "clear-all random-seed 7 nw:generate-small-world turtles arrows 3 4 0.5 false",
        &[LINKS, DRAW],
    ),
    (
        "small-world-asked",
        "clear-all random-seed 8 nw:generate-small-world turtles links 3 3 2.0 false [ set label random 100 ]",
        &[LINKS, LABELS, DRAW],
    ),
    (
        "small-world-wide",
        "clear-all random-seed 9 nw:generate-small-world turtles links 2 8 0 false",
        &[LINKS, DRAW],
    ),
    (
        "small-world-wide-torus",
        "clear-all random-seed 10 nw:generate-small-world turtles links 6 3 1.0 true",
        &[LINKS, DRAW],
    ),
    (
        "small-world-errors",
        "clear-all nw:generate-small-world turtles links 4 1 2.0 false",
        &[],
    ),
    (
        "louvain",
        "make set g nw:louvain-communities",
        &[COMMUNITIES, DRAW],
    ),
    (
        "louvain-arrows",
        "make-arrows nw:set-context turtles arrows set g nw:louvain-communities",
        &[COMMUNITIES, DRAW],
    ),
    (
        "louvain-bigger",
        "clear-all random-seed 3 nw:generate-watts-strogatz turtles links 30 2 0.2 set g nw:louvain-communities",
        &[COMMUNITIES, DRAW],
    ),
    (
        "louvain-preferential",
        "clear-all random-seed 8 nw:generate-preferential-attachment turtles links 40 2 set g nw:louvain-communities",
        &[COMMUNITIES, DRAW],
    ),
    (
        "louvain-alone",
        "clear-all random-seed 4 crt 3 set g nw:louvain-communities",
        &[COMMUNITIES, DRAW],
    ),
    // `clear-all` doesn't number the library's vertices from 1 again.
    (
        "lattice-after-clear-all",
        "clear-all nw:generate-lattice-2d turtles links 2 2 false clear-all random-seed 3 set g [] nw:generate-lattice-2d turtles links 3 3 false [ set g lput who g ]",
        &["g", DRAW],
    ),
];

/// A model with the case's code and a 33 by 33 world that wraps.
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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/nw.json")
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error.
fn answers(bridge: &Bridge) -> Json {
    let mut out = serde_json::Map::new();
    for (name, commands, reporters) in CASES {
        let ws = bridge.open_string(&model()).expect("open").workspace;
        let answer = match bridge.command_with_timeout(ws, commands, Duration::from_secs(60)) {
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
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/nw.json"]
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

/// The cases whose answers differ from NetLogo's, with the reason; checked to still differ,
/// so a fix shows.
const KNOWN: &[(&str, &str)] = &[];

#[test]
fn nw_matches_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let mut differ = Vec::new();
    for (name, _, reporters) in CASES {
        let known = KNOWN.iter().any(|(n, _)| n == name);
        let same = got[name] == want[name];
        if same == !known {
            continue;
        }
        if known {
            differ.push(format!("{name}: now matches NetLogo; take it out of KNOWN"));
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
