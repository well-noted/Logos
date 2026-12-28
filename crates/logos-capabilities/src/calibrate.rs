//! `experiment.calibrate` and `experiment.calibration`: adaptive calibration for the assistant, MCP and Python, over the same `calibration.json` the app saves.
//!
//! A calibration runs in waves, each an experiment whose design table is the wave's parameter
//! sets. A call does not wait for a wave: `start` begins the first wave and `continue` reads
//! the wave that finished, saves it and begins the next, so the caller polls
//! `experiment.progress` between calls. What the call is waiting for is kept in the
//! calibration's folder (`calibrate-wave.json`), so a calibration can be continued after
//! Logos restarts.

use std::path::{Path, PathBuf};

use logos_experiment::calibration::{Ask, Calibration, Spec, collect_rounds, wave_runs};
use logos_experiment::design::Design;
use logos_experiment::results::ResultsDir;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{CallError, Capability, Category, Context, Entry, ErrorKind, entry};

pub(crate) fn entries() -> Vec<Entry> {
    vec![
        entry::<ExperimentCalibrate>(),
        entry::<ExperimentCalibration>(),
    ]
}

/// The app's file for a calibration's state.
const STATE_FILE: &str = "calibration.json";
/// The wave this capability started and has not yet read.
const WAVE_FILE: &str = "calibrate-wave.json";

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum CalibrateAction {
    /// Begin a calibration and its first wave.
    Start,
    /// Read the wave that finished and begin the next.
    Continue,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalibrateParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    pub action: CalibrateAction,
    /// `start`: the BehaviorSpace experiment whose settings, engine and metrics each wave
    /// runs with. `continue`: only for a calibration the app started.
    pub experiment: Option<String>,
    /// `start`: what to calibrate, as the app saves it: `method` (an object with `kind` of
    /// `abc-smc` with `particles`, `waves` and `quantile`; `nsga2` with `population` and
    /// `generations`; `gp-ei` with `initial`, `batch` and `waves`; `simulated-annealing` with
    /// `iterations`, `initial_temperature`, `cooling_rate` and `step_size`;
    /// `differential-evolution` with `population`, `f`, `cr` and `generations`;
    /// `hybrid-evolutionary` (IPOP-CMA-ES, then a local search) with `generations`, `restarts`,
    /// `population`, `sigma`, `local_search` (`none`, `nelder-mead`, `solis-wets` or `both`) and
    /// `polish_waves`; or `morris-fit` (Morris screening, then a fit of the parameters that
    /// matter) with `trajectories`, `levels`, `keep` and `then`, the method that fits them), `parameters` (a list
    /// of `name`, `min`, `max`), `targets` (a list of `metric`, `observed` and optionally
    /// `scale`) optionally `seed`, and optionally `replication` (`replicates`, `commonRandomNumbers`, and `adaptive` with `halfWidth` and `maxReplicates`), which runs each setting's replicates itself with seeds it chooses.
    #[schemars(with = "Option<serde_json::Value>")]
    pub spec: Option<Value>,
    /// `continue`: the calibration's folder, as `start` returned it.
    pub folder: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CalibrateOutput {
    /// The calibration's folder, relative to the project.
    pub folder: String,
    /// `running` (a wave is running: wait for `experiment.progress` to finish, then
    /// `continue`), `finished`, or `needs-continue` (the last wave stopped or failed; call
    /// `continue` to run it again).
    pub state: String,
    /// The wave running, or the last wave done.
    pub wave: usize,
    pub waves: usize,
    /// The running wave's id for `experiment.progress` and `experiment.stop`.
    pub experiment_id: Option<String>,
    /// What happened, in a sentence.
    pub summary: String,
    /// What the calibration has found so far: its best parameter set and estimates.
    #[schemars(with = "serde_json::Value")]
    pub result: Value,
}

#[derive(Serialize, Deserialize)]
struct Marker {
    experiment: String,
    wave: usize,
    id: Option<String>,
    /// A replicated wave's later rounds so far, each the replicates it asked for (the first
    /// round is the spec's `first_round`). The round in flight is the last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rounds: Vec<Vec<Ask>>,
}

pub struct ExperimentCalibrate;

impl Capability for ExperimentCalibrate {
    const NAME: &'static str = "experiment.calibrate";
    const DESCRIPTION: &'static str = "Starts a calibration (ABC-SMC, NSGA-II, Gaussian-process expected improvement, simulated annealing, differential evolution, IPOP-CMA-ES with a local search polish, or Morris screening followed by a fit) of an experiment's parameters against observed values, or continues one: each call that continues reads the wave that finished and begins the next.";
    const CATEGORIES: &'static [Category] = &[Category::Experiment];
    type Params = CalibrateParams;
    type Output = CalibrateOutput;

    fn call(cx: &Context, p: CalibrateParams) -> Result<CalibrateOutput, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let project = model.parent().unwrap_or(Path::new("")).to_path_buf();
        match p.action {
            CalibrateAction::Start => {
                let experiment = p
                    .experiment
                    .ok_or_else(|| invalid("start needs experiment"))?;
                let mut spec: Spec =
                    serde_json::from_value(p.spec.ok_or_else(|| invalid("start needs spec"))?)
                        .map_err(|e| invalid(format!("spec: {e}")))?;
                logos_experiment::calibration::resolve_series(&project, &mut spec)
                    .map_err(invalid)?;
                let cal = Calibration::new(spec).map_err(|e| invalid(e.to_string()))?;
                if cal.spec.replication.is_some() {
                    check_replication_experiment(cx, &model, &experiment)?;
                }
                let folder = project.join("results").join(format!(
                    "{}-calibration-{}",
                    safe_name(&experiment),
                    chrono::Local::now().format("%Y%m%d-%H%M%S")
                ));
                std::fs::create_dir_all(&folder).map_err(io)?;
                save(&folder, &cal)?;
                launch(
                    cx,
                    &model,
                    &project,
                    &folder,
                    cal,
                    Marker {
                        experiment,
                        wave: 0,
                        id: None,
                        rounds: Vec::new(),
                    },
                )
            }
            CalibrateAction::Continue => {
                let rel = p.folder.ok_or_else(|| invalid("continue needs folder"))?;
                let folder = calibration_folder(cx, &project, &rel)?;
                let cal = load(&folder)?;
                let marker = std::fs::read_to_string(folder.join(WAVE_FILE))
                    .ok()
                    .and_then(|t| serde_json::from_str::<Marker>(&t).ok());
                let marker = match (marker, p.experiment) {
                    (Some(m), _) => m,
                    (None, Some(experiment)) => Marker {
                        experiment,
                        wave: 0,
                        id: None,
                        rounds: Vec::new(),
                    },
                    (None, None) => {
                        return Err(invalid(
                            "this calibration wasn't started here; say which experiment with `experiment`",
                        ));
                    }
                };
                advance(cx, &model, &project, &folder, cal, marker)
            }
        }
    }

    fn summary(p: &CalibrateParams) -> String {
        let what = p.experiment.as_deref().unwrap_or("an experiment");
        match p.action {
            CalibrateAction::Start => format!("Start calibrating {what}"),
            CalibrateAction::Continue => format!(
                "Continue the calibration in {}",
                p.folder.as_deref().unwrap_or("its folder")
            ),
        }
    }
}

/// A replicated calibration sets `random-seed` in every run, one run for each replicate, so
/// the experiment must run each design row once and not set the seed itself.
fn check_replication_experiment(
    cx: &Context,
    model: &Path,
    experiment: &str,
) -> Result<(), CallError> {
    let text = cx
        .host
        .text(model)
        .ok_or_else(|| CallError::not_found(format!("cannot read {}", model.display())))?;
    let e = match logos_experiment::find_experiment(&text, experiment) {
        Err(logos_experiment::ExperimentError::NotFound(_)) => {
            return Err(CallError::not_found(format!(
                "the model has no experiment {experiment}"
            )));
        }
        found => found.map_err(io)?,
    };
    if e.repetitions != 1 {
        return Err(invalid(format!(
            "{experiment} runs each setting {} times; with replication the calibration makes the \
             replicates itself, so set the experiment's repetitions to 1",
            e.repetitions
        )));
    }
    Ok(())
}

fn invalid(m: impl Into<String>) -> CallError {
    CallError::new(ErrorKind::InvalidParams, m)
}

fn io(e: impl std::fmt::Display) -> CallError {
    CallError::failed(e.to_string())
}

fn safe_name(experiment: &str) -> String {
    experiment
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// A calibration folder named relative to the project, which must be under its results.
fn calibration_folder(cx: &Context, project: &Path, rel: &str) -> Result<PathBuf, CallError> {
    let folder = cx.resolve(&project.join(rel).to_string_lossy())?;
    if !folder.starts_with(logos_lsp::program::normalize(&project.join("results"))) {
        return Err(invalid("folder must be under the model's results folder"));
    }
    Ok(folder)
}

fn rel(project: &Path, folder: &Path) -> String {
    folder
        .strip_prefix(project)
        .unwrap_or(folder)
        .to_string_lossy()
        .replace('\\', "/")
}

fn load(folder: &Path) -> Result<Calibration, CallError> {
    let text = std::fs::read_to_string(folder.join(STATE_FILE))
        .map_err(|e| CallError::not_found(format!("{}: {e}", folder.display())))?;
    serde_json::from_str(&text).map_err(io)
}

fn save(folder: &Path, cal: &Calibration) -> Result<(), CallError> {
    let text = serde_json::to_string_pretty(cal).map_err(io)?;
    crate::host::edit_text_file(&folder.join(STATE_FILE), &text).map_err(io)
}

fn save_marker(folder: &Path, m: &Marker) -> Result<(), CallError> {
    let text = serde_json::to_string_pretty(m).map_err(io)?;
    crate::host::edit_text_file(&folder.join(WAVE_FILE), &text).map_err(io)
}

fn engine<'a>(cx: &'a Context) -> Result<&'a dyn crate::Engine, CallError> {
    cx.host.engine().ok_or_else(|| {
        CallError::new(
            ErrorKind::Engine,
            "no engine is available here; open the model in the Logos app",
        )
    })
}

fn output(
    project: &Path,
    folder: &Path,
    cal: &Calibration,
    state: &str,
    id: Option<String>,
    summary: String,
) -> CalibrateOutput {
    CalibrateOutput {
        folder: rel(project, folder),
        state: state.into(),
        wave: cal.waves.len() + usize::from(id.is_some()),
        waves: cal.total_waves(),
        experiment_id: id,
        summary,
        result: json!(cal.result()),
    }
}

/// The design table a wave runs: its parameter sets, in the calibration's parameter order.
fn wave_design(cal: &Calibration, batch: Vec<Vec<f64>>) -> Design {
    cal.spec.wave_design(&batch)
}

/// Where a wave's runs are: its first round in `wave-NN`, a later round of a replicated wave
/// in `wave-NN-rK`.
fn round_dir(folder: &Path, wave: usize, round: usize) -> PathBuf {
    if round == 0 {
        folder.join(format!("wave-{wave:02}"))
    } else {
        folder.join(format!("wave-{wave:02}-r{round}"))
    }
}

/// Begins the next wave, or reports the calibration finished.
fn launch(
    cx: &Context,
    model: &Path,
    project: &Path,
    folder: &Path,
    mut cal: Calibration,
    marker: Marker,
) -> Result<CalibrateOutput, CallError> {
    let Some(batch) = cal.next_batch() else {
        let summary = format!("The calibration finished after {} waves", cal.waves.len());
        return Ok(output(project, folder, &cal, "finished", None, summary));
    };
    // The batch is saved before it runs, so the same one is read when the wave ends.
    save(folder, &cal)?;
    let wave = cal.waves.len() + 1;
    let design = if cal.spec.replication.is_some() {
        let first = cal.spec.first_round(batch.len());
        cal.spec.replicated_design(&batch, wave, &first)
    } else {
        wave_design(&cal, batch)
    };
    let out_dir = round_dir(folder, wave, 0);
    let _ = std::fs::remove_dir_all(&out_dir);
    let id = engine(cx)?.experiment_start_design(
        model,
        &marker.experiment,
        &design,
        &out_dir,
        &cx.session.actor.label(),
    )?;
    save_marker(
        folder,
        &Marker {
            experiment: marker.experiment,
            wave,
            id: Some(id.clone()),
            rounds: Vec::new(),
        },
    )?;
    let summary = format!("Wave {wave} of {} is running", cal.total_waves());
    Ok(output(project, folder, &cal, "running", Some(id), summary))
}

/// Reads the wave in flight if it has finished and begins the next.
fn advance(
    cx: &Context,
    model: &Path,
    project: &Path,
    folder: &Path,
    mut cal: Calibration,
    marker: Marker,
) -> Result<CalibrateOutput, CallError> {
    let in_flight = marker.id.is_some() && marker.wave == cal.waves.len() + 1;
    if !in_flight {
        return launch(cx, model, project, folder, cal, marker);
    }
    let wave = marker.wave;
    let out_dir = round_dir(folder, wave, marker.rounds.len());
    let complete = ResultsDir::open(&out_dir).ok().is_some_and(|r| {
        r.saved_runs()
            .is_ok_and(|s| s.len() as u64 >= r.meta.run_count)
    });
    if !complete {
        let id = marker.id.clone().unwrap_or_default();
        match engine(cx)?.experiment_progress(&id) {
            Ok(p) if matches!(p.state.as_str(), "running" | "stopping") => {
                let summary = format!(
                    "Wave {wave} of {} is running: {} of {} runs done",
                    cal.total_waves(),
                    p.done,
                    p.total
                );
                return Ok(output(project, folder, &cal, "running", Some(id), summary));
            }
            Ok(p) if p.state == "finished" => {}
            other => {
                // Stopped, failed, or an engine that lost the id (Logos restarted): the wave
                // is run again from its start on the next `continue`.
                save_marker(folder, &Marker { id: None, ..marker })?;
                let why = match other {
                    Ok(p) => p.state,
                    Err(e) => e.message,
                };
                let summary =
                    format!("Wave {wave} didn't finish ({why}); continue to run it again");
                return Ok(output(
                    project,
                    folder,
                    &cal,
                    "needs-continue",
                    None,
                    summary,
                ));
            }
        }
    }
    let batch = cal
        .next_batch()
        .ok_or_else(|| CallError::failed("the calibration has no wave waiting"))?;
    if cal.spec.replication.is_some() {
        return advance_replicated(cx, model, project, folder, cal, marker, batch);
    }
    let design = wave_design(&cal, batch.clone());
    let text = cx
        .host
        .text(model)
        .ok_or_else(|| CallError::not_found(format!("cannot read {}", model.display())))?;
    // Only this experiment: another one's pre-experiment command doesn't stop it.
    let e = match logos_experiment::find_experiment(&text, &marker.experiment) {
        Err(logos_experiment::ExperimentError::NotFound(_)) => {
            return Err(CallError::not_found(format!(
                "the model has no experiment {}",
                marker.experiment
            )));
        }
        found => found.map_err(io)?,
    };
    let runs = wave_runs(
        &out_dir,
        &design,
        &cal.spec,
        &batch,
        e.repetitions,
        e.sequential_run_order,
    )
    .map_err(CallError::failed)?;
    cal.observe_runs(&batch, runs);
    save(folder, &cal)?;
    launch(
        cx,
        model,
        project,
        folder,
        cal,
        Marker {
            experiment: marker.experiment,
            wave,
            id: None,
            rounds: Vec::new(),
        },
    )
}

/// Reads a replicated wave's finished round: when some settings' fit is still uncertain begins
/// a round that adds replicates to them, otherwise records the wave and begins the next.
fn advance_replicated(
    cx: &Context,
    model: &Path,
    project: &Path,
    folder: &Path,
    mut cal: Calibration,
    marker: Marker,
    batch: Vec<Vec<f64>>,
) -> Result<CalibrateOutput, CallError> {
    let wave = marker.wave;
    let mut asked: Vec<Vec<Ask>> = vec![cal.spec.first_round(batch.len())];
    asked.extend(marker.rounds.iter().cloned());
    let dirs: Vec<PathBuf> = (0..asked.len())
        .map(|r| round_dir(folder, wave, r))
        .collect();
    let rounds: Vec<(&Path, &[Ask])> = dirs
        .iter()
        .map(PathBuf::as_path)
        .zip(asked.iter().map(Vec::as_slice))
        .collect();
    let merged = collect_rounds(&cal.spec, &batch, wave, &rounds).map_err(CallError::failed)?;
    let mut scheduled = vec![0usize; batch.len()];
    for a in asked.iter().flatten() {
        scheduled[a.setting] += a.count;
    }
    let more = cal.next_round(&merged, &scheduled);
    if more.is_empty() {
        cal.observe_runs(&batch, merged);
        save(folder, &cal)?;
        return launch(
            cx,
            model,
            project,
            folder,
            cal,
            Marker {
                experiment: marker.experiment,
                wave,
                id: None,
                rounds: Vec::new(),
            },
        );
    }
    let round = asked.len();
    let design = cal.spec.replicated_design(&batch, wave, &more);
    let out_dir = round_dir(folder, wave, round);
    let _ = std::fs::remove_dir_all(&out_dir);
    let id = engine(cx)?.experiment_start_design(
        model,
        &marker.experiment,
        &design,
        &out_dir,
        &cx.session.actor.label(),
    )?;
    let settings = more.len();
    let mut rounds = marker.rounds;
    rounds.push(more);
    save_marker(
        folder,
        &Marker {
            experiment: marker.experiment,
            wave,
            id: Some(id.clone()),
            rounds,
        },
    )?;
    let summary = format!(
        "Wave {wave} of {}, round {} running: {settings} of {} settings are still uncertain and get more replicates",
        cal.total_waves(),
        round + 1,
        batch.len()
    );
    Ok(output(project, folder, &cal, "running", Some(id), summary))
}

// ---------------------------------------------------------------------------------- reading

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalibrationParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// A calibration's folder, as `experiment.calibrate` returned it. Without it the model's
    /// calibrations are listed, newest first.
    pub folder: Option<String>,
}

pub struct ExperimentCalibration;

impl Capability for ExperimentCalibration {
    const NAME: &'static str = "experiment.calibration";
    const DESCRIPTION: &'static str = "Reads a saved calibration (its spec, every wave and its result), or lists the model's calibrations with their method, waves done and best distance.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = CalibrationParams;
    type Output = Value;

    fn call(cx: &Context, p: CalibrationParams) -> Result<Value, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let project = model.parent().unwrap_or(Path::new("")).to_path_buf();
        if let Some(r) = p.folder {
            let folder = calibration_folder(cx, &project, &r)?;
            let cal = load(&folder)?;
            let pending = folder.join(WAVE_FILE).is_file() && !cal.done();
            return Ok(json!({
                "folder": rel(&project, &folder),
                "spec": cal.spec,
                "waves": cal.waves,
                "result": cal.result(),
                "wavesPlanned": cal.total_waves(),
                "waveInFlight": pending,
            }));
        }
        let mut found: Vec<(String, Value)> = Vec::new();
        for e in std::fs::read_dir(project.join("results"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let dir = e.path();
            if let Ok(cal) = load(&dir) {
                let r = cal.result();
                let name = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                found.push((
                    name,
                    json!({
                        "folder": rel(&project, &dir),
                        "method": r.method,
                        "waves": r.waves,
                        "wavesPlanned": cal.total_waves(),
                        "done": r.done,
                        "bestDistance": r.best_distance,
                    }),
                ));
            }
        }
        found.sort_by(|a, b| b.0.cmp(&a.0));
        Ok(Value::Array(found.into_iter().map(|(_, v)| v).collect()))
    }
}
