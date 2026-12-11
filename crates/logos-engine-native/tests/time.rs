//! Events and state interrupts: the engine's queue against `logos-time.nls`.
//!
//! Each program below runs its commands in order and writes what happens into the global
//! `trace`. It runs on the engine's queue (the model includes the file as Logos writes it), on
//! the file's own code run by the engine (a copy with one more line, which the engine doesn't
//! replace), and, in `programs_match_netlogo`, in NetLogo 7.0.4 through the bridge. The trace
//! and the error each command ends with must be the same each way.

mod common;

use std::path::{Path, PathBuf};

use common::{language, with_big_stack};
use logos_bridge_client::{Bridge, BridgeConfig, ClientError};
use logos_engine_native::prims::time::{SHIM, SHIM_FILE, is_shim};
use logos_engine_native::{Interface, Model, Topology};
use logos_protocol::NlValue;

struct Program {
    name: &'static str,
    code: &'static str,
    commands: &'static [&'static str],
    /// False where the engine runs NetLogo's code differently from NetLogo (a `stop` in an
    /// anonymous command that an agent runs with `run`, see `stops`; contexts checked when
    /// NetLogo compiles, see `observer-only`), so the file's own code run by the engine isn't
    /// compared.
    file_runs_alike: bool,
    /// False where NetLogo refuses a command when it compiles it, in words about the code's
    /// context (`turtle/patch/link` for `ask turtle 0 [...]`), and the queue when it runs it,
    /// in words about the agent running it: only which commands fail is compared with NetLogo.
    same_words: bool,
}

/// A program's code, with the file included and the procedure the programs write the trace
/// with (after the program's declarations, as NetLogo requires).
fn code(program: &Program) -> String {
    format!(
        "__includes [ \"logos-time.nls\" ]\n{}\nto note [x] set trace lput (list ticks x) trace end\n",
        program.code
    )
}

const ORDER: Program = Program {
    name: "order",
    code: r#"
globals [ trace ]
turtles-own [ state kind time ]
to setup
  clear-all
  random-seed 1
  set trace []
  reset-ticks
  crt 3
  schedule-at 2 [ [] -> note "observer at 2" ]
  ask turtle 2 [ schedule-at 1 [ [] -> note "turtle 2 at 1" ] ]
  ask turtle 0 [ schedule-at 1 [ [] -> note "turtle 0 at 1" ] ]
  ask patch 0 0 [ schedule-at 1 [ [] -> note "patch 0 0 at 1" ] ]
  ask patch -1 1 [ schedule-at 1 [ [] -> note "patch -1 1 at 1" ] ]
  schedule-at 1 [ [] -> note "observer at 1" ]
  schedule-at-priority 1 -1 [ [] -> note "observer at 1, priority -1" ]
  ask turtle 1 [ schedule-in-priority 1 -1 [ [] -> note "turtle 1 at 1, priority -1" ] ]
  schedule-at 1.0000004 [ [] -> note "observer at 1.0000004" ]
  schedule-in 0.5 [ [] -> note "observer at 0.5" schedule-in 0.25 [ [] -> note "observer at 0.75" ] ]
  ask turtle 1 [ when-state [ [] -> ticks >= 1 ] [ [] -> note "turtle 1's state" ] ]
  ask turtle 1 [ schedule-at 3 [ [] -> note "turtle 1 at 3 dies" die ] ]
  ask turtle 1 [ schedule-at 4 [ [] -> note "turtle 1 at 4, never" ] ]
  schedule-at 0.1234567 [ [] -> note "observer at 0.1234567" ]
  schedule-at 0.3 [ [] -> note "observer at 0.3" ]
  schedule-at (0.1 + 0.2) [ [] -> note "observer at 0.1 + 0.2" ]
end
"#,
    commands: &[
        "setup",
        "run-until 2.5",
        "set trace lput (list \"at\" ticks any-events? next-event-time) trace",
        "run-until 10",
        "set trace lput (list \"at\" ticks any-events?) trace",
    ],
    file_runs_alike: true,
    same_words: true,
};

const TIES: Program = Program {
    name: "ties",
    code: r#"
globals [ trace ]
turtles-own [ fired ]
to setup
  clear-all
  random-seed 7
  set trace []
  reset-ticks
  crt 20 [
    repeat 5 [ schedule-at-priority (precision (random-float 3) 1) (random 3) [ [] -> fire ] ]
  ]
  ask n-of 5 patches [ schedule-in (random 3) [ [] -> note (list "patch" pxcor pycor) ] ]
end
to fire
  note (list who fired)
  set fired fired + 1
  if fired mod 4 = 0 [ schedule-in 0 [ [] -> note (list who "again") ] ]
  if fired = 3 and who mod 3 = 0 [ die ]
end
"#,
    commands: &[
        "setup",
        "run-until 1",
        "run-until 3.5",
        "set trace lput (list \"left\" any-events?) trace",
    ],
    file_runs_alike: true,
    same_words: true,
};

const INTERRUPTS: Program = Program {
    name: "interrupts",
    code: r#"
globals [ trace level ]
turtles-own [ limit ]
to setup
  clear-all
  random-seed 3
  set trace []
  reset-ticks
  crt 6 [ set limit 1 + random 5 ]
  ask turtles [
    when-state [ [] -> level >= limit ] [ [] ->
      note (list who "reached" limit)
      if who = 2 [ ask turtle 4 [ cancel-events ] ]
      if who = 1 [ when-state [ [] -> level >= 5 ] [ [] -> note (list who "again") ] ]
    ]
  ]
  when-state [ [] -> level = 3 ] [ [] -> note "observer: level 3" ask turtle 5 [ die ] ]
  ask patch 1 1 [ when-state [ [] -> level > 4 ] [ [] -> note "patch 1 1: past 4" ] ]
  foreach range 8 [ i -> schedule-at (i / 2) [ [] -> set level level + 1 note (list "level" level) ] ]
  schedule-at 1.25 [ [] -> ask turtle 0 [ die ] ]
end
"#,
    commands: &[
        "setup",
        "run-until 1",
        "run-until 4",
        "set trace lput (list \"events\" any-events?) trace",
    ],
    file_runs_alike: true,
    same_words: true,
};

const ERRORS: Program = Program {
    name: "errors",
    code: r#"
globals [ trace ]
to setup
  clear-all
  set trace []
end
to make-link
  crt 2
  ask turtle 0 [ create-link-with turtle 1 ]
end
"#,
    commands: &[
        "setup",
        "schedule-in 1 [ [] -> ]",
        "run-until 1",
        "run-next-event",
        "when-state [ [] -> true ] [ [] -> note \"true at once\" ]",
        "reset-ticks",
        "run-until -1",
        "schedule-at -0.5 [ [] -> ]",
        "schedule-at 0.0000004 [ [] -> note \"0.0000004 is 0\" ]",
        "schedule-at \"soon\" [ [] -> ]",
        "schedule-in \"soon\" [ [] -> ]",
        "schedule-at-priority 1 \"high\" [ [] -> ]",
        "schedule-at 1 3",
        "schedule-at 1 [ [] -> 3 ]",
        "schedule-at 1e303 [ [] -> ]",
        "when-state [ [] -> set trace trace ] [ [] -> ]",
        "when-state [ [] -> true ] 5",
        "make-link",
        "ask one-of links [ schedule-at 5 [ [] -> ] ]",
        "ask one-of links [ when-state [ [] -> true ] [ [] -> ] ]",
        "ask one-of links [ cancel-events ]",
        "schedule-at 1 [ [] -> run-until 2 ]",
        "run-until 3",
        "set trace lput (list \"after the nested run\" ticks any-events?) trace",
        "when-state [ [] -> 5 ] [ [] -> ]",
        "run-until 4",
        "run-until 5",
        "set trace lput (list \"after the condition\" ticks) trace",
        "let t next-event-time",
        "run-until \"later\"",
    ],
    file_runs_alike: true,
    same_words: true,
};

/// NetLogo refuses this when it compiles the command (`tick-advance` is observer-only), the
/// queue when it runs; the engine running the file's code checks no contexts.
const OBSERVER_ONLY: Program = Program {
    name: "observer-only",
    code: r#"
globals [ trace ]
to setup
  clear-all
  random-seed 4
  set trace []
  reset-ticks
  crt 1
end
"#,
    commands: &[
        "setup",
        "ask turtle 0 [ run-until 6 ]",
        "ask turtle 0 [ run-next-event ]",
    ],
    file_runs_alike: false,
    same_words: false,
};

const STOPS: Program = Program {
    name: "stops",
    code: r#"
globals [ trace ]
to setup
  clear-all
  random-seed 2
  set trace []
  reset-ticks
  crt 1
  schedule-at 1 [ [] -> note "observer before stop" stop note "observer after stop" ]
  when-state [ [] -> ticks >= 1 ] [ [] -> note "state before stop" stop note "state after stop" ]
  ask turtle 0 [ schedule-at 2 [ [] -> note "turtle before stop" stop note "turtle after stop" ] ]
  ask patch 0 0 [ schedule-at 3 [ [] -> note "patch before stop" stop ] ]
  schedule-at 4 [ [] -> note "at 4" ]
end
"#,
    commands: &[
        "setup",
        "run-until 1.5",
        "run-until 2.5",
        "set trace lput (list \"after the turtle\" ticks) trace",
        "run-until 3.5",
        "run-until 5",
    ],
    file_runs_alike: false,
    same_words: true,
};

const SERVICE: Program = Program {
    name: "service",
    code: r#"
globals [ trace served waiting ]
to setup
  clear-all
  random-seed 11
  set trace []
  reset-ticks
  schedule-in random-exponential 1 [ [] -> arrive ]
end
to arrive
  set waiting waiting + 1
  note (list "arrive" waiting)
  if waiting = 1 [ schedule-in random-exponential 0.8 [ [] -> depart ] ]
  if ticks < 20 [ schedule-in random-exponential 1 [ [] -> arrive ] ]
end
to depart
  set waiting waiting - 1
  set served served + 1
  note (list "depart" waiting)
  if waiting > 0 [ schedule-in random-exponential 0.8 [ [] -> depart ] ]
end
"#,
    commands: &[
        "setup",
        "while [ any-events? ] [ run-next-event ]",
        "set trace lput (list \"served\" served) trace",
    ],
    file_runs_alike: true,
    same_words: true,
};

const CLEARS: Program = Program {
    name: "clears",
    code: r#"
globals [ trace ]
to setup
  clear-all
  random-seed 5
  set trace []
  reset-ticks
  crt 3
  ask turtles [ schedule-at (1 + who) [ [] -> note (list "turtle" who) ] ]
  ask turtle 0 [ when-state [ [] -> ticks >= 2 ] [ [] -> note "turtle 0's state" ] ]
  schedule-at 1.5 [ [] -> note "clear-turtles" clear-turtles crt 3 ]
  schedule-at 2.5 [ [] -> note "clear-events" clear-events schedule-at 2.75 [ [] -> note "after clear-events" ] ]
  schedule-at 3.5 [ [] -> note "never" ]
end
to clear-in-an-event
  schedule-at 10 [ [] -> clear-all ]
  schedule-at 11 [ [] -> note "never" ]
end
"#,
    commands: &[
        "setup",
        "run-until 5",
        "set trace lput (list \"any\" any-events?) trace",
        "clear-in-an-event",
        "run-until 12",
        "reset-ticks",
        "set trace (list \"after clear-all\" any-events? ticks)",
        "run-until 1",
    ],
    file_runs_alike: true,
    same_words: true,
};

const TICKS: Program = Program {
    name: "ticks",
    code: r#"
globals [ trace ]
to setup
  clear-all
  set trace []
  reset-ticks
  schedule-at 0.5 [ [] -> note "half" ]
  schedule-at 2 [ [] -> note "two" ]
  schedule-at 3.3 [ [] -> note "3.3" ]
end
to go
  run-until ticks + 1
  note "go"
end
"#,
    commands: &[
        "setup",
        "go",
        "go",
        "tick-advance 0.25",
        "go",
        "tick",
        "go",
        "set trace lput (list \"next\" any-events?) trace",
    ],
    file_runs_alike: true,
    same_words: true,
};

const PROGRAMS: &[&Program] = &[
    &ORDER,
    &INTERRUPTS,
    &TIES,
    &ERRORS,
    &OBSERVER_ONLY,
    &STOPS,
    &SERVICE,
    &CLEARS,
    &TICKS,
];

/// The trace and how each command ended (its error message, with runs of white space as one
/// space: NetLogo's compiler breaks lines in its messages).
#[derive(Debug, PartialEq)]
struct Outcome {
    trace: NlValue,
    ended: Vec<Result<(), String>>,
}

fn message(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn topology() -> Topology {
    Topology::new((-2, 2), (-2, 2), true, true).unwrap()
}

/// Runs a program on the engine, with this text as `logos-time.nls`.
fn native(program: &'static Program, shim: String) -> Outcome {
    with_big_stack(move || {
        let code = code(program);
        let mut model = Model::new(
            language(),
            &[&code, &shim],
            &Interface::default(),
            topology(),
            0,
        )
        .unwrap_or_else(|e| panic!("{}: {e}", program.name));
        assert!(model.unsupported().is_empty(), "{}", program.name);
        let ended = program
            .commands
            .iter()
            .map(|c| {
                model
                    .run(c)
                    .map(|_| ())
                    .map_err(|e| message(&e.to_string()))
            })
            .collect();
        let trace = model.report("trace").unwrap();
        Outcome {
            trace: model.world().to_protocol(&trace),
            ended,
        }
    })
}

/// The file with one more line, which the engine runs as NetLogo code.
fn edited_shim() -> String {
    format!("{SHIM}\n; edited\n")
}

/// `run-until` and `run-next-event` are observer-only: NetLogo refuses them in `ask turtle`
/// when it compiles, and the engine when it runs them, whatever runs the code (the tree, the
/// closures, or machine code), the first time and the hundredth.
#[test]
fn event_commands_refuse_an_agent_in_every_mode() {
    with_big_stack(|| {
        let code = code(&OBSERVER_ONLY);
        for (name, jit) in [
            ("default", None),
            ("tree", Some(false)),
            ("closures and machine code", Some(true)),
        ] {
            let mut model = Model::new(
                language(),
                &[&code, SHIM],
                &Interface::default(),
                topology(),
                0,
            )
            .unwrap();
            if let Some(on) = jit
                && model.set_jit(on).is_err()
            {
                continue;
            }
            model.run("setup").unwrap();
            for command in [
                "ask turtle 0 [ run-until 6 ]",
                "ask turtle 0 [ run-next-event ]",
                "ask patch 0 0 [ run-until 6 ]",
                "ask turtles [ run-next-event ]",
            ] {
                // Run again and again, so a body compiled after a warm-up is run too.
                for round in 0..80 {
                    let said = model.run(command).expect_err(&format!(
                        "{name}, round {round}: {command} should be refused"
                    ));
                    assert!(
                        said.to_string().to_lowercase().contains("observer"),
                        "{name}: {command}: {said}"
                    );
                }
            }
        }
    });
}

#[test]
fn the_file_is_recognized_only_as_written() {
    assert!(is_shim(SHIM));
    assert!(is_shim(&SHIM.replace('\n', "\r\n")));
    assert!(!is_shim(&edited_shim()));
    assert_eq!(SHIM_FILE, "logos-time.nls");
}

#[test]
fn the_queue_gives_what_the_file_gives() {
    for program in PROGRAMS.iter().filter(|p| p.file_runs_alike) {
        let queue = native(program, SHIM.to_owned());
        let file = native(program, edited_shim());
        assert_eq!(queue, file, "{}", program.name);
    }
}

fn labels(trace: &NlValue) -> Vec<String> {
    let NlValue::List(items) = trace else {
        panic!("the trace is not a list: {trace:?}");
    };
    items
        .iter()
        .map(|item| match item {
            NlValue::List(pair) => match (&pair[0], &pair[1]) {
                (NlValue::Number(t), NlValue::String(s)) => format!("{t} {s}"),
                _ => format!("{pair:?}"),
            },
            other => format!("{other:?}"),
        })
        .collect()
}

/// The order NetLogo 7.0.4 gave on 2026-10-26: time, then priority, then the observer,
/// turtles by who number and patches in NetLogo's order, then the order of scheduling; times
/// to the microsecond; an interrupt checked after each event; a dead turtle's event dropped.
#[test]
fn events_fire_in_order() {
    let outcome = native(&ORDER, SHIM.to_owned());
    assert!(outcome.ended.iter().all(Result::is_ok), "{outcome:?}");
    let labels = labels(&outcome.trace);
    assert_eq!(
        labels[..15],
        [
            "0.123457 observer at 0.1234567",
            "0.3 observer at 0.3",
            "0.3 observer at 0.1 + 0.2",
            "0.5 observer at 0.5",
            "0.75 observer at 0.75",
            "1 observer at 1, priority -1",
            "1 turtle 1's state",
            "1 turtle 1 at 1, priority -1",
            "1 observer at 1",
            "1 observer at 1.0000004",
            "1 turtle 0 at 1",
            "1 turtle 2 at 1",
            "1 patch -1 1 at 1",
            "1 patch 0 0 at 1",
            "2 observer at 2",
        ]
    );
    assert_eq!(labels[16], "3 turtle 1 at 3 dies");
    assert_eq!(labels.len(), 18, "{labels:?}");
}

fn model_file(code: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-2" height="439" showTickCounter="true" patchSize="13.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="2" updateMode="1" maxPxcor="2" minPxcor="-2"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn on_netlogo(bridge: &Bridge, dir: &Path, program: &Program) -> Outcome {
    let file = dir.join(format!("{}.nlogox", program.name));
    std::fs::write(&file, model_file(&code(program))).unwrap();
    let open = bridge.open(&file).unwrap();
    assert!(open.compiled, "{}: {:?}", program.name, open.errors);
    let ended = program
        .commands
        .iter()
        .map(|c| {
            bridge.command(open.workspace, c).map_err(|e| match e {
                ClientError::Rpc(e) => message(&e.message),
                other => panic!("{}: {other}", program.name),
            })
        })
        .collect();
    let observed = bridge.observe(open.workspace, &["trace"]).unwrap();
    let trace = observed.values.into_iter().next().unwrap().unwrap();
    bridge.dispose(open.workspace).unwrap();
    Outcome { trace, ended }
}

/// Every program gives the same trace and the same errors in NetLogo 7.0.4 as on the engine:
/// the file runs in NetLogo, and the engine's queue fires the same events in the same order.
/// Needs NetLogo 7.0.4 and the bridge jar (`bridge/build/libs/logos-bridge-0.0.0.jar`, or
/// `LOGOS_BRIDGE_JAR`).
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn programs_match_netlogo() {
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let home = logos_bridge_client::find_netlogo_home("7.0.4")
        .expect("NetLogo 7.0.4 isn't installed; set LOGOS_NETLOGO_HOME");
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge starts");
    let dir = std::env::temp_dir().join(format!("logos-time-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(SHIM_FILE), SHIM).unwrap();
    for program in PROGRAMS {
        let netlogo = on_netlogo(&bridge, &dir, program);
        let native = native(program, SHIM.to_owned());
        println!("{}: {:?}", program.name, netlogo.ended);
        if program.same_words {
            assert_eq!(netlogo, native, "{}", program.name);
        } else {
            assert_eq!(netlogo.trace, native.trace, "{}", program.name);
            let failed = |o: &Outcome| o.ended.iter().map(Result::is_err).collect::<Vec<_>>();
            assert_eq!(failed(&netlogo), failed(&native), "{}", program.name);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
