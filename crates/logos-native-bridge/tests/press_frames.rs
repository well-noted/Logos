//! The native engine keeps the room of a machine's frames and slots from one press to the next
//! (`Machine::with_spares` in the engine): a forever button's iterations, and the commands typed
//! between them, each start a machine, and the next one takes the last one's empty frames. Only
//! the room may pass on, never a value. So a model whose presses leave frames in every state
//! (locals in the commands themselves, procedures that call themselves, a runtime error deep in
//! a call and one in the middle of a run, `stop`, `carefully`) must give the numbers, the random
//! draws and the error messages NetLogo 7.0.4 gives, press after press.
//!
//! The NetLogo half is ignored by default: it needs NetLogo 7.0.4 and the bridge jar.
//!
//! ```text
//! cd bridge && ./gradlew jar
//! cargo test -p logos-native-bridge --test press_frames -- --include-ignored
//! ```

use std::path::PathBuf;
use std::time::Duration;

use logos_bridge_client::protocol::{RunStreams, WorkspaceId};
use logos_bridge_client::{Bridge, BridgeConfig, ClientError, find_netlogo_home};

const NETLOGO_VERSION: &str = "7.0.4";

const CODE: &str = "globals [ total tripped notes probe ]
turtles-own [ n ]
to setup
  clear-all
  random-seed 7
  create-turtles 5 [ setxy random-xcor random-ycor ]
  set notes []
  reset-ticks
end
to-report down [ k ]
  let here k * 2
  if k = 0 [ report random 5 ]
  let below down (k - 1)
  report here + below
end
to walk [ k ]
  let a random 10
  let b a + k
  set total total + b
  if k > 0 [ walk k - 1 ]
end
to fall [ k ]
  let a random 10
  set total total + a
  if k = 0 [ error (word \"fell with \" a) ]
  fall k - 1
end
to go
  let draw random 100
  let s down (ticks mod 7)
  walk (ticks mod 5)
  ask turtles [ let d random 3 set n n + d + s ]
  set notes lput (draw + s) notes
  if ticks = 6 and tripped = 0 [ set tripped 1 set total total / (tripped - 1) ]
  if ticks = 11 and tripped = 1 [ set tripped 2 tick stop ]
  tick
end";

const REPORTERS: [&str; 6] = [
    "ticks",
    "total",
    "sum [ n ] of turtles",
    "tripped",
    "probe",
    "(word notes)",
];

fn model(code: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="false">
  <code><![CDATA[{code}]]></code>
  <widgets>
    <view x="0" wrappingAllowedX="true" y="0" frameRate="30.0" minPycor="-5" height="110" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="true" width="110" tickCounterLabel="ticks" maxPycor="5" updateMode="1" maxPxcor="5" minPxcor="-5"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

/// The model's numbers after a press, with one more random draw, so the generator's place is
/// part of what is compared.
fn state(bridge: &Bridge, ws: WorkspaceId) -> String {
    bridge
        .command(ws, "set probe random 1000000")
        .expect("the probe");
    let r = bridge.observe(ws, &REPORTERS).unwrap();
    r.values
        .iter()
        .map(|v| match v {
            Ok(v) => format!("{v:?}"),
            Err(e) => format!("error {e:?}"),
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

/// A press of a once button: how the command ended.
fn command(bridge: &Bridge, ws: WorkspaceId, source: &str) -> String {
    match bridge.command(ws, source) {
        Ok(()) => "ran".to_owned(),
        Err(ClientError::Rpc(e)) => format!("error: {}", e.message),
        Err(e) => panic!("{source}: {e}"),
    }
}

/// A press of the forever button for at most `n` iterations: how the run ended, after how many
/// iterations, and with which error.
fn run(bridge: &Bridge, ws: WorkspaceId, n: u64) -> String {
    let id = bridge
        .run(ws, "go", Some(n), &RunStreams::default())
        .unwrap();
    let done = bridge
        .wait_run_finished(ws, id, Duration::from_secs(120))
        .unwrap();
    let message = done
        .error
        .as_ref()
        .and_then(|e| e.get("message"))
        .and_then(|m| m.as_str())
        .unwrap_or("none");
    format!(
        "{:?} after {} iterations, error: {message}",
        done.reason, done.iterations
    )
}

/// The presses, in order, each with what it gave and the model's state after it.
fn presses(bridge: &Bridge) -> Vec<String> {
    let ws = bridge.open_string(&model(CODE)).unwrap().workspace;
    let mut log = Vec::new();
    let mut press = |what: &str, gave: String| {
        log.push(format!("{what}: {gave} -> {}", state(bridge, ws)));
    };
    press("setup", command(bridge, ws, "setup"));
    // Six iterations, then a run whose first iteration ends in a runtime error.
    press("run 6", run(bridge, ws, 6));
    press("run into the error", run(bridge, ws, 5));
    // Commands with locals of their own, between runs.
    press(
        "locals",
        command(
            bridge,
            ws,
            "let q random 50 let r down 3 set total total + q + r",
        ),
    );
    // The same iteration again, now past the error, on to the `stop` at 11 ticks.
    press("run to the stop", run(bridge, ws, 8));
    // An error thirty calls deep, each call holding locals.
    press("fall", command(bridge, ws, "fall 30"));
    press("run 20", run(bridge, ws, 20));
    press(
        "more locals",
        command(
            bridge,
            ws,
            "let a random 10 let b down 20 let c a + b set total total + c walk 12",
        ),
    );
    press(
        "carefully",
        command(
            bridge,
            ws,
            "carefully [ fall 5 ] [ set notes lput error-message notes ]",
        ),
    );
    press("no locals", command(bridge, ws, "set total total + 1"));
    press("run 3", run(bridge, ws, 3));
    press("fall again", command(bridge, ws, "fall 2"));
    press("run 1", run(bridge, ws, 1));
    log
}

/// NetLogo 7.0.4's answers for these presses, checked by `the_presses_match_between_the_engines`.
const EXPECTED: &[&str] = &[
    "setup: ran -> Number(0.0) | Number(0.0) | Number(0.0) | Number(0.0) | Number(89628.0) | String(\"[]\")",
    "run 6: Completed after 6 iterations, error: none -> Number(6.0) | Number(79.0) | Number(433.0) | Number(0.0) | Number(105722.0) | String(\"[31 36 27 113 83 113]\")",
    "run into the error: Error after 0 iterations, error: Division by zero. -> Number(6.0) | Number(82.0) | Number(665.0) | Number(1.0) | Number(534629.0) | String(\"[31 36 27 113 83 113 104]\")",
    "locals: ran -> Number(6.0) | Number(132.0) | Number(665.0) | Number(1.0) | Number(292751.0) | String(\"[31 36 27 113 83 113 104]\")",
    "run to the stop: Stopped after 6 iterations, error: none -> Number(12.0) | Number(233.0) | Number(1141.0) | Number(2.0) | Number(264877.0) | String(\"[31 36 27 113 83 113 104 122 38 80 80 38 99]\")",
    "fall: error: fell with 1 -> Number(12.0) | Number(367.0) | Number(1141.0) | Number(2.0) | Number(111166.0) | String(\"[31 36 27 113 83 113 104 122 38 80 80 38 99]\")",
    "run 20: Completed after 20 iterations, error: none -> Number(32.0) | Number(741.0) | Number(3037.0) | Number(2.0) | Number(886433.0) | String(\"[31 36 27 113 83 113 104 122 38 80 80 38 99 91 117 26 33 18 70 111 87 46 30 73 102 85 68 113 79 82 82 59 37]\")",
    "more locals: ran -> Number(32.0) | Number(1287.0) | Number(3037.0) | Number(2.0) | Number(689046.0) | String(\"[31 36 27 113 83 113 104 122 38 80 80 38 99 91 117 26 33 18 70 111 87 46 30 73 102 85 68 113 79 82 82 59 37]\")",
    "carefully: ran -> Number(32.0) | Number(1317.0) | Number(3037.0) | Number(2.0) | Number(957203.0) | String(\"[31 36 27 113 83 113 104 122 38 80 80 38 99 91 117 26 33 18 70 111 87 46 30 73 102 85 68 113 79 82 82 59 37 fell with 8]\")",
    "no locals: ran -> Number(32.0) | Number(1318.0) | Number(3037.0) | Number(2.0) | Number(638643.0) | String(\"[31 36 27 113 83 113 104 122 38 80 80 38 99 91 117 26 33 18 70 111 87 46 30 73 102 85 68 113 79 82 82 59 37 fell with 8]\")",
    "run 3: Completed after 3 iterations, error: none -> Number(35.0) | Number(1384.0) | Number(3531.0) | Number(2.0) | Number(207160.0) | String(\"[31 36 27 113 83 113 104 122 38 80 80 38 99 91 117 26 33 18 70 111 87 46 30 73 102 85 68 113 79 82 82 59 37 fell with 8 65 116 140]\")",
    "fall again: error: fell with 4 -> Number(35.0) | Number(1398.0) | Number(3531.0) | Number(2.0) | Number(620619.0) | String(\"[31 36 27 113 83 113 104 122 38 80 80 38 99 91 117 26 33 18 70 111 87 46 30 73 102 85 68 113 79 82 82 59 37 fell with 8 65 116 140]\")",
    "run 1: Completed after 1 iterations, error: none -> Number(36.0) | Number(1400.0) | Number(3550.0) | Number(2.0) | Number(300444.0) | String(\"[31 36 27 113 83 113 104 122 38 80 80 38 99 91 117 26 33 18 70 111 87 46 30 73 102 85 68 113 79 82 82 59 37 fell with 8 65 116 140 78]\")",
];

fn show(name: &str, log: &[String]) {
    for line in log {
        eprintln!("{name} | {line}");
    }
}

#[test]
fn presses_pass_on_room_and_no_values() {
    let bridge = logos_native_bridge::start().unwrap();
    let log = presses(&bridge);
    show("native", &log);
    assert_eq!(log, EXPECTED);
    // A second model in the same engine starts from nothing the first one left.
    assert_eq!(presses(&bridge), EXPECTED);
    bridge.shutdown().unwrap();
}

/// The same presses on the tree, on the closures and in machine code compiled at once: the
/// test above run again as a child process, as the engine's settings are fixed for a process.
#[test]
fn presses_pass_on_room_and_no_values_in_every_mode() {
    let exe = std::env::current_exe().unwrap();
    let mut modes: Vec<(&str, Vec<(&str, &str)>)> = vec![
        (
            "tree",
            vec![("LOGOS_NATIVE_CLOSURES", "0"), ("LOGOS_JIT", "0")],
        ),
        (
            "closures",
            vec![("LOGOS_NATIVE_CLOSURES", "1"), ("LOGOS_JIT", "0")],
        ),
    ];
    if cfg!(feature = "jit") {
        modes.push((
            "machine code at once",
            vec![
                ("LOGOS_NATIVE_CLOSURES", "1"),
                ("LOGOS_JIT", "1"),
                ("LOGOS_JIT_WARM", "0"),
                ("LOGOS_JIT_SYNC", "1"),
            ],
        ));
    }
    for (name, env) in modes {
        let mut child = std::process::Command::new(&exe);
        child.args([
            "--exact",
            "presses_pass_on_room_and_no_values",
            "--test-threads",
            "1",
        ]);
        for var in [
            "LOGOS_JIT",
            "LOGOS_NATIVE_CLOSURES",
            "LOGOS_JIT_WARM",
            "LOGOS_JIT_SYNC",
        ] {
            child.env_remove(var);
        }
        let ran = child.envs(env).output().unwrap();
        let out = String::from_utf8_lossy(&ran.stdout);
        assert!(
            ran.status.success() && out.contains("1 passed"),
            "{name}: {out} {}",
            String::from_utf8_lossy(&ran.stderr)
        );
    }
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn the_presses_match_between_the_engines() {
    let native = logos_native_bridge::start().unwrap();
    let home = find_netlogo_home(NETLOGO_VERSION).expect("NetLogo 7.0.4; set LOGOS_NETLOGO_HOME");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .ancestors()
                .nth(2)
                .unwrap()
                .join("bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let netlogo = Bridge::spawn(&BridgeConfig::new(home, NETLOGO_VERSION, jar)).expect("bridge");
    let (ours, theirs) = (presses(&native), presses(&netlogo));
    show("native ", &ours);
    show("NetLogo", &theirs);
    assert_eq!(theirs, EXPECTED, "NetLogo against the record");
    assert_eq!(ours, theirs, "the native engine against NetLogo");
    native.shutdown().unwrap();
    netlogo.shutdown().unwrap();
}
