//! Experiments, studies and the classroom: listing and editing BehaviorSpace experiments,
//! running them into results folders, calibration, assignments and their submissions,
//! walkthroughs, observations and handouts.

use std::path::{Path, PathBuf};

use serde_json::{Value as Json, json};

use crate::assistant;
use crate::experiments;
use crate::session::{self, AppError, AppResult};
use crate::state::{CoreState, blocking, model_path};

#[tauri::command]
pub(crate) async fn experiments_list(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Vec<experiments::ExperimentView>> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let path = s.get(id)?.path.clone();
        let text = s.text_of(&path).unwrap_or_default();
        experiments::list(&path, &text)
    })
    .await
}

/// An edit to a BehaviorSpace experiment stored in the model. Experiments
/// are named by their current name.
#[derive(serde::Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(crate) enum ExperimentOp {
    Attr {
        name: String,
        attr: String,
        value: String,
    },
    Text {
        name: String,
        part: String,
        text: String,
    },
    TimeLimit {
        name: String,
        steps: u64,
    },
    Metrics {
        name: String,
        metrics: Vec<String>,
    },
    Values {
        name: String,
        variable: String,
        values: Vec<String>,
    },
    Stepped {
        name: String,
        variable: String,
        first: String,
        step: String,
        last: String,
    },
    RemoveVariable {
        name: String,
        variable: String,
    },
    Duplicate {
        name: String,
        new_name: String,
    },
    Delete {
        name: String,
    },
    /// A new experiment that varies one slider (a classroom sweep).
    Create {
        spec: logos_experiment::classroom::OneFactor,
    },
}

impl ExperimentOp {
    /// The experiment and variable a change of values names, with the new values (empty for
    /// removing the variable), for checking it against the experiment's preset.
    fn values_change(&self) -> Option<(&str, &str, Vec<String>)> {
        match self {
            ExperimentOp::Values {
                name,
                variable,
                values,
            } => Some((name, variable, values.clone())),
            ExperimentOp::Stepped {
                name,
                variable,
                first,
                step,
                last,
            } => {
                let (a, d, b) = (
                    first.parse::<f64>().ok()?,
                    step.parse::<f64>().ok()?,
                    last.parse::<f64>().ok()?,
                );
                let mut out = Vec::new();
                let mut x = a;
                while d > 0.0 && x <= b + d * 1e-9 && out.len() < 10_000 {
                    out.push(logos_experiment::design::format_netlogo_float(x));
                    x += d;
                }
                Some((name, variable, out))
            }
            ExperimentOp::RemoveVariable { name, variable } => Some((name, variable, Vec::new())),
            _ => None,
        }
    }
}

fn apply_experiment_op(n: &mut logos_nlogox::Nlogox, op: ExperimentOp) -> Result<(), String> {
    let index = |n: &logos_nlogox::Nlogox, name: &str| {
        n.experiment_index(name)
            .ok_or_else(|| format!("no experiment named {name}"))
    };
    let r = match op {
        ExperimentOp::Attr { name, attr, value } => {
            n.set_experiment_attribute(index(n, &name)?, &attr, &value)
        }
        ExperimentOp::Text { name, part, text } => {
            n.set_experiment_text(index(n, &name)?, &part, &text)
        }
        ExperimentOp::TimeLimit { name, steps } => {
            n.set_experiment_time_limit(index(n, &name)?, steps)
        }
        ExperimentOp::Metrics { name, metrics } => {
            n.set_experiment_metrics(index(n, &name)?, &metrics)
        }
        ExperimentOp::Values {
            name,
            variable,
            values,
        } => n.set_experiment_values(index(n, &name)?, &variable, &values),
        ExperimentOp::Stepped {
            name,
            variable,
            first,
            step,
            last,
        } => n.set_experiment_stepped(index(n, &name)?, &variable, &first, &step, &last),
        ExperimentOp::RemoveVariable { name, variable } => {
            n.remove_experiment_variable(index(n, &name)?, &variable)
        }
        ExperimentOp::Duplicate { name, new_name } => n
            .duplicate_experiment(index(n, &name)?, &new_name)
            .map(|_| ()),
        ExperimentOp::Delete { name } => n.delete_experiment(index(n, &name)?),
        ExperimentOp::Create { spec } => {
            return logos_experiment::classroom::add_one_factor(n, &spec);
        }
    };
    r.map_err(|e| e.to_string())
}

/// Edits an experiment in the model; one undo step, shared with interface edits.
#[tauri::command]
pub(crate) async fn experiment_edit(
    core: CoreState<'_>,
    id: u64,
    op: ExperimentOp,
) -> AppResult<session::WidgetEdit> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        // A preset's locked sliders and ranges hold in the experiments made from it.
        if let Some((name, variable, values)) = op.values_change()
            && let Some(why) =
                experiments::classroom::refuse_edit(&s.get(id)?.path, name, variable, &values)
        {
            return Err(AppError::new(format!(
                "Not changed: {why}. Unlock it first (Enable anyway) to keep the change on record."
            )));
        }
        s.edit_widgets(id, |n| apply_experiment_op(n, op))
    })
    .await
}

/// The instructor presets in the model's experiment settings.
#[tauri::command]
pub(crate) async fn presets_list(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Vec<logos_experiment::classroom::Preset>> {
    let core = core.inner().clone();
    blocking(move || Ok(experiments::classroom::presets(&model_path(&core, id)?))).await
}

#[tauri::command]
pub(crate) async fn preset_save(
    core: CoreState<'_>,
    id: u64,
    preset: logos_experiment::classroom::Preset,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || experiments::classroom::save_preset(&model_path(&core, id)?, &preset)).await
}

/// Makes a Logos assignment (*.lga) of the open model, saved, with presets as its parts.
#[tauri::command]
pub(crate) async fn assignment_make(
    core: CoreState<'_>,
    id: u64,
    spec: logos_experiment::assignment::PackageSpec,
    output: PathBuf,
) -> AppResult<logos_experiment::assignment::Manifest> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        if s.get(id)?.is_dirty() {
            return Err(AppError::new(
                "Save the model first: the assignment packages the model file as it is on disk.",
            ));
        }
        experiments::classroom::make_assignment(&model_path(&core, id)?, &spec, &output)
    })
    .await
}

/// What Make a Logos assignment fills in from: what the model was last made into an assignment
/// with, or the assignment it was opened from, or null.
#[tauri::command]
pub(crate) async fn assignment_draft(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Option<logos_experiment::assignment::PackageSpec>> {
    let core = core.inner().clone();
    blocking(move || {
        Ok(experiments::classroom::assignment_draft(&model_path(
            &core, id,
        )?))
    })
    .await
}

/// The student's observation of an observation part: its snapshots and answers.
#[tauri::command]
pub(crate) async fn observation_get(
    core: CoreState<'_>,
    id: u64,
    part: String,
) -> AppResult<logos_experiment::classroom::Observation> {
    let core = core.inner().clone();
    blocking(move || {
        Ok(experiments::classroom::observation(
            &model_path(&core, id)?,
            &part,
        ))
    })
    .await
}

/// Keeps a snapshot of an observation part, with the view's picture (a PNG `data:` address).
#[tauri::command]
pub(crate) async fn observation_snapshot(
    core: CoreState<'_>,
    id: u64,
    part: String,
    snapshot: logos_experiment::classroom::Snapshot,
    picture: String,
) -> AppResult<logos_experiment::classroom::Observation> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let path = s.get(id)?.path.clone();
        let text = s.text_of(&path).unwrap_or_default();
        experiments::classroom::save_snapshot(&path, &text, &part, snapshot, &picture)
    })
    .await
}

/// How an experiment's runs go, to run one again on the Interface tab: from the runs
/// recorded in `dir` when given, else from the experiment; with the pictures its part asks for.
#[tauri::command]
pub(crate) async fn experiment_replay_plan(
    core: CoreState<'_>,
    id: u64,
    name: String,
    dir: Option<PathBuf>,
) -> AppResult<experiments::classroom::ReplayPlan> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let path = s.get(id)?.path.clone();
        let text = s.text_of(&path).unwrap_or_default();
        experiments::classroom::replay_plan(&path, &text, &name, dir.as_deref())
    })
    .await
}

/// Keeps a picture of a run (a PNG `data:` address) in its results folder `dir`.
#[tauri::command]
pub(crate) async fn experiment_picture_save(
    core: CoreState<'_>,
    id: u64,
    dir: PathBuf,
    picture: logos_experiment::classroom::Snapshot,
    png: String,
) -> AppResult<Vec<logos_experiment::classroom::Snapshot>> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let path = s.get(id)?.path.clone();
        let text = s.text_of(&path).unwrap_or_default();
        experiments::classroom::save_picture(&path, &text, &dir, picture, &png)
    })
    .await
}

/// Saves an observation's notes and answers, and which snapshots it keeps.
#[tauri::command]
pub(crate) async fn observation_save(
    core: CoreState<'_>,
    id: u64,
    observation: logos_experiment::classroom::Observation,
) -> AppResult<logos_experiment::classroom::Observation> {
    let core = core.inner().clone();
    blocking(move || {
        experiments::classroom::save_observation(&model_path(&core, id)?, &observation)
    })
    .await
}

/// Unpacks a Logos assignment (*.lga) beside it; the front end then opens its model.
#[tauri::command]
pub(crate) async fn assignment_open(path: PathBuf) -> AppResult<Json> {
    blocking(move || experiments::classroom::open_assignment(&path)).await
}

/// A walkthrough file (*.lgw) the user chose to add, as its text.
#[tauri::command]
pub(crate) async fn walkthrough_read(path: PathBuf) -> AppResult<String> {
    blocking(move || experiments::walkthroughs::read(&path)).await
}

/// A picture beside a walkthrough file, named by one of its `image:` lines, as a data URL.
#[tauri::command]
pub(crate) async fn walkthrough_media(tour: PathBuf, src: String) -> AppResult<String> {
    blocking(move || experiments::walkthroughs::media(&tour, &src)).await
}

/// A walkthrough's completion record, written to the text file the user chose.
#[tauri::command]
pub(crate) async fn walkthrough_record_write(path: PathBuf, text: String) -> AppResult<()> {
    blocking(move || experiments::walkthroughs::write_record(&path, &text)).await
}

/// A bundled starter model, copied to the learner's folder once (Learn ABM).
#[tauri::command]
pub(crate) async fn starter_copy(path: PathBuf, text: String) -> AppResult<bool> {
    blocking(move || experiments::walkthroughs::write_starter(&path, &text)).await
}

/// Those of the recent models that an assignment unpacked, with its title.
#[tauri::command]
pub(crate) async fn assignment_recent(
    recent: Vec<String>,
) -> AppResult<Vec<experiments::walkthroughs::RecentAssignment>> {
    blocking(move || Ok(experiments::walkthroughs::recent_assignments(&recent))).await
}

/// The walkthroughs the assignment beside the open model carries, offered to the student.
#[tauri::command]
pub(crate) async fn assignment_walkthroughs(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Vec<experiments::walkthroughs::Carried>> {
    let core = core.inner().clone();
    blocking(move || {
        Ok(experiments::walkthroughs::of_assignment(&model_path(
            &core, id,
        )?))
    })
    .await
}

/// The assignment beside the open model and each part's progress, or null.
#[tauri::command]
pub(crate) async fn assignment_view(core: CoreState<'_>, id: u64) -> AppResult<Option<Json>> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let path = s.get(id)?.path.clone();
        let text = s.text_of(&path).unwrap_or_default();
        Ok(experiments::classroom::assignment_view(&path, &text))
    })
    .await
}

/// Runs 3 runs of each part of a Logos submission (*.lgs) again from their recorded seeds, one
/// at a time on the engine the settings ask for, and compares their final values.
#[tauri::command]
pub(crate) async fn submission_rerun(
    core: CoreState<'_>,
    id: u64,
    path: PathBuf,
) -> AppResult<Json> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let model = s.get(id)?.path.clone();
        let text = s.text_of(&model).unwrap_or_default();
        // On `engine` when a snapshot names the one it was taken on, else as the settings ask.
        let run = |m: &Path,
                   experiment: &str,
                   out: &Path,
                   engine: Option<&str>,
                   update_plots: bool|
         -> AppResult<()> {
            let store = core.store.load();
            let req = experiments::StartRequest {
                model: m.to_owned(),
                experiment: experiment.to_owned(),
                settings: experiments::LogosSettings {
                    workers: 1,
                    update_plots,
                    ..Default::default()
                },
                resume: None,
                replay: None,
                out_dir: Some(out.to_owned()),
                config: core.netlogo_config(),
                passphrase: core.passphrase.lock().unwrap().clone(),
                engine: engine
                    .and_then(logos_project::EngineKind::parse)
                    .or(store.engine_kind()),
                on_netlogo: false,
                parallel: store.parallel(),
                gpu: store.gpu(),
                jit: store.jit(),
                netlogo_let_quirk: store.netlogo_let_quirk(),
                python: store.python(),
            };
            let study = core.studies.start(req, core.emit.clone())?;
            let started = std::time::Instant::now();
            loop {
                let v = core.studies.get(study)?;
                match v.state.as_str() {
                    "finished" => return Ok(()),
                    "failed" | "stopped" => {
                        return Err(AppError::new(
                            v.error.unwrap_or_else(|| format!("the run {}", v.state)),
                        ));
                    }
                    _ => {}
                }
                if started.elapsed() > std::time::Duration::from_secs(600) {
                    let _ = core.studies.stop(study);
                    return Err(AppError::new("the run took more than 10 minutes"));
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        };
        experiments::classroom::recheck(&model, &text, &path, 3, &run)
    })
    .await
}

/// The settings an assignment's parts lock, for the Interface tab, and those unlocked there.
#[tauri::command]
pub(crate) async fn assignment_locks(
    core: CoreState<'_>,
    id: u64,
    experiment: Option<String>,
) -> AppResult<Json> {
    let core = core.inner().clone();
    blocking(move || {
        Ok(experiments::classroom::assignment_locks(
            &model_path(&core, id)?,
            experiment.as_deref(),
        ))
    })
    .await
}

/// Unlocks an assignment's locked setting on the Interface tab ("Enable anyway").
#[tauri::command]
pub(crate) async fn assignment_unlock_interface(
    core: CoreState<'_>,
    id: u64,
    variable: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || {
        experiments::classroom::unlock_on_interface(&model_path(&core, id)?, &variable)
    })
    .await
}

/// Writes the student's Logos submission (*.lgs).
#[tauri::command]
pub(crate) async fn assignment_submit(
    core: CoreState<'_>,
    id: u64,
    student: String,
    output: PathBuf,
    instructions_html: Option<std::collections::HashMap<String, String>>,
    assignment_html: Option<String>,
) -> AppResult<Json> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let path = s.get(id)?.path.clone();
        let text = s.text_of(&path).unwrap_or_default();
        // The assistant's chats about the student's copy (none where it was off).
        let chats = assistant::sessions(&core, id).map_or(0, |l| l.len() as u64);
        experiments::classroom::submit(
            &path,
            &text,
            &student,
            &output,
            &instructions_html.unwrap_or_default(),
            assignment_html.as_deref(),
            chats,
        )
    })
    .await
}

/// Writes the whole assignment with the student's work so far to `output`, as a page
/// (`.html`) or a PDF; returns the page, which the app prints where it can't write a PDF.
#[tauri::command]
pub(crate) async fn assignment_export(
    app: tauri::AppHandle,
    core: CoreState<'_>,
    id: u64,
    student: String,
    output: Option<PathBuf>,
    assignment_html: String,
    instructions_html: std::collections::HashMap<String, String>,
) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let path = s.get(id)?.path.clone();
        let text = s.text_of(&path).unwrap_or_default();
        let worked = experiments::classroom::worked_assignment(
            &path,
            &text,
            &student,
            "Exported",
            &assignment_html,
            &instructions_html,
        )?;
        match output {
            Some(out) => experiments::classroom::export_worked(&worked, &out, &|page, out| {
                experiments::printpdf::write(&app, page, out)
            }),
            None => Ok(worked.html()),
        }
    })
    .await
}

/// Checks a Logos submission (*.lgs) against the open model.
#[tauri::command]
pub(crate) async fn submission_check(
    core: CoreState<'_>,
    id: u64,
    path: PathBuf,
) -> AppResult<Json> {
    let core = core.inner().clone();
    blocking(move || experiments::classroom::check_submission(&model_path(&core, id)?, &path)).await
}

/// Unlocks a preset's locked setting in an experiment ("Enable anyway"), recording when.
#[tauri::command]
pub(crate) async fn experiment_unlock(
    core: CoreState<'_>,
    id: u64,
    name: String,
    variable: String,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || experiments::classroom::unlock(&model_path(&core, id)?, &name, &variable))
        .await
}

#[tauri::command]
pub(crate) async fn preset_delete(core: CoreState<'_>, id: u64, name: String) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || experiments::classroom::delete_preset(&model_path(&core, id)?, &name)).await
}

/// A results folder's summary by a parameter's values, with a chart per metric.
#[tauri::command]
pub(crate) async fn results_summary(dir: PathBuf, parameter: Option<String>) -> AppResult<Json> {
    blocking(move || experiments::classroom::summary(&dir, parameter)).await
}

/// Writes an experiment's report (Markdown or HTML, by `output`'s extension) from the results
/// in `dir`, or the newest complete ones; returns the files written.
#[tauri::command]
pub(crate) async fn experiment_report(
    core: CoreState<'_>,
    id: u64,
    name: String,
    dir: Option<PathBuf>,
    output: PathBuf,
    instructions_html: Option<String>,
) -> AppResult<Vec<PathBuf>> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let path = s.get(id)?.path.clone();
        let text = s.text_of(&path).unwrap_or_default();
        experiments::classroom::write_report(
            &path,
            &text,
            &name,
            dir.as_deref(),
            &output,
            instructions_html,
        )
    })
    .await
}

/// Copies a chosen picture beside the model for an assignment's instructions; its Markdown.
#[tauri::command]
pub(crate) async fn assignment_add_picture(
    core: CoreState<'_>,
    id: u64,
    path: PathBuf,
) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || experiments::classroom::add_picture(&model_path(&core, id)?, &path)).await
}

/// Instructions imported from a Word document or a PDF, as Markdown.
#[tauri::command]
pub(crate) async fn assignment_import(
    core: CoreState<'_>,
    id: u64,
    path: PathBuf,
) -> AppResult<String> {
    let core = core.inner().clone();
    blocking(move || experiments::classroom::import_instructions(&model_path(&core, id)?, &path))
        .await
}

#[tauri::command]
pub(crate) async fn experiment_save_settings(
    core: CoreState<'_>,
    id: u64,
    name: String,
    settings: experiments::LogosSettings,
) -> AppResult<()> {
    let core = core.inner().clone();
    blocking(move || experiments::save_settings(&model_path(&core, id)?, &name, &settings)).await
}

#[tauri::command]
pub(crate) async fn experiment_export_behaviorspace(
    core: CoreState<'_>,
    id: u64,
    name: String,
    design: logos_experiment::design::Design,
    output: PathBuf,
) -> AppResult<usize> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let path = s.get(id)?.path.clone();
        let text = s.text_of(&path).unwrap_or_default();
        let base = logos_experiment::behaviorspace::find_experiment(&text, &name)
            .map_err(|e| AppError::new(e.to_string()))?;
        let (_, rows) =
            logos_experiment::design::design_string_rows(&base, &design).map_err(AppError::new)?;
        let exported = logos_experiment::design::export_to_behaviorspace(&text, &name, &design)
            .map_err(AppError::new)?;
        crate::settings::write_atomically(&output, exported.as_bytes())
            .map_err(|e| AppError::new(format!("{}: {e}", output.display())))?;
        Ok(rows.len())
    })
    .await
}

/// Starts calibrating an experiment's parameters against observed values, or
/// continues the calibration saved in `resume`.
#[tauri::command]
pub(crate) async fn calibration_start(
    core: CoreState<'_>,
    id: u64,
    name: String,
    spec: logos_experiment::calibration::Spec,
    resume: Option<PathBuf>,
) -> AppResult<u64> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let session = s.get(id)?;
        if session.is_dirty() {
            return Err(AppError::new(
                "Save the model first: calibration runs the model file as it is on disk.",
            ));
        }
        let text = s.text_of(&session.path).unwrap_or_default();
        // Only this experiment: another one's pre-experiment command doesn't stop it. Its
        // waves run from a file of rows, which carries no such commands, so one that has them
        // is refused by name.
        let e = calibration_experiment(&text, &name)?;
        let config = core.netlogo_config();
        let base = experiments::calibrate::Base {
            model: session.path.clone(),
            settings: experiments::SettingsFile::load(&session.path).get(&name),
            experiment: name,
            config,
            passphrase: core.passphrase.lock().unwrap().clone(),
            engine: core.store.load().engine_kind(),
            parallel: core.store.load().parallel(),
            gpu: core.store.load().gpu(),
            jit: core.store.load().jit(),
            netlogo_let_quirk: core.store.load().netlogo_let_quirk(),
            python: core.store.load().python(),
            repetitions: e.repetitions,
            sequential: e.sequential_run_order,
        };
        core.calibrations
            .start(core.studies.clone(), base, spec, resume, core.emit.clone())
    })
    .await
}

#[tauri::command]
pub(crate) fn calibration_get(
    core: CoreState,
    id: u64,
) -> AppResult<experiments::calibrate::CalibrationView> {
    core.calibrations.get(id)
}

#[tauri::command]
pub(crate) fn calibration_stop(core: CoreState, id: u64) -> AppResult<()> {
    core.calibrations.stop(id, &core.studies)
}

/// The model's saved calibrations, newest first: folder (relative to the project), method, waves
/// and result.
#[tauri::command]
pub(crate) async fn calibration_list(core: CoreState<'_>, id: u64) -> AppResult<Vec<Json>> {
    let core = core.inner().clone();
    blocking(move || {
        let m = model_path(&core, id)?;
        let project = m.parent().unwrap_or(Path::new(".")).to_path_buf();
        let mut out: Vec<(String, Json)> = Vec::new();
        for e in std::fs::read_dir(project.join("results"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let dir = e.path();
            if let Ok((c, r)) = experiments::calibrate::load(&dir) {
                let name = dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                out.push((
                    name.clone(),
                    json!({
                        "folder": format!("results/{name}"),
                        "path": dir,
                        "spec": c.spec,
                        "result": r,
                    }),
                ));
            }
        }
        out.sort_by(|a, b| b.0.cmp(&a.0));
        Ok(out.into_iter().map(|(_, v)| v).collect())
    })
    .await
}

/// The experiment `name` as calibration reads it: by name, so the model's other experiments
/// don't matter, and refused, saying why, when it has commands a wave's file of rows can't
/// carry.
fn calibration_experiment(text: &str, name: &str) -> AppResult<logos_experiment::Experiment> {
    use logos_experiment::ExperimentError;
    logos_experiment::find_experiment(text, name).map_err(|e| match e {
        ExperimentError::NotFound(_) => {
            AppError::new(format!("The model has no experiment {name}."))
        }
        ExperimentError::Unsupported { feature, .. } => AppError::new(format!(
            "Calibration can't run the experiment {name} yet: it has {feature}, which the \
             calibration's runs would leave out. Make a new sweep (Experiments, New sweep) and \
             calibrate that."
        )),
        other => AppError::new(other.to_string()),
    })
}

#[tauri::command]
pub(crate) async fn experiment_run(
    core: CoreState<'_>,
    id: u64,
    name: String,
    settings: experiments::LogosSettings,
    resume: Option<PathBuf>,
    replay: Option<PathBuf>,
    on_netlogo: Option<bool>,
) -> AppResult<u64> {
    let core = core.inner().clone();
    blocking(move || {
        let s = core.sessions()?;
        let session = s.get(id)?;
        // On NetLogo when the user asked after a native run stopped, or reopened the model
        // there.
        let on_netlogo = on_netlogo.unwrap_or(false) || s.on_netlogo(&session.path);
        if session.is_dirty() {
            return Err(AppError::new(
                "Save the model first: experiments run the model file as it is on disk.",
            ));
        }
        let text = s.text_of(&session.path).unwrap_or_default();
        experiments::classroom::check_run(&session.path, &text, &name)?;
        let config = core.netlogo_config();
        let req = experiments::StartRequest {
            model: session.path.clone(),
            experiment: name,
            settings,
            resume,
            replay,
            out_dir: None,
            config,
            passphrase: core.passphrase.lock().unwrap().clone(),
            engine: core.store.load().engine_kind(),
            on_netlogo,
            parallel: core.store.load().parallel(),
            gpu: core.store.load().gpu(),
            jit: core.store.load().jit(),
            netlogo_let_quirk: core.store.load().netlogo_let_quirk(),
            python: core.store.load().python(),
        };
        core.studies.start(req, core.emit.clone())
    })
    .await
}

#[tauri::command]
pub(crate) fn study_status(core: CoreState, id: u64) -> AppResult<experiments::StudyView> {
    core.studies.get(id)
}

#[tauri::command]
pub(crate) fn study_stop(core: CoreState, id: u64) -> AppResult<()> {
    core.studies.stop(id)
}

#[tauri::command]
pub(crate) fn study_stop_now(core: CoreState, id: u64) -> AppResult<()> {
    core.studies.stop_now(id)
}

#[tauri::command]
pub(crate) async fn results_past(
    core: CoreState<'_>,
    id: u64,
) -> AppResult<Vec<experiments::PastRun>> {
    let core = core.inner().clone();
    blocking(move || Ok(experiments::past(&model_path(&core, id)?))).await
}

#[tauri::command]
pub(crate) async fn results_read(dir: PathBuf) -> AppResult<Json> {
    blocking(move || experiments::read_results(&dir, 2000)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const WSP: &str = include_str!(
        "../../../../corpus/conformance-models/Sample Models/Biology/Wolf Sheep Predation.nlogox"
    );

    /// A sweep added to Wolf Sheep Predation calibrates although the model's stock experiments
    /// have pre-experiment commands.
    #[test]
    fn another_experiments_pre_experiment_command_does_not_stop_calibration() {
        let sweep = r#"<experiment name="My sweep" repetitions="2" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="50">
      <setup>setup</setup>
      <go>go</go>
      <metrics>
        <metric>count sheep</metric>
      </metrics>
      <constants>
        <enumeratedValueSet variable="initial-number-sheep">
          <value value="50"></value>
          <value value="100"></value>
        </enumeratedValueSet>
      </constants>
    </experiment>
    "#;
        let at = WSP.find("<experiment ").unwrap();
        let text = format!("{}{sweep}{}", &WSP[..at], &WSP[at..]);
        let e = calibration_experiment(&text, "My sweep").unwrap();
        assert_eq!(e.repetitions, 2);
        assert!(e.sequential_run_order);
        // A stock experiment with a pre-experiment command is refused by name, with a way on.
        let refused = calibration_experiment(&text, "New BehaviorSpace Features").unwrap_err();
        assert!(refused.message.contains("New sweep"), "{}", refused.message);
        assert!(
            refused.message.contains("preExperiment"),
            "{}",
            refused.message
        );
        let missing = calibration_experiment(&text, "Nope").unwrap_err();
        assert_eq!(missing.message, "The model has no experiment Nope.");
    }
}
