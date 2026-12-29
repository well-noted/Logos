//! `experiment.calibrate` and `experiment.calibration`: a two-wave ABC-SMC
//! calibration of a synthetic model, with no NetLogo. The engine answers a wave by writing the
//! results folder the app and `logos run` write, with the model's count a smooth function of
//! the two parameters.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;

use logos_capabilities::engine::{
    Access, ApplyResult, CommandResult, ExperimentProgress, Observed, RunRequest, RunResult,
};
use logos_capabilities::{
    ActivityEntry, Actor, CallError, Channel, Engine, Host, Layer, Permissions,
};
use logos_experiment::design::Design;
use logos_experiment::provenance::{Provenance, RunRecord};
use logos_experiment::results::{ResultsDir, RunMeta};
use logos_project::check::Environment;
use serde_json::json;

mod common;
use common::{Env, aa4, call};

const MODEL: &str = "AA4-Combined.nlogox";

fn truth(crowding: f64, fertility: f64) -> f64 {
    100.0 + 400.0 * fertility - 80.0 * (crowding - 0.4).powi(2)
}

/// What a run's seed adds to the model's count: the same for the same seed.
fn noise(seed: Option<f64>) -> f64 {
    seed.map_or(0.0, |s| ((s as u64 % 1000) as f64 - 500.0) / 100.0)
}

fn record(n: u64) -> RunRecord {
    RunRecord {
        run_number: n,
        started: "2026-10-29T09:00:00-07:00".into(),
        ended: "2026-10-29T09:00:01-07:00".into(),
        worker: 0,
        random_seed: None,
        seed: None,
        llm: None,
        design: None,
        provenance: Provenance {
            logos_version: "0.0.0".into(),
            netlogo_version: "7.0.4".into(),
            engine: None,
            tool: None,
            tool_version: None,
            netlogo_let_quirk: None,
            bridge_version: "0.0.0".into(),
            java_version: "17".into(),
            java_vendor: "x".into(),
            os: "linux".into(),
            arch: "x86_64".into(),
            files: Vec::new(),
            secrets: Vec::new(),
        },
    }
}

/// Runs a wave at once: one saved run for each row of the design table.
struct WaveEngine {
    started: Mutex<Vec<String>>,
}

impl WaveEngine {
    fn new() -> WaveEngine {
        WaveEngine {
            started: Mutex::new(Vec::new()),
        }
    }
}

fn unused() -> CallError {
    CallError::failed("not used by this test")
}

impl Engine for WaveEngine {
    fn command(&self, _: &Path, _: &str, _: &str) -> Result<CommandResult, CallError> {
        Err(unused())
    }
    fn run(&self, _: &Path, _: &RunRequest, _: &str) -> Result<RunResult, CallError> {
        Err(unused())
    }
    fn observe(&self, _: &Path, _: &[String], _: Access) -> Result<Vec<Observed>, CallError> {
        Err(unused())
    }
    fn snapshot(&self, _: &Path, _: Access) -> Result<Vec<u8>, CallError> {
        Err(unused())
    }
    fn apply(&self, _: &Path, _: bool, _: &str) -> Result<ApplyResult, CallError> {
        Err(unused())
    }
    fn experiment_start(
        &self,
        _: &Path,
        _: &str,
        _: Option<usize>,
        _: bool,
        _: &str,
    ) -> Result<String, CallError> {
        Err(unused())
    }
    fn experiment_start_design(
        &self,
        model: &Path,
        experiment: &str,
        design: &Design,
        out_dir: &Path,
        _: &str,
    ) -> Result<String, CallError> {
        let names: Vec<String> = design.ranges.iter().map(|r| r.name.clone()).collect();
        let seed_at = names.iter().position(|n| n == "random-seed");
        let meta = RunMeta {
            experiment: experiment.into(),
            model: model.to_path_buf(),
            project: model.parent().unwrap().to_path_buf(),
            setup_file: None,
            netlogo_version: "7.0.4".into(),
            run_count: design.table.len() as u64,
            variables: names.clone(),
            metrics: vec!["count households".into()],
            update_plots: false,
            created: "2026-10-29T09:00:00-07:00".into(),
            provenance: None,
            measuring: None,
        };
        let r = ResultsDir::create(out_dir, meta).map_err(|e| CallError::failed(e.to_string()))?;
        for (i, row) in design.table.iter().enumerate() {
            let n = i as u64 + 1;
            let settings: Vec<_> = names
                .iter()
                .zip(row)
                .map(|(name, v)| json!({"name": name, "value": v, "text": v.to_string()}))
                .collect();
            let run = logos_protocol::LabRunResult::from_json(&json!({
                "runNumber": n,
                "settings": settings,
                "reason": "completed",
                "steps": 10,
                "measurements": [
                    {"step": 10, "values": [{"value": truth(row[0], row[1]) + noise(seed_at.map(|k| row[k])), "text": "x"}]}
                ],
                "errors": [],
                "elapsedMillis": 1.0
            }))
            .unwrap();
            r.save_run(&run, &record(n))
                .map_err(|e| CallError::failed(e.to_string()))?;
        }
        let mut started = self.started.lock().unwrap();
        started.push(out_dir.file_name().unwrap().to_string_lossy().into());
        Ok(format!("w{}", started.len()))
    }
    fn experiment_progress(&self, id: &str) -> Result<ExperimentProgress, CallError> {
        Ok(ExperimentProgress {
            state: "finished".into(),
            done: 8,
            failed: 0,
            total: 8,
            results: id.into(),
        })
    }
    fn experiment_stop(&self, _: &str) -> Result<(), CallError> {
        Ok(())
    }
}

struct EngineHost {
    engine: WaveEngine,
}

impl Host for EngineHost {
    fn text(&self, path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }
    fn language(&self, _: &[String]) -> Option<Arc<logos_syntax::Language>> {
        None
    }
    fn compile(&self, _: &Path, _: &str) -> Option<Vec<logos_protocol::ModelError>> {
        None
    }
    fn environment(&self, _: &Path) -> Box<dyn Environment + '_> {
        Box::new(Env)
    }
    fn edit_model(
        &self,
        model: &Path,
        _: &str,
        edit: logos_capabilities::host::ModelEdit,
    ) -> Result<(String, String), CallError> {
        logos_capabilities::host::edit_file(model, edit)
    }
    fn record(&self, _: ActivityEntry) {}
    fn activity(&self) -> Vec<ActivityEntry> {
        Vec::new()
    }
    fn engine(&self) -> Option<&dyn Engine> {
        Some(&self.engine)
    }
}

#[test]
fn a_two_wave_abc_calibration_runs_and_is_read_back() {
    let dir = aa4();
    let layer = Layer::new(Box::new(EngineHost {
        engine: WaveEngine::new(),
    }));
    let s = layer.open_session(
        Actor::Client("test".into()),
        Channel::Api,
        Some(dir.path().to_path_buf()),
    );
    layer.set_permissions(
        s,
        Permissions {
            allow_all: true,
            ..Permissions::default()
        },
    );
    call(&layer, s, "project.open", json!({ "path": MODEL }));

    let started = call(
        &layer,
        s,
        "experiment.calibrate",
        json!({
            "action": "start",
            "experiment": "E3-crowding-sweep",
            "spec": {
                "method": {"kind": "abc-smc", "particles": 8, "waves": 2, "quantile": 0.5},
                "parameters": [
                    {"name": "crowding", "min": 0.0, "max": 1.0},
                    {"name": "fertility", "min": 0.1, "max": 0.3}
                ],
                "targets": [{"metric": "count households", "observed": truth(0.4, 0.2)}],
                "seed": 7
            }
        }),
    );
    assert_eq!(started["state"], "running", "{started}");
    assert_eq!(started["wave"], 1);
    assert_eq!(started["waves"], 2);
    assert_eq!(started["experimentId"], "w1");
    let folder = started["folder"].as_str().unwrap().to_owned();
    assert!(folder.starts_with("results/E3-crowding-sweep-calibration-"));

    // The first wave finished at once: reading it begins the second.
    let second = call(
        &layer,
        s,
        "experiment.calibrate",
        json!({ "action": "continue", "folder": folder }),
    );
    assert_eq!(second["state"], "running", "{second}");
    assert_eq!(second["wave"], 2);
    assert_eq!(second["experimentId"], "w2");
    assert_eq!(second["result"]["waves"], 1);

    let done = call(
        &layer,
        s,
        "experiment.calibrate",
        json!({ "action": "continue", "folder": folder }),
    );
    assert_eq!(done["state"], "finished", "{done}");
    assert_eq!(done["result"]["waves"], 2);
    assert_eq!(done["result"]["runs"], 16);
    assert_eq!(done["result"]["done"], true);
    assert!(
        done["result"]["bestDistance"].as_f64().unwrap() < 0.2,
        "{done}"
    );
    // Continuing a finished calibration changes nothing.
    let again = call(
        &layer,
        s,
        "experiment.calibrate",
        json!({ "action": "continue", "folder": folder }),
    );
    assert_eq!(again["state"], "finished");
    assert_eq!(again["result"]["waves"], 2);

    // The app's file: the calibration reads back with both waves.
    let read = call(
        &layer,
        s,
        "experiment.calibration",
        json!({ "folder": folder }),
    );
    assert_eq!(read["waves"].as_array().unwrap().len(), 2);
    assert_eq!(read["result"]["method"], "abc-smc");
    assert_eq!(read["waveInFlight"], false);
    let list = call(&layer, s, "experiment.calibration", json!({}));
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["folder"], folder);
    assert_eq!(list[0]["done"], true);

    // A folder outside the results is refused.
    let bad = layer.call(
        s,
        "experiment.calibration",
        json!({ "folder": "../elsewhere" }),
    );
    assert!(bad.is_err());
    let _: PathBuf = dir.path().to_path_buf();
}

fn session(dir: &Path) -> (Layer, u64) {
    let layer = Layer::new(Box::new(EngineHost {
        engine: WaveEngine::new(),
    }));
    let s = layer.open_session(
        Actor::Client("test".into()),
        Channel::Api,
        Some(dir.to_path_buf()),
    );
    layer.set_permissions(
        s,
        Permissions {
            allow_all: true,
            ..Permissions::default()
        },
    );
    call(&layer, s, "project.open", json!({ "path": MODEL }));
    (layer, s)
}

/// Starts a calibration and continues it until it says finished; the answers, in order.
fn run_to_end(layer: &Layer, s: u64, spec: serde_json::Value) -> Vec<serde_json::Value> {
    let mut answers = vec![call(
        layer,
        s,
        "experiment.calibrate",
        json!({"action": "start", "experiment": "E3-crowding-sweep", "spec": spec}),
    )];
    let folder = answers[0]["folder"].as_str().unwrap().to_owned();
    for _ in 0..200 {
        if answers.last().unwrap()["state"] == "finished" {
            return answers;
        }
        answers.push(call(
            layer,
            s,
            "experiment.calibrate",
            json!({"action": "continue", "folder": folder}),
        ));
    }
    panic!(
        "the calibration did not finish: {}",
        answers.last().unwrap()
    );
}

fn two_parameters() -> serde_json::Value {
    json!([
        {"name": "crowding", "min": 0.0, "max": 1.0},
        {"name": "fertility", "min": 0.1, "max": 0.3}
    ])
}

#[test]
fn simulated_annealing_and_differential_evolution_run_through_the_capability() {
    let dir = aa4();
    let (layer, s) = session(dir.path());
    let spec = |method: serde_json::Value| {
        json!({
            "method": method,
            "parameters": two_parameters(),
            "targets": [{"metric": "count households", "observed": truth(0.4, 0.2)}],
            "seed": 3
        })
    };
    let sa = run_to_end(
        &layer,
        s,
        spec(
            json!({"kind": "simulated-annealing", "iterations": 10, "initial_temperature": 1.0,
                    "cooling_rate": 0.9, "step_size": 0.3}),
        ),
    );
    let last = sa.last().unwrap();
    assert_eq!(last["result"]["method"], "simulated-annealing");
    assert_eq!(last["result"]["waves"], 10);
    assert!(last["result"]["bestDistance"].as_f64().unwrap().is_finite());

    let de = run_to_end(
        &layer,
        s,
        spec(
            json!({"kind": "differential-evolution", "population": 6, "f": 0.7, "cr": 0.9,
                    "generations": 3}),
        ),
    );
    let last = de.last().unwrap();
    assert_eq!(last["result"]["method"], "differential-evolution");
    assert_eq!(last["result"]["waves"], 3);
    assert!(last["result"]["bestDistance"].as_f64().unwrap().is_finite());

    // The capability says it offers both.
    let table = layer.table();
    let c = table
        .iter()
        .find(|c| c.name == "experiment.calibrate")
        .unwrap();
    for word in ["simulated annealing", "differential evolution"] {
        assert!(c.description.contains(word), "{}", c.description);
    }
    let schema = c.params.to_string();
    assert!(schema.contains("simulated-annealing") && schema.contains("differential-evolution"));
}

fn seeds_of(design: &Design) -> Vec<(Vec<f64>, f64)> {
    let k = design
        .ranges
        .iter()
        .position(|r| r.name == "random-seed")
        .unwrap();
    design
        .table
        .iter()
        .map(|row| (row[..k].to_vec(), row[k]))
        .collect()
}

#[test]
fn replicates_share_their_seeds_across_settings_and_grow_where_the_fit_is_uncertain() {
    let dir = aa4();
    let (layer, s) = session(dir.path());
    let spec = |half_width: f64| {
        json!({
            "method": {"kind": "abc-smc", "particles": 5, "waves": 1, "quantile": 0.5},
            "parameters": two_parameters(),
            "targets": [{"metric": "count households", "observed": truth(0.4, 0.2)}],
            "seed": 9,
            "replication": {"replicates": 3, "commonRandomNumbers": true,
                            "adaptive": {"halfWidth": half_width, "maxReplicates": 6}}
        })
    };
    // A half-width no seed-noise can meet: every setting gets the second round, then the cap.
    let answers = run_to_end(&layer, s, spec(1e-9));
    assert_eq!(answers.len(), 3, "{answers:?}");
    assert_eq!(answers[0]["state"], "running");
    assert_eq!(answers[1]["state"], "running");
    assert!(answers[1]["summary"].as_str().unwrap().contains("round 2"));
    assert_eq!(answers[2]["state"], "finished");
    // The engine saw wave 1 (3 seeds for each of 5 settings) and its second round (3 more).
    let folder = dir.path().join(answers[0]["folder"].as_str().unwrap());
    let (first_dir, second_dir) = (folder.join("wave-01"), folder.join("wave-01-r1"));
    assert!(first_dir.is_dir() && second_dir.is_dir());
    let designs = [read_design(&first_dir), read_design(&second_dir)];
    let first = seeds_of(&designs[0]);
    assert_eq!(first.len(), 15);
    let mut per_setting: Vec<Vec<f64>> = Vec::new();
    for chunk in first.chunks(3) {
        assert!(
            chunk.iter().all(|(p, _)| *p == chunk[0].0),
            "a setting's rows are together"
        );
        per_setting.push(chunk.iter().map(|(_, seed)| *seed).collect());
    }
    // Common random numbers: every setting ran with the same three seeds, all different.
    assert!(per_setting.iter().all(|seeds| *seeds == per_setting[0]));
    assert!(per_setting[0][0] != per_setting[0][1] && per_setting[0][1] != per_setting[0][2]);
    // The second round continues the replicate numbers: new seeds, again shared.
    let second = seeds_of(&designs[1]);
    assert_eq!(second.len(), 15);
    assert!(
        second
            .iter()
            .all(|(_, seed)| !per_setting[0].contains(seed))
    );

    // A half-width everything meets: the first round settles the wave.
    let answers = run_to_end(&layer, s, spec(1e9));
    assert_eq!(answers.len(), 2, "{answers:?}");
    assert_eq!(answers[1]["state"], "finished");
}

fn read_design(out_dir: &Path) -> Design {
    // The engine wrote one run per design row, with its settings, in run order.
    let r = ResultsDir::open(out_dir).unwrap();
    let mut runs = r.saved_runs().unwrap();
    runs.sort_by_key(|run| run.run_number);
    let names = r.meta.variables.clone();
    let table = runs
        .iter()
        .map(|run| {
            names
                .iter()
                .map(|n| {
                    run.settings
                        .iter()
                        .find(|st| &st.name == n)
                        .and_then(|st| st.cell.text.parse::<f64>().ok())
                        .unwrap()
                })
                .collect()
        })
        .collect();
    Design {
        ranges: names
            .into_iter()
            .map(|name| logos_experiment::design::VariableRange {
                name,
                min: 0.0,
                max: 1.0,
            })
            .collect(),
        table,
        ..Design::default()
    }
}

#[test]
fn replication_needs_an_experiment_that_runs_each_setting_once() {
    let dir = aa4();
    let model = dir.path().join(MODEL);
    let text = std::fs::read_to_string(&model).unwrap();
    let text = text.replace(
        "<experiment name=\"E3-crowding-sweep\" repetitions=\"1\"",
        "<experiment name=\"E3-crowding-sweep\" repetitions=\"3\"",
    );
    std::fs::write(&model, text).unwrap();
    let (layer, s) = session(dir.path());
    let err = layer
        .call(
            s,
            "experiment.calibrate",
            json!({"action": "start", "experiment": "E3-crowding-sweep", "spec": {
                "method": {"kind": "abc-smc", "particles": 5, "waves": 1, "quantile": 0.5},
                "parameters": two_parameters(),
                "targets": [{"metric": "count households", "observed": 1.0}],
                "replication": {"replicates": 3}
            }}),
        )
        .unwrap_err();
    assert!(err.message.contains("repetitions to 1"), "{}", err.message);
}

#[test]
fn the_hybrid_evolutionary_method_calibrates_through_the_capability() {
    let dir = aa4();
    let (layer, s) = session(dir.path());
    let spec = |seed: u64| {
        json!({
            "method": {"kind": "hybrid-evolutionary", "generations": 12, "restarts": 1,
                       "population": 8, "sigma": 0.3, "local_search": "both", "polish_waves": 14},
            "parameters": two_parameters(),
            "targets": [{"metric": "count households", "observed": truth(0.4, 0.2)}],
            "seed": seed
        })
    };
    let answers = run_to_end(&layer, s, spec(5));
    let last = answers.last().unwrap();
    assert_eq!(last["state"], "finished");
    assert_eq!(last["result"]["method"], "hybrid-evolutionary");
    // 12 generations of 8, then the polish: the fit is close (the count is 180 at the truth).
    assert!(
        last["result"]["bestDistance"].as_f64().unwrap() < 0.02,
        "{last}"
    );
    let best = last["result"]["best"].as_array().unwrap();
    assert!((best[1].as_f64().unwrap() - 0.2).abs() < 0.02, "{best:?}");
    // The same seed gives the same calibration, a different one a different path.
    let again = run_to_end(&layer, s, spec(5));
    assert_eq!(
        again.last().unwrap()["result"]["best"],
        last["result"]["best"]
    );
    let other = run_to_end(&layer, s, spec(6));
    assert_ne!(
        other.last().unwrap()["result"]["best"],
        last["result"]["best"]
    );
}

#[test]
fn morris_screening_fixes_the_parameter_the_model_does_not_use_then_fits_the_rest() {
    let dir = aa4();
    let (layer, s) = session(dir.path());
    let spec = json!({
        "method": {"kind": "morris-fit", "trajectories": 6, "levels": 4, "keep": 0.1,
                   "then": {"kind": "differential-evolution", "population": 8, "f": 0.7,
                            "cr": 0.9, "generations": 6}},
        "parameters": [
            {"name": "crowding", "min": 0.0, "max": 1.0},
            {"name": "fertility", "min": 0.1, "max": 0.3},
            {"name": "unused", "min": 0.0, "max": 1.0}
        ],
        "targets": [{"metric": "count households", "observed": truth(0.4, 0.2)}],
        "seed": 4
    });
    let answers = run_to_end(&layer, s, spec);
    let last = answers.last().unwrap();
    // One screening wave and the six of the fit.
    assert_eq!(last["waves"], 7, "{last}");
    assert_eq!(last["result"]["waves"], 7);
    assert_eq!(last["result"]["method"], "differential-evolution");
    let folder = last["folder"].as_str().unwrap();
    let read = call(
        &layer,
        s,
        "experiment.calibration",
        json!({ "folder": folder }),
    );
    let screening = &read["result"]["screening"];
    assert_eq!(screening["kept"], json!([true, true, false]), "{screening}");
    assert!(screening["muStar"][1].as_f64().unwrap() > screening["muStar"][0].as_f64().unwrap());
    assert_eq!(screening["muStar"][2], 0.0);
    let fixed = screening["fixed"][2].as_f64().unwrap();
    // After the screening wave the unused parameter never moves from where it was held.
    let waves = read["waves"].as_array().unwrap();
    assert_eq!(waves.len(), 7);
    for w in &waves[1..] {
        for p in w["points"].as_array().unwrap() {
            assert_eq!(p[2].as_f64().unwrap(), fixed);
        }
    }
    // And the first wave is the Morris design: 6 trajectories of 4 settings.
    assert_eq!(waves[0]["points"].as_array().unwrap().len(), 24);
    assert!(
        last["result"]["bestDistance"].as_f64().unwrap() < 0.05,
        "{last}"
    );
    // The spec as saved narrows the held parameter to its value, and the report keeps the range.
    assert_eq!(
        read["spec"]["parameters"][2]["min"],
        read["spec"]["parameters"][2]["max"]
    );
    assert_eq!(screening["original"][2]["max"], 1.0);
}
