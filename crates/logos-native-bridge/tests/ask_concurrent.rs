//! `ask-concurrent` and `without-interruption` on the native engine (`prims/concurrent.rs`),
//! against NetLogo 7.0.4. Most cases measure how many turns a command takes inside
//! `ask-concurrent`: turtle 0 moves a clock one step a turn, and turtle 1 notes the clock
//! before and after the command, so the two notes are one turn apart for a command that doesn't
//! end a turn and more for one that does. Other cases show the order of the turns, what runs
//! without turns (asks inside, reporters, `without-interruption`), errors and the generator.
//! NetLogo's answers are in `tests/data/ask_concurrent.json`.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test ask_concurrent -- --ignored record`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

/// A draw after the case's commands, to see that the generator is where NetLogo's is.
const DRAW: &str = "random 2147483647";

/// The model's code around a probed command (`COMMAND`): `setup`, then `go`, in which turtle
/// 0 is the clock and turtle 1 notes it around the command.
const PROBE: &str = "globals [ clock notes n ]
turtles-own [ v ]
to setup
  clear-all
  random-seed 7
  set notes []
  reset-ticks
  crt 2 [ set heading 0 ]
end
to nothing
end
to set-it
  set n 1
end
to set-twice
  set n 1
  set n 2
end
to-report the-value
  set n 1
  set n 2
  report 3
end
to stop-early
  set n 1
  stop
  set n 2
end
to go
  ask-concurrent turtles [
    ifelse who = 0 [ repeat 40 [ set clock clock + 1 ] ]
    [ set notes lput clock notes
      COMMAND
      set notes lput clock notes ]
  ]
end";

/// The probed commands: a name and the command.
const PROBES: &[(&str, &str)] = &[
    ("nothing-between", ""),
    ("set-global", "set n 5"),
    ("set-same-global", "set n n"),
    ("let", "let z 1"),
    ("set-local", "let z 1 set z 2"),
    ("set-turtle-var", "set v 1"),
    ("set-color", "set color red"),
    ("set-pcolor", "set pcolor red"),
    ("set-label", "set label \"a\""),
    ("fd-half", "fd 0.5"),
    ("fd-1", "fd 1"),
    ("fd-2", "fd 2"),
    ("fd-2.5", "fd 2.5"),
    ("fd-0", "fd 0"),
    ("fd-minus-2", "fd -2"),
    ("bk-2", "bk 2"),
    ("bk-1.5", "bk 1.5"),
    ("jump", "jump 3"),
    ("rt", "rt 90"),
    ("lt", "lt 90"),
    ("setxy", "setxy 1 1"),
    ("move-to", "move-to patch 2 2"),
    ("face", "face patch 3 3"),
    ("home", "home"),
    ("print", "print \"x\""),
    ("show", "show \"x\""),
    ("type", "type \"x\""),
    ("output-print", "output-print \"x\""),
    ("hatch", "hatch 1"),
    (
        "hatch-block",
        "hatch 1 [ set notes lput -1 notes set notes lput -1 notes ]",
    ),
    ("stamp", "stamp"),
    ("pen-down", "pd"),
    ("ask-patch", "ask patch 0 0 [ set pcolor blue ]"),
    (
        "ask-patch-block",
        "ask patch 0 0 [ set notes lput -1 notes set notes lput -1 notes ]",
    ),
    ("ask-self-empty", "ask self [ ]"),
    ("if-empty", "if true [ ]"),
    ("if-set", "if true [ set n 1 ]"),
    ("ifelse-set", "ifelse false [ ] [ set n 1 set n 2 ]"),
    ("repeat-empty", "repeat 3 [ ]"),
    ("repeat-set", "repeat 3 [ set n n + 1 ]"),
    ("while-set", "while [ n < 3 ] [ set n n + 1 ]"),
    ("loop-stop", "loop [ set n n + 1 if n = 2 [ stop ] ]"),
    ("call-empty", "nothing"),
    ("call-set", "set-it"),
    ("call-set-twice", "set-twice"),
    ("call-stop", "stop-early"),
    ("reporter-call", "let z the-value"),
    (
        "without-interruption",
        "without-interruption [ set n 1 set n 2 set n 3 ]",
    ),
    ("random", "let z random 10"),
    ("wait", "wait 0"),
    ("display", "display"),
    ("die", "die"),
    ("stop", "stop"),
    ("carefully", "carefully [ set n 1 set n 2 ] [ ]"),
    (
        "carefully-error",
        "carefully [ set n 1 set n 1 / (n - 1) ] [ set n 3 ]",
    ),
    ("run-text", "run \"set n 1 set n 2\""),
    ("run-closure", "run [ -> set n 1 set n 2 ]"),
    ("foreach", "foreach [1 2] [ x -> set n x ]"),
    ("error", "set n 1 / n"),
    ("every", "every 0 [ set n 1 ]"),
    ("set-xcor", "set xcor 2"),
    ("set-heading", "set heading 45"),
    ("create-link", "create-link-with turtle 0"),
];

/// Other cases: a name, the model's code, the commands, and the reporters.
type Case = (
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
);

const ORDER: &str = "globals [ notes ]
to setup
  clear-all
  random-seed 11
  set notes []
  crt 4
end
to go
  ask-concurrent turtles [ repeat 3 [ set notes lput who notes ] ]
end";

const STEPS: &str = "globals [ notes ]
to setup
  clear-all
  random-seed 5
  set notes []
  crt 3 [ set heading 90 * who ]
end
to go
  ask-concurrent turtles [ fd who + 1.5 set notes lput (list who xcor ycor) notes ]
end
to go-watched
  ask-concurrent turtles [
    ifelse who = 0
      [ repeat 6 [ set notes lput [list precision xcor 2 precision ycor 2] of turtle 1 notes ] ]
      [ fd 2.5 ]
  ]
end";

const NESTED: &str = "globals [ notes ]
to setup
  clear-all
  random-seed 9
  set notes []
  crt 3
end
to inside-ask
  ask turtle 1 [ ask-concurrent turtles with [ true ] [ repeat 2 [ set notes lput who notes ] ] ]
end
to inside-without
  ask-concurrent turtles with [ who = 0 ] [
    without-interruption [ ask-concurrent turtles with [ true ] [ repeat 2 [ set notes lput who notes ] ] ]
  ]
end
to nested-mixed
  ask-concurrent turtles [
    ifelse who = 0
      [ ask-concurrent patches with [ pxcor = 0 and pycor >= 0 and pycor < 2 ] [
          repeat 2 [ set notes lput (list pycor) notes ]
        ]
        set notes lput 100 notes ]
      [ repeat 5 [ set notes lput who notes ] ]
  ]
end
to nested-two
  ask-concurrent turtles with [ who < 2 ] [
    ask-concurrent patches with [ pxcor = [who] of myself and pycor >= 0 and pycor < 1 + [who] of myself ] [
      repeat 2 [ set notes lput (list pxcor pycor) notes ]
    ]
    set notes lput who notes
  ]
end
to patch-stop
  ask-concurrent patches with [ pxcor = 0 and pycor = 0 ] [ set notes lput 1 notes stop ]
end
to inside-reporter
  let z the-notes
end
to-report the-notes
  ask-concurrent turtles [ repeat 2 [ set notes lput who notes ] ]
  report 0
end
to twice
  ask-concurrent turtles [
    set notes lput who notes
    ask-concurrent patches with [ pxcor = 0 and pycor >= 0 and pycor < 2 ] [
      set notes lput (list pycor) notes set notes lput (list pycor) notes
    ]
    set notes lput who notes
  ]
end
to without
  ask-concurrent turtles [
    without-interruption [ repeat 2 [ set notes lput who notes ] ]
    set notes lput who notes
  ]
end
to patches-too
  ask-concurrent patches with [ pxcor = 0 and pycor >= 0 and pycor < 3 ] [
    repeat 2 [ set notes lput pycor notes ]
  ]
end
to dying
  ask-concurrent turtles [ set notes lput who notes if who = 1 [ die ] set notes lput who notes ]
end
to new-turtles
  ask-concurrent turtles [ hatch 1 set notes lput count turtles notes ]
end";

const EXAMPLE: &str = "turtles-own [done?]
to setup
  clear-all
  random-seed 4
  ask patches with [pycor = 0] [ sprout 1 [ set heading 0 ] ]
  reset-ticks
end
to go
  ask patches with [pycor = 0] [ ask patch-at 0 (random world-height) [ set pcolor red ] ]
  go-turtles
  tick
end
to go-turtles
  ask-concurrent turtles [
    while [pcolor != red] [ fd 1 ]
    set pcolor black
  ]
end";

const CASES: &[Case] = &[
    ("order", ORDER, "setup go", &["notes", DRAW]),
    (
        "steps",
        STEPS,
        "setup go",
        &["notes", "[list xcor ycor] of turtles", DRAW],
    ),
    ("steps-watched", STEPS, "setup go-watched", &["notes", DRAW]),
    ("inside-ask", NESTED, "setup inside-ask", &["notes", DRAW]),
    (
        "inside-reporter",
        NESTED,
        "setup inside-reporter",
        &["notes", DRAW],
    ),
    ("twice", NESTED, "setup twice", &["notes", DRAW]),
    (
        "inside-without",
        NESTED,
        "setup inside-without",
        &["notes", DRAW],
    ),
    (
        "nested-mixed",
        NESTED,
        "setup nested-mixed",
        &["notes", DRAW],
    ),
    ("nested-two", NESTED, "setup nested-two", &["notes", DRAW]),
    ("patch-stop", NESTED, "setup patch-stop", &["notes"]),
    (
        "all-turtles-from-a-turtle",
        NESTED,
        "setup ask turtle 0 [ ask-concurrent turtles [ ] ]",
        &["notes"],
    ),
    (
        "all-patches-from-a-patch",
        NESTED,
        "setup ask patch 0 0 [ ask-concurrent patches [ ] ]",
        &["notes"],
    ),
    (
        "ask-all-turtles-from-a-turtle",
        NESTED,
        "setup ask turtle 0 [ ask turtles [ ] ]",
        &["notes"],
    ),
    (
        "ask-all-patches-from-a-turtle",
        NESTED,
        "setup ask turtle 0 [ ask patches [ ] ]",
        &["notes"],
    ),
    ("without", NESTED, "setup without", &["notes", DRAW]),
    ("patches-too", NESTED, "setup patches-too", &["notes", DRAW]),
    (
        "dying",
        NESTED,
        "setup dying",
        &["notes", "count turtles", DRAW],
    ),
    (
        "new-turtles",
        NESTED,
        "setup new-turtles",
        &["notes", "count turtles", DRAW],
    ),
    (
        "an-agent",
        NESTED,
        "setup ask-concurrent turtle 0 [ ]",
        &["notes"],
    ),
    (
        "nobody",
        NESTED,
        "setup ask-concurrent nobody [ ]",
        &["notes"],
    ),
    (
        "turtle-asks",
        NESTED,
        "setup ask turtle 0 [ ask-concurrent other turtles [ set notes lput who notes set notes lput who notes ] ]",
        &["notes", DRAW],
    ),
    (
        "example",
        EXAMPLE,
        "setup repeat 3 [ go ]",
        &["map [t -> [ycor] of t] sort turtles", DRAW],
    ),
];

/// A model with this code and a 33 by 33 world that wraps.
fn model(code: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-16" height="439" showTickCounter="true" patchSize="13.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="16" updateMode="1" maxPxcor="16" minPxcor="-16"></view>
    <output x="10" y="10" height="100" width="190" fontSize="12"></output>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/ask_concurrent.json")
}

/// One case's answer on a bridge: each reporter's value or error, or the commands' error.
fn answer(bridge: &Bridge, code: &str, commands: &str, reporters: &[&str]) -> Json {
    let ws = bridge.open_string(&model(code)).expect("open").workspace;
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
    let _ = bridge.dispose(ws);
    answer
}

/// Every case's answers on a bridge.
fn answers(bridge: &Bridge) -> Json {
    let mut out = serde_json::Map::new();
    for (name, command) in PROBES {
        let code = PROBE.replace("COMMAND", command);
        let reporters = [
            "notes",
            "n",
            "[(list xcor ycor heading)] of turtle 1",
            "count turtles",
            DRAW,
        ];
        out.insert(
            format!("probe-{name}"),
            answer(bridge, &code, "setup go", &reporters),
        );
    }
    for (name, code, commands, reporters) in CASES {
        out.insert((*name).into(), answer(bridge, code, commands, reporters));
    }
    Json::Object(out)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/ask_concurrent.json"]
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
fn ask_concurrent_matches_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge);
    let mut differ = Vec::new();
    for (name, value) in want.as_object().unwrap() {
        let known = KNOWN.iter().any(|(n, _)| n == name);
        if (got[name] == *value) != known {
            continue;
        }
        if known {
            differ.push(format!("{name}: now matches NetLogo; take it out of KNOWN"));
            continue;
        }
        differ.push(format!(
            "{name}\n  NetLogo: {value}\n  native:  {}",
            got[name]
        ));
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

/// The cases whose answers differ from NetLogo's, with the reason; checked to still differ,
/// so a fix shows.
const KNOWN: &[(&str, &str)] = &[
    (
        "probe-run-text",
        "`run` given text: NetLogo takes turns inside the text's commands; the native engine \
         runs them in one go",
    ),
];
