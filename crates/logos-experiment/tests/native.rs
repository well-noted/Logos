//! The BehaviorSpace runner on the native engine: the timing of metrics, the end
//! of a run, seeds, workers and the table, on a small model; and, with NetLogo installed,
//! which of the conformance models it can't run.
//!
//! ```text
//! cargo test -p logos-experiment --test native -- --ignored --nocapture
//! ```

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use logos_bridge_client::protocol::{LabRunEnd, LabRunResult, LoadedExperiment, NlValue};
use logos_experiment::ExperimentOutcome;
use logos_experiment::native::{find_primitive_table, run_native, unsupported_primitives};
use logos_experiment::parquet::{FileInfo, read_parquet, write_parquet};
use logos_experiment::provenance::EngineIdentity;
use logos_experiment::runner::{ExperimentSource, RunHooks, RunOptions, RunOutcome, RunStart};
use logos_experiment::table::{Table, TableWriter};
use logos_syntax::Language;

const MODEL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[globals [ base total extra ]
to setup
  clear-turtles
  clear-patches
  create-turtles n [ setxy random-xcor random-ycor ]
  set total 0
  reset-ticks
end
to go
  if ticks >= 4 and stop-at-4? [ stop ]
  ask turtles [ fd 1 rt random 30 ]
  set total total + count turtles with [ xcor > 0 ]
  tick
end]]></code>
  <widgets>
    <view x="0" y="0" width="100" height="100" patchSize="5.0" minPxcor="-10" maxPxcor="10" minPycor="-10" maxPycor="10" wrappingAllowedX="true" wrappingAllowedY="true"></view>
    <slider x="0" y="0" width="100" height="40" min="0" max="50" default="5.0" step="1" variable="n" display="n" direction="Horizontal"></slider>
    <switch x="0" y="0" width="100" height="40" on="false" variable="stop-at-4?" display="stop-at-4?"></switch>
  </widgets>
  <info></info>
  <experiments>
    <experiment name="end" repetitions="2" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="10">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>count turtles</metric><metric>ticks</metric></metrics>
      <constants><enumeratedValueSet variable="n"><value value="3"></value><value value="5"></value></enumeratedValueSet></constants>
    </experiment>
    <experiment name="every" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="true" timeLimit="5">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>ticks</metric></metrics>
    </experiment>
    <experiment name="condition" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="6">
      <setup>setup</setup>
      <go>go</go>
      <runMetricsCondition>ticks mod 2 = 0</runMetricsCondition>
      <metrics><metric>ticks</metric></metrics>
    </experiment>
    <experiment name="exit" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false">
      <setup>setup</setup>
      <go>go</go>
      <exitCondition>ticks &gt;= 3</exitCondition>
      <metrics><metric>ticks</metric></metrics>
    </experiment>
    <experiment name="stop" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="100">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>ticks</metric></metrics>
      <constants><enumeratedValueSet variable="stop-at-4?"><value value="true"></value></enumeratedValueSet></constants>
    </experiment>
    <experiment name="seeds" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="20">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>sum [xcor] of turtles</metric></metrics>
      <constants><enumeratedValueSet variable="random-seed"><value value="1"></value><value value="1"></value><value value="2"></value></enumeratedValueSet></constants>
    </experiment>
    <experiment name="seeds-noisy" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="true" timeLimit="20">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>random 1000</metric><metric>sum [xcor] of turtles</metric></metrics>
      <constants><enumeratedValueSet variable="random-seed"><value value="1"></value><value value="1"></value><value value="2"></value></enumeratedValueSet></constants>
    </experiment>
    <experiment name="no-variable" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="3">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>ticks</metric></metrics>
      <constants><enumeratedValueSet variable="nonexistent"><value value="1"></value></enumeratedValueSet></constants>
    </experiment>
    <experiment name="pre-post" repetitions="2" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="1">
      <preExperiment>set base 100</preExperiment>
      <setup>setup</setup>
      <go>go</go>
      <postRun>set base base + 1</postRun>
      <metrics><metric>base</metric></metrics>
    </experiment>
    <experiment name="bad-metric" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="1">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>1 / 0</metric><metric>ticks</metric></metrics>
    </experiment>
    <experiment name="bs-reporters" repetitions="2" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="1">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>behaviorspace-run-number</metric><metric>behaviorspace-experiment-name</metric></metrics>
    </experiment>
    <experiment name="go-fails" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="5">
      <setup>setup</setup>
      <go>let x 1 / 0</go>
      <metrics><metric>ticks</metric></metrics>
    </experiment>
    <experiment name="sub" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="1">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>count turtles</metric><metric>base</metric></metrics>
      <constants>
        <enumeratedValueSet variable="n"><value value="3"></value></enumeratedValueSet>
        <enumeratedValueSet variable="base"><value value="1"></value><value value="2"></value></enumeratedValueSet>
      </constants>
      <subExperiments>
        <subExperiment><enumeratedValueSet variable="n"><value value="4"></value><value value="5"></value></enumeratedValueSet></subExperiment>
        <subExperiment><enumeratedValueSet variable="base"><value value="7"></value></enumeratedValueSet></subExperiment>
      </subExperiments>
    </experiment>
    <experiment name="sub-unset" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="1">
      <setup>setup</setup>
      <go>go</go>
      <metrics><metric>count turtles</metric></metrics>
      <constants><enumeratedValueSet variable="n"><value value="3"></value></enumeratedValueSet></constants>
      <subExperiments>
        <subExperiment><enumeratedValueSet variable="n"><value value="4"></value></enumeratedValueSet></subExperiment>
        <subExperiment><enumeratedValueSet variable="extra"><value value="9"></value></enumeratedValueSet></subExperiment>
      </subExperiments>
    </experiment>
  </experiments>
</model>"#;

fn language() -> Arc<Language> {
    find_primitive_table(Path::new(env!("CARGO_MANIFEST_DIR")))
        .language()
        .expect("the table reads")
}

#[derive(Default)]
struct Collect {
    runs: Mutex<Vec<LabRunResult>>,
    seed: Option<i64>,
    /// (run, steps) from each progress report.
    progress: Mutex<Vec<(u64, u64)>>,
}

impl RunHooks for Collect {
    fn before_run(&self, _worker: usize, _run: u64) -> Result<RunStart, String> {
        Ok(RunStart { seed: self.seed })
    }
    fn done(&self, _e: &LoadedExperiment, o: &RunOutcome) {
        self.runs.lock().unwrap().push(o.result.clone());
    }
    fn progress(&self, _worker: usize, run: u64, steps: u64, _elapsed_millis: f64) {
        self.progress.lock().unwrap().push((run, steps));
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    model: PathBuf,
    language: Arc<Language>,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("test.nlogox");
    std::fs::write(&model, MODEL).unwrap();
    Fixture {
        _dir: dir,
        model,
        language: language(),
    }
}

fn run_with(
    f: &Fixture,
    name: &str,
    workers: usize,
    seed: Option<i64>,
) -> (ExperimentOutcome, Vec<LabRunResult>) {
    let source = ExperimentSource {
        model: f.model.clone(),
        name: name.into(),
        file: None,
    };
    let hooks = Collect {
        seed,
        ..Collect::default()
    };
    let options = RunOptions {
        workers,
        ..RunOptions::default()
    };
    let outcome = run_native(&f.language, &source, &options, &hooks)
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut runs = hooks.runs.into_inner().unwrap();
    runs.sort_by_key(|r| r.run_number);
    (outcome, runs)
}

fn run(f: &Fixture, name: &str, workers: usize) -> (ExperimentOutcome, Vec<LabRunResult>) {
    run_with(f, name, workers, None)
}

fn texts(r: &LabRunResult) -> Vec<(u64, Vec<String>)> {
    r.measurements
        .iter()
        .map(|m| (m.step, m.values.iter().map(|c| c.text.clone()).collect()))
        .collect()
}

fn s(x: &str) -> String {
    x.to_string()
}

#[test]
fn metrics_are_measured_once_at_the_end() {
    let f = fixture();
    let (outcome, runs) = run(&f, "end", 1);
    assert_eq!(runs.len(), 4);
    // Two values of n, each twice, in BehaviorSpace order.
    let n: Vec<&str> = runs
        .iter()
        .map(|r| r.settings[0].cell.text.as_str())
        .collect();
    assert_eq!(n, ["3", "3", "5", "5"]);
    for (r, turtles) in runs.iter().zip(["3", "3", "5", "5"]) {
        assert_eq!(r.reason, LabRunEnd::Completed);
        assert_eq!(r.steps, 10);
        assert_eq!(texts(r), [(10, vec![s(turtles), s("10")])]);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
    }
    assert_eq!(outcome.experiment.variables, ["n"]);
    assert_eq!(outcome.experiment.metrics, ["count turtles", "ticks"]);
    assert_eq!(outcome.experiment.world_dimensions.max_pxcor, 10);
}

#[test]
fn a_run_in_progress_reports_its_steps() {
    let f = fixture();
    let source = ExperimentSource {
        model: f.model.clone(),
        name: "end".into(),
        file: None,
    };
    let hooks = Collect::default();
    run_native(&f.language, &source, &RunOptions::default(), &hooks).unwrap();
    // Each run reports after its first step, then a few times a second.
    let progress = hooks.progress.into_inner().unwrap();
    for run in 1..=4 {
        let steps: Vec<u64> = progress
            .iter()
            .filter(|(r, _)| *r == run)
            .map(|(_, s)| *s)
            .collect();
        assert_eq!(steps.first(), Some(&1), "run {run}: {progress:?}");
        assert!(steps.iter().all(|s| (1..=10).contains(s)), "{progress:?}");
    }
}

#[test]
fn every_step_measures_after_setup_and_each_step() {
    let f = fixture();
    let (_, runs) = run(&f, "every", 1);
    let steps: Vec<(u64, Vec<String>)> = (0..=5).map(|k| (k, vec![k.to_string()])).collect();
    assert_eq!(texts(&runs[0]), steps);
    assert_eq!(runs[0].steps, 5);
}

#[test]
fn a_metrics_condition_measures_when_true_and_not_again_at_the_end() {
    let f = fixture();
    let (_, runs) = run(&f, "condition", 1);
    let steps: Vec<u64> = runs[0].measurements.iter().map(|m| m.step).collect();
    assert_eq!(steps, [0, 2, 4, 6]);
}

#[test]
fn the_stop_condition_ends_the_run() {
    let f = fixture();
    let (_, runs) = run(&f, "exit", 1);
    assert_eq!(runs[0].steps, 3);
    assert_eq!(texts(&runs[0]), [(3, vec![s("3")])]);
    assert_eq!(runs[0].reason, LabRunEnd::Completed);
}

#[test]
fn stop_in_go_ends_the_run() {
    // As NetLogo 7.0.4 does (checked on Fire): four steps tick, the fifth runs `stop`, and that
    // step is neither counted nor measured.
    let f = fixture();
    let (_, runs) = run(&f, "stop", 1);
    assert_eq!(runs[0].reason, LabRunEnd::Completed);
    assert_eq!(runs[0].steps, 4);
    assert_eq!(texts(&runs[0]), [(4, vec![s("4")])]);
}

#[test]
fn the_same_seed_gives_the_same_run_and_measuring_never_changes_it() {
    let f = fixture();
    let (_, plain) = run(&f, "seeds", 1);
    let (_, noisy) = run(&f, "seeds-noisy", 1);
    let end = |r: &LabRunResult| {
        r.measurements
            .last()
            .unwrap()
            .values
            .last()
            .unwrap()
            .text
            .clone()
    };
    assert_eq!(end(&plain[0]), end(&plain[1]));
    assert_ne!(end(&plain[0]), end(&plain[2]));
    // The noisy experiment draws `random 1000` after every step, on a clone of the generator,
    // so the world ends where the plain run's did.
    for i in 0..3 {
        assert_eq!(end(&plain[i]), end(&noisy[i]), "run {}", i + 1);
    }
    // Each draw starts from the generator as it is, so a draw after step k is the one
    // after step k + 1 only if the run's own draws didn't move it: they did.
    let draws: Vec<String> = noisy[0]
        .measurements
        .iter()
        .map(|m| m.values[0].text.clone())
        .collect();
    assert!(draws.iter().any(|d| d != &draws[0]), "{draws:?}");
}

#[test]
fn a_seed_from_the_caller_seeds_the_run() {
    let f = fixture();
    // Runs 1 and 2 of "end" have the same settings and no seed of their own, so only the
    // caller's seed makes them alike.
    let (_, runs) = run_with(&f, "end", 1, Some(9));
    assert_eq!(texts(&runs[0]), texts(&runs[1]));
}

#[test]
fn several_workers_give_the_same_results_as_one() {
    let f = fixture();
    let (_, one) = run(&f, "seeds", 1);
    let (_, three) = run(&f, "seeds", 3);
    let all = |runs: &[LabRunResult]| runs.iter().map(texts).collect::<Vec<_>>();
    assert_eq!(all(&one), all(&three));
}

#[test]
fn a_variable_the_model_lacks_fails_the_run() {
    let f = fixture();
    let (_, runs) = run(&f, "no-variable", 1);
    assert_eq!(runs[0].reason, LabRunEnd::Failed);
    assert!(!runs[0].errors.is_empty());
}

#[test]
fn pre_experiment_and_post_run_commands_run() {
    let f = fixture();
    let (outcome, runs) = run(&f, "pre-post", 1);
    // `base` is set before the first run, and the post-run commands add 1 after each, in a
    // workspace the second run reuses.
    assert_eq!(runs[0].measurements[0].values[0].text, "100");
    assert_eq!(runs[1].measurements[0].values[0].text, "101");
    assert!(outcome.pre_experiment_error.is_none());
    assert!(outcome.post_experiment_error.is_none());
}

#[test]
fn a_failed_metric_is_written_as_netlogo_writes_it() {
    let f = fixture();
    let (_, runs) = run(&f, "bad-metric", 1);
    let v = &runs[0].measurements[0].values;
    assert_eq!(v[0].text, "<RuntimePrimitiveException>");
    assert!(v[0].value.is_err());
    assert_eq!(v[1].text, "1");
    assert_eq!(runs[0].reason, LabRunEnd::Completed);
}

#[test]
fn a_run_knows_its_number_and_its_experiment() {
    let f = fixture();
    let (_, runs) = run(&f, "bs-reporters", 2);
    let seen: Vec<Vec<(u64, Vec<String>)>> = runs.iter().map(texts).collect();
    assert_eq!(
        seen,
        [
            vec![(1, vec![s("1"), s("bs-reporters")])],
            vec![(1, vec![s("2"), s("bs-reporters")])],
        ]
    );
}

#[test]
fn an_error_in_go_is_listed_and_the_run_goes_on() {
    let f = fixture();
    let (_, runs) = run(&f, "go-fails", 1);
    // The error is listed once per step that fails, and the run goes on to its time limit.
    assert_eq!(runs[0].reason, LabRunEnd::Completed);
    assert_eq!(runs[0].errors.len(), 5);
    assert_eq!(runs[0].steps, 5);
    assert_eq!(runs[0].measurements.len(), 1);
}

#[test]
fn the_table_has_the_bridges_columns() {
    let f = fixture();
    let (outcome, runs) = run(&f, "every", 1);
    let mut table = TableWriter::append(Vec::new(), &outcome.experiment);
    for r in &runs {
        table.write_run(r).unwrap();
    }
    let text = String::from_utf8(table.into_inner()).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.len() >= 6, "{text}");
    assert_eq!(lines[0], "\"1\",\"0\",\"0\"");
    assert_eq!(lines.len(), 6);
}

#[test]
fn a_run_survives_the_results_folder() {
    // `raw` is what the results folder keeps; a resumed experiment reads it back.
    let f = fixture();
    let (_, runs) = run(&f, "end", 1);
    for r in &runs {
        let back = LabRunResult::from_json(&r.raw).unwrap();
        assert_eq!(texts(&back), texts(r));
        assert_eq!(back.reason, r.reason);
        assert_eq!(back.steps, r.steps);
        assert_eq!(back.settings, r.settings);
    }
}

#[test]
fn a_model_using_a_missing_primitive_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("missing.nlogox");
    std::fs::write(
        &model,
        MODEL.replace(
            "to go\n",
            "to add-client\n  __hubnet-create-client\nend\nto go\n",
        ),
    )
    .unwrap();
    let names = unsupported_primitives(&language(), &model).unwrap();
    assert!(
        names.iter().any(|n| n.contains("__hubnet-create-client")),
        "{names:?}"
    );
    let source = ExperimentSource {
        model,
        name: "end".into(),
        file: None,
    };
    let err = run_native(
        &language(),
        &source,
        &RunOptions::default(),
        &Collect::default(),
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("native engine doesn't support"),
        "{err}"
    );
}

/// Which conformance models the runner can't run, by the primitives they use that the
/// engine lacks. Reads the models from the NetLogo install; run with `--ignored`.
#[test]
#[ignore = "reads the Models Library from a NetLogo install"]
fn which_conformance_models_cannot_run_yet() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let manifest: toml_edit::DocumentMut = std::fs::read_to_string(corpus.join("manifest.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let list: toml_edit::DocumentMut = std::fs::read_to_string(corpus.join("conformance.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let home = logos_bridge_client::find_netlogo_home("7.0.4");
    let language = language();
    let (mut ok, mut blocked) = (Vec::new(), Vec::new());
    for entry in list["model"].as_array_of_tables().unwrap().iter() {
        let id = entry["id"].as_str().unwrap();
        let m = manifest["model"]
            .as_array_of_tables()
            .unwrap()
            .iter()
            .find(|m| m["id"].as_str() == Some(id))
            .unwrap_or_else(|| panic!("{id} is not in the manifest"));
        let path = m["path"].as_str().unwrap();
        let file = if m["source"].as_str() == Some("netlogo-install") {
            match &home {
                Some(h) => h.join(path),
                None => continue,
            }
        } else {
            corpus.join(path)
        };
        match unsupported_primitives(&language, &file) {
            Ok(missing) if missing.is_empty() => ok.push(id.to_owned()),
            Ok(missing) => blocked.push(format!("{id}: {}", missing.join(", "))),
            Err(e) => blocked.push(format!("{id}: {e}")),
        }
    }
    println!(
        "can run on the native engine ({}): {}",
        ok.len(),
        ok.join(", ")
    );
    println!("cannot run yet ({}):", blocked.len());
    for b in &blocked {
        println!("  {b}");
    }
}

/// NetLogo's Fire model with experiments added, to run on both engines.
fn fire_with_experiments() -> Option<(tempfile::TempDir, PathBuf)> {
    let home = logos_bridge_client::find_netlogo_home("7.0.4")?;
    let fire = std::fs::read_to_string(home.join("models/Sample Models/Earth Science/Fire.nlogox"))
        .ok()?;
    let metrics = "<metrics><metric>count patches with [ pcolor = green ]</metric>\
                   <metric>count patches with [ pcolor = red ]</metric><metric>ticks</metric></metrics>";
    let values = |variable: &str, list: &str| {
        let each: String = list
            .split(' ')
            .map(|v| format!("<value value=\"{v}\"/>"))
            .collect();
        format!("<enumeratedValueSet variable=\"{variable}\">{each}</enumeratedValueSet>")
    };
    let experiment =
        |name: &str, every: bool, limit: u32, extra: &str, seeds: &str, density: &str| {
            let limit = if limit > 0 {
                format!(" timeLimit=\"{limit}\"")
            } else {
                String::new()
            };
            format!(
                "<experiment name=\"{name}\" repetitions=\"1\" sequentialRunOrder=\"true\" \
             runMetricsEveryStep=\"{every}\"{limit}><setup>setup</setup><go>go</go>{extra}{metrics}\
             <constants>{}{}</constants></experiment>",
                values("density", density),
                values("random-seed", seeds)
            )
        };
    let all = [
        experiment("end", false, 30, "", "1 2", "57 61"),
        experiment("every", true, 10, "", "3", "60"),
        experiment(
            "condition",
            false,
            12,
            "<runMetricsCondition>ticks mod 3 = 0</runMetricsCondition>",
            "4",
            "62",
        ),
        experiment("natural-stop", false, 0, "", "5 6", "70"),
        experiment(
            "exit",
            false,
            0,
            "<exitCondition>ticks &gt;= 7</exitCondition>",
            "7",
            "70",
        ),
        experiment("every-stop", true, 0, "", "8", "65"),
        // A metric that fails, and a `go` that fails in its fourth step.
        experiment("bad-metric", false, 3, "", "9", "60").replace(
            "<metric>ticks</metric>",
            "<metric>1 / (ticks - ticks)</metric><metric>ticks</metric>",
        ),
        experiment("go-error", false, 8, "", "10", "60")
            .replace("<go>go</go>", "<go>go let x 1 / (ticks - 3)</go>"),
        experiment("go-error-every", true, 6, "", "11", "60")
            .replace("<go>go</go>", "<go>go let x 1 / (ticks - 3)</go>"),
        experiment("setup-error", false, 4, "", "12", "60").replace(
            "<setup>setup</setup>",
            "<setup>setup let x 1 / (ticks - ticks)</setup>",
        ),
        experiment("setup-error-every", true, 4, "", "13", "60").replace(
            "<setup>setup</setup>",
            "<setup>setup let x 1 / (ticks - ticks)</setup>",
        ),
    ]
    .concat();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fire.nlogox");
    std::fs::write(
        &path,
        fire.replace(
            "</model>",
            &format!("<experiments>{all}</experiments>\n</model>"),
        ),
    )
    .unwrap();
    Some((dir, path))
}

/// The same experiments, on NetLogo through the bridge and on the native engine, give the same
/// runs: the same settings, steps, end, and the same rows at the same steps with the same
/// text. Covers measuring at every step, at the end and by a condition, the stop condition,
/// the time limit, and `go` stopping itself. Needs NetLogo 7.0.4 and the bridge jar
/// (`bridge/build/libs/logos-bridge-0.0.0.jar`, or `LOGOS_BRIDGE_JAR`).
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn fire_experiments_match_netlogo() {
    let Some((_dir, model)) = fire_with_experiments() else {
        panic!("NetLogo 7.0.4 isn't installed; set LOGOS_NETLOGO_HOME");
    };
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let home = logos_bridge_client::find_netlogo_home("7.0.4").unwrap();
    let bridge = logos_bridge_client::Bridge::spawn(&logos_bridge_client::BridgeConfig::new(
        home, "7.0.4", jar,
    ))
    .expect("the bridge starts");
    let language = language();
    for name in [
        "end",
        "every",
        "condition",
        "natural-stop",
        "exit",
        "every-stop",
        "bad-metric",
        "go-error",
        "go-error-every",
        "setup-error",
        "setup-error-every",
    ] {
        let source = ExperimentSource {
            model: model.clone(),
            name: name.into(),
            file: None,
        };
        let options = RunOptions::default();
        let on_netlogo =
            logos_experiment::run_experiment(&bridge, &source, &options, &|_, _| {}, &|_, _| {})
                .unwrap_or_else(|e| panic!("{name} on NetLogo: {e}"));
        let on_native = run_native(&language, &source, &options, &Collect::default())
            .unwrap_or_else(|e| panic!("{name} natively: {e}"));
        assert_eq!(
            on_netlogo.experiment.variables, on_native.experiment.variables,
            "{name}"
        );
        assert_eq!(
            on_netlogo.experiment.metrics, on_native.experiment.metrics,
            "{name}"
        );
        assert_eq!(on_netlogo.runs.len(), on_native.runs.len(), "{name}");
        for (a, b) in on_netlogo.runs.iter().zip(&on_native.runs) {
            let (a, b) = (&a.result, &b.result);
            assert_eq!(
                (a.run_number, a.reason, a.steps),
                (b.run_number, b.reason, b.steps),
                "{name}"
            );
            assert_eq!(a.settings, b.settings, "{name} run {}", a.run_number);
            assert_eq!(texts(a), texts(b), "{name} run {}", a.run_number);
            assert_eq!(a.errors, b.errors, "{name} run {}", a.run_number);
        }
        println!("{name}: {} runs match", on_native.runs.len());
    }
    // A variable the model lacks fails each run, on both.
    let source = ExperimentSource {
        model: model.clone(),
        name: "end".into(),
        file: None,
    };
    let broken = std::fs::read_to_string(&model).unwrap().replace(
        "<enumeratedValueSet variable=\"density\">",
        "<enumeratedValueSet variable=\"nonexistent\">",
    );
    let broken_path = model.with_file_name("broken.nlogox");
    std::fs::write(&broken_path, broken).unwrap();
    let source = ExperimentSource {
        model: broken_path,
        ..source
    };
    let a = logos_experiment::run_experiment(
        &bridge,
        &source,
        &RunOptions::default(),
        &|_, _| {},
        &|_, _| {},
    );
    let b = run_native(
        &language,
        &source,
        &RunOptions::default(),
        &Collect::default(),
    );
    let (a, b) = (a.unwrap(), b.unwrap());
    for (a, b) in a.runs.iter().zip(&b.runs) {
        assert_eq!(a.result.reason, LabRunEnd::Failed);
        assert_eq!(b.result.reason, LabRunEnd::Failed);
        assert_eq!(a.result.steps, b.result.steps);
        assert_eq!(a.result.errors, b.result.errors);
    }
    assert_eq!(a.runs.len(), b.runs.len());
    let _ = bridge.shutdown();
}

#[test]
fn a_hubnet_activity_built_from_its_file_knows_its_client_widgets() {
    // A HubNet activity built without its client interface would fail `hubnet-broadcast` to a
    // client monitor with no client logged in (Polling HubNet's "Current Question"). NetLogo
    // 7.0.4 takes a monitor's label as a tag and refuses one no client widget has (`crates/logos-native-bridge/tests/data/hubnet.json`).
    // SAFETY: the tests that start a HubNet server set the same value.
    unsafe { std::env::set_var("LOGOS_HUBNET_ADDRESS", "127.0.0.1") };
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Polling.nlogox");
    std::fs::write(
        &file,
        MODEL.replace(
            "  <info></info>",
            "  <hubNetClient>\n    <monitor x=\"4\" precision=\"3\" y=\"35\" height=\"49\" \
             fontSize=\"11\" display=\"Current Question\" width=\"385\" sizeVersion=\"0\">\
             </monitor>\n  </hubNetClient>\n  <info></info>",
        ),
    )
    .unwrap();
    let mut model = logos_experiment::native::build_model(&language(), &file, 1).unwrap();
    model
        .run("hubnet-reset hubnet-broadcast \"Current Question\" \"Which?\"")
        .unwrap();
    let err = model
        .run("hubnet-broadcast \"no-such-widget\" 1")
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "no-such-widget is not a valid tag on the client."
    );
}

/// A sub-experiment's value for a constant goes under that constant's column, as in NetLogo
/// 7.0.4's table.
#[test]
fn sub_experiment_settings_are_written_under_their_own_columns() {
    let f = fixture();
    let (outcome, runs) = run(&f, "sub", 1);
    let mut table = TableWriter::new(
        Vec::new(),
        "native-0.0.0",
        "test.nlogox",
        &outcome.experiment,
    )
    .unwrap();
    for r in &runs {
        table.write_run(r).unwrap();
    }
    let table = Table::parse(&String::from_utf8(table.into_inner()).unwrap()).unwrap();
    assert_eq!(
        table.columns,
        [
            "[run number]",
            "n",
            "base",
            "[step]",
            "count turtles",
            "base"
        ]
    );
    let expected = [
        ["1", "4", "1", "1", "4", "1"],
        ["2", "4", "2", "1", "4", "2"],
        ["3", "5", "1", "1", "5", "1"],
        ["4", "5", "2", "1", "5", "2"],
        ["5", "3", "7", "1", "3", "7"],
    ];
    assert_eq!(table.rows, expected);

    let path = f.model.with_file_name("results.parquet");
    let refs: Vec<&LabRunResult> = runs.iter().collect();
    let identity = EngineIdentity::from_label("native-0.0.0");
    let info = FileInfo {
        model_path: "test.nlogox",
        netlogo_version: "native-0.0.0",
        identity: &identity,
    };
    write_parquet(&path, &outcome.experiment, &refs, &info).unwrap();
    let back = read_parquet(&path).unwrap();
    assert_eq!(back.columns[1..3], ["n", "base"]);
    let number = |x: f64| Some(NlValue::Number(x));
    assert_eq!(back.rows[0][1..3], [number(4.0), number(1.0)]);
    assert_eq!(back.rows[4][1..3], [number(3.0), number(7.0)]);
}

/// NetLogo gives a variable no value in the runs of a sub-experiment that doesn't set it,
/// which the native engine can't do, so it refuses before any run.
#[test]
fn a_variable_some_sub_experiments_leave_unset_is_refused() {
    let f = fixture();
    let source = ExperimentSource {
        model: f.model.clone(),
        name: "sub-unset".into(),
        file: None,
    };
    let hooks = Collect::default();
    let why = run_native(&f.language, &source, &RunOptions::default(), &hooks)
        .map(|_| ())
        .unwrap_err()
        .to_string();
    assert!(
        why.starts_with("experiment `sub-unset` doesn't set extra"),
        "{why}"
    );
    assert!(why.contains("--engine netlogo"), "{why}");
    assert!(hooks.runs.into_inner().unwrap().is_empty());
}
