//! How a BehaviorSpace run ends: the time limit, the stop condition, the metrics condition
//! and a `stop` in the go commands, in every combination, with the rows each leaves in the
//! table. The native runner's rows are fixed here; with NetLogo 7.0.4 and the bridge jar, an
//! ignored test runs the same experiments through NetLogo and compares step by step.
//!
//! ```text
//! cargo test -p logos-experiment --test limits -- --include-ignored --nocapture
//! ```

use std::path::{Path, PathBuf};
use std::sync::Arc;

use logos_bridge_client::protocol::LabRunResult;
use logos_bridge_client::{Bridge, BridgeConfig, find_netlogo_home};
use logos_experiment::native::{find_primitive_table, run_native};
use logos_experiment::runner::{
    ExperimentSource, RunHooks, RunOptions, RunOutcome, RunStart, run_experiment,
};
use logos_syntax::Language;

/// Four ways for `go` to end the run, each with `tick` in it:
/// `plain` never stops; `before` stops at the top once four ticks have passed; `after`
/// stops after its tick; `nested` is `after` in a procedure `go` calls; `fails` has an error
/// before its `stop`, which BehaviorSpace lists and goes on from, so the run is not stopped.
const CODE: &str = "to setup
  clear-all
  reset-ticks
end
to plain
  tick
end
to before
  if ticks >= 4 [ stop ]
  tick
end
to after
  tick
  if ticks >= 4 [ stop ]
end
to fails
  tick
  if ticks >= 4 [ let x item ticks [ 1 ] ]
  if ticks >= 4 [ stop ]
end
to nested
  step-nested
end
to step-nested
  tick
  if ticks >= 4 [ stop ]
end";

/// One experiment per combination of go commands and how the run is bounded.
fn experiments() -> Vec<(String, String)> {
    let mut all = Vec::new();
    for go in ["plain", "before", "after", "nested", "fails"] {
        for every in [false, true] {
            for limit in [0, 3, 4, 6] {
                for bound in ["", "exit", "condition", "both"] {
                    // `plain` and `nested` never stop, so they need a limit or an exit condition.
                    if matches!(go, "plain" | "nested" | "fails") && limit == 0 && bound != "exit" {
                        continue;
                    }
                    let name = format!("{go}-every{every}-limit{limit}-{bound}");
                    let extra = match bound {
                        "exit" => "<exitCondition>ticks &gt;= 5</exitCondition>",
                        "condition" => "<runMetricsCondition>ticks mod 2 = 0</runMetricsCondition>",
                        "both" => {
                            "<exitCondition>ticks &gt;= 5</exitCondition>                             <runMetricsCondition>ticks mod 2 = 0</runMetricsCondition>"
                        }
                        _ => "",
                    };
                    let xml = format!(
                        "<experiment name=\"{name}\" repetitions=\"1\" sequentialRunOrder=\"true\" \
                         runMetricsEveryStep=\"{every}\" timeLimit=\"{limit}\"><setup>setup</setup>\
                         <go>{go}</go>{extra}<metrics><metric>ticks</metric></metrics></experiment>"
                    );
                    all.push((name, xml));
                }
            }
        }
    }
    all
}

fn model_text() -> String {
    let body: String = experiments().into_iter().map(|(_, x)| x).collect();
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{CODE}]]></code>
  <widgets>
    <view x="0" wrappingAllowedX="true" y="0" frameRate="30.0" minPycor="-5" height="110" showTickCounter="true" patchSize="10.0" fontSize="10" wrappingAllowedY="true" width="110" tickCounterLabel="ticks" maxPycor="5" updateMode="1" maxPxcor="5" minPxcor="-5"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
  <experiments>{body}</experiments>
</model>
"#
    )
}

fn language() -> Arc<Language> {
    find_primitive_table(Path::new(env!("CARGO_MANIFEST_DIR")))
        .language()
        .expect("the table reads")
}

struct Quiet;
impl RunHooks for Quiet {
    fn before_run(&self, _worker: usize, _run: u64) -> Result<RunStart, String> {
        Ok(RunStart { seed: Some(1) })
    }
    fn done(&self, _e: &logos_bridge_client::protocol::LoadedExperiment, _o: &RunOutcome) {}
}

/// The steps measured and the steps taken, as the table shows them.
fn shape(r: &LabRunResult) -> (Vec<u64>, u64) {
    (r.measurements.iter().map(|m| m.step).collect(), r.steps)
}

fn setup() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("limits.nlogox");
    std::fs::write(&model, model_text()).unwrap();
    (dir, model)
}

fn native(model: &Path, name: &str) -> LabRunResult {
    let source = ExperimentSource {
        model: model.to_path_buf(),
        name: name.into(),
        file: None,
    };
    let outcome = run_native(&language(), &source, &RunOptions::default(), &Quiet)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    outcome.runs[0].result.clone()
}

/// The rows a run leaves, by hand from NetLogo's rules: a measurement at step 0 and after
/// each step when measuring every step (or when the condition holds); the metrics once at
/// the end otherwise; a step whose go ran `stop` is neither counted nor measured; the time
/// limit and the stop condition are checked before each step.
#[test]
fn rows_follow_netlogo_rules() {
    let (_dir, model) = setup();
    let cases = [
        // (experiment, measured steps, steps)
        ("plain-everytrue-limit3-", vec![0, 1, 2, 3], 3),
        ("plain-everyfalse-limit3-", vec![3], 3),
        ("plain-everytrue-limit0-exit", vec![0, 1, 2, 3, 4, 5], 5),
        ("before-everytrue-limit6-", vec![0, 1, 2, 3, 4], 4),
        ("after-everytrue-limit6-", vec![0, 1, 2, 3], 3),
        // An error before the `stop` leaves the step counted and measured, as in NetLogo.
        ("fails-everytrue-limit6-", vec![0, 1, 2, 3, 4, 5, 6], 6),
        // `stop` two procedures down ends only the inner one, so the run goes on.
        ("nested-everytrue-limit6-", vec![0, 1, 2, 3, 4, 5, 6], 6),
        ("after-everytrue-limit3-", vec![0, 1, 2, 3], 3),
        ("after-everytrue-limit4-", vec![0, 1, 2, 3], 3),
        ("after-everyfalse-limit6-", vec![3], 3),
        ("plain-everyfalse-limit6-condition", vec![0, 2, 4, 6], 6),
        // A metrics condition does not replace the measurement at the end of the run.
        ("plain-everyfalse-limit3-condition", vec![0, 2, 3], 3),
        ("after-everyfalse-limit6-condition", vec![0, 2, 3], 3),
        ("plain-everyfalse-limit0-exit", vec![5], 5),
    ];
    for (name, rows, steps) in cases {
        let r = native(&model, name);
        assert_eq!(shape(&r), (rows, steps), "{name}");
    }
}

fn bridge() -> Bridge {
    let home = find_netlogo_home("7.0.4").expect("NetLogo 7.0.4; set LOGOS_NETLOGO_HOME");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge starts")
}

/// Every combination, native against NetLogo: the same rows, steps and end.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn every_combination_matches_netlogo() {
    let (_dir, model) = setup();
    let bridge = bridge();
    let mut differ = Vec::new();
    for (name, _) in experiments() {
        let source = ExperimentSource {
            model: model.clone(),
            name: name.clone(),
            file: None,
        };
        let nl = run_experiment(
            &bridge,
            &source,
            &RunOptions::default(),
            &|_, _| {},
            &|_, _| {},
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"));
        let nl = &nl.runs[0].result;
        let lg = native(&model, &name);
        let same = shape(nl) == shape(&lg)
            && nl.reason == lg.reason
            && nl.measurements.iter().zip(&lg.measurements).all(|(a, b)| {
                a.values
                    .iter()
                    .zip(&b.values)
                    .all(|(x, y)| x.text == y.text)
            });
        eprintln!(
            "{} {name}: NetLogo {:?}, Logos {:?}",
            if same { "same   " } else { "DIFFERS" },
            shape(nl),
            shape(&lg)
        );
        if !same {
            differ.push(name);
        }
    }
    let _ = bridge.shutdown();
    assert!(differ.is_empty(), "differences: {differ:?}");
}
