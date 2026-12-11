//! The `profiler` extension on the native engine, against NetLogo 7.0.4 with its bundled
//! extension: the calls each procedure gets, while the profiler runs and not otherwise, its
//! `profiler:data` and `profiler:report`. The times differ from run to run, so a time is
//! compared only as a number (and inclusive as no less than exclusive), and the report with its
//! times written as `T` and the lines of each part in order. NetLogo's answers are in
//! `tests/data/profiler.json`.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test profiler -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

const CODE: &str = r#"extensions [ profiler ]
globals [ g ]

to setup
  clear-all
  set g 0
end

to go
  repeat 3 [ step ]
  set g g + double 1
end

to step
  set g g + 1
  helper
end

to helper
  set g g + 0
end

to-report double [ x ]
  report x * 2
end

to recurse [ n ]
  if n > 0 [ recurse n - 1 ]
end

to run-it
  run "step"
  run [ -> helper ]
end

to fail
  error "boom"
end

to start-inside
  profiler:start
  step
end
"#;

/// The reporters every case observes: each procedure's calls, the names and calls of
/// `profiler:data`, its length, and the times as numbers.
const OBSERVED: &[&str] = &[
    "map [ p -> profiler:calls p ] [ \"setup\" \"go\" \"step\" \"helper\" \"double\" \"recurse\" \"run-it\" \"fail\" \"start-inside\" \"nothing\" \"Go\" ]",
    "map first profiler:data",
    "map [ r -> item 1 r ] profiler:data",
    "length profiler:data",
    "map [ p -> is-number? profiler:inclusive-time p ] [ \"go\" \"nothing\" ]",
    "map [ p -> profiler:inclusive-time p >= profiler:exclusive-time p ] [ \"go\" \"step\" \"recurse\" ]",
    "map [ p -> (list profiler:inclusive-time p profiler:exclusive-time p) ] [ \"nothing\" ]",
    "map [ r -> map is-number? but-first r ] but-first profiler:data",
    "profiler:report",
];

/// A case: its name and the commands; then [`OBSERVED`].
const CASES: &[(&str, &str)] = &[
    ("not-started", "setup go"),
    (
        "calls",
        "profiler:reset profiler:start setup go go profiler:stop",
    ),
    (
        "recursion",
        "profiler:reset profiler:start recurse 5 profiler:stop",
    ),
    ("stop", "profiler:reset profiler:start go profiler:stop go"),
    (
        "reset",
        "profiler:reset profiler:start go profiler:reset go",
    ),
    (
        "run",
        "profiler:reset profiler:start run-it run \"step\" profiler:stop",
    ),
    (
        "error",
        "profiler:reset profiler:start carefully [ fail ] [ ] go profiler:stop",
    ),
    (
        "start-inside",
        "profiler:reset start-inside go profiler:stop",
    ),
    (
        "start-twice",
        "profiler:reset profiler:start go profiler:start go profiler:stop",
    ),
    ("still-running", "profiler:reset profiler:start go"),
];

/// The report with line breaks as `\n`, each row's name and calls in their columns and its
/// three times (which differ from run to run, and so in width) as `T`, and the rows of each
/// part in order: rows of equal times come in Java's order of objects in NetLogo.
fn report_shape(report: &str) -> String {
    let report = report.replace("\r\n", "\n");
    let mut out = Vec::new();
    let mut part: Vec<String> = Vec::new();
    for line in report.lines() {
        let row = !line.is_empty()
            && !line.starts_with("BEGIN")
            && !line.starts_with("END")
            && !line.starts_with("Sorted")
            && !line.starts_with("Name");
        if row {
            let (name, rest) = line.split_at(line.len().min(30));
            let fields: Vec<&str> = rest.split_whitespace().collect();
            part.push(format!(
                "{name}{:>10} {}",
                fields.first().copied().unwrap_or(""),
                vec!["T"; fields.len().saturating_sub(1)].join(" ")
            ));
        } else {
            part.sort();
            out.append(&mut part);
            out.push(line.to_owned());
        }
    }
    part.sort();
    out.append(&mut part);
    out.join("\n")
}

/// An answer as compared: the report's shape in place of the report.
fn portable(answer: Json) -> Json {
    match answer {
        Json::Array(mut values) => {
            if let Some(last) = values.last_mut()
                && let Some(text) = last.get("ok").and_then(Json::as_str)
            {
                *last = json!({ "ok": report_shape(text) });
            }
            Json::Array(values)
        }
        other => other,
    }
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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/profiler.json")
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error.
fn answers(bridge: &Bridge) -> Json {
    let mut answers = serde_json::Map::new();
    for (name, commands) in CASES {
        let opened = bridge.open_string(&model()).expect("open");
        assert!(
            opened.compiled,
            "the model doesn't compile: {:?}",
            opened.errors
        );
        let ws = opened.workspace;
        let answer = match bridge.command_with_timeout(ws, commands, Duration::from_secs(120)) {
            Err(e) => json!({ "error": e.to_string() }),
            Ok(()) => {
                let observed = bridge
                    .call(
                        "workspace.observe",
                        json!({ "workspace": ws, "reporters": OBSERVED }),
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
        answers.insert((*name).into(), portable(answer));
        let _ = bridge.dispose(ws);
    }
    Json::Object(answers)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/profiler.json"]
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
fn profiler_matches_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let mut differ = Vec::new();
    for (name, _) in CASES {
        if got[name] == want[name] {
            continue;
        }
        match (want[name].as_array(), got[name].as_array()) {
            (Some(w), Some(g)) => {
                for (i, r) in OBSERVED.iter().enumerate() {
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
