//! Running a calibration: each wave of `logos_experiment::calibration`
//! runs as the experiment with the wave's parameter sets as its design table, in its own
//! results folder inside the calibration's folder; each run of a parameter set is observed
//! with the combination of the experiment's other swept variables it ran under (its
//! condition), and `calibration.json` is saved after every wave, with its result, so the
//! calibration can be read, and continued, later.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use logos_experiment::calibration::{
    Ask, Calibration, CalibrationResult, Spec, collect_rounds, wave_runs,
};
use serde::Serialize;
use serde_json::json;

use crate::experiments::{LogosSettings, StartRequest, Studies};
use crate::session::{AppError, AppResult, Emit};

pub const STATE_FILE: &str = "calibration.json";

fn err(e: impl std::fmt::Display) -> AppError {
    AppError::new(e.to_string())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationView {
    pub id: u64,
    pub experiment: String,
    pub folder: PathBuf,
    /// `running`, `finished`, `stopped` or `failed`.
    pub state: String,
    pub wave: usize,
    pub waves: usize,
    /// The experiment run of the current wave, for its progress.
    pub study: Option<u64>,
    pub result: Option<CalibrationResult>,
    pub error: Option<String>,
}

struct Run {
    view: Mutex<CalibrationView>,
    cancel: AtomicBool,
}

#[derive(Default)]
pub struct Calibrations {
    all: Mutex<HashMap<u64, Arc<Run>>>,
    next: AtomicU64,
}

/// What a calibration runs: the model's experiment and its settings, as a normal run would.
pub struct Base {
    pub model: PathBuf,
    pub experiment: String,
    pub settings: LogosSettings,
    /// NetLogo's bridge configuration; `None` when NetLogo wasn't found.
    pub config: Option<logos_bridge_client::BridgeConfig>,
    pub passphrase: Option<String>,
    /// The engine the user's settings ask for, and parallel mode and the GPU on it.
    pub engine: Option<logos_project::EngineKind>,
    pub parallel: Option<logos_project::ParallelSetting>,
    pub gpu: Option<bool>,
    /// Machine code on the native engine, as Settings has it.
    pub jit: Option<bool>,
    pub netlogo_let_quirk: Option<bool>,
    /// Logos's Python from Settings, for the `py` extension.
    pub python: Option<String>,
    /// Repetitions and run order of the experiment, to find each run's parameter set.
    pub repetitions: u64,
    pub sequential: bool,
}

/// Reads a calibration's saved state and its result: the one saved with it, worked out again
/// when there is none or it doesn't read.
pub fn load(folder: &Path) -> AppResult<(Calibration, CalibrationResult)> {
    let text = std::fs::read_to_string(folder.join(STATE_FILE)).map_err(err)?;
    let mut value: serde_json::Value = serde_json::from_str(&text).map_err(err)?;
    let saved = value
        .as_object_mut()
        .and_then(|o| o.remove("result"))
        .and_then(|r| serde_json::from_value::<CalibrationResult>(r).ok());
    let c: Calibration = serde_json::from_value(value).map_err(err)?;
    let r = saved.unwrap_or_else(|| c.result());
    Ok((c, r))
}

/// Saves the state with its result (which the notebook reads too); returns the result.
fn save(folder: &Path, c: &Calibration) -> AppResult<CalibrationResult> {
    let r = c.result();
    let mut value = serde_json::to_value(c).map_err(err)?;
    if let Some(o) = value.as_object_mut() {
        o.insert("result".into(), serde_json::to_value(&r).map_err(err)?);
    }
    let text = serde_json::to_string_pretty(&value).map_err(err)?;
    crate::settings::write_atomically(&folder.join(STATE_FILE), text.as_bytes()).map_err(err)?;
    Ok(r)
}

impl Calibrations {
    pub fn get(&self, id: u64) -> AppResult<CalibrationView> {
        let all = self.all.lock().unwrap();
        let r = all
            .get(&id)
            .ok_or_else(|| AppError::new(format!("no calibration {id}")))?;
        Ok(r.view.lock().unwrap().clone())
    }

    /// Stops after the current wave's runs; the state saved so far can be continued.
    pub fn stop(&self, id: u64, studies: &Studies) -> AppResult<()> {
        let all = self.all.lock().unwrap();
        let r = all
            .get(&id)
            .ok_or_else(|| AppError::new(format!("no calibration {id}")))?;
        r.cancel.store(true, Ordering::SeqCst);
        if let Some(s) = r.view.lock().unwrap().study {
            let _ = studies.stop(s);
        }
        Ok(())
    }

    /// Starts a calibration, or continues the one in `resume`.
    pub fn start(
        self: &Arc<Self>,
        studies: Arc<Studies>,
        base: Base,
        spec: Spec,
        resume: Option<PathBuf>,
        emit: Emit,
    ) -> AppResult<u64> {
        let (mut cal, folder) = match resume {
            Some(f) => (load(&f)?.0, f),
            None => {
                let project = base.model.parent().unwrap_or(Path::new("."));
                // Recorded series are read now, so the calibration keeps what it was fitted to.
                let mut spec = spec;
                logos_experiment::calibration::resolve_series(project, &mut spec)
                    .map_err(AppError::new)?;
                let cal = Calibration::new(spec).map_err(err)?;
                if cal.spec.replication.is_some() && base.repetitions != 1 {
                    return Err(AppError::new(format!(
                        "{} runs each setting {} times; with replication the calibration makes                          the replicates itself, so set the experiment's repetitions to 1",
                        base.experiment, base.repetitions
                    )));
                }
                let name: String = base
                    .experiment
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect();
                let folder = project.join("results").join(format!(
                    "{name}-calibration-{}",
                    chrono::Local::now().format("%Y%m%d-%H%M%S")
                ));
                std::fs::create_dir_all(&folder).map_err(err)?;
                save(&folder, &cal)?;
                (cal, folder)
            }
        };
        let id = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let run = Arc::new(Run {
            view: Mutex::new(CalibrationView {
                id,
                experiment: base.experiment.clone(),
                folder: folder.clone(),
                state: "running".into(),
                wave: cal.waves.len(),
                waves: cal.total_waves(),
                study: None,
                result: Some(cal.result()),
                error: None,
            }),
            cancel: AtomicBool::new(false),
        });
        self.all.lock().unwrap().insert(id, run.clone());
        std::thread::Builder::new()
            .name(format!("logos-calibration-{id}"))
            .spawn(move || {
                let notify = |v: &CalibrationView| emit("calibration", json!(v));
                let outcome = (|| -> AppResult<String> {
                    while let Some(batch) = cal.next_batch() {
                        if run.cancel.load(Ordering::SeqCst) {
                            return Ok("stopped".into());
                        }
                        let wave = cal.waves.len() + 1;
                        let replicated = cal.spec.replication.is_some();
                        // A replicated wave runs in rounds: every setting's first replicates,
                        // then more for the settings whose fit is still uncertain.
                        let mut asked: Vec<Vec<Ask>> = if replicated {
                            vec![cal.spec.first_round(batch.len())]
                        } else {
                            Vec::new()
                        };
                        let mut design = if replicated {
                            cal.spec.replicated_design(&batch, wave, &asked[0])
                        } else {
                            cal.spec.wave_design(&batch)
                        };
                        let first_design = design.clone();
                        let runs = loop {
                            let round = asked.len().saturating_sub(1);
                            let out_dir = if round == 0 {
                                folder.join(format!("wave-{wave:02}"))
                            } else {
                                folder.join(format!("wave-{wave:02}-r{round}"))
                            };
                            let _ = std::fs::remove_dir_all(&out_dir);
                            let mut settings = base.settings.clone();
                            settings.design = design.clone();
                            let sid = studies.start(
                                StartRequest {
                                    model: base.model.clone(),
                                    experiment: base.experiment.clone(),
                                    settings,
                                    resume: None,
                                    replay: None,
                                    out_dir: Some(out_dir.clone()),
                                    config: base.config.clone(),
                                    passphrase: base.passphrase.clone(),
                                    engine: base.engine,
                                    on_netlogo: false,
                                    parallel: base.parallel,
                                    gpu: base.gpu,
                                    jit: base.jit,
                                    netlogo_let_quirk: base.netlogo_let_quirk,
                                    python: base.python.clone(),
                                },
                                emit.clone(),
                            )?;
                            {
                                let mut v = run.view.lock().unwrap();
                                v.study = Some(sid);
                                v.wave = wave;
                                notify(&v);
                            }
                            let end = loop {
                                std::thread::sleep(Duration::from_millis(300));
                                let s = studies.get(sid)?;
                                if !matches!(s.state.as_str(), "starting" | "running" | "stopping")
                                {
                                    break s;
                                }
                            };
                            if end.state != "finished" {
                                if run.cancel.load(Ordering::SeqCst) {
                                    return Ok("stopped".into());
                                }
                                return Err(AppError::new(format!(
                                    "wave {wave} didn't finish: {}",
                                    end.error.unwrap_or(end.state)
                                )));
                            }
                            if !replicated {
                                break wave_runs(
                                    &out_dir,
                                    &first_design,
                                    &cal.spec,
                                    &batch,
                                    base.repetitions,
                                    base.sequential,
                                )
                                .map_err(err)?;
                            }
                            let dirs: Vec<PathBuf> = (0..asked.len())
                                .map(|r| {
                                    if r == 0 {
                                        folder.join(format!("wave-{wave:02}"))
                                    } else {
                                        folder.join(format!("wave-{wave:02}-r{r}"))
                                    }
                                })
                                .collect();
                            let rounds: Vec<(&Path, &[Ask])> = dirs
                                .iter()
                                .map(PathBuf::as_path)
                                .zip(asked.iter().map(Vec::as_slice))
                                .collect();
                            let merged =
                                collect_rounds(&cal.spec, &batch, wave, &rounds).map_err(err)?;
                            let mut scheduled = vec![0usize; batch.len()];
                            for a in asked.iter().flatten() {
                                scheduled[a.setting] += a.count;
                            }
                            let more = cal.next_round(&merged, &scheduled);
                            if more.is_empty() {
                                break merged;
                            }
                            design = cal.spec.replicated_design(&batch, wave, &more);
                            asked.push(more);
                        };
                        cal.observe_runs(&batch, runs);
                        let result = save(&folder, &cal)?;
                        let mut v = run.view.lock().unwrap();
                        v.result = Some(result);
                        v.study = None;
                        notify(&v);
                    }
                    Ok("finished".into())
                })();
                let mut v = run.view.lock().unwrap();
                v.study = None;
                if v.result.is_none() {
                    v.result = Some(cal.result());
                }
                match outcome {
                    Ok(s) => v.state = s,
                    Err(e) => {
                        v.state = "failed".into();
                        v.error = Some(e.message);
                    }
                }
                notify(&v);
            })
            .map_err(err)?;
        Ok(id)
    }
}
