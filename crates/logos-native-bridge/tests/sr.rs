//! The `sr` (Simple R) extension on the native engine, against NetLogo 7.0.4 with its bundled
//! extension: R's values as NetLogo gets them, NetLogo's values (agents too) as R gets them, the
//! extension's lists and data frames, R's errors and warnings, and R's state from one call to
//! the next. NetLogo's answers are in `tests/data/sr.json`, recorded with R 4.6.1.
//!
//! The cases need R: `LOGOS_TEST_R` names `Rscript` or its folder, else `Rscript` on the path,
//! else (on Windows) the newest R in `C:\Program Files\R`; its folder goes first on the path
//! of this process, where both NetLogo and the native engine look for `Rscript`. Without R the
//! comparison says so and checks nothing.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test sr -- --ignored record`; `SR_CASES` (names
//! separated by commas) records only those cases. NetLogo's first `sr:setup` installs the
//! `rjson` package it converts values with, from CRAN, in NetLogo's own folder for the user.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

const CODE: &str = r#"extensions [ sr table ]
breed [ goats goat ]
undirected-link-breed [ friendships friendship ]
goats-own [ energy agent-var agentset-var ]
patches-own [ heat ]
links-own [ strength ]
globals [ g ]

; A fresh world and a fresh R.
to start
  clear-all
  random-seed 0
  sr:setup
end
"#;

/// A case: its name, the commands, and the reporters.
type Case = (&'static str, &'static str, &'static [&'static str]);

const CASES: &[Case] = &[
    // First, while no R has been started in this NetLogo.
    ("not-started", "clear-all sr:run \"x <- 1\"", &[]),
    (
        "from-r",
        "start",
        &[
            "sr:runresult \"1:3\"",
            "sr:runresult \"5\"",
            "sr:runresult \"2.5\"",
            "sr:runresult \"'hi'\"",
            "sr:runresult \"TRUE\"",
            "sr:runresult \"c(TRUE, FALSE)\"",
            "sr:runresult \"NULL\"",
            "sr:runresult \"list(TRUE, 1, 'two')\"",
            "sr:runresult \"list(a = 1, b = 'x')\"",
            "sr:runresult \"c(a = 1, b = 2)\"",
            "sr:runresult \"list(1, list(2, 3))\"",
            "sr:runresult \"list()\"",
            "sr:runresult \"character(0)\"",
            "sr:runresult \"numeric(0)\"",
            "sr:runresult \"5L\"",
            "sr:runresult \"factor(c('a', 'b', 'a'))\"",
            "sr:runresult \"matrix(1:6, nrow = 2)\"",
            "sr:runresult \"data.frame(x = 1:2, y = c('a', 'b'))\"",
            "sr:runresult \"head(iris, 2)\"",
            "sr:runresult \"'a\\\"b'\"",
            "sr:runresult \"'line\\nbreak\\ttab'\"",
        ],
    ),
    (
        "from-r-numbers",
        "start",
        &[
            "sr:runresult \"pi\"",
            "sr:runresult \"1 / 3\"",
            "sr:runresult \"2 / 3\"",
            "sr:runresult \"0.1 + 0.2\"",
            "sr:runresult \"1e20\"",
            "sr:runresult \"1e-20\"",
            "sr:runresult \"123456789.123\"",
            "sr:runresult \"2^53 + 1\"",
            "sr:runresult \"1e15\"",
            "sr:runresult \"1e16\"",
            "sr:runresult \"100000\"",
            "sr:runresult \"-0.5\"",
            "sr:runresult \".Machine$double.xmax\"",
        ],
    ),
    (
        "from-r-special-values",
        "start",
        &[
            "sr:runresult \"NA\"",
            "sr:runresult \"c(1, NA, 3)\"",
            "sr:runresult \"NaN\"",
            "sr:runresult \"Inf\"",
            "sr:runresult \"-Inf\"",
            "sr:runresult \"c(1, Inf, -Inf, NaN)\"",
            "sr:runresult \"NA_character_\"",
            "sr:runresult \"c('a', NA)\"",
            "sr:runresult \"list(a = NULL, b = 1)\"",
        ],
    ),
    (
        "from-r-other-types",
        "start",
        &[
            "sr:runresult \"complex(real = 1, imaginary = 2)\"",
            "sr:runresult \"function(x) x\"",
            "sr:runresult \"quote(x + 1)\"",
            "sr:runresult \"as.Date('2024-01-02')\"",
            "sr:runresult \"list(1, 'a', list(b = 2))\"",
            "sr:runresult \"array(1:8, c(2, 2, 2))\"",
        ],
    ),
    (
        "to-r",
        "start sr:set \"num\" 1 sr:set \"f\" 2.5 sr:set \"s\" \"hi\" sr:set \"b\" true sr:set \"nums\" [1 2 3] sr:set \"strs\" [\"a\" \"b\"] sr:set \"bools\" [true false] sr:set \"mixed\" [1 \"a\" true] sr:set \"nested\" [[1 2] [3 4]] sr:set \"empty\" [] sr:set \"big\" 1e20 sr:set \"neg\" -0",
        &[
            "sr:runresult \"num\"",
            "sr:runresult \"class(num)\"",
            "sr:runresult \"f\"",
            "sr:runresult \"s\"",
            "sr:runresult \"b\"",
            "sr:runresult \"class(nums)\"",
            "sr:runresult \"nums\"",
            "sr:runresult \"class(strs)\"",
            "sr:runresult \"class(bools)\"",
            "sr:runresult \"class(mixed)\"",
            "sr:runresult \"mixed\"",
            "sr:runresult \"class(nested)\"",
            "sr:runresult \"nested\"",
            "sr:runresult \"class(empty)\"",
            "sr:runresult \"length(empty)\"",
            "sr:runresult \"big\"",
            "sr:runresult \"neg\"",
            "sr:runresult \"sprintf('%.17g', big)\"",
        ],
    ),
    (
        "to-r-text",
        "start sr:set \"q\" \"a \\\"quoted\\\" \\\\ back\\nline\\ttab\"",
        &["sr:runresult \"q\"", "sr:runresult \"nchar(q)\""],
    ),
    (
        "to-r-text-beyond-ascii",
        "start sr:set \"u\" \"😃é\"",
        &["sr:runresult \"u\"", "sr:runresult \"nchar(u)\""],
    ),
    (
        "from-r-text-beyond-ascii",
        "start",
        &[
            "sr:runresult \"'héllo 😃'\"",
            "sr:runresult \"nchar('héllo 😃')\"",
        ],
    ),
    (
        "set-nobody",
        "start sr:set \"x\" nobody",
        &["sr:runresult \"x\""],
    ),
    (
        "set-nobody-in-list",
        "start sr:set \"x\" (list 1 nobody 2)",
        &["sr:runresult \"x\"", "sr:runresult \"length(x)\""],
    ),
    (
        "set-turtle",
        "start create-goats 2 [ set color 75 set heading 0 ] ask goat 0 [ set energy 42 set xcor 5 ] ask goat 1 [ set energy -42 set xcor -5 ] sr:set \"goatZero\" goat 0 sr:set \"goats_list\" goats sr:run \"goats_frame <- as.data.frame(do.call(rbind, goats_list))\"",
        &[
            "sr:runresult \"goatZero\"",
            "sr:runresult \"class(goatZero)\"",
            "sr:runresult \"goats_list\"",
            "sr:runresult \"goats_frame\"",
        ],
    ),
    (
        "set-agent-variables",
        "start create-goats 2 [ set heading 0 ] ask goat 0 [ set agent-var goat 1 set agentset-var goats set energy nobody ] sr:set \"g\" goat 0",
        &["sr:runresult \"g\""],
    ),
    (
        "set-patch-and-link",
        "start create-turtles 2 [ set heading 0 ] ask turtle 0 [ create-link-with turtle 1 [ set strength 2 ] ] ask patch 1 2 [ set pcolor red set heat 3.5 ] sr:set \"p\" patch 1 2 sr:set \"k\" link 0 1",
        &["sr:runresult \"p\"", "sr:runresult \"k\""],
    ),
    (
        "set-list",
        "start sr:set-list \"a\" 10 sr:set \"c1\" sr:runresult \"class(a)\" (sr:set-list \"b\" 10 20 30) (sr:set-list \"c\" 1 \"x\" true)",
        &[
            "sr:runresult \"a\"",
            "sr:runresult \"c1\"",
            "sr:runresult \"b\"",
            "sr:runresult \"class(b)\"",
            "sr:runresult \"c\"",
            "sr:runresult \"class(c)\"",
        ],
    ),
    (
        "set-named-list",
        "start sr:set-named-list \"a\" \"x\" 10 (sr:set-named-list \"b\" \"x\" 10 \"y\" 20 \"z\" 30) (sr:set-named-list \"c\" \"x\" 1 \"y\" \"two\")",
        &[
            "sr:runresult \"a\"",
            "sr:runresult \"class(a)\"",
            "sr:runresult \"b\"",
            "sr:runresult \"class(b)\"",
            "sr:runresult \"c\"",
            "sr:runresult \"class(c)\"",
        ],
    ),
    (
        "set-named-list-odd",
        "start (sr:set-named-list \"a\" \"x\" 10 \"y\")",
        &[],
    ),
    (
        "set-data-frame",
        "start sr:set-data-frame \"a\" \"x\" 10 (sr:set-data-frame \"b\" \"x\" [10 20 30] \"y\" [\"f\" \"g\" \"h\"] \"z\" [true false true])",
        &[
            "sr:runresult \"a\"",
            "sr:runresult \"class(a)\"",
            "sr:runresult \"b\"",
            "sr:runresult \"class(b)\"",
            "sr:runresult \"nrow(b)\"",
        ],
    ),
    (
        "set-agent",
        "start create-turtles 1 [ set color red set heading 90 set label \"a\" ] create-turtles 1 [ set color blue set heading 180 set label \"b\" ] sr:set-agent \"a\" turtle 0 \"color\" (sr:set-agent \"b\" turtle 0 \"color\" \"heading\" \"label\") sr:set-agent \"c\" turtles \"color\" (sr:set-agent \"d\" turtles \"color\" \"heading\" \"label\")",
        &[
            "sr:runresult \"a\"",
            "sr:runresult \"class(a)\"",
            "sr:runresult \"b\"",
            "sr:runresult \"class(b)\"",
            "sr:runresult \"c\"",
            "sr:runresult \"class(c)\"",
            "sr:runresult \"d\"",
        ],
    ),
    (
        "set-agent-data-frame",
        "start create-turtles 1 [ set color red set heading 90 set label \"a\" ] create-turtles 1 [ set color blue set heading 180 set label \"b\" ] sr:set-agent-data-frame \"a\" turtle 0 \"color\" (sr:set-agent-data-frame \"b\" turtles \"color\" \"heading\" \"label\" \"hidden?\")",
        &[
            "sr:runresult \"a\"",
            "sr:runresult \"class(a)\"",
            "sr:runresult \"b\"",
            "sr:runresult \"class(b)\"",
            "sr:runresult \"colnames(b)\"",
        ],
    ),
    (
        "r-errors",
        "start",
        &[
            "sr:runresult \"undefined_name\"",
            "sr:runresult \"strsplit(123456789, '2')\"",
            "sr:runresult \"1 +\"",
            "sr:runresult \"stop('in a reporter')\"",
        ],
    ),
    ("run-error", "start sr:run \"stop('hi')\"", &[]),
    (
        "warnings",
        "start sr:run \"x <- as.numeric('a')\"",
        &[
            "sr:runresult \"mean('boom')\"",
            "sr:runresult \"1:3\"",
            "sr:runresult \"exists('x')\"",
        ],
    ),
    (
        "multiline",
        "start (sr:run \"x <- 0\" \"for (i in 1:10) {\" \"  x <- x + i\" \"}\")",
        &["sr:runresult \"x\""],
    ),
    (
        "state",
        "start sr:run \"a <- 5\" sr:set \"b\" 10",
        &["sr:runresult \"a + b\"", "sr:runresult \"exists('a')\""],
    ),
    (
        "setup-again",
        "start sr:run \"a <- 5\" sr:setup",
        &["sr:runresult \"exists('a')\""],
    ),
    (
        "headless-commands",
        "start sr:set-plot-device sr:show-console",
        &["sr:runresult \"1:3\""],
    ),
    (
        "print",
        "start sr:run \"print(1:3)\" sr:run \"cat('no line break')\" sr:run \"message('to stderr')\"",
        &["sr:runresult \"1\""],
    ),
    ("exit", "start sr:run \"quit()\"", &[]),
];

/// The folder of the `Rscript` the cases run: empty when it is on the path already.
fn r_folder() -> Option<PathBuf> {
    if let Some(r) = std::env::var_os("LOGOS_TEST_R") {
        let r = PathBuf::from(r);
        return Some(if r.is_dir() {
            r
        } else {
            r.parent()?.to_path_buf()
        });
    }
    let on_path = Command::new("Rscript")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if on_path {
        return Some(PathBuf::new());
    }
    if cfg!(windows) {
        let mut found: Vec<PathBuf> = std::fs::read_dir("C:\\Program Files\\R")
            .ok()?
            .flatten()
            .map(|e| e.path().join("bin"))
            .filter(|bin| bin.join("Rscript.exe").is_file())
            .collect();
        found.sort();
        return found.pop();
    }
    None
}

/// Puts the R the cases run first on this process's path, once; false when there is no R.
fn with_r() -> bool {
    static PATH: Once = Once::new();
    let Some(folder) = r_folder() else {
        return false;
    };
    PATH.call_once(|| {
        if folder.as_os_str().is_empty() {
            return;
        }
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut paths = vec![folder];
        paths.extend(std::env::split_paths(&path));
        let joined = std::env::join_paths(paths).expect("a path");
        // SAFETY: set once, before this test starts NetLogo or the native engine, and no
        // other thread reads the environment meanwhile.
        unsafe { std::env::set_var("PATH", joined) };
    });
    true
}

/// The answers with the user's home folder written as `HOME` and line breaks as `\n`.
fn portable(answer: Json) -> Json {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .unwrap_or_default();
    match answer {
        Json::String(s) => {
            let mut s = s.replace("\r\n", "\n");
            if !home.is_empty() {
                s = s.replace(&home, "HOME");
            }
            Json::String(s)
        }
        Json::Array(items) => Json::Array(items.into_iter().map(portable).collect()),
        Json::Object(map) => Json::Object(map.into_iter().map(|(k, v)| (k, portable(v))).collect()),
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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/sr.json")
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error.
fn answers(bridge: &Bridge) -> Json {
    let only = std::env::var("SR_CASES").ok();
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
        let answer = match bridge.command_with_timeout(ws, commands, Duration::from_secs(300)) {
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
        answers.insert((*name).into(), portable(answer));
        let _ = bridge.dispose(ws);
    }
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

#[test]
#[ignore = "needs NetLogo 7.0.4, the bridge jar and R; writes tests/data/sr.json"]
fn record() {
    assert!(with_r(), "R");
    let bridge = netlogo();
    let mut recorded = answers(&bridge);
    if std::env::var_os("SR_CASES").is_some()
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
}

/// `sr:r-home` answers from the machine's own R, so it isn't recorded: this asks NetLogo and
/// the native engine on this machine and compares.
#[test]
#[ignore = "needs NetLogo 7.0.4, the bridge jar and R"]
fn finds_r_as_netlogo_does() {
    assert!(with_r(), "R");
    let ask = |bridge: &Bridge| {
        let opened = bridge.open_string(&model()).expect("open");
        bridge
            .command_with_timeout(opened.workspace, "sr:setup", Duration::from_secs(300))
            .expect("sr:setup");
        let observed = bridge
            .call(
                "workspace.observe",
                json!({ "workspace": opened.workspace, "reporters": ["sr:r-home"] }),
                Duration::from_secs(120),
            )
            .expect("observe");
        let _ = bridge.dispose(opened.workspace);
        observed["values"].clone()
    };
    let netlogo = netlogo();
    let want = ask(&netlogo);
    let _ = netlogo.shutdown();
    let native = logos_native_bridge::start().expect("the native bridge");
    let got = ask(&native);
    println!("NetLogo: {want}\nnative:  {got}");
    assert_eq!(got, want);
}

/// The cases whose answers differ from NetLogo's, with the reason; checked to still differ,
/// so a fix shows.
const KNOWN: &[(&str, &str)] = &[(
    "exit",
    "an R that quits: NetLogo waits for an answer that never comes (the recording gave up after 300 seconds); the native engine says R ended, as it does for any request after",
)];

#[test]
fn sr_matches_netlogo() {
    if !with_r() {
        eprintln!("no R to run the sr cases with: nothing checked");
        return;
    }
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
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
