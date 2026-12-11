//! NetLogo's limit on numbers: arithmetic whose
//! result is infinite or not a number is an error in NetLogo 7.0.4, and the engine reports the
//! same error in the same words for the same reporters.
//!
//! `native_errors_are_netlogos` needs no NetLogo: it compares the engine with the messages
//! recorded from NetLogo 7.0.4 below. `record_from_netlogo` asks NetLogo through the bridge
//! (`LOGOS_BRIDGE_JAR`, or `bridge/build/libs/logos-bridge-0.0.0.jar` in the repository) and
//! checks the recording still holds:
//!
//! ```text
//! cargo test -p logos-engine-native --release --test number_limit -- --ignored --nocapture
//! ```

mod common;

use common::{blank, with_big_stack};

/// Reporters and what NetLogo 7.0.4 reports for them: a number, or the error's message.
const RECORDED: &[(&str, &str)] = &[
    (
        "1e300 * 1e300",
        "math operation produced a number too large for NetLogo",
    ),
    (
        "10 ^ 400",
        "math operation produced a number too large for NetLogo",
    ),
    (
        "exp 1000",
        "math operation produced a number too large for NetLogo",
    ),
    (
        "1e308 + 1e308",
        "math operation produced a number too large for NetLogo",
    ),
    (
        "(0 - 1e308) - 1e308",
        "math operation produced a number too large for NetLogo",
    ),
    (
        "sum (list 1e308 1e308)",
        "math operation produced a number too large for NetLogo",
    ),
    (
        "reduce [ [a b] -> a * b ] (list 1e200 1e200)",
        "math operation produced a number too large for NetLogo",
    ),
    ("1e308 * 1", "1.0E308"),
    ("2 ^ 1023", "8.98846567431158E307"),
    ("1 / 0", "Division by zero."),
    (
        "0 ^ -1",
        "math operation produced a number too large for NetLogo",
    ),
    ("ln 0", "Can't take logarithm of 0."),
];

fn native(reporter: &str) -> String {
    let mut m = blank("");
    match m.report(reporter) {
        Ok(v) => logos_engine_native::dump::dump(m.world(), &v, true),
        Err(e) => e.to_string(),
    }
}

#[test]
fn native_errors_are_netlogos() {
    with_big_stack(|| {
        for (reporter, expected) in RECORDED {
            let got = native(reporter);
            assert_eq!(&got, expected, "{reporter}");
        }
    });
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn record_from_netlogo() {
    use logos_bridge_client::{Bridge, BridgeConfig};
    use std::path::{Path, PathBuf};

    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let home = logos_bridge_client::find_netlogo_home("7.0.4")
        .expect("NetLogo 7.0.4 isn't installed; set LOGOS_NETLOGO_HOME");
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge starts");
    let dir = std::env::temp_dir().join(format!("logos-number-limit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("limit.nlogox");
    std::fs::write(
        &file,
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="true" y="10" frameRate="30.0" minPycor="-2" height="439" showTickCounter="true" patchSize="13.0" fontSize="10" wrappingAllowedY="true" width="439" tickCounterLabel="ticks" maxPycor="2" updateMode="1" maxPxcor="2" minPxcor="-2"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#,
    )
    .unwrap();
    let open = bridge.open(&file).unwrap();
    assert!(open.compiled, "{:?}", open.errors);
    let mut mismatches = Vec::new();
    for (reporter, expected) in RECORDED {
        let observed = bridge.observe(open.workspace, &[reporter]).unwrap();
        let got = match observed.values.into_iter().next().unwrap() {
            Ok(v) => logos_protocol::display::display(&v, None),
            Err(e) => e.message.trim_start_matches("Runtime error: ").to_string(),
        };
        println!("{reporter}  =>  {got}");
        if got.split_whitespace().collect::<Vec<_>>()
            != expected.split_whitespace().collect::<Vec<_>>()
        {
            mismatches.push(format!(
                "{reporter}: NetLogo says {got:?}, recorded {expected:?}"
            ));
        }
    }
    bridge.dispose(open.workspace).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
