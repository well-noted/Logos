//! The `nw` extension's network files on the native engine (`crates/logos-nw`), against NetLogo
//! 7.0.4 with `nw` 4.1.1: each format saved from networks of several kinds (undirected links of
//! a breed, directed links, both kinds at once with labels, transparent colors and text that
//! needs escaping, no links, no turtles, a context of part of the world) and compared byte for
//! byte, then loaded back; files in every format the graph library reads, written by hand as
//! other tools write them, some with mistakes (`tests/data/nw/`), loaded; and the primitives'
//! errors. NetLogo's answers and files are in `tests/data/nw_files.json`.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test nw_files -- --ignored record`; `NW_CASES` (names
//! separated by commas) records only those cases.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

const DRAW: &str = "random 2147483647";

const CODE: &str = r#"extensions [ nw ]
breed [ nodes node ]
breed [ hubs hub ]
directed-link-breed [ arrows arrow ]
undirected-link-breed [ bonds bond ]
turtles-own [ energy name flag ]
nodes-own [ rank ]
links-own [ weight note ]
bonds-own [ strength ]
globals [ g ]

; Six turtles of two breeds, with numbers, text and true/false in their variables, and
; undirected links of a breed.
to make
  clear-all
  random-seed 9
  create-nodes 4 [ set energy who * 1.5 set name (word "n" who) set flag (who mod 2 = 0) set rank who + 10 ]
  create-hubs 2 [ set energy "lots" set name "hub \"quoted\" <&>" set flag true set color red set label "a hub" ]
  ask node 0 [ create-bonds-with (turtle-set node 1 node 2) [ set weight 2 set note "x" set strength 5 ] ]
  ask node 3 [ create-bond-with hub 4 [ set weight 1.5 set color blue ] ]
  ask hub 5 [ create-bond-with node 1 ]
end

; Five turtles with directed links, no breed for the turtles.
to make-directed
  clear-all
  random-seed 4
  crt 5 [ set energy who set name "t" ]
  ask turtle 0 [ create-arrows-to (turtle-set turtle 1 turtle 2) [ set weight 3 ] ]
  ask turtle 3 [ create-arrow-to turtle 4 ]
  ask turtle 4 [ create-arrow-to turtle 0 [ set note "back" ] ]
end

; Labels all different (one with quotes, markup and an accent, one a number), colors with
; transparency and black, turtles away from the origin, and links of both kinds.
to make-labeled
  clear-all
  random-seed 11
  create-nodes 3 [ set label (word "n " who) setxy who 2 set size 2 ]
  create-hubs 1 [ set label "a \"q\" <&> é" set color [255 0 0 128] ]
  create-turtles 1 [ set label 7 set color [0 0 0] ]
  ask node 0 [
    create-arrow-to node 1 [ set color [0 255 0 0] set label "x" ]
    create-bond-with node 2 [ set color [0 0 255 100] set weight 1 ]
  ]
  ask hub 3 [ create-bond-with turtle 4 [ set label "y z" ] ]
end

; Turtles labeled with these names, the first linked with the others.
to make-named [ names ]
  clear-all
  random-seed 3
  create-turtles length names [ set label item who names ]
  ask turtle 0 [ create-links-with other turtles ]
end
"#;

/// Each turtle: who, breed, color, heading, size, label and its own variables, in who order.
const TURTLES: &str =
    "map [ t -> [(list who breed color heading size label energy name flag)] of t ] sort turtles";
/// Each node's rank.
const RANKS: &str = "map [ t -> [rank] of t ] sort nodes";
/// Each link: its ends, breed, color, and its own variables, in link order.
const LINKS: &str =
    "map [ l -> [(list [who] of end1 [who] of end2 breed color weight note)] of l ] sort links";
/// Each bond's strength.
const STRENGTHS: &str = "map [ l -> [strength] of l ] sort bonds";
/// Whether each link is directed, in link order.
const DIRECTED: &str = "map [ l -> [is-directed-link? self] of l ] sort links";

/// A case: its name, the commands, and the reporters.
type Case = (&'static str, &'static str, &'static [&'static str]);

/// The formats by the extension of their files, and the primitives' names.
const FORMATS: &[&str] = &["gml", "gexf", "gdf", "dl", "vna"];

const CASES: &[Case] = &[
    ("save-matrix", "make nw:save-matrix \"OUT/net.txt\"", &[]),
    (
        "save-matrix-directed",
        "make-directed nw:save-matrix \"OUT/directed.txt\"",
        &[],
    ),
    (
        "save-graphml",
        "make nw:save-graphml \"OUT/net.graphml\"",
        &[],
    ),
    (
        "save-graphml-directed",
        "make-directed nw:save-graphml \"OUT/directed.graphml\"",
        &[],
    ),
    ("save-gml", "make nw:save-gml \"OUT/net.gml\"", &[]),
    (
        "save-gml-directed",
        "make-directed nw:save-gml \"OUT/directed.gml\"",
        &[],
    ),
    ("save-gexf", "make nw:save-gexf \"OUT/net.gexf\"", &[]),
    (
        "save-gexf-directed",
        "make-directed nw:save-gexf \"OUT/directed.gexf\"",
        &[],
    ),
    ("save-gdf", "make nw:save-gdf \"OUT/net.gdf\"", &[]),
    (
        "save-gdf-directed",
        "make-directed nw:save-gdf \"OUT/directed.gdf\"",
        &[],
    ),
    ("save-dl", "make nw:save-dl \"OUT/net.dl\"", &[]),
    (
        "save-dl-directed",
        "make-directed nw:save-dl \"OUT/directed.dl\"",
        &[],
    ),
    ("save-vna", "make nw:save-vna \"OUT/net.vna\"", &[]),
    (
        "save-vna-directed",
        "make-directed nw:save-vna \"OUT/directed.vna\"",
        &[],
    ),
    (
        "save-by-name",
        "make nw:save \"OUT/byname.gml\" nw:save \"OUT/byname.gexf\" nw:save \"OUT/byname.gdf\" nw:save \"OUT/byname.dl\" nw:save \"OUT/byname.vna\" nw:save \"OUT/byname.net\"",
        &[],
    ),
    (
        "save-graphml-by-name",
        "make nw:save \"OUT/byname.graphml\"",
        &[],
    ),
    ("save-csv", "make nw:save \"OUT/byname.csv\"", &[]),
    ("save-unknown", "make nw:save \"OUT/byname.xyz\"", &[]),
    (
        "save-labeled",
        "make-labeled nw:save \"OUT/labeled.gml\" nw:save \"OUT/labeled.gexf\" nw:save \"OUT/labeled.gdf\" nw:save \"OUT/labeled.dl\" nw:save \"OUT/labeled.vna\" nw:save \"OUT/labeled.net\"",
        &[],
    ),
    (
        "save-dl-unique",
        "make-named [\"a\" \"b\" \"c\" \"d\"] nw:save-dl \"OUT/unique.dl\"",
        &[],
    ),
    (
        "save-dl-one-twin",
        "make-named [\"a\" \"b\" \"a\" \"c\"] nw:save-dl \"OUT/one-twin.dl\"",
        &[],
    ),
    (
        "save-dl-two-twins",
        "make-named [\"a\" \"a\" \"a\" \"c\"] nw:save-dl \"OUT/two-twins.dl\"",
        &[],
    ),
    (
        "save-no-links",
        "make-named [\"a\" \"b\" \"c\"] clear-links nw:save \"OUT/nolinks.gml\" nw:save \"OUT/nolinks.gexf\" nw:save \"OUT/nolinks.gdf\" nw:save \"OUT/nolinks.dl\" nw:save \"OUT/nolinks.vna\" nw:save \"OUT/nolinks.net\"",
        &[],
    ),
    (
        "save-nothing",
        "clear-all nw:save \"OUT/nothing.gml\" nw:save \"OUT/nothing.gexf\" nw:save \"OUT/nothing.gdf\" nw:save \"OUT/nothing.dl\" nw:save \"OUT/nothing.vna\" nw:save \"OUT/nothing.net\"",
        &[],
    ),
    (
        "save-context",
        "make nw:set-context nodes bonds nw:save-gml \"OUT/context.gml\" nw:save-gdf \"OUT/context.gdf\"",
        &[],
    ),
    (
        "save-weight-not-a-number",
        "make ask bond 0 1 [ set weight \"heavy\" ] nw:save-gml \"OUT/heavy.gml\"",
        &[],
    ),
    ("save-tsv", "make nw:save \"OUT/byname.tsv\"", &[]),
    ("save-edges", "make nw:save \"OUT/byname.edges\"", &[]),
    ("save-upper-case", "make nw:save \"OUT/byname.GML\"", &[]),
    (
        "load-matrix",
        "make nw:save-matrix \"OUT/m.txt\" clear-all random-seed 5 nw:load-matrix \"OUT/m.txt\" nodes bonds [ set size 2 ]",
        &["count turtles", TURTLES, LINKS, DRAW],
    ),
    (
        "load-matrix-directed",
        "make-directed nw:save-matrix \"OUT/md.txt\" clear-all random-seed 5 nw:load-matrix \"OUT/md.txt\" turtles arrows",
        &["count turtles", TURTLES, LINKS, DRAW],
    ),
    (
        "load-graphml",
        "make nw:save-graphml \"OUT/g.graphml\" clear-all random-seed 5 nw:load-graphml \"OUT/g.graphml\" [ set size 2 ]",
        &["count turtles", TURTLES, RANKS, LINKS, STRENGTHS, DRAW],
    ),
    (
        "load-graphml-directed",
        "make-directed nw:save-graphml \"OUT/gd.graphml\" clear-all random-seed 5 nw:load-graphml \"OUT/gd.graphml\"",
        &["count turtles", TURTLES, LINKS, DRAW],
    ),
    (
        "load-gml",
        "make nw:save-gml \"OUT/l.gml\" clear-all random-seed 5 nw:load-gml \"OUT/l.gml\" nodes bonds [ set size 2 ]",
        &["count turtles", TURTLES, RANKS, LINKS, STRENGTHS, DRAW],
    ),
    (
        "load-gexf",
        "make nw:save-gexf \"OUT/l.gexf\" clear-all random-seed 5 nw:load-gexf \"OUT/l.gexf\" nodes bonds [ set size 2 ]",
        &["count turtles", TURTLES, RANKS, LINKS, STRENGTHS, DRAW],
    ),
    (
        "load-gdf",
        "make nw:save-gdf \"OUT/l.gdf\" clear-all random-seed 5 nw:load-gdf \"OUT/l.gdf\" nodes bonds [ set size 2 ]",
        &["count turtles", TURTLES, RANKS, LINKS, STRENGTHS, DRAW],
    ),
    (
        "load-dl",
        "make nw:save-dl \"OUT/l.dl\" clear-all random-seed 5 nw:load-dl \"OUT/l.dl\" nodes bonds [ set size 2 ]",
        &["count turtles", TURTLES, RANKS, LINKS, STRENGTHS, DRAW],
    ),
    (
        "load-vna",
        "make nw:save-vna \"OUT/l.vna\" clear-all random-seed 5 nw:load-vna \"OUT/l.vna\" nodes bonds [ set size 2 ]",
        &["count turtles", TURTLES, RANKS, LINKS, STRENGTHS, DRAW],
    ),
    (
        "load-directed",
        "make-directed nw:save-gml \"OUT/d.gml\" nw:save-gexf \"OUT/d.gexf\" clear-all random-seed 5 nw:load-gml \"OUT/d.gml\" turtles arrows nw:load-gexf \"OUT/d.gexf\" turtles arrows",
        &["count turtles", TURTLES, LINKS, DRAW],
    ),
    (
        "load-by-name",
        "make nw:save \"OUT/n.gml\" nw:save \"OUT/n.gexf\" clear-all random-seed 5 nw:load \"OUT/n.gml\" nodes bonds nw:load \"OUT/n.gexf\" turtles links",
        &["count turtles", TURTLES, LINKS, DRAW],
    ),
    (
        "load-external-graphml",
        "clear-all random-seed 5 nw:load-graphml \"DATA/external.graphml\" [ set size 2 ]",
        &["count turtles", TURTLES, RANKS, LINKS, STRENGTHS, DRAW],
    ),
    (
        "load-external-matrix",
        "clear-all random-seed 5 nw:load-matrix \"DATA/external-matrix.txt\" turtles arrows [ set size 2 ]",
        &["count turtles", TURTLES, LINKS, DRAW],
    ),
    (
        "load-external-matrix-undirected",
        "clear-all random-seed 5 nw:load-matrix \"DATA/external-matrix.txt\" nodes bonds",
        &["count turtles", TURTLES, LINKS, DRAW],
    ),
    (
        "load-external-gml",
        "clear-all random-seed 5 nw:load-gml \"DATA/external.gml\" turtles links [ set size 2 ]",
        &["count turtles", TURTLES, LINKS, DRAW],
    ),
    (
        "load-external-gexf",
        "clear-all random-seed 5 nw:load-gexf \"DATA/external.gexf\" turtles links [ set size 2 ]",
        &["count turtles", TURTLES, LINKS, DRAW],
    ),
    (
        "load-external-gdf",
        "clear-all random-seed 5 nw:load-gdf \"DATA/external.gdf\" turtles links",
        &["count turtles", TURTLES, LINKS, DRAW],
    ),
    (
        "load-external-dl",
        "clear-all random-seed 5 nw:load-dl \"DATA/external.dl\" turtles links",
        &["count turtles", TURTLES, LINKS, DRAW],
    ),
    (
        "load-external-vna",
        "clear-all random-seed 5 nw:load-vna \"DATA/external.vna\" turtles links",
        &["count turtles", TURTLES, LINKS, DRAW],
    ),
    (
        "load-missing",
        "clear-all nw:load-gml \"OUT/missing.gml\" turtles links",
        &[],
    ),
    (
        "load-graphml-by-name",
        "make nw:save-graphml \"OUT/x.graphml\" clear-all nw:load \"OUT/x.graphml\" turtles links",
        &[],
    ),
    (
        "load-not-a-breed",
        "make nw:save-gml \"OUT/y.gml\" clear-all nw:load-gml \"OUT/y.gml\" turtles with [ true ] links",
        &[],
    ),
    (
        "generate-not-a-breed",
        "nw:generate-ring turtles with [ true ] links 5",
        &[],
    ),
    (
        "load-unknown",
        "nw:load \"DATA/external.xyz\" turtles links",
        &[],
    ),
    (
        "load-csv",
        "nw:load \"DATA/external.csv\" turtles links",
        &[],
    ),
    (
        "load-labeled-gml",
        "make-labeled nw:save \"OUT/lab.gml\" clear-all random-seed 5 nw:load \"OUT/lab.gml\" nodes bonds",
        &["count turtles", TURTLES, LINKS, DIRECTED, DRAW],
    ),
    (
        "load-labeled-gexf",
        "make-labeled nw:save \"OUT/lab.gexf\" clear-all random-seed 5 nw:load \"OUT/lab.gexf\" nodes bonds",
        &["count turtles", TURTLES, LINKS, DIRECTED, DRAW],
    ),
    (
        "load-labeled-gdf",
        "make-labeled nw:save \"OUT/lab.gdf\" clear-all random-seed 5 nw:load \"OUT/lab.gdf\" nodes bonds",
        &["count turtles", TURTLES, LINKS, DIRECTED, DRAW],
    ),
    (
        "load-labeled-vna",
        "make-labeled nw:save \"OUT/lab.vna\" clear-all random-seed 5 nw:load \"OUT/lab.vna\" nodes bonds",
        &["count turtles", TURTLES, LINKS, DIRECTED, DRAW],
    ),
    (
        "load-labeled-pajek",
        "make-labeled nw:save \"OUT/lab.net\" clear-all random-seed 5 nw:load \"OUT/lab.net\" turtles links",
        &["count turtles", TURTLES, LINKS, DIRECTED, DRAW],
    ),
    (
        "load-labeled-dl",
        "make-labeled nw:save \"OUT/lab.dl\" clear-all random-seed 5 nw:load \"OUT/lab.dl\" turtles links",
        &["count turtles", TURTLES, LINKS, DIRECTED, DRAW],
    ),
    (
        "load-external-pajek",
        "clear-all random-seed 5 nw:load \"DATA/external.net\" turtles links",
        &["count turtles", TURTLES, LINKS, DIRECTED, DRAW],
    ),
    (
        "load-external-tgf",
        "clear-all random-seed 5 nw:load \"DATA/external.tgf\" turtles links",
        &["count turtles", TURTLES, LINKS, DIRECTED, DRAW],
    ),
    (
        "load-external-tlp",
        "clear-all random-seed 5 nw:load \"DATA/external.tlp\" turtles links",
        &["count turtles", TURTLES, LINKS, DIRECTED, DRAW],
    ),
    (
        "load-external-dot",
        "clear-all random-seed 5 nw:load \"DATA/external.dot\" turtles links",
        &["count turtles", TURTLES, LINKS, DIRECTED, DRAW],
    ),
    (
        "load-external-types-gexf",
        "clear-all random-seed 5 nw:load \"DATA/external-types.gexf\" turtles arrows",
        &["count turtles", TURTLES, LINKS, DIRECTED, DRAW],
    ),
    (
        "load-external-quoted-gdf",
        "clear-all random-seed 5 nw:load \"DATA/external-quoted.gdf\" turtles links",
        &["count turtles", TURTLES, LINKS, DIRECTED, DRAW],
    ),
    (
        "load-external-types-gml",
        "clear-all random-seed 5 nw:load \"DATA/external-types.gml\" turtles links",
        &["count turtles", TURTLES, LINKS, DIRECTED, DRAW],
    ),
    (
        "load-external-props-vna",
        "clear-all random-seed 5 nw:load \"DATA/external-props.vna\" turtles links",
        &["count turtles", TURTLES, LINKS, DIRECTED, DRAW],
    ),
    (
        "load-bad-gdf",
        "clear-all nw:load \"DATA/bad.gdf\" turtles links",
        &[],
    ),
    (
        "load-bad-pajek",
        "clear-all nw:load \"DATA/bad.net\" turtles links",
        &[],
    ),
    (
        "load-bad-tgf",
        "clear-all nw:load \"DATA/bad.tgf\" turtles links",
        &[],
    ),
    (
        "load-empty-id-gml",
        "clear-all nw:load \"DATA/external-empty-id.gml\" turtles links",
        &[],
    ),
    (
        "load-directedness-error",
        "clear-all random-seed 5 nw:load \"DATA/external-quoted.gdf\" turtles bonds",
        &[],
    ),
];

/// The files the cases write, compared byte for byte (a GEXF file's date of writing left out).
fn written(case: &str) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    match case {
        "save-matrix" => files.push("net.txt".into()),
        "save-matrix-directed" => files.push("directed.txt".into()),
        "save-graphml" => files.push("net.graphml".into()),
        "save-graphml-directed" => files.push("directed.graphml".into()),
        "save-by-name" | "save-labeled" | "save-no-links" | "save-nothing" => {
            let stem = match case {
                "save-by-name" => "byname",
                "save-labeled" => "labeled",
                "save-no-links" => "nolinks",
                _ => "nothing",
            };
            files.extend(FORMATS.iter().map(|f| format!("{stem}.{f}")));
            files.push(format!("{stem}.net"));
        }
        "save-dl-unique" => files.push("unique.dl".into()),
        "save-dl-one-twin" => files.push("one-twin.dl".into()),
        "save-dl-two-twins" => files.push("two-twins.dl".into()),
        "save-context" => files.extend(["context.gml".into(), "context.gdf".into()]),
        "save-weight-not-a-number" => files.push("heavy.gml".into()),
        "save-tsv" => files.push("byname.tsv".into()),
        _ => {
            for f in FORMATS {
                if case == format!("save-{f}") {
                    files.push(format!("net.{f}"));
                } else if case == format!("save-{f}-directed") {
                    files.push(format!("directed.{f}"));
                }
            }
        }
    }
    files
}

/// A written file as the answer keeps it: its text, a GEXF file's date of writing left out.
fn stored(path: &Path) -> Json {
    let Ok(bytes) = std::fs::read(path) else {
        return Json::Null;
    };
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if let Some(at) = text.find("lastmodifieddate=\"") {
        let start = at + "lastmodifieddate=\"".len();
        if let Some(len) = text[start..].find('"') {
            text.replace_range(start..start + len, "DATE");
        }
    }
    Json::String(text)
}

/// The folder of the files from other tools, with forward slashes for NetLogo code.
fn fixtures() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/nw")
        .display()
        .to_string()
        .replace('\\', "/")
}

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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/nw_files.json")
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error,
/// and the files it wrote.
fn answers(bridge: &Bridge, out: &Path) -> Json {
    let _ = std::fs::remove_dir_all(out);
    std::fs::create_dir_all(out).unwrap();
    let out_slashes = out.display().to_string().replace('\\', "/");
    let only = std::env::var("NW_CASES").ok();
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
        let commands = commands
            .replace("OUT", &out_slashes)
            .replace("DATA", &fixtures());
        let answer = match bridge.command_with_timeout(ws, &commands, Duration::from_secs(60)) {
            Err(e) => {
                let data = fixtures();
                json!({ "error": e
                    .to_string()
                    .replace(&out_slashes, "OUT")
                    .replace(&out.display().to_string(), "OUT")
                    .replace(&data, "DATA")
                    .replace(&data.replace('/', "\\"), "DATA") })
            }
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
        let files: serde_json::Map<String, Json> = written(name)
            .into_iter()
            .map(|f| {
                let content = stored(&out.join(&f));
                (f, content)
            })
            .collect();
        answers.insert((*name).into(), json!({ "answer": answer, "files": files }));
        let _ = bridge.dispose(ws);
    }
    Json::Object(answers)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/nw_files.json"]
fn record() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    let out = std::env::temp_dir().join(format!("logos-nw-netlogo-{}", std::process::id()));
    let mut recorded = answers(&bridge, &out);
    // Some cases recorded again (`NW_CASES`) go in with the others.
    if std::env::var_os("NW_CASES").is_some()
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
    let _ = std::fs::remove_dir_all(&out);
}

/// The cases whose answers differ from NetLogo's, with the reason; checked to still differ,
/// so a fix shows.
const KNOWN: &[(&str, &str)] = &[
    (
        "load-dl",
        "the graph library's exception: NetLogo reports it as an internal error (code 1099), which `carefully` doesn't catch; the native engine as a runtime error with the same message (code 1002)",
    ),
    ("load-labeled-gml", "as load-dl"),
    ("load-bad-gdf", "as load-dl"),
    ("load-bad-pajek", "as load-dl"),
    ("load-bad-tgf", "as load-dl"),
    ("load-empty-id-gml", "as load-dl"),
    (
        "load-not-a-link-breed",
        "NetLogo's compiler checks the kind of agentset an input takes; the native engine checks when the primitive runs, with the extension's message (P9)",
    ),
];

/// The answers with the paths in error messages written with forward slashes, as NetLogo on
/// Windows writes them with backslashes (Java's `File`) and the native engine as the system
/// does.
fn portable(mut answers: Json) -> Json {
    for (_, case) in answers.as_object_mut().into_iter().flatten() {
        if let Some(Json::String(e)) = case["answer"].get_mut("error") {
            *e = e.replace('\\', "/");
        }
    }
    answers
}

#[test]
fn nw_files_match_netlogo() {
    let want: Json = portable(
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap(),
    );
    let out = std::env::temp_dir().join(format!("logos-nw-native-{}", std::process::id()));
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = portable(answers(&bridge, &out));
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
        let (w, g) = (&want[name], &got[name]);
        for (file, content) in w["files"].as_object().into_iter().flatten() {
            if g["files"][file] != *content {
                differ.push(format!(
                    "{name}: {file}\n  NetLogo: {content}\n  native:  {}",
                    g["files"][file]
                ));
            }
        }
        match (w["answer"].as_array(), g["answer"].as_array()) {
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
            _ if w["answer"] != g["answer"] => differ.push(format!(
                "{name}\n  NetLogo: {}\n  native:  {}",
                w["answer"], g["answer"]
            )),
            _ => {}
        }
    }
    let _ = std::fs::remove_dir_all(&out);
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
