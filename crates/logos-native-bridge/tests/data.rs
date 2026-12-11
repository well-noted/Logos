//! The `table`, `array` and `csv` extensions on the native engine (`prims/data.rs`), against
//! NetLogo 7.0.4: each case is commands and reporters observed afterwards; NetLogo's answers
//! are in `tests/data/data.json` and the native engine's must be the same.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test data -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// A case: its name, the commands, and the reporters (the model's code is [`CODE`]).
type Case = (&'static str, &'static str, &'static [&'static str]);

const DRAW: &str = "random 2147483647";

/// Cases the native engine knowingly answers differently, and why: recorded, not compared.
const KNOWN: &[(&str, &str)] = &[(
    "table-from-json-null",
    "JSON's null: NetLogo keeps Java's null, which no NetLogo value is (it shows as <null>, and \
     table:to-json leaves a member that holds it out); the native engine reads it as nobody",
)];

const CODE: &str = "extensions [ table array csv ]
globals [ t u a ]
to make
  clear-all
  random-seed 5
  set t table:make
  table:put t \"turtle\" \"cute\"
  table:put t 1 [ 2 3 ]
  table:put t [ 1 \"a\" ] true
  table:put t \"turtle\" \"cuter\"
  set a array:from-list [ 10 20 30 ]
end";

pub const CASES: &[Case] = &[
    (
        "table",
        "make",
        &[
            "(word t)",
            "table:length t",
            "table:get t \"turtle\"",
            "table:get t [ 1 \"a\" ]",
            "table:get-or-default t \"x\" 7",
            "table:has-key? t 1",
            "table:has-key? t 2",
            "table:keys t",
            "table:values t",
            "table:to-list t",
            "t = t",
        ],
    ),
    (
        "table-change",
        "make set u t table:remove t \"turtle\" table:put u 4 5 table:put t 1.0 \"one\"",
        &["table:to-list t", "table:length u", "table:get t 1"],
    ),
    (
        "table-clear",
        "make table:clear t",
        &["table:length t", "(word t)"],
    ),
    (
        "table-from",
        "make",
        &[
            "table:to-list table:from-list [ [ \"a\" 1 ] [ \"b\" 2 ] [ \"a\" 3 ] ]",
            "table:to-list table:counts [ 1 2 1 \"x\" 1 2 ]",
            "table:to-list table:group-items range 10 [ n -> n mod 3 ]",
            "table:length table:make",
        ],
    ),
    (
        "table-group-agents",
        "make crt 20 [ set color one-of [ red green blue ] ]",
        &[
            "map [ p -> (list first p count last p) ] table:to-list table:group-agents turtles [ color ]",
            DRAW,
        ],
    ),
    (
        "table-equal",
        "make set u table:make table:put u \"a\" 1",
        &["u = table:from-list [ [ \"a\" 1 ] ]", "u = t", "(word u)"],
    ),
    // Reporters each run on a fresh copy of the generator, so the draws are checked
    // after commands.
    (
        "table-group-agents-draws",
        "make crt 20 [ set color one-of [ red green blue ] ] let g table:group-agents turtles [ color ]",
        &[DRAW],
    ),
    ("table-missing", "make let x table:get t \"leopard\"", &[]),
    (
        "table-bad-key",
        "make crt 1 table:put t one-of turtles 10",
        &[],
    ),
    (
        "table-to-json",
        "make let j table:make table:put j \"a\" 1 table:put j \"b\" 2.5 \
         table:put j \"c\" \"say \\\"hi\\\"\\n\\tok \\\\ end\" table:put j \"d\" [ 1 [ 2 true ] ] \
         table:put j \"e\" false table:put j \"f\" table:from-list [ [ \"g\" -3 ] ] set u j",
        &[
            "table:to-json u",
            "table:to-json table:make",
            "table:to-json table:from-list [ [ \"big\" 1e20 ] [ \"small\" 0.0001 ] [ \"neg\" -0.5 ] [ \"whole\" 3.0 ] ]",
            "table:to-json table:from-list [ [ 1 2 ] ]",
            "table:to-json table:from-list [ [ \"l\" [] ] [ \"t\" [ \"x\" \"y\" ] ] ]",
        ],
    ),
    (
        "table-to-json-nobody",
        "make",
        &["table:to-json table:from-list [ [ \"n\" nobody ] ]"],
    ),
    (
        "table-from-json",
        "make set u table:from-json \"{\\\"a\\\": 1, \\\"b\\\": [1, 2.5, \\\"x\\\", true], \
         \\\"c\\\": {\\\"d\\\": \\\"e\\\", \\\"f\\\": {}}, \\\"g\\\": 1e3, \\\"h\\\": -0.25, \
         \\\"i\\\": \\\"\\\\u00e9\\\\n\\\\\\\"q\\\\\\\"\\\", \\\"z\\\": false, \\\"y\\\": 7}\"",
        &[
            "table:to-list u",
            "table:keys u",
            "(word u)",
            "table:to-json u",
            "table:get table:get u \"c\" \"d\"",
        ],
    ),
    (
        "table-from-json-null",
        "make set u table:from-json \"{\\\"n\\\": null, \\\"l\\\": [1, null]}\"",
        &["table:to-list u", "(word u)", "table:to-json u"],
    ),
    (
        "table-from-json-array",
        "make set u table:from-json \"[1, 2]\"",
        &[],
    ),
    (
        "table-from-json-pairs",
        "make set u table:from-json \"[[\\\"a\\\", 1], [\\\"b\\\", 2]]\"",
        &["table:to-list u"],
    ),
    (
        "table-from-json-lenient",
        "make set u table:from-json \"{a: 1, 'b': 'two', c: [x, 2]}\"",
        &["table:to-list u"],
    ),
    (
        "table-from-json-unclosed",
        "make set u table:from-json \"{\\\"a\\\": 1\"",
        &[],
    ),
    (
        "table-from-json-no-value",
        "make set u table:from-json \"{\\\"a\\\": }\"",
        &[],
    ),
    (
        "table-from-json-duplicate",
        "make set u table:from-json \"{\\\"a\\\": 1, \\\"a\\\": 2}\"",
        &["table:to-list u"],
    ),
    (
        "table-from-json-number-key",
        "make set u table:from-json \"{\\\"1\\\": 2}\"",
        &["table:keys u"],
    ),
    (
        "table-to-json-html",
        "make",
        &[
            "table:to-json table:from-list [ [ \"h\" \"<a & b='c'> = d\" ] ]",
            "table:to-json table:from-list [ [ \"<k>\" 1 ] ]",
        ],
    ),
    (
        "table-from-json-file",
        "make set u table:from-json-file \"FILES/table.json\"",
        &["table:to-list u"],
    ),
    (
        "table-from-json-missing-file",
        "make set u table:from-json-file \"FILES/no-such-table.json\"",
        &[],
    ),
    (
        "array",
        "make array:set a 1 \"twenty\"",
        &[
            "(word a)",
            "array:length a",
            "array:item a 0",
            "array:item a 1",
            "array:to-list a",
            "array:to-list array:from-list []",
        ],
    ),
    ("array-bad-index", "make let x array:item a 3", &[]),
    (
        "csv",
        "make",
        &[
            "csv:from-row \"a,1,true,2.5,\"",
            "csv:from-row \"x;y z;-3\" \";\"",
            "csv:from-row \"\\\"quoted, text\\\",\\\"say \\\"\\\"hi\\\"\\\"\\\"\"",
            "csv:to-row [ \"a\" 1 true 2.5 \"b,c\" \"say \\\"hi\\\"\" [ 1 2 ] ]",
            "(csv:to-row [ \"a\" 1 ] \";\")",
            "csv:from-string \"a,b\\n1,2\\n\"",
            "csv:to-string [ [ \"a\" \"b\" ] [ 1 2 ] ]",
            "csv:from-row \" 1 , x \"",
            "csv:from-row \"1e3,0x10,TRUE\"",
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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/data.json")
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error.
fn answers(bridge: &Bridge) -> Json {
    // FILES in a case is the folder of the files it reads; an error names it FILES too, with
    // either separator.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/data-files")
        .display()
        .to_string();
    let (back, forward) = (dir.replace('/', "\\"), dir.replace('\\', "/"));
    let mut out = serde_json::Map::new();
    for (name, commands, reporters) in CASES {
        let ws = bridge.open_string(&model()).expect("open").workspace;
        let commands = commands.replace("FILES", &forward);
        let answer = match bridge.command_with_timeout(ws, &commands, Duration::from_secs(60)) {
            Err(e) => {
                let message = e
                    .to_string()
                    .replace(&back, "FILES")
                    .replace(&forward, "FILES");
                json!({ "error": message })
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
        out.insert((*name).into(), answer);
        let _ = bridge.dispose(ws);
    }
    Json::Object(out)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/data.json"]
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
fn data_extensions_match_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let mut differ = Vec::new();
    for (name, _, reporters) in CASES {
        if got[name] == want[name] || KNOWN.iter().any(|(k, _)| k == name) {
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
