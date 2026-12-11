//! The `py` extension on the native engine, against NetLogo 7.0.4 with its bundled Python
//! extension: Python's values as NetLogo gets them, NetLogo's values (agents too) as Python
//! gets them, Python's errors and the extension's, and Python's state from one call to the
//! next. NetLogo's answers are in `tests/data/py.json`, recorded with Python 3.12.
//!
//! The cases need Python 3: `LOGOS_TEST_PYTHON` names one, else `python3` or `python` on the
//! path; without one the comparison says so and checks nothing.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test py -- --ignored record`; `PY_CASES` (names
//! separated by commas) records only those cases.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

mod recorded_on_windows;

const CODE: &str = r#"extensions [ py table ]
breed [ goats goat ]
undirected-link-breed [ friendships friendship ]
goats-own [ energy agent-var agentset-var ]
patches-own [ heat ]
links-own [ strength ]
globals [ g ]

; A fresh world and a fresh Python.
to start
  clear-all
  random-seed 0
  py:setup PYTHON
end
"#;

/// A case: its name, the commands, and the reporters.
type Case = (&'static str, &'static str, &'static [&'static str]);

const CASES: &[Case] = &[
    // First, while no Python has been started in this NetLogo.
    ("not-started", "clear-all py:run \"x = 1\"", &[]),
    (
        "from-python",
        "start",
        &[
            "py:runresult \"1\"",
            "py:runresult \"1.5\"",
            "py:runresult \"'hi'\"",
            "py:runresult \"True\"",
            "py:runresult \"False\"",
            "py:runresult \"None\"",
            "py:runresult \"[1, 'hi', [2, 'bye']]\"",
            "py:runresult \"(1, (2, 3))\"",
            "py:runresult \"{'a': 1, 'b': [2, 3]}\"",
            "py:runresult \"{1: 'x', 2.5: 'y', True: 'z', None: 'w'}\"",
            "py:runresult \"{'1': 'a', 1: 'b'}\"",
            "py:runresult \"{1, 1}\"",
            "py:runresult \"range(4)\"",
            "py:runresult \"b'ab'\"",
            "py:runresult \"{}\"",
            "py:runresult \"[]\"",
            "py:runresult \"''\"",
            "py:runresult \"'a\\nb\\t\\\"c\\\"'\"",
            "py:runresult \"True + 1\"",
        ],
    ),
    (
        "from-python-text-beyond-ascii",
        "start",
        &["py:runresult \"'😃é'\""],
    ),
    (
        "from-python-numbers",
        "start",
        &[
            "py:runresult \"10 ** 20\"",
            "py:runresult \"2 ** 53 + 1\"",
            "py:runresult \"-0.0\"",
            "py:runresult \"0.1 + 0.2\"",
            "py:runresult \"1e-7\"",
            "py:runresult \"123456789.123\"",
            "py:runresult \"1e300 * 1e8\"",
            "py:runresult \"float('nan')\"",
            "py:runresult \"float('inf')\"",
            "py:runresult \"-float('inf')\"",
            "py:runresult \"10 ** 400\"",
            "py:runresult \"[1, [2, float('nan')], float('inf')]\"",
            "py:runresult \"{'a': float('inf'), 'b': float('nan')}\"",
        ],
    ),
    (
        "from-python-other-types",
        "start py:run \"c = []\" py:run \"c.append(c)\"",
        &[
            "py:runresult \"__import__('fractions').Fraction(1, 4)\"",
            "py:runresult \"__import__('decimal').Decimal('2.5')\"",
            "py:runresult \"__import__('collections').OrderedDict([('b', 1), ('a', 2)])\"",
            "py:runresult \"__import__('collections').Counter('aab')\"",
            "py:runresult \"__import__('array').array('d', [1.5, 2])\"",
            "py:runresult \"{'k': {3}}\"",
            "py:runresult \"iter([1])\"",
            "py:runresult \"object()\"",
            "py:runresult \"complex(1, 2)\"",
            "py:runresult \"{(1, 2): 3}\"",
            "py:runresult \"c\"",
        ],
    ),
    (
        "to-python",
        "start py:set \"num\" 1 py:set \"f\" 2.5 py:set \"s\" \"hi\" py:set \"l\" [1 \"hi\" [2 \"bye\"]] py:set \"b\" true py:set \"e\" [] py:set \"nums\" (list 1e15 1e16 1e17 1e18 1e20 (2 ^ 53) (2 ^ 53 + 1) 0.1 -0 -3 1e-5 1.5e-7 123456789.25)",
        &[
            "py:runresult \"[num, f, s, l, b, e]\"",
            "py:runresult \"[type(v).__name__ for v in [num, f, s, l, b, e]]\"",
            "py:runresult \"[repr(v) for v in nums]\"",
            "py:runresult \"nums\"",
        ],
    ),
    (
        "to-python-text",
        "start py:set \"q\" \"a \\\"quoted\\\" \\\\ back\\nline\\ttab\"",
        &["py:runresult \"q\"", "py:runresult \"len(q)\""],
    ),
    (
        "to-python-text-beyond-ascii",
        "start py:set \"u\" \"😃é\"",
        &["py:runresult \"[len(u), u]\""],
    ),
    ("set-nobody", "start py:set \"x\" nobody", &[]),
    (
        "set-nobody-in-list",
        "start py:set \"x\" (list 1 nobody 2)",
        &["py:runresult \"x\"", "py:runresult \"len(x)\""],
    ),
    (
        "set-extension-value",
        "start py:set \"x\" (list 1 table:make)",
        &[],
    ),
    (
        "set-turtle",
        "start create-goats 1 [ set heading 0 set color 75 ] ask goat 0 [ set energy 42 ] py:set \"goat\" goat 0",
        &["py:runresult \"goat\"", "py:runresult \"str(goat)\""],
    ),
    (
        "set-agent-variables",
        "start create-goats 2 [ set heading 0 set color 75 ] ask goat 0 [ set agent-var goat 1 set agentset-var goats ] py:set \"goat\" goat 0",
        &["py:runresult \"goat\""],
    ),
    (
        "set-agent-nobody-variable",
        "start create-goats 1 [ set heading 0 set energy nobody set label \"x\" ] py:set \"g\" goat 0",
        &["py:runresult \"g\""],
    ),
    (
        "set-agent-list-variable",
        "start create-turtles 2 [ set heading 0 ] create-goats 1 [ set heading 0 set agentset-var (list turtle 1 patch 0 0) ] py:set \"g\" goat 2",
        &["py:runresult \"g\""],
    ),
    (
        "set-agent-unnamed-agentset-variable",
        "start create-goats 2 [ set heading 0 ] ask goat 0 [ set agent-var goats with [ who > 0 ] ] py:set \"g\" goat 0",
        &[],
    ),
    (
        "set-plain-turtle",
        "start create-turtles 1 [ set heading 90 set xcor 1.5 set hidden? true set pen-size 2.5 ] py:set \"t\" turtle 0",
        &["py:runresult \"t\""],
    ),
    (
        "set-patch",
        "start ask patch 1 2 [ set pcolor red set heat 3.5 set plabel \"p\" ] py:set \"p\" patch 1 2",
        &["py:runresult \"p\""],
    ),
    (
        "set-link",
        "start create-turtles 2 ask turtle 0 [ create-link-with turtle 1 [ set strength 2 ] ] py:set \"k\" link 0 1",
        &["py:runresult \"k\""],
    ),
    (
        "set-breed-link",
        "start create-turtles 2 ask turtle 0 [ create-friendship-with turtle 1 ] py:set \"k\" one-of friendships",
        &["py:runresult \"k\""],
    ),
    (
        "set-agentsets",
        "start create-turtles 3 [ set heading 0 ] py:set \"ts\" (turtle-set turtle 2 turtle 0 turtle 1) py:set \"ps\" patches with [ pxcor = 0 and abs pycor < 2 ] py:set \"none\" no-turtles py:set \"inlist\" (list turtle 2)",
        &[
            "py:runresult \"[t['WHO'] for t in ts]\"",
            "py:runresult \"[[p['PXCOR'], p['PYCOR']] for p in ps]\"",
            "py:runresult \"none\"",
            "py:runresult \"inlist\"",
        ],
    ),
    (
        "set-dead-agent",
        "start create-goats 2 [ set heading 0 ] ask goat 0 [ set agent-var goat 1 ] ask goat 1 [ die ] py:set \"g\" goat 0",
        &["py:runresult \"g\""],
    ),
    (
        "set-dead-turtle",
        "start create-turtles 2 [ set heading 0 ] create-goats 1 [ set heading 0 ] ask goat 2 [ set agent-var turtle 1 ] ask turtle 1 [ die ] py:set \"g\" goat 2",
        &["py:runresult \"g\""],
    ),
    // Lists of every length and depth, with empty lists and repeated values, both ways
    // (recorded on Linux with Python 3.14; the shapes don't depend on either).
    (
        "lists-from-python",
        "start",
        &[
            "py:runresult \"[[], [[1, 1], [1, 2]]]\"",
            "py:runresult \"[[], [1, 1, 2, 2, 2], [3, 3, 3]]\"",
            "py:runresult \"[1, 1, 2]\"",
            "py:runresult \"[[], [[x, y] for x in range(-4, 5) for y in range(-4, 5)]]\"",
            "py:runresult \"[[], [x for x in range(-4, 5) for y in range(-4, 5)], [y for x in range(-4, 5) for y in range(-4, 5)]]\"",
            "py:runresult \"[[x, z] for x in range(-8, 9) for z in range(-8, 9)]\"",
            "py:runresult \"[[], []]\"",
            "py:runresult \"[[]]\"",
            "py:runresult \"[(1, 1), (1, 1), ()]\"",
            "py:runresult \"['a', 'a', '']\"",
            "py:runresult \"[1.5, 1.5, 0.0, -0.0]\"",
            "py:runresult \"[True, True, False, None, None]\"",
            "py:runresult \"[2 ** 53, 2 ** 53, 2 ** 64]\"",
        ],
    ),
    (
        "lists-round-trip",
        "start py:set \"v\" [[] [1 1 2] [[1 1] [1 1]] [\"a\" \"a\"] [true true]]",
        &["py:runresult \"v\"", "py:runresult \"repr(v)\""],
    ),
    (
        "python-errors",
        "start",
        &[
            "py:runresult \"1 / 0\"",
            "py:runresult \"undefined_name\"",
            "py:runresult \"{}['k']\"",
            "py:runresult \"x = 1\"",
            "py:runresult \"int('z')\"",
            "py:runresult \"[][1]\"",
        ],
    ),
    ("run-error", "start py:run \"raise Exception('hi')\"", &[]),
    (
        "run-error-text",
        "start py:run \"raise ValueError('héllo 😃')\"",
        &[],
    ),
    ("run-error-empty", "start py:run \"raise Exception()\"", &[]),
    ("run-syntax-error", "start py:run \"x = = 1\"", &[]),
    (
        "multiline",
        "start (py:run \"x = 0\" \"for i in range(11):\" \"    x += i\" \"x += 45\")",
        &["py:runresult \"x\"", "py:runresult \"(1 +\\n 2)\""],
    ),
    (
        "comprehension",
        "start (py:run \"x = 2\" \"y = [i ** x for i in range(5)]\")",
        &["py:runresult \"y\""],
    ),
    (
        "state",
        "start py:run \"z = 5\" py:set \"my var\" 3",
        &[
            "py:runresult \"z * 2\"",
            "py:runresult \"sorted(globals().keys())\"",
            "py:runresult \"globals()['my var']\"",
            "py:runresult \"__name__\"",
        ],
    ),
    (
        "setup-again",
        "start py:run \"z = 1\" py:setup PYTHON",
        &["py:runresult \"z\""],
    ),
    (
        "setup-arguments",
        "clear-all (py:setup PYTHON \"-O\")",
        &["py:runresult \"__debug__\"", "py:runresult \"0\""],
    ),
    (
        "big",
        "start py:set \"foo\" range 100000",
        &[
            "length py:runresult \"foo\"",
            "sum py:runresult \"foo\"",
            "py:runresult \"len(foo)\"",
        ],
    ),
    (
        "print",
        "start py:run \"print('hello from python')\" py:run \"import sys\" py:run \"print('to stderr', file=sys.stderr)\"",
        &["py:runresult \"1\""],
    ),
    (
        "exit",
        "start py:run \"import sys\" py:run \"sys.exit(3)\"",
        &[],
    ),
    (
        "after-exit",
        "start py:run \"import sys\" carefully [ py:run \"sys.exit()\" ] [ set g error-message ]",
        &["g", "py:runresult \"1\""],
    ),
    (
        "setup-missing",
        "clear-all py:setup \"C:/no/such/python.exe\"",
        &[],
    ),
];

/// The Python the cases run, as NetLogo code names it: `LOGOS_TEST_PYTHON`, else the first
/// of `python3` and `python` that runs.
fn python() -> Option<String> {
    if let Some(p) = std::env::var_os("LOGOS_TEST_PYTHON") {
        return Some(p.to_string_lossy().replace('\\', "/"));
    }
    ["python3", "python"]
        .into_iter()
        .find(|name| {
            Command::new(name)
                .arg("--version")
                .output()
                .is_ok_and(|o| o.status.success())
        })
        .map(String::from)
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

fn model(python: &str) -> String {
    let code = CODE.replace("PYTHON", &format!("\"{python}\""));
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}]]></code>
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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/py.json")
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error.
fn answers(bridge: &Bridge, python: &str) -> Json {
    let only = std::env::var("PY_CASES").ok();
    let mut answers = serde_json::Map::new();
    for (name, commands, reporters) in CASES {
        if only
            .as_ref()
            .is_some_and(|o| !o.split(',').any(|c| c == *name))
        {
            continue;
        }
        let opened = bridge.open_string(&model(python)).expect("open");
        assert!(
            opened.compiled,
            "the model doesn't compile: {:?}",
            opened.errors
        );
        let ws = opened.workspace;
        let commands = commands.replace("PYTHON", &format!("\"{python}\""));
        let answer = match bridge.command_with_timeout(ws, &commands, Duration::from_secs(120)) {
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

#[test]
#[ignore = "needs NetLogo 7.0.4, the bridge jar and Python 3; writes tests/data/py.json"]
fn record() {
    let python = python().expect("Python 3");
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    let mut recorded = answers(&bridge, &python);
    if std::env::var_os("PY_CASES").is_some()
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
        ascii(&serde_json::to_string_pretty(&recorded).unwrap()) + "\n",
    )
    .unwrap();
    let _ = bridge.shutdown();
}

/// JSON text with every character beyond ASCII escaped: the answers hold the text NetLogo's
/// Python garbles, which `cargo xtask check-encoding` would take for a file saved in the wrong
/// encoding.
fn ascii(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut units = [0u16; 2];
            for unit in c.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out
}

/// `py:python` and its kin, and `py:__path`, answer from the machine's own Pythons, so they
/// aren't recorded: this asks NetLogo and the native engine on this machine and compares.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn finds_pythons_as_netlogo_does() {
    let reporters = ["py:python", "py:python3", "py:python2", "py:__path"];
    let ask = |bridge: &Bridge| {
        let opened = bridge.open_string(&model("python")).expect("open");
        let observed = bridge
            .call(
                "workspace.observe",
                json!({ "workspace": opened.workspace, "reporters": reporters }),
                Duration::from_secs(120),
            )
            .expect("observe");
        let _ = bridge.dispose(opened.workspace);
        observed["values"].clone()
    };
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let netlogo = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    let mut want = ask(&netlogo);
    let _ = netlogo.shutdown();
    if !cfg!(windows) {
        // NetLogo for Linux words its "no Python" error differently from NetLogo for Windows
        // (the engine says it in Logos's words); the rest is the same.
        let linux = "Please set the path to your Python executable in the Python > Configure menu.";
        let logos = "Set the project's Python on the Project page, or Logos's in Settings (Running models), or supply the path to a Python as an argument to PY:SETUP.";
        let text = want.to_string().replace(linux, logos);
        want = serde_json::from_str(&text).unwrap();
    }
    let native = logos_native_bridge::start().expect("the native bridge");
    let got = ask(&native);
    println!("NetLogo: {want}\nnative:  {got}");
    assert_eq!(got, want);
}

/// Why text beyond ASCII differs: NetLogo sends its requests to Python in UTF-8, and its script
/// reads them in the system's encoding, which on Windows (where these answers were recorded) is
/// a code page, so each of the UTF-8 bytes of "😃é" reaches Python as a character of its own,
/// six characters for two. Where the system's encoding is UTF-8 the text arrives whole, as it
/// does on the native engine everywhere.
const TEXT_BEYOND_ASCII: &str = "NetLogo's Python reads the text in the system's code page on Windows, garbling what isn't ASCII; the native engine's keeps it";

/// The cases whose answers differ from NetLogo's, with the reason; checked to still differ,
/// so a fix shows.
const KNOWN: &[(&str, &str)] = &[
    ("from-python-text-beyond-ascii", TEXT_BEYOND_ASCII),
    ("to-python-text-beyond-ascii", TEXT_BEYOND_ASCII),
    ("run-error-text", TEXT_BEYOND_ASCII),
    (
        "set-dead-agent",
        "a dead turtle of a breed in an agent's variable: NetLogo gives Python its breed's name and -1 (\"goat -1\"); the native engine doesn't keep a dead turtle's breed and gives \"turtle -1\"",
    ),
    (
        "set-agent-unnamed-agentset-variable",
        "an agentset that isn't a breed in an agent's variable: NetLogo fails with an internal error of its own (a scala.MatchError), which `carefully` doesn't catch; the native engine's runtime error says Python can't be given the agent",
    ),
    (
        "set-extension-value",
        "another extension's value (a table) in a list: NetLogo fails with an internal error of its own (a scala.MatchError), which `carefully` doesn't catch; the native engine's runtime error says Python can't be given the value",
    ),
];

/// NetLogo's messages send the user to its Python menu; the native engine's name the project's
/// Python and Logos's Settings, which the app has in its place.
const NETLOGO_MENU: &str = "Check to make sure the correct path was entered in the Python configuration menu or supply the correct path as an argument to PY:SETUP.";
const LOGOS_SETTINGS: &str = "Set the project's Python on the Project page, or Logos's in Settings (Running models), or supply the correct path as an argument to PY:SETUP.";

/// NetLogo's answers with its menu's sentence in Logos's words.
fn in_logos_words(answer: Json) -> Json {
    match answer {
        Json::String(s) => Json::String(s.replace(NETLOGO_MENU, LOGOS_SETTINGS)),
        Json::Array(items) => Json::Array(items.into_iter().map(in_logos_words).collect()),
        Json::Object(map) => Json::Object(
            map.into_iter()
                .map(|(k, v)| (k, in_logos_words(v)))
                .collect(),
        ),
        other => other,
    }
}

#[test]
fn py_matches_netlogo() {
    let Some(python) = python() else {
        eprintln!("no Python 3 to run the py cases with: nothing checked");
        return;
    };
    let recorded: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    assert!(
        recorded.to_string().contains(NETLOGO_MENU),
        "the recording no longer has NetLogo's menu sentence"
    );
    let want = recorded_on_windows::here(in_logos_words(recorded), &["C:"]);
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge, &python);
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

/// `workspace.engineOptions`' `python`: `py:python3` reports the project's Python, then
/// Logos's; one the user hasn't confirmed is passed over, and the model's output says so.
#[test]
fn engine_options_name_the_python() {
    let Some(python) = python() else {
        eprintln!("no Python 3: nothing checked");
        return;
    };
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let ask = |options: Json| {
        let opened = bridge.open_string(&model(&python)).expect("open");
        let ws = opened.workspace;
        bridge
            .call(
                "workspace.engineOptions",
                json!({ "workspace": ws, "python": options }),
                Duration::from_secs(60),
            )
            .expect("engineOptions");
        let observed = bridge
            .call(
                "workspace.observe",
                json!({ "workspace": ws, "reporters": ["py:python3"] }),
                Duration::from_secs(120),
            )
            .expect("observe");
        let _ = bridge.dispose(ws);
        observed["values"][0]["ok"].clone()
    };
    // The same Python written another way, to tell the two settings apart: with backslashes
    // on Windows, through the folder's `.` elsewhere (where a backslash isn't a separator).
    let respelled = if cfg!(windows) {
        python.replace('/', "\\")
    } else {
        match python.rsplit_once('/') {
            Some((dir, file)) => format!("{dir}/./{file}"),
            None => python.clone(),
        }
    };
    assert_eq!(
        ask(json!({ "project": python, "settings": respelled })),
        json!(python)
    );
    assert_eq!(
        ask(json!({ "held": "C:/somewhere/else/python.exe", "settings": respelled })),
        json!(respelled)
    );
}
