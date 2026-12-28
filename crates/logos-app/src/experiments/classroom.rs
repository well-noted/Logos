//! Classroom experiments in the app: a one-factor sweep made from a form or an instructor's
//! preset, the presets themselves, the per-value summary of a results folder, and the report.
//! The data and the report's layout are [`logos_experiment::classroom`] and
//! [`logos_experiment::report`]; this module reads them from the model's files.

use std::path::{Path, PathBuf};

use logos_experiment::assignment::{self as package, Manifest, PackageSpec};
use logos_experiment::classroom::{
    self, ChartStyle, Observation, PartKind, Preset, RunFinal, Snapshot, Summary,
};
use logos_experiment::report::{Report, Work, WorkedAssignment, WorkedPart};
use logos_experiment::results::ResultsDir;
use serde_json::{Value as Json, json};

use crate::experiments::{SettingsFile, past, save_file};
use crate::session::{AppError, AppResult};

mod owncode;
use owncode::OwnCode;

fn err(e: impl std::fmt::Display) -> AppError {
    AppError::new(e.to_string())
}

/// The instructor presets in the model's settings file.
pub fn presets(model: &Path) -> Vec<Preset> {
    Preset::all(SettingsFile::load(model).doc())
}

/// Saves `preset` under its name, replacing one of that name. A part where the student chooses
/// has its choices checked, each as the preset it becomes once chosen.
pub fn save_preset(model: &Path, preset: &Preset) -> AppResult<()> {
    if preset.name.trim().is_empty() {
        return Err(AppError::new("Give the preset a name."));
    }
    if preset.kind == PartKind::Observe {
        // The student runs the model; nothing is varied.
    } else if preset.choices.is_empty() {
        check_varied(preset)?;
    } else {
        if !preset.parameters.is_empty() {
            return Err(AppError::new(
                "A part where the student chooses varies no slider of its own.",
            ));
        }
        for c in &preset.choices {
            if c.value.trim().is_empty() {
                return Err(AppError::new(format!(
                    "Give {} the value it is held at when another setting is chosen.",
                    c.name
                )));
            }
            check_varied(&preset.with_choice(Some(&c.name)))?;
        }
    }
    let mut f = SettingsFile::load(model);
    preset.to_doc(f.doc_mut());
    save_file(model, &f)
}

/// What's wrong with the slider `preset` varies: none, no values or range, a range the wrong way
/// round, its own values outside it, or locked too.
fn check_varied(preset: &Preset) -> AppResult<()> {
    let Some(p) = preset.parameters.first() else {
        return Err(AppError::new("Choose the slider the preset varies."));
    };
    if p.values.is_empty() && (p.min.is_none() || p.max.is_none()) {
        return Err(AppError::new(format!(
            "Give {} some values, or the range the student may choose them in.",
            p.name
        )));
    }
    if let (Some(a), Some(b)) = (p.min, p.max)
        && a > b
    {
        return Err(AppError::new(format!(
            "The range of {} runs from {a} up to {b}: the smallest value goes first.",
            p.name
        )));
    }
    if let Some(why) = preset.refuse(&p.name, &p.values) {
        return Err(AppError::new(format!("The preset's own values: {why}.")));
    }
    if preset
        .locked
        .iter()
        .any(|l| l.name.eq_ignore_ascii_case(&p.name))
    {
        return Err(AppError::new(format!(
            "{} can't be both varied and locked.",
            p.name
        )));
    }
    Ok(())
}

pub fn delete_preset(model: &Path, name: &str) -> AppResult<()> {
    let mut f = SettingsFile::load(model);
    Preset::remove(f.doc_mut(), name);
    save_file(model, &f)
}

/// The preset `experiment` was made from, when the settings file still has it, as the
/// student's choice makes it in a part where they choose ([`Preset::with_choice`]).
pub fn preset_for(model: &Path, experiment: &str) -> Option<Preset> {
    let f = SettingsFile::load(model);
    let name = classroom::preset_of(f.doc(), experiment)?;
    let chosen = classroom::chosen_of(f.doc(), experiment);
    Preset::get(f.doc(), &name).map(|p| p.with_choice(chosen.as_deref()))
}

/// Why setting `variable` of `experiment` to `values` breaks its preset.
pub fn refuse_edit(
    model: &Path,
    experiment: &str,
    variable: &str,
    values: &[String],
) -> Option<String> {
    let doc = SettingsFile::load(model);
    if classroom::unlocks_of(doc.doc(), experiment)
        .iter()
        .any(|u| u.name.eq_ignore_ascii_case(variable))
    {
        return None;
    }
    preset_for(model, experiment)?.refuse(variable, values)
}

/// Records that the person unlocked `variable` in `experiment` ("Enable anyway"), so changing
/// it is allowed and every output made from the runs afterwards says so.
pub fn unlock(model: &Path, experiment: &str, variable: &str) -> AppResult<()> {
    if preset_for(model, experiment).is_none() {
        return Err(AppError::new(format!(
            "{experiment} wasn't made from a preset, so nothing in it is locked."
        )));
    }
    let mut f = SettingsFile::load(model);
    let at = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
    classroom::add_unlock(f.doc_mut(), experiment, variable, &at);
    save_file(model, &f)
}

/// The settings the open part of the assignment beside `model` locks, with their values, for
/// the Interface tab: the part `experiment` was made from, as the student's choice makes
/// it. With no part open, only what every part locks at the same value. Empty for a model that
/// isn't an assignment's.
pub fn assignment_locks(model: &Path, experiment: Option<&str>) -> Json {
    let Some(m) = Manifest::beside(model) else {
        return json!({ "locked": [], "unlocked": [] });
    };
    let f = SettingsFile::load(model);
    // The open part: the experiment's, or an observation part by its name.
    let open = experiment
        .and_then(|e| {
            preset_for(model, e)
                .or_else(|| Preset::get(f.doc(), e).filter(|p| p.kind == PartKind::Observe))
        })
        .filter(|p| m.parts.contains(&p.name));
    let mut locked: Vec<Json> = Vec::new();
    match open {
        Some(p) => {
            for l in &p.locked {
                locked.push(json!({ "name": l.name, "value": l.value, "preset": p.name }));
            }
        }
        None => {
            let parts: Vec<Preset> = m
                .parts
                .iter()
                .filter_map(|part| Preset::get(f.doc(), part))
                .collect();
            if let Some((first, rest)) = parts.split_first() {
                for l in &first.locked {
                    let everywhere = rest.iter().all(|p| {
                        p.locked_value(&l.name)
                            .is_some_and(|o| classroom::same_literal(&o.value, &l.value))
                            && p.choice(&l.name).is_none()
                    });
                    if everywhere && first.choice(&l.name).is_none() {
                        locked.push(
                            json!({ "name": l.name, "value": l.value, "preset": "every part" }),
                        );
                    }
                }
            }
        }
    }
    json!({ "locked": locked, "unlocked": classroom::interface_unlocks(f.doc()) })
}

/// Records that a locked setting was unlocked on the Interface tab ("Enable anyway").
pub fn unlock_on_interface(model: &Path, variable: &str) -> AppResult<()> {
    if Manifest::beside(model).is_none() {
        return Err(AppError::new(
            "This model wasn't opened from a Logos assignment (*.lga).",
        ));
    }
    let mut f = SettingsFile::load(model);
    let at = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
    classroom::add_interface_unlock(f.doc_mut(), variable, &at);
    save_file(model, &f)
}

/// The preset `experiment` was made from and where `model_text`'s experiment deviates from it.
pub fn assignment_record(
    model: &Path,
    model_text: &str,
    experiment: &str,
) -> Option<classroom::AssignmentRecord> {
    let preset = preset_for(model, experiment)?;
    let e = logos_experiment::find_experiment(model_text, experiment).ok()?;
    let file = SettingsFile::load(model);
    let unlocks = classroom::unlocks_of(file.doc(), experiment);
    // An earlier run's record keeps the first; else the notes as they are now.
    let notes = classroom::Notes::from_doc(file.doc(), experiment);
    let first = past(model)
        .into_iter()
        .filter(|r| r.experiment == experiment)
        .filter_map(|r| classroom::AssignmentRecord::read(&r.dir))
        .rfind(|r| r.hypothesis.is_some());
    let (hypothesis, reasoning) = match first {
        Some(r) => (r.hypothesis, r.reasoning),
        None => (
            Some(notes.hypothesis.clone()),
            Some(notes.reasoning.clone()),
        ),
    };
    Some(classroom::AssignmentRecord {
        hypothesis,
        reasoning,
        deviations: preset.deviations(&e, &unlocks),
        chosen: classroom::chosen_of(file.doc(), experiment),
        preset: preset.name,
        interface_unlocked: classroom::interface_unlocks(file.doc()),
        model_core_sha256: Some(package::model_core_sha256(model_text)),
    })
}

/// Refuses to run an experiment that deviates from its preset where the person didn't unlock
/// it (a change made outside the app's prompt), saying what changed.
pub fn check_run(model: &Path, model_text: &str, experiment: &str) -> AppResult<()> {
    let Some(record) = assignment_record(model, model_text, experiment) else {
        return Ok(());
    };
    if Manifest::beside(model).is_some()
        && let Some(p) = preset_for(model, experiment)
    {
        let notes = classroom::Notes::from_doc(SettingsFile::load(model).doc(), experiment);
        let missing = p.run_missing(&notes);
        if !missing.is_empty() {
            return Err(AppError::new(format!(
                "Before Run, write {}.",
                join_words(&missing)
            )));
        }
    }
    let silent: Vec<String> = record
        .deviations
        .iter()
        .filter(|d| d.unlocked.is_none())
        .map(|d| {
            format!(
                "{} is {} where the assignment has {}",
                d.name, d.used, d.default
            )
        })
        .collect();
    if silent.is_empty() {
        return Ok(());
    }
    Err(AppError::new(format!(
        "This experiment was made from the preset {} and differs from it where nothing was \
         unlocked: {}. Unlock the setting in the experiment (Enable anyway) to keep the change \
         on record, or put it back.",
        record.preset,
        silent.join("; ")
    )))
}

/// Writes the assignment record into a new results folder, for an experiment made from a
/// preset, from the model file the runs read.
pub fn record_assignment(model: &Path, results: &Path, experiment: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(model).map_err(|e| e.to_string())?;
    match assignment_record(model, &text, experiment) {
        Some(r) => r.write(results).map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

/// The parameter a summary groups the runs by: the preset's, else the first variable that
/// differs between runs, else the experiment's first swept variable.
fn parameter_for(
    runs: &[RunFinal],
    experiment: Option<&logos_experiment::Experiment>,
    preset: Option<&Preset>,
) -> Option<String> {
    let varied = classroom::varied(runs);
    if let Some(p) = preset.and_then(|p| p.parameters.first())
        && (varied.is_empty() || varied.iter().any(|v| v.eq_ignore_ascii_case(&p.name)))
    {
        return Some(p.name.clone());
    }
    varied.first().cloned().or_else(|| {
        experiment?
            .variables
            .iter()
            .find(|v| v.values.len() > 1)
            .map(|v| v.name.clone())
    })
}

/// A results folder's runs, final values, and summary by `parameter` (or the one
/// [`parameter_for`] picks).
fn summarize_dir(
    dir: &Path,
    parameter: Option<String>,
    experiment: Option<&logos_experiment::Experiment>,
    preset: Option<&Preset>,
) -> AppResult<(ResultsDir, Vec<RunFinal>, Option<Summary>)> {
    let r = ResultsDir::open(dir).map_err(err)?;
    let runs = classroom::finals(&r.saved_runs().map_err(err)?);
    let parameter = parameter.or_else(|| parameter_for(&runs, experiment, preset));
    let summary = parameter
        .filter(|_| !runs.is_empty())
        .map(|p| classroom::summarize(&runs, &r.meta.metrics, &p));
    Ok((r, runs, summary))
}

/// The summary of a results folder for the run page: the variables that differ between runs,
/// the summary by `parameter`, and each metric's chart in the app's colors.
pub fn summary(dir: &Path, parameter: Option<String>) -> AppResult<Json> {
    let (r, runs, summary) = summarize_dir(dir, parameter, None, None)?;
    let preset = preset_for(&r.meta.model, &r.meta.experiment);
    let summary = match (&summary, &preset) {
        // The preset's parameter when the runs vary it.
        (Some(s), Some(p))
            if p.parameters.first().is_some_and(|pp| {
                !pp.name.eq_ignore_ascii_case(&s.parameter)
                    && classroom::varied(&runs)
                        .iter()
                        .any(|v| v.eq_ignore_ascii_case(&pp.name))
            }) =>
        {
            Some(classroom::summarize(
                &runs,
                &r.meta.metrics,
                &p.parameters[0].name,
            ))
        }
        _ => summary,
    };
    // The charts' axes name a metric by its monitor's label where the model has one, as the
    // table beside them does.
    let labels = monitor_labels(&r.meta.model);
    let charts: Vec<Option<String>> = summary
        .as_ref()
        .map(|s| {
            let mut named = s.clone();
            for m in &mut named.metrics {
                if let Some((_, label)) = labels.iter().find(|(reporter, _)| same_code(reporter, m))
                {
                    *m = label.clone();
                }
            }
            (0..named.metrics.len())
                .map(|m| classroom::chart_svg(&named, m, ChartStyle::APP))
                .collect()
        })
        .unwrap_or_default();
    Ok(json!({
        "varied": classroom::varied(&runs),
        "summary": summary,
        "charts": charts,
        "assignment": classroom::AssignmentRecord::read(dir).map(|a| a.lines()),
    }))
}

/// The model's monitors that have a label: (reporter, label).
fn monitor_labels(model: &Path) -> Vec<(String, String)> {
    let Some(m) = std::fs::read_to_string(model)
        .ok()
        .and_then(|t| logos_nlogox::Nlogox::parse(t).ok())
    else {
        return Vec::new();
    };
    m.typed_widgets()
        .into_iter()
        .filter_map(|w| match (&w.data, w.display.as_deref()) {
            (logos_nlogox::widgets::WidgetData::Monitor { source, .. }, Some(label))
                if !label.trim().is_empty() =>
            {
                Some((source.clone(), label.trim().to_owned()))
            }
            _ => None,
        })
        .collect()
}

/// Whether two pieces of code are the same but for their spacing.
fn same_code(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

/// How a run of `e` ends, as a phrase.
fn stop_phrase(e: &logos_experiment::Experiment) -> String {
    let cond = e.exit_condition.trim();
    match (e.time_limit, cond.is_empty()) {
        (0, true) => "when the model stops itself".into(),
        (0, false) => format!("when {cond} reports true"),
        (n, true) => format!("at tick {n}"),
        (n, false) => format!("when {cond} reports true, or at tick {n}"),
    }
}

/// The message an assistant request gets in a model whose assignment turns the assistant off.
pub const ASSISTANT_OFF: &str = "This assignment has the assistant turned off.";

/// Whether the model was opened from a Logos assignment that turns the assistant off.
pub fn assistant_off(model: &Path) -> bool {
    Manifest::beside(model).is_some_and(|m| m.assistant_off)
}

/// "a, b and c".
fn join_words(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Whether the student has done what the part asks before the next part and Submit,
/// and what is left, in words: "the runs", "2 pictures", "3 answers". An experiment part's newest experiment with results counts.
pub fn part_left(model: &Path, model_text: &str, part: &Preset) -> Vec<String> {
    let needs = part.next_needs();
    let need = |n: &str| needs.iter().any(|x| x == n);
    let count = |n: usize, one: &str, many: &str| {
        if n == 1 {
            format!("1 {one}")
        } else {
            format!("{n} {many}")
        }
    };
    let mut left = Vec::new();
    if part.kind == PartKind::Observe {
        let o = observation(model, &part.name);
        if need("runs") {
            let missing = part
                .snapshots
                .iter()
                .filter(|m| !o.snapshots.iter().any(|s| s.name == m.name))
                .count();
            if missing > 0 {
                left.push(count(missing, "snapshot", "snapshots"));
            } else if o.snapshots.is_empty() {
                left.push("a snapshot".into());
            }
        }
        if need("answers") {
            let mut n = part
                .questions
                .iter()
                .filter(|q| {
                    !o.answers
                        .iter()
                        .any(|a| &a.question == *q && !a.answer.trim().is_empty())
                })
                .count();
            for m in &part.snapshots {
                let taken = o.snapshots.iter().find(|s| s.name == m.name);
                n += m
                    .questions
                    .iter()
                    .filter(|q| {
                        !taken.is_some_and(|s| {
                            s.answers
                                .iter()
                                .any(|a| &a.question == *q && !a.answer.trim().is_empty())
                        })
                    })
                    .count();
            }
            if n > 0 {
                left.push(count(n, "answer", "answers"));
            }
        }
        return left;
    }
    let tried = experiments_of(model, &part.name);
    let done = tried
        .iter()
        .find_map(|e| latest_results(model, e).map(|d| (e.clone(), d)));
    let experiment = done
        .as_ref()
        .map(|(e, _)| e.clone())
        .or_else(|| tried.first().cloned());
    let notes = experiment
        .as_deref()
        .map(|e| classroom::Notes::from_doc(SettingsFile::load(model).doc(), e))
        .unwrap_or_default();
    let p = experiment
        .as_deref()
        .and_then(|e| preset_for(model, e))
        .unwrap_or_else(|| part.clone());
    if need("runs") && done.is_none() {
        left.push("the runs".into());
    }
    if need("pictures")
        && let Some((e, dir)) = &done
        && let Ok(plan) = replay_plan(model, model_text, e, Some(dir))
    {
        let missing = plan
            .pictures
            .iter()
            .filter(|p| !plan.taken.iter().any(|t| t.name == p.name))
            .count();
        if missing > 0 {
            left.push(count(missing, "picture", "pictures"));
        }
    }
    if need("answers") {
        let mut n = p.unanswered(&notes).len();
        if p.asks_for("hypothesis") && notes.hypothesis.trim().is_empty() {
            n += 1;
        }
        if p.asks_for("reasoning") && notes.reasoning.trim().is_empty() {
            n += 1;
        }
        if n > 0 {
            left.push(count(n, "answer", "answers"));
        }
    }
    left
}

/// The newest complete results folder of `experiment`.
pub fn latest_results(model: &Path, experiment: &str) -> Option<PathBuf> {
    past(model)
        .into_iter()
        .find(|p| p.experiment == experiment && p.complete)
        .map(|p| p.dir)
}

/// What the report of `experiment` says, from the model, its settings and the results in
/// `dir` (the newest complete ones when `None`).
pub fn build_report(
    model: &Path,
    model_text: &str,
    experiment: &str,
    dir: Option<&Path>,
) -> AppResult<Report> {
    let e = logos_experiment::find_experiment(model_text, experiment).ok();
    let settings = SettingsFile::load(model).get(experiment);
    let preset = preset_for(model, experiment);
    let dir = dir
        .map(Path::to_path_buf)
        .or_else(|| latest_results(model, experiment));
    let (meta, saved, runs, summary) = match &dir {
        Some(d) => {
            let (r, runs, summary) = summarize_dir(d, None, e.as_ref(), preset.as_ref())?;
            let saved = r.saved().map_err(err)?;
            (Some(r.meta), saved, runs, summary)
        }
        None => (None, Vec::new(), Vec::new(), None),
    };
    let parameter = summary
        .as_ref()
        .map(|s| s.parameter.clone())
        .or_else(|| preset.as_ref()?.parameters.first().map(|p| p.name.clone()))
        .or_else(|| {
            e.as_ref()?
                .variables
                .iter()
                .find(|v| v.values.len() > 1)
                .map(|v| v.name.clone())
        })
        .unwrap_or_default();
    let values = summary
        .as_ref()
        .map(|s| s.groups.iter().map(|g| g.value.clone()).collect())
        .or_else(|| {
            e.as_ref()?
                .variables
                .iter()
                .find(|v| v.name.eq_ignore_ascii_case(&parameter))
                .map(|v| v.values.clone())
        })
        .unwrap_or_default();
    let held = e
        .as_ref()
        .map(|e| {
            e.variables
                .iter()
                .filter(|v| v.values.len() == 1 && !v.name.eq_ignore_ascii_case(&parameter))
                .map(|v| {
                    let locked = preset
                        .as_ref()
                        .is_some_and(|p| p.locked_value(&v.name).is_some());
                    (v.name.clone(), v.values[0].clone(), locked)
                })
                .collect()
        })
        .unwrap_or_default();
    let provenance = meta.as_ref().and_then(|m| m.provenance.clone());
    let model_hash = provenance.as_ref().and_then(|p| {
        p.files
            .iter()
            .find(|f| f.role == "model")
            .and_then(|f| f.sha256.clone())
    });
    let engine = provenance
        .as_ref()
        .map(|p| {
            let language = match &p.tool {
                Some(tool) => format!("{tool} {}", p.tool_version.clone().unwrap_or_default())
                    .trim()
                    .to_owned(),
                None => format!("NetLogo {}", p.netlogo_version),
            };
            if p.engine.as_deref() == Some("native") {
                format!("the Logos native engine, running the model as {language}")
            } else {
                language
            }
        })
        .unwrap_or_else(|| "no runs yet".into());
    Ok(Report {
        experiment: experiment.to_owned(),
        model: model
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        made: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
        runs_started: meta
            .as_ref()
            .map(|m| {
                m.created
                    .chars()
                    .take(16)
                    .collect::<String>()
                    .replace('T', " ")
            })
            .unwrap_or_else(|| "not run yet".into()),
        parameter,
        values,
        // A sweep's runs per value are its seeds times BehaviorSpace's repetitions.
        repetitions: e.as_ref().map_or(1, |e| {
            let seeds = e
                .variables
                .iter()
                .find(|v| v.name.eq_ignore_ascii_case(classroom::SEED))
                .map_or(1, |v| v.values.len().max(1) as u64);
            e.repetitions.max(1) * seeds
        }),
        stop: e
            .as_ref()
            .map(stop_phrase)
            .unwrap_or_else(|| "as the model's experiment says".into()),
        metrics: meta
            .as_ref()
            .map(|m| m.metrics.clone())
            .or_else(|| e.as_ref().map(|e| e.metrics.clone()))
            .unwrap_or_default(),
        held,
        preset: preset.as_ref().map(|p| p.name.clone()),
        instructions: preset
            .as_ref()
            .map(|p| p.instructions.clone())
            .unwrap_or_default(),
        notes: settings.notes,
        summary,
        seeds: saved
            .iter()
            .map(|s| {
                (
                    s.result.run_number,
                    s.record.as_ref().and_then(|r| {
                        r.random_seed
                            .clone()
                            .or_else(|| r.seed.map(|x| x.to_string()))
                    }),
                )
            })
            .collect(),
        runs,
        model_hash,
        model_hash_now: logos_experiment::provenance::hash_file(model).ok(),
        instructions_html: None,
        labels: measure_labels(model_text, preset.as_ref()),
        // The runs' own record when they have one, else the experiment as it is now.
        assignment: dir
            .as_deref()
            .and_then(classroom::AssignmentRecord::read)
            .or_else(|| assignment_record(model, model_text, experiment)),
        logos_version: provenance
            .as_ref()
            .map(|p| p.logos_version.clone())
            .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned()),
        engine,
    })
}

/// Writes the report of `experiment` to `output` as Markdown (`.md`, its charts as SVG files
/// beside it) or HTML (anything else); returns the files written.
pub fn write_report(
    model: &Path,
    model_text: &str,
    experiment: &str,
    dir: Option<&Path>,
    output: &Path,
    instructions_html: Option<String>,
) -> AppResult<Vec<PathBuf>> {
    let mut report = build_report(model, model_text, experiment, dir)?;
    report.instructions_html = instructions_html;
    let write = |path: &Path, text: &str| {
        crate::settings::write_atomically(path, text.as_bytes())
            .map_err(|e| AppError::new(format!("{}: {e}", path.display())))
    };
    let markdown = output
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("md") || x.eq_ignore_ascii_case("markdown"));
    if !markdown {
        write(output, &report.html())?;
        return Ok(vec![output.to_owned()]);
    }
    let stem = output
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "report".into());
    let mut written = Vec::new();
    let mut charts = Vec::new();
    if let Some(s) = &report.summary {
        for m in 0..s.metrics.len() {
            match classroom::chart_svg(s, m, ChartStyle::PRINT) {
                Some(svg) => {
                    let name = format!("{stem} chart {}.svg", m + 1);
                    let path = output.with_file_name(&name);
                    write(&path, &svg)?;
                    written.push(path);
                    charts.push(Some(name));
                }
                None => charts.push(None),
            }
        }
    }
    write(output, &report.markdown(&charts))?;
    written.insert(0, output.to_owned());
    Ok(written)
}

// ---- assignment packages -------------------------------------------------------------

fn made_with() -> String {
    format!("Logos {}", logos_experiment::replies::build_id())
}

// ---- observation parts --------------------------------------------------------------

/// A part's name as a folder name: what Windows can't have in one, as hyphens.
fn folder_name(part: &str) -> String {
    part.chars()
        .map(|c| {
            if "<>:\"/\\|?*".contains(c) || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim()
        .trim_end_matches('.')
        .to_owned()
}

/// Where an observation part's snapshots are kept, beside the model, and in a submission.
pub fn observation_path(part: &str) -> String {
    format!("observations/{}", folder_name(part))
}

/// The student's observation of `part`: its snapshots and answers, or none yet.
pub fn observation(model: &Path, part: &str) -> Observation {
    let dir = model
        .parent()
        .unwrap_or(Path::new("."))
        .join(observation_path(part));
    std::fs::read_to_string(dir.join(classroom::OBSERVATION_FILE))
        .ok()
        .and_then(|t| serde_json::from_str::<Observation>(&t).ok())
        .unwrap_or_else(|| Observation {
            part: part.to_owned(),
            ..Observation::default()
        })
}

fn write_observation(model: &Path, o: &Observation) -> AppResult<()> {
    let dir = model
        .parent()
        .unwrap_or(Path::new("."))
        .join(observation_path(&o.part));
    std::fs::create_dir_all(&dir).map_err(err)?;
    let text = serde_json::to_string_pretty(o).map_err(err)?;
    crate::settings::write_atomically(&dir.join(classroom::OBSERVATION_FILE), text.as_bytes())
        .map_err(err)
}

/// Keeps a snapshot of `part`: its picture (a PNG as a `data:` address) in the part's folder,
/// and the snapshot, with when and from which model it was taken, in its record.
pub fn save_snapshot(
    model: &Path,
    model_text: &str,
    part: &str,
    mut snapshot: Snapshot,
    picture: &str,
) -> AppResult<Observation> {
    use base64::Engine as _;
    let mut o = observation(model, part);
    let folder = model
        .parent()
        .unwrap_or(Path::new("."))
        .join(observation_path(part));
    // A picture's name no other snapshot has, a removed one's included.
    let mut n = o.snapshots.len() + 1;
    while folder.join(format!("snapshot {n}.png")).exists()
        || o.snapshots
            .iter()
            .any(|s| s.picture == format!("snapshot {n}.png"))
    {
        n += 1;
    }
    let file = format!("snapshot {n}.png");
    let dir = model
        .parent()
        .unwrap_or(Path::new("."))
        .join(observation_path(part));
    std::fs::create_dir_all(&dir).map_err(err)?;
    if let Some(b64) = picture.strip_prefix("data:image/png;base64,") {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| AppError::new(format!("The view's picture can't be read: {e}")))?;
        std::fs::write(dir.join(&file), bytes).map_err(err)?;
        snapshot.picture = file;
    }
    snapshot.at = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
    snapshot.model_core_sha256 = package::model_code_sha256(model_text);
    o.snapshots.push(snapshot);
    write_observation(model, &o)?;
    Ok(o)
}

/// Saves the notes and answers of `obs` (and which snapshots it keeps), leaving what each kept
/// snapshot recorded as it was.
pub fn save_observation(model: &Path, obs: &Observation) -> AppResult<Observation> {
    let old = observation(model, &obs.part);
    let mut o = Observation {
        part: obs.part.clone(),
        answers: obs.answers.clone(),
        snapshots: Vec::new(),
    };
    for s in &obs.snapshots {
        if let Some(kept) = old
            .snapshots
            .iter()
            .find(|k| k.picture == s.picture && k.at == s.at)
        {
            o.snapshots.push(Snapshot {
                name: s.name.clone(),
                note: s.note.clone(),
                answers: s.answers.clone(),
                ..kept.clone()
            });
        }
    }
    write_observation(model, &o)?;
    Ok(o)
}

// ---- watching a run, and the pictures an experiment part asks for ------------------

/// One run of an experiment as the Interface tab runs it again: its number, its settings (the
/// seed among them) as NetLogo literals, the value of the setting varied, and, for a run that
/// has finished, its final values as text.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayRun {
    pub run: u64,
    pub settings: Vec<classroom::LockedValue>,
    pub value: String,
    pub finals: Vec<String>,
    /// The steps it made, for a run that has finished.
    pub steps: Option<u64>,
}

/// A picture the part asks for, of one run.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PictureToTake {
    pub run: u64,
    /// The tick (a run's steps); `None` at the run's end.
    pub tick: Option<u64>,
    pub name: String,
}

/// What running an experiment's runs again on the Interface tab needs: its setup and go
/// commands, how a run stops, its metrics, each run, and the pictures its part asks for with
/// those already taken of the results in `dir`.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayPlan {
    pub setup: String,
    pub go: String,
    pub exit_condition: String,
    /// The most steps a run makes; 0 when the model stops itself.
    pub time_limit: u64,
    pub metrics: Vec<String>,
    /// The setting the experiment varies, or empty.
    pub parameter: String,
    pub runs: Vec<ReplayRun>,
    pub pictures: Vec<PictureToTake>,
    pub taken: Vec<Snapshot>,
    /// The pictures no run can give, each in a sentence: a run that ended before the tick.
    pub missed: Vec<String>,
}

/// A recorded setting's value as a NetLogo literal: a string quoted, else its text.
fn setting_literal(s: &logos_bridge_client::protocol::Setting) -> String {
    match &s.cell.value {
        Ok(logos_bridge_client::protocol::NlValue::String(v)) => {
            logos_nlogox::widgets::netlogo_string(v)
        }
        _ => s.cell.text.clone(),
    }
}

/// The pictures kept in a results folder.
pub fn pictures_in(dir: &Path) -> Vec<Snapshot> {
    std::fs::read(dir.join(classroom::PICTURES_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// How the runs of `experiment` go, to run them again on the Interface tab: from the runs
/// recorded in `dir` when it has them (their settings and seeds as they ran), else from the
/// experiment's definition, as BehaviorSpace numbers its runs.
pub fn replay_plan(
    model: &Path,
    model_text: &str,
    experiment: &str,
    dir: Option<&Path>,
) -> AppResult<ReplayPlan> {
    let e = logos_experiment::behaviorspace::find_experiment_full(model_text, experiment)
        .map_err(err)?;
    let settings = SettingsFile::load(model);
    let preset = classroom::preset_of(settings.doc(), experiment)
        .and_then(|p| Preset::get(settings.doc(), &p))
        .map(|p| p.with_choice(classroom::chosen_of(settings.doc(), experiment).as_deref()));
    let parameter = preset
        .as_ref()
        .and_then(|p| p.parameters.first().map(|x| x.name.clone()))
        .or_else(|| {
            e.variables
                .iter()
                .find(|v| v.values.len() > 1 && !v.name.eq_ignore_ascii_case(classroom::SEED))
                .map(|v| v.name.clone())
        })
        .unwrap_or_default();
    let recorded = dir
        .and_then(|d| ResultsDir::open(d).ok())
        .and_then(|d| d.saved_runs().ok())
        .filter(|r| !r.is_empty());
    let runs: Vec<ReplayRun> = match recorded {
        Some(saved) => saved
            .iter()
            .map(|r| {
                let settings: Vec<classroom::LockedValue> = r
                    .settings
                    .iter()
                    .map(|s| classroom::LockedValue {
                        name: s.name.clone(),
                        value: setting_literal(s),
                    })
                    .collect();
                ReplayRun {
                    run: r.run_number,
                    value: settings
                        .iter()
                        .find(|l| l.name.eq_ignore_ascii_case(&parameter))
                        .map(|l| l.value.clone())
                        .unwrap_or_default(),
                    settings,
                    finals: r
                        .measurements
                        .last()
                        .map(|m| m.values.iter().map(|c| c.text.clone()).collect())
                        .unwrap_or_default(),
                    steps: Some(r.steps),
                }
            })
            .collect(),
        None => e
            .runs()
            .into_iter()
            .map(|r| ReplayRun {
                run: r.run_number,
                value: r
                    .values
                    .iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case(&parameter))
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default(),
                settings: r
                    .values
                    .into_iter()
                    .map(|(name, value)| classroom::LockedValue { name, value })
                    .collect(),
                finals: Vec::new(),
                steps: None,
            })
            .collect(),
    };
    let numbered: Vec<(u64, String)> = runs.iter().map(|r| (r.run, r.value.clone())).collect();
    let mut pictures: Vec<PictureToTake> = Vec::new();
    let mut missed = Vec::new();
    for spec in preset.iter().flat_map(|p| &p.pictures) {
        for run in spec.runs_of(&numbered) {
            let name = spec.name(run);
            let ended = runs.iter().find(|r| r.run == run).and_then(|r| r.steps);
            if let (Some(tick), Some(end)) = (spec.tick, ended)
                && tick > end
            {
                missed.push(format!("run {run} ended at tick {end}, before tick {tick}"));
                continue;
            }
            if !pictures.iter().any(|p| p.name == name) {
                pictures.push(PictureToTake {
                    run,
                    tick: spec.tick,
                    name,
                });
            }
        }
    }
    Ok(ReplayPlan {
        setup: e.setup.clone(),
        go: e.go.clone(),
        exit_condition: e.exit_condition.clone(),
        time_limit: e.time_limit,
        metrics: e.metrics.clone(),
        parameter,
        runs,
        pictures,
        taken: dir.map(pictures_in).unwrap_or_default(),
        missed,
    })
}

/// Keeps a picture of a run in its results folder `dir` (a PNG as a `data:` address), replacing
/// one of the same name, with when and from which model's code it was taken. `dir` must be one of
/// the model's results folders.
pub fn save_picture(
    model: &Path,
    model_text: &str,
    dir: &Path,
    mut picture: Snapshot,
    png: &str,
) -> AppResult<Vec<Snapshot>> {
    use base64::Engine as _;
    let results = model.parent().unwrap_or(Path::new(".")).join("results");
    if !dir.starts_with(&results) || !dir.is_dir() {
        return Err(AppError::new(
            "Pictures are kept in one of the model's results folders.",
        ));
    }
    let Some(run) = picture.run else {
        return Err(AppError::new("A picture of a run names its run."));
    };
    let file = match picture.name.rsplit_once(" at tick ") {
        Some((_, tick)) => format!("run-{run}-tick-{}.png", tick.trim()),
        None => format!("run-{run}-end.png"),
    };
    let folder = dir.join(classroom::PICTURES_DIR);
    std::fs::create_dir_all(&folder).map_err(err)?;
    let b64 = png
        .strip_prefix("data:image/png;base64,")
        .ok_or_else(|| AppError::new("The view's picture isn't a PNG."))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| AppError::new(format!("The view's picture can't be read: {e}")))?;
    std::fs::write(folder.join(&file), bytes).map_err(err)?;
    picture.picture = format!("{}/{file}", classroom::PICTURES_DIR);
    picture.at = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false);
    picture.model_core_sha256 = package::model_code_sha256(model_text);
    let mut all = pictures_in(dir);
    all.retain(|s| s.name != picture.name);
    all.push(picture);
    all.sort_by_key(|s| (s.run.unwrap_or(0), s.tick as u64));
    let text = serde_json::to_string_pretty(&all).map_err(err)?;
    crate::settings::write_atomically(&dir.join(classroom::PICTURES_FILE), text.as_bytes())
        .map_err(err)?;
    Ok(all)
}

/// The pictures in `dir` as `data:` addresses, for the exported document.
fn pictures_with_data(dir: &Path) -> Vec<(Snapshot, String)> {
    use base64::Engine as _;
    pictures_in(dir)
        .into_iter()
        .map(|s| {
            let src = std::fs::read(dir.join(&s.picture))
                .map(|b| {
                    format!(
                        "data:image/png;base64,{}",
                        base64::engine::general_purpose::STANDARD.encode(b)
                    )
                })
                .unwrap_or_default();
            (s, src)
        })
        .collect()
}

/// An observation part's report: the part's instructions, and each snapshot with its picture,
/// tick, monitors, note and answers, then the part's answers.
fn observation_report(
    title: &str,
    student: &str,
    part: &Preset,
    o: &Observation,
    picture: &dyn Fn(&str) -> Option<Vec<u8>>,
    instructions_html: Option<&str>,
) -> String {
    use base64::Engine as _;
    let h = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let mut out = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>{} - {}</title>\n<style>body{{font-family:system-ui,'Segoe UI',sans-serif;color:#1f2328;margin:0;line-height:1.5}}main{{max-width:820px;margin:0 auto;padding:24px 16px}}img{{max-width:100%;border:1px solid #d1d9e0}}table{{border-collapse:collapse}}th,td{{border:1px solid #d1d9e0;padding:3px 8px;text-align:left}}section{{margin:18px 0}}</style></head><body><main>\n<h1>{}</h1>\n<p>{}{}</p>\n",
        h(title),
        h(&part.name),
        h(&part.name),
        h(title),
        if student.is_empty() {
            String::new()
        } else {
            format!(", {}", h(student))
        }
    );
    if let Some(html) = instructions_html.filter(|x| !x.trim().is_empty()) {
        out.push_str(&format!(
            "<h2>Instructions</h2>\n<div class=\"instructions\">{html}</div>\n"
        ));
    }
    out.push_str("<h2>Snapshots</h2>\n");
    if o.snapshots.is_empty() {
        out.push_str("<p>None yet.</p>\n");
    }
    for s in &o.snapshots {
        out.push_str(&format!(
            "<section>\n<h3>{} (tick {})</h3>\n",
            h(&s.name),
            s.tick
        ));
        if let Some(bytes) = picture(&s.picture) {
            out.push_str(&format!(
                "<img alt=\"The view at tick {}\" src=\"data:image/png;base64,{}\">\n",
                s.tick,
                base64::engine::general_purpose::STANDARD.encode(bytes)
            ));
        }
        if !s.monitors.is_empty() {
            out.push_str("<table><tbody>");
            for m in &s.monitors {
                out.push_str(&format!(
                    "<tr><th>{}</th><td>{}</td></tr>",
                    h(&m.label),
                    h(&m.text)
                ));
            }
            out.push_str("</tbody></table>\n");
        }
        if !s.note.trim().is_empty() {
            out.push_str(&format!("<p>{}</p>\n", h(s.note.trim())));
        }
        for a in &s.answers {
            out.push_str(&format!(
                "<p><strong>{}</strong><br>{}</p>\n",
                h(&a.question),
                h(&a.answer)
            ));
        }
        out.push_str("</section>\n");
    }
    if !o.answers.is_empty() {
        out.push_str("<h2>Answers</h2>\n");
        for a in &o.answers {
            out.push_str(&format!(
                "<p><strong>{}</strong><br>{}</p>\n",
                h(&a.question),
                h(&a.answer)
            ));
        }
    }
    out.push_str("</main></body></html>\n");
    out
}

/// The table in the model's settings file that keeps what the model was last made into an
/// assignment with, so Make a Logos assignment fills in from it the next time. It stays
/// in the instructor's folder: the package's settings carry only the parts' presets. Apart
/// from `[assignment]`, which holds the Interface tab's unlocks; a draft found there
/// is still read, and moved on the next save.
const DRAFT: &str = "assignment_draft";
const OLD_DRAFT: &str = "assignment";

/// What Make a Logos assignment starts from: what the model was last made into an assignment
/// with, else the assignment it was opened from, else nothing.
pub fn assignment_draft(model: &Path) -> Option<PackageSpec> {
    let f = SettingsFile::load(model);
    let draft = f
        .doc()
        .get(DRAFT)
        .and_then(|i| i.as_table_like())
        .or_else(|| {
            f.doc()
                .get(OLD_DRAFT)
                .and_then(|i| i.as_table_like())
                .filter(|t| t.contains_key("title"))
        });
    if let Some(t) = draft {
        let text = |k: &str| {
            t.get(k)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_owned()
        };
        let list = |k: &str| -> Vec<String> {
            t.get(k)
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default()
        };
        return Some(PackageSpec {
            title: text("title"),
            instructions: text("instructions"),
            parts: list("parts"),
            author: text("author"),
            credit: text("credit"),
            files: list("files"),
            students_change_logos_settings: t
                .get("students_change_logos_settings")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            assistant_off: t
                .get("assistant_off")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            runs: list("runs"),
        });
    }
    let m = Manifest::beside(model)?;
    // The files the instructor named, without those that go in by themselves: the model, its
    // settings, the project file, included code and the instructions' pictures.
    let stem = model
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut own = vec![
        m.model.clone(),
        format!("{stem}.experiments.toml"),
        "logos.toml".to_owned(),
    ];
    own.extend(crate::editors::infomedia::files_named(&m.instructions));
    for p in presets(model) {
        own.extend(crate::editors::infomedia::files_named(&p.instructions));
    }
    // The recorded runs it carried, as the folders they were packed from (`reference/x`, `runs/y`).
    let is_run = |f: &str| f.starts_with("reference/") || f.starts_with("runs/");
    let mut runs: Vec<String> = Vec::new();
    for f in m.files.iter().filter(|f| is_run(f)) {
        let folder: Vec<&str> = f.splitn(3, '/').take(2).collect();
        let folder = folder.join("/");
        if f.matches('/').count() >= 2 && !runs.contains(&folder) {
            runs.push(folder);
        }
    }
    let files = m
        .files
        .iter()
        .filter(|f| !own.contains(f) && !f.to_ascii_lowercase().ends_with(".nls") && !is_run(f))
        .cloned()
        .collect();
    Some(PackageSpec {
        title: m.title,
        instructions: m.instructions,
        parts: m.parts,
        author: m.author,
        credit: m.credit,
        files,
        students_change_logos_settings: m.students_change_logos_settings,
        assistant_off: m.assistant_off,
        runs,
    })
}

/// Keeps `spec` in the model's settings as the draft the next Make a Logos assignment starts
/// from.
fn save_draft(model: &Path, spec: &PackageSpec) -> AppResult<()> {
    let strings = |v: &[String]| v.iter().map(String::as_str).collect::<toml_edit::Array>();
    let mut t = toml_edit::Table::new();
    t["title"] = toml_edit::value(spec.title.trim());
    t["instructions"] = toml_edit::value(spec.instructions.trim());
    t["parts"] = toml_edit::value(strings(&spec.parts));
    if !spec.author.trim().is_empty() {
        t["author"] = toml_edit::value(spec.author.trim());
    }
    t["credit"] = toml_edit::value(spec.credit.trim());
    t["files"] = toml_edit::value(strings(&spec.files));
    if !spec.runs.is_empty() {
        t["runs"] = toml_edit::value(strings(&spec.runs));
    }
    if spec.students_change_logos_settings {
        t["students_change_logos_settings"] = toml_edit::value(true);
    }
    if spec.assistant_off {
        t["assistant_off"] = toml_edit::value(true);
    }
    let mut f = SettingsFile::load(model);
    f.doc_mut()[DRAFT] = toml_edit::Item::Table(t);
    if let Some(old) = f
        .doc_mut()
        .get_mut(OLD_DRAFT)
        .and_then(|i| i.as_table_like_mut())
    {
        for k in [
            "title",
            "instructions",
            "parts",
            "author",
            "credit",
            "files",
        ] {
            old.remove(k);
        }
        if old.is_empty() {
            f.doc_mut().remove(OLD_DRAFT);
        }
    }
    save_file(model, &f)
}

/// Makes a Logos assignment (`.lga`) of the saved model with `spec`'s presets as its parts, and
/// keeps `spec` as the draft the next one starts from.
pub fn make_assignment(model: &Path, spec: &PackageSpec, out: &Path) -> AppResult<Manifest> {
    let made = package_assignment(model, spec, out)?;
    save_draft(model, spec)?;
    Ok(made)
}

fn package_assignment(model: &Path, spec: &PackageSpec, out: &Path) -> AppResult<Manifest> {
    let mut spec = spec.clone();
    let settings = SettingsFile::load(model);
    let mut texts = vec![spec.instructions.clone()];
    texts.extend(
        spec.parts
            .iter()
            .filter_map(|p| Preset::get(settings.doc(), p))
            .map(|p| p.instructions),
    );
    for name in texts
        .iter()
        .flat_map(|t| crate::editors::infomedia::files_named(t))
    {
        if !spec.files.contains(&name) {
            spec.files.push(name);
        }
    }
    package::make_package(model, &spec, &made_with(), out).map_err(AppError::new)
}

/// Copies a picture the instructor chose into the folder beside the model that the Info tab's
/// pasted files go to, and returns its Markdown.
pub fn add_picture(model: &Path, path: &Path) -> AppResult<String> {
    let bytes =
        std::fs::read(path).map_err(|e| AppError::new(format!("{}: {e}", path.display())))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "picture.png".into());
    let src =
        crate::editors::infomedia::save_pasted(model, &name, &bytes).map_err(AppError::new)?;
    let alt = name
        .rsplit_once('.')
        .map_or(name.as_str(), |(s, _)| s)
        .replace(['[', ']'], "");
    Ok(format!("![{alt}]({src})"))
}

/// Instructions imported from a Word document or a PDF as Markdown, their pictures saved beside
/// the model as [`add_picture`] saves them.
pub fn import_instructions(model: &Path, path: &Path) -> AppResult<String> {
    let bytes =
        std::fs::read(path).map_err(|e| AppError::new(format!("{}: {e}", path.display())))?;
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let imported = match ext.as_str() {
        "docx" => crate::experiments::importdoc::from_docx(&bytes),
        "pdf" => crate::experiments::importdoc::from_pdf(&bytes),
        _ => Err("choose a Word document (.docx) or a PDF".into()),
    }
    .map_err(|e| AppError::new(format!("{}: {e}", path.display())))?;
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut md = imported.markdown;
    for (i, (name, bytes)) in imported.pictures.iter().enumerate() {
        let saved = crate::editors::infomedia::save_pasted(model, &format!("{stem} {name}"), bytes)
            .map_err(AppError::new)?;
        let alt = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
        md = md.replace(
            &crate::experiments::importdoc::placeholder(i),
            &format!("![{alt}]({saved})"),
        );
    }
    Ok(md)
}

/// Unpacks a Logos assignment beside it and returns where its model is. Nothing is granted or
/// run: the model opens like any other, and the assignment's panel says what to do.
pub fn open_assignment(lga: &Path) -> AppResult<Json> {
    let u = package::open_package(lga).map_err(AppError::new)?;
    Ok(json!({
        "folder": u.folder,
        "model": u.model,
        "title": u.manifest.title,
        "reopened": u.reopened,
    }))
}

/// The experiments made from `preset` in the model's settings, the newest results first.
fn experiments_of(model: &Path, preset: &str) -> Vec<String> {
    let f = SettingsFile::load(model);
    let Some(t) = f.doc().get("experiments").and_then(|e| e.as_table_like()) else {
        return Vec::new();
    };
    let mut names: Vec<String> = t
        .iter()
        .map(|(name, _)| name.to_owned())
        .filter(|name| classroom::preset_of(f.doc(), name).as_deref() == Some(preset))
        .collect();
    let newest = |name: &str| {
        past(model)
            .into_iter()
            .find(|p| p.experiment == name && p.complete)
            .map(|p| p.created)
    };
    // One set up and not run yet is the part's current attempt (a student who started over,
    // say), the latest set up first; then those with results, the newest first.
    let mut keyed: Vec<(Option<String>, usize, String)> = names
        .drain(..)
        .enumerate()
        .map(|(i, n)| (newest(&n), i, n))
        .collect();
    keyed.sort_by(|a, b| match (&a.0, &b.0) {
        (None, None) => b.1.cmp(&a.1),
        (None, Some(_)) => std::cmp::Ordering::Less,
        (Some(_), None) => std::cmp::Ordering::Greater,
        (Some(x), Some(y)) => y.cmp(x),
    });
    keyed.into_iter().map(|(_, _, n)| n).collect()
}

/// The assignment beside the open model, with each part's experiment and newest complete
/// results, or `None` for a model that isn't an assignment's.
pub fn assignment_view(model: &Path, model_text: &str) -> Option<Json> {
    let m = Manifest::beside(model)?;
    // By name: one experiment Logos can't read yet doesn't hide the parts'.
    let in_model: Vec<String> = logos_nlogox::Nlogox::parse(model_text)
        .map(|n| {
            n.experiment_elements()
                .iter()
                .filter_map(|e| n.attribute_value(e, "name"))
                .collect()
        })
        .unwrap_or_default();
    let presets = presets(model);
    let parts: Vec<Json> = m
        .parts
        .iter()
        .map(|part| {
            let experiment = experiments_of(model, part)
                .into_iter()
                .find(|e| in_model.contains(e));
            let results = experiment.as_deref().and_then(|e| latest_results(model, e));
            let runs = results
                .as_deref()
                .and_then(|d| ResultsDir::open(d).ok())
                .map_or(0, |r| r.meta.run_count);
            let observe = presets
                .iter()
                .any(|p| &p.name == part && p.kind == PartKind::Observe);
            let left = presets
                .iter()
                .find(|p| &p.name == part)
                .map(|p| part_left(model, model_text, p))
                .unwrap_or_else(|| vec!["its preset".into()]);
            json!({
                "part": part,
                "complete": left.is_empty(),
                "left": left,
                "observe": observe,
                "snapshots": if observe { observation(model, part).snapshots.len() } else { 0 },
                "preset": presets.iter().any(|p| &p.name == part),
                "experiment": experiment,
                "results": results,
                "runs": runs,
            })
        })
        .collect();
    // The parts add experiments; anything else changed in the model shows.
    let unchanged = if m.model_core_sha256.is_empty() {
        logos_experiment::provenance::hash_file(model).is_ok_and(|h| h == m.model_sha256)
    } else {
        package::model_core_sha256(model_text) == m.model_core_sha256
    };
    Some(json!({
        "title": m.title,
        "instructions": m.instructions,
        "author": m.author,
        "credit": m.credit,
        "parts": parts,
        "modelUnchanged": unchanged,
        "logosSettings": m.students_change_logos_settings,
        "assistantOff": m.assistant_off,
    }))
}

/// The whole assignment beside `model` with the student's work so far: each part's
/// newest experiment with results (else the one set up), or its snapshots, or nothing yet. The
/// instructions come rendered by the app, as everywhere else.
pub fn worked_assignment(
    model: &Path,
    model_text: &str,
    student: &str,
    how: &str,
    assignment_html: &str,
    instructions_html: &std::collections::HashMap<String, String>,
) -> AppResult<WorkedAssignment> {
    use base64::Engine as _;
    let m = Manifest::beside(model).ok_or_else(|| {
        AppError::new("This model wasn't opened from a Logos assignment (*.lga).")
    })?;
    let settings = SettingsFile::load(model);
    let mut parts = Vec::new();
    for name in &m.parts {
        let preset = Preset::get(settings.doc(), name);
        let mut part = WorkedPart {
            name: name.clone(),
            instructions_html: instructions_html.get(name).cloned().unwrap_or_default(),
            questions: preset
                .as_ref()
                .map(|p| p.questions.clone())
                .unwrap_or_default(),
            work: Work::NotStarted,
            form: preset.as_ref().map(|p| p.form.clone()).unwrap_or_default(),
            picks: preset.as_ref().map(|p| p.picks.clone()).unwrap_or_default(),
            pictures: preset
                .as_ref()
                .filter(|p| p.kind == PartKind::Experiment)
                .map(|p| p.pictures.clone())
                .unwrap_or_default(),
            taken: Vec::new(),
            missed: Vec::new(),
            keep_hypothesis: preset.as_ref().is_some_and(|p| p.keep_hypothesis),
        };
        if let Some(p) = preset.as_ref().filter(|p| p.kind == PartKind::Observe) {
            let o = observation(model, name);
            if !o.snapshots.is_empty() || !o.answers.is_empty() {
                let dir = model
                    .parent()
                    .unwrap_or(Path::new("."))
                    .join(observation_path(name));
                let pictures = o
                    .snapshots
                    .iter()
                    .filter_map(|s| {
                        let bytes = std::fs::read(dir.join(&s.picture)).ok()?;
                        Some((
                            s.picture.clone(),
                            format!(
                                "data:image/png;base64,{}",
                                base64::engine::general_purpose::STANDARD.encode(bytes)
                            ),
                        ))
                    })
                    .collect();
                part.work = Work::Observe {
                    moments: p.snapshots.clone(),
                    observation: o,
                    pictures,
                };
            }
        } else {
            let tried = experiments_of(model, name);
            let with_results = tried
                .iter()
                .find_map(|e| latest_results(model, e).map(|d| (e.clone(), Some(d))));
            if let Some((experiment, dir)) =
                with_results.or_else(|| tried.first().map(|e| (e.clone(), None)))
            {
                let mut report = build_report(model, model_text, &experiment, dir.as_deref())?;
                if dir.is_none() {
                    report.runs.clear();
                    report.summary = None;
                }
                part.taken = dir.as_deref().map(pictures_with_data).unwrap_or_default();
                part.missed = replay_plan(model, model_text, &experiment, dir.as_deref())
                    .map(|p| p.missed)
                    .unwrap_or_default();
                part.work = Work::Experiment {
                    chosen: classroom::chosen_of(settings.doc(), &experiment),
                    report: Box::new(report),
                };
            }
        }
        parts.push(part);
    }
    Ok(WorkedAssignment {
        title: m.title,
        student: student.trim().to_owned(),
        made: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
        made_how: how.to_owned(),
        instructions_html: assignment_html.to_owned(),
        author: m.author,
        credit: m.credit,
        parts,
    })
}

/// Writes the whole assignment with the student's work to `out`: the page itself for `.html`,
/// else a PDF through `pdf` (WebView2's PrintToPdf on Windows). Returns the page.
pub fn export_worked(
    worked: &WorkedAssignment,
    out: &Path,
    pdf: &dyn Fn(&str, &Path) -> AppResult<()>,
) -> AppResult<String> {
    let page = worked.html();
    let is_pdf = out
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    if is_pdf {
        pdf(&page, out)?;
    } else {
        std::fs::write(out, &page).map_err(|e| AppError::new(format!("{}: {e}", out.display())))?;
    }
    Ok(page)
}

/// Writes the student's submission (`.lgs`) of the assignment beside `model`: each part's
/// report, the experiment settings with the notes and answers, and each part's newest complete
/// results. A part without results is left out and named in the error when none has any.
pub fn submit(
    model: &Path,
    model_text: &str,
    student: &str,
    out: &Path,
    instructions_html: &std::collections::HashMap<String, String>,
    assignment_html: Option<&str>,
    assistant_chats: u64,
) -> AppResult<Json> {
    let m = Manifest::beside(model).ok_or_else(|| {
        AppError::new("This model wasn't opened from a Logos assignment (*.lga).")
    })?;
    if student.trim().is_empty() {
        return Err(AppError::new("Type your name for the submission."));
    }
    let mut files = std::collections::BTreeMap::new();
    let mut parts = Vec::new();
    let mut missing = Vec::new();
    let settings_doc = SettingsFile::load(model);
    for part in &m.parts {
        if let Some(p) =
            Preset::get(settings_doc.doc(), part).filter(|p| p.kind == PartKind::Observe)
        {
            let o = observation(model, part);
            if o.snapshots.is_empty() {
                missing.push(part.clone());
                continue;
            }
            let prefix = observation_path(part);
            let dir = model.parent().unwrap_or(Path::new(".")).join(&prefix);
            let picture = |f: &str| std::fs::read(dir.join(f)).ok();
            let html = observation_report(
                &m.title,
                student.trim(),
                &p,
                &o,
                &picture,
                instructions_html.get(part).map(String::as_str),
            );
            files.insert(format!("{part} report.html"), html.into_bytes());
            files.insert(
                format!("{prefix}/{}", classroom::OBSERVATION_FILE),
                serde_json::to_vec_pretty(&o).map_err(err)?,
            );
            for s in &o.snapshots {
                if let Some(b) = picture(&s.picture) {
                    files.insert(format!("{prefix}/{}", s.picture), b);
                }
            }
            parts.push(package::SubmittedPart {
                part: part.clone(),
                experiment: String::new(),
                results: prefix,
                runs: o.snapshots.len() as u64,
                chosen: None,
            });
            continue;
        }
        let Some((experiment, dir)) = experiments_of(model, part)
            .into_iter()
            .find_map(|e| latest_results(model, &e).map(|d| (e, d)))
        else {
            missing.push(part.clone());
            continue;
        };
        let mut report = build_report(model, model_text, &experiment, Some(&dir))?;
        report.instructions_html = instructions_html.get(part).cloned();
        let stem = format!("{part} report");
        files.insert(format!("{stem}.html"), report.html().into_bytes());
        let mut charts = Vec::new();
        if let Some(s) = &report.summary {
            for i in 0..s.metrics.len() {
                match classroom::chart_svg(s, i, ChartStyle::PRINT) {
                    Some(svg) => {
                        let name = format!("{stem} chart {}.svg", i + 1);
                        files.insert(name.clone(), svg.into_bytes());
                        charts.push(Some(name));
                    }
                    None => charts.push(None),
                }
            }
        }
        files.insert(format!("{stem}.md"), report.markdown(&charts).into_bytes());
        let prefix = format!("results/{part}");
        files.extend(package::results_files(&dir, &prefix).map_err(AppError::new)?);
        parts.push(package::SubmittedPart {
            part: part.clone(),
            chosen: classroom::chosen_of(SettingsFile::load(model).doc(), &experiment),
            experiment,
            results: prefix,
            runs: report.runs.len() as u64,
        });
    }
    if parts.is_empty() {
        return Err(AppError::new(format!(
            "No part has finished runs yet ({}): run each part's experiment first.",
            missing.join(", ")
        )));
    }
    let worked = worked_assignment(
        model,
        model_text,
        student,
        "Submitted",
        assignment_html.unwrap_or_default(),
        instructions_html,
    )?;
    files.insert(package::DOCUMENT_FILE.into(), worked.html().into_bytes());
    let settings = crate::experiments::settings_path(model);
    if let Ok(bytes) = std::fs::read(&settings) {
        files.insert(
            settings
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            bytes,
        );
    }
    let manifest = package::SubmissionManifest {
        student: student.trim().to_owned(),
        submitted: chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
        made_with: made_with(),
        assignment: m.title.clone(),
        model_sha256: m.model_sha256.clone(),
        parts,
        assistant_off: m.assistant_off,
        assistant_chats: if m.assistant_off { assistant_chats } else { 0 },
    };
    files.insert(
        package::SUBMISSION_FILE.into(),
        manifest.to_toml().into_bytes(),
    );
    package::write_zip(out, &files).map_err(AppError::new)?;
    Ok(json!({ "path": out, "missing": missing, "parts": manifest.parts.len() }))
}

/// Reads a student's submission (`.lgs`) and checks it against the open model, the
/// assignment's: whether each part's runs came from the unmodified model and where they
/// deviated. The reports are unpacked into a folder beside the submission for reading.
/// The student's notes and answers for `experiment`, from the experiment settings in their
/// submission.
fn submitted_notes(
    files: &std::collections::BTreeMap<String, Vec<u8>>,
    experiment: &str,
) -> classroom::Notes {
    files
        .iter()
        .find(|(n, _)| !n.contains('/') && n.ends_with(".experiments.toml"))
        .and_then(|(_, b)| {
            String::from_utf8_lossy(b)
                .parse::<toml_edit::DocumentMut>()
                .ok()
        })
        .map(|d| classroom::Notes::from_doc(&d, experiment))
        .unwrap_or_default()
}

pub fn check_submission(model: &Path, lgs: &Path) -> AppResult<Json> {
    let files = package::read_zip(lgs).map_err(AppError::new)?;
    // Against the assignment beside the model, else the model as it is.
    let (hash, core) = match Manifest::beside(model) {
        Some(m) => (m.model_sha256, m.model_core_sha256),
        None => (
            logos_experiment::provenance::hash_file(model).unwrap_or_default(),
            std::fs::read_to_string(model)
                .map(|t| package::model_core_sha256(&t))
                .unwrap_or_default(),
        ),
    };
    let mut check = package::check_submission(&files, &hash, &core).map_err(AppError::new)?;
    let settings = SettingsFile::load(model);
    let package::SubmissionCheck {
        manifest, parts, ..
    } = &mut check;
    for (pc, sub) in parts.iter_mut().zip(&manifest.parts) {
        if let Some(p) =
            Preset::get(settings.doc(), &pc.part).filter(|p| p.kind == PartKind::Observe)
        {
            let o = files
                .get(&format!("{}/{}", sub.results, classroom::OBSERVATION_FILE))
                .and_then(|b| serde_json::from_slice::<Observation>(b).ok())
                .unwrap_or_default();
            // Against the open model's code: the student changes the interface's values as
            // they run it, and the snapshot records those.
            let code = std::fs::read_to_string(model)
                .map(|t| package::model_code_sha256(&t))
                .unwrap_or_default();
            pc.answers = p.marked_answers(&classroom::Notes {
                answers: o.answers.clone(),
                ..classroom::Notes::default()
            });
            pc.runs = o.snapshots.len();
            pc.unmodified_runs = o
                .snapshots
                .iter()
                .filter(|s| s.model_core_sha256 == code)
                .count();
            pc.other_model_runs = (1..=o.snapshots.len() as u64)
                .filter(|i| o.snapshots[*i as usize - 1].model_core_sha256 != code)
                .collect();
            for (i, s) in o.snapshots.iter().enumerate() {
                for l in &p.locked {
                    if let Some(v) = s
                        .settings
                        .iter()
                        .find(|v| v.name.eq_ignore_ascii_case(&l.name))
                        && !classroom::same_literal(&v.value, &l.value)
                    {
                        pc.deviations.push(format!(
                            "Snapshot {} ({}): {} was {} where the part holds it at {}",
                            i + 1,
                            s.name,
                            l.name,
                            v.value,
                            l.value
                        ));
                    }
                }
            }
            continue;
        }
        if let Some(p) = Preset::get(settings.doc(), &pc.part) {
            let found = against_part(&p, sub, &files, &pc.deviations);
            // The student's record said nothing deviated; what the check found says otherwise.
            if !found.is_empty()
                && pc.deviations.len() == 1
                && pc.deviations[0].starts_with("No settings deviated")
            {
                pc.deviations.clear();
            }
            pc.deviations.extend(found);
            pc.answers = p.marked_answers(&submitted_notes(&files, &sub.experiment));
            if p.keep_hypothesis
                && let Some(record) = files
                    .get(&format!("{}/{}", sub.results, classroom::ASSIGNMENT_FILE))
                    .and_then(|b| serde_json::from_slice::<classroom::AssignmentRecord>(b).ok())
            {
                let notes = submitted_notes(&files, &sub.experiment);
                if record.notes_changed(&notes) {
                    if pc.deviations.len() == 1
                        && pc.deviations[0].starts_with("No settings deviated")
                    {
                        pc.deviations.clear();
                    }
                    pc.deviations.push(format!(
                        "The hypothesis or reasoning was changed after the runs started. At Run: “{}” / “{}”. Submitted: “{}” / “{}”.",
                        record.hypothesis.as_deref().unwrap_or("").trim(),
                        record.reasoning.as_deref().unwrap_or("").trim(),
                        notes.hypothesis.trim(),
                        notes.reasoning.trim()
                    ));
                }
            }
        }
    }
    let stem = lgs
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "submission".into());
    let folder = lgs.with_file_name(format!("{stem} reports"));
    std::fs::create_dir_all(&folder)
        .map_err(|e| AppError::new(format!("{}: {e}", folder.display())))?;
    for (name, bytes) in files
        .iter()
        .filter(|(n, _)| !n.contains('/') && n.as_str() != package::SUBMISSION_FILE)
    {
        std::fs::write(folder.join(name), bytes)
            .map_err(|e| AppError::new(format!("{name}: {e}")))?;
    }
    // The worked assignment shows on the check page itself.
    let document_html = files
        .get(package::DOCUMENT_FILE)
        .map(|b| String::from_utf8_lossy(b).into_owned());
    // So are the parts' own reports, which a grader would otherwise open from the folder.
    let report_html: std::collections::BTreeMap<&String, String> = files
        .iter()
        .filter(|(n, _)| {
            !n.contains('/') && n.ends_with(".html") && n.as_str() != package::DOCUMENT_FILE
        })
        .map(|(n, b)| (n, String::from_utf8_lossy(b).into_owned()))
        .collect();
    Ok(json!({
        "check": check, "reports": folder, "documentHtml": document_html,
        "reportHtml": report_html,
    }))
}

/// Where a submitted part's runs break its preset as the student's choice makes it, as lines:
/// no choice, or one the part doesn't offer, in a part where the student chooses; a held
/// setting at another value, or a varied one outside its range, in any run. A setting the
/// student's own record already names (`known`) isn't named again.
fn against_part(
    part: &Preset,
    sub: &package::SubmittedPart,
    files: &std::collections::BTreeMap<String, Vec<u8>>,
    known: &[String],
) -> Vec<String> {
    let mut out = Vec::new();
    if !part.choices.is_empty() {
        let offered = part
            .choices
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        match sub.chosen.as_deref() {
            None => out.push(format!(
                "No setting was chosen to vary; the part lets the student choose one of {offered}"
            )),
            Some(c) if part.choice(c).is_none() => out.push(format!(
                "{c} was chosen to vary, which the part doesn't offer (it offers {offered})"
            )),
            Some(_) => {}
        }
    }
    let p = part.with_choice(sub.chosen.as_deref());
    let prefix = format!("{}/{}/", sub.results, logos_experiment::results::RUNS_DIR);
    let mut broken: Vec<(String, String, Vec<u64>)> = Vec::new();
    for (_, bytes) in files
        .range(prefix.clone()..)
        .take_while(|(n, _)| n.starts_with(&prefix))
    {
        let Ok(v) = serde_json::from_slice::<Json>(bytes) else {
            continue;
        };
        let run = v["result"]["runNumber"].as_u64().unwrap_or(0);
        for s in v["result"]["settings"].as_array().into_iter().flatten() {
            let (Some(name), Some(text)) = (s["name"].as_str(), s["text"].as_str()) else {
                continue;
            };
            if known.iter().any(|k| k.starts_with(name)) {
                continue;
            }
            if let Some(why) = p.refuse(name, &[literal(&s["value"], text)]) {
                match broken.iter_mut().find(|(n, _, _)| n == name) {
                    Some((_, _, runs)) => runs.push(run),
                    None => broken.push((name.to_owned(), why, vec![run])),
                }
            }
        }
    }
    for (_, why, runs) in broken {
        let runs = runs
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        out.push(format!("In run {runs}: {why}"));
    }
    out
}

/// A submitted run to run again: its part, number, settings as NetLogo literals (the seed
/// among them), and its final values as text.
#[derive(Debug, Clone, PartialEq)]
pub struct SubmittedRun {
    pub part: String,
    pub run: u64,
    pub settings: Vec<(String, String)>,
    pub finals: Vec<String>,
}

/// A run setting's value as a NetLogo literal: the recorded text, quoted for a string.
fn literal(value: &Json, text: &str) -> String {
    match value {
        Json::String(s) => logos_nlogox::widgets::netlogo_string(s),
        _ => text.to_owned(),
    }
}

/// Up to `per_part` runs of each part of a submission: the first, the last and those between,
/// evenly spread.
pub fn runs_to_recheck(
    files: &std::collections::BTreeMap<String, Vec<u8>>,
    parts: &[package::SubmittedPart],
    per_part: usize,
) -> Vec<SubmittedRun> {
    let mut out = Vec::new();
    for p in parts {
        let prefix = format!("{}/{}/", p.results, logos_experiment::results::RUNS_DIR);
        let runs: Vec<Json> = files
            .range(prefix.clone()..)
            .take_while(|(n, _)| n.starts_with(&prefix))
            .filter_map(|(_, b)| serde_json::from_slice::<Json>(b).ok())
            .collect();
        let n = runs.len();
        let mut picked: Vec<usize> = (0..per_part.min(n))
            .map(|k| {
                if per_part <= 1 {
                    0
                } else {
                    k * (n - 1) / (per_part.min(n) - 1).max(1)
                }
            })
            .collect();
        picked.dedup();
        for i in picked {
            let r = &runs[i]["result"];
            let settings = r["settings"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|s| {
                            Some((
                                s["name"].as_str()?.to_owned(),
                                literal(&s["value"], s["text"].as_str()?),
                            ))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let finals = r["measurements"]
                .as_array()
                .and_then(|m| m.last())
                .and_then(|m| m["values"].as_array())
                .map(|vs| {
                    vs.iter()
                        .map(|v| v["text"].as_str().unwrap_or("").to_owned())
                        .collect()
                })
                .unwrap_or_default();
            out.push(SubmittedRun {
                part: p.part.clone(),
                run: r["runNumber"].as_u64().unwrap_or(0),
                settings,
                finals,
            });
        }
    }
    out
}

/// Each run a submission recorded in the results folder `results`, by number: its settings
/// (the seed among them) as NetLogo literals.
fn recorded_settings(
    files: &std::collections::BTreeMap<String, Vec<u8>>,
    results: &str,
) -> std::collections::BTreeMap<u64, Vec<(String, String)>> {
    let prefix = format!("{results}/{}/", logos_experiment::results::RUNS_DIR);
    files
        .range(prefix.clone()..)
        .take_while(|(n, _)| n.starts_with(&prefix))
        .filter_map(|(_, b)| serde_json::from_slice::<Json>(b).ok())
        .filter_map(|v| {
            let r = &v["result"];
            let settings = r["settings"]
                .as_array()?
                .iter()
                .filter_map(|s| {
                    Some((
                        s["name"].as_str()?.to_owned(),
                        literal(&s["value"], s["text"].as_str()?),
                    ))
                })
                .collect();
            Some((r["runNumber"].as_u64()?, settings))
        })
        .collect()
}

/// The model text with an experiment that runs `run` once, with every setting it had (its
/// seed included), the part's metrics and stop tick. The settings run as code, so a run from a
/// submission comes here through [`OwnCode::run`].
pub fn recheck_model(model_text: &str, run: &SubmittedRun, preset: &Preset) -> AppResult<String> {
    let mut n = logos_nlogox::Nlogox::parse(model_text.to_owned()).map_err(err)?;
    let (first, rest) = run
        .settings
        .iter()
        .partition::<Vec<_>, _>(|(name, _)| !name.eq_ignore_ascii_case(classroom::SEED));
    let Some((parameter, value)) = first.first().cloned() else {
        return Err(AppError::new(format!(
            "run {} records no settings",
            run.run
        )));
    };
    let mut constants: Vec<classroom::LockedValue> = first[1..]
        .iter()
        .map(|(name, value)| classroom::LockedValue {
            name: name.clone(),
            value: value.clone(),
        })
        .collect();
    // The seed last, so it replaces the seeds a sweep gives itself.
    constants.extend(rest.iter().map(|(name, value)| classroom::LockedValue {
        name: name.clone(),
        value: value.clone(),
    }));
    let spec = classroom::OneFactor {
        name: RECHECK.into(),
        parameter: parameter.clone(),
        values: vec![value.clone()],
        repetitions: 1,
        stop_tick: preset.stop_tick,
        metrics: preset.metrics.clone(),
        setup: "setup".into(),
        go: "go".into(),
        pre_experiment: String::new(),
        exit_condition: String::new(),
        constants,
    };
    classroom::add_one_factor(&mut n, &spec).map_err(AppError::new)?;
    Ok(n.into_text())
}

/// The experiment a re-run adds to its copy of the model.
pub const RECHECK: &str = "Logos re-run";

/// Names for measures by their reporter: the assignment document's own words where the part
/// has them, else the monitor's label.
pub fn measure_labels(model_text: &str, preset: Option<&Preset>) -> Vec<(String, String)> {
    let mut labels: Vec<(String, String)> = logos_nlogox::Nlogox::parse(model_text)
        .map(|n| {
            n.typed_widgets()
                .into_iter()
                .filter_map(|w| match w.data {
                    logos_nlogox::WidgetData::Monitor { source, .. } => {
                        Some((source.trim().to_owned(), w.display?.trim().to_owned()))
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    if let Some(p) = preset {
        for m in &p.metrics {
            if let Some(w) = p.wording(m) {
                labels.retain(|(r, _)| r.trim() != m.trim());
                labels.insert(0, (m.trim().to_owned(), w));
            }
        }
    }
    labels
}

/// A measure's name for the check: its label and reporter, or the reporter.
fn measure_name(labels: &[(String, String)], reporter: &str) -> String {
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    match labels.iter().find(|(r, _)| flat(r) == flat(reporter)) {
        Some((_, l)) if l != reporter => format!("{l} ({})", flat(reporter)),
        _ => flat(reporter),
    }
}

/// Runs again, from their recorded settings and seeds, up to `per_part` runs of each part of the
/// submission `lgs`, each in a copy of the open model in a temporary folder, and compares their
/// final values with the submitted ones. Its snapshots and pictures are run again likewise. Only
/// the open model's own code and plain values are run ([`OwnCode`]): what holds anything else is
/// listed as refused, with the reason. `run` runs an experiment of a model into a results
/// folder and returns when it has finished.
pub fn recheck(
    model: &Path,
    model_text: &str,
    lgs: &Path,
    per_part: usize,
    run: &RunCopy<'_>,
) -> AppResult<Json> {
    let files = package::read_zip(lgs).map_err(AppError::new)?;
    let sub = package::SubmissionManifest::from_toml(&String::from_utf8_lossy(
        files
            .get(package::SUBMISSION_FILE)
            .ok_or_else(|| AppError::new("This isn't a Logos submission (*.lgs)."))?,
    ))
    .map_err(AppError::new)?;
    let settings = SettingsFile::load(model);
    let dir = model.parent().unwrap_or(Path::new("."));
    let model_name = model
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "model.nlogox".into());
    // The files the model reads beside it go with each copy.
    let beside: Vec<String> = Manifest::beside(model)
        .map(|m| m.files)
        .unwrap_or_default()
        .into_iter()
        .filter(|f| *f != model_name && !f.ends_with(".experiments.toml"))
        .collect();
    let own = OwnCode::of(model_text, dir, &beside, &Preset::all(settings.doc()));
    // A folder of its own, so that two checks at once don't clear each other's copies.
    static CHECKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "logos-rerun-{}-{}",
        std::process::id(),
        CHECKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&root);
    let mut out = Vec::new();
    for (k, r) in runs_to_recheck(&files, &sub.parts, per_part)
        .iter()
        .enumerate()
    {
        let preset = Preset::get(settings.doc(), &r.part).ok_or_else(|| {
            AppError::new(format!(
                "The open model's settings have no preset named {}: open the assignment's model.",
                r.part
            ))
        })?;
        let r = &match own.run(r) {
            Ok(r) => r,
            Err(why) => {
                out.push(json!({ "part": r.part, "run": r.run, "refused": true, "error": refusal(&why) }));
                continue;
            }
        };
        let folder = root.join(k.to_string());
        std::fs::create_dir_all(&folder).map_err(err)?;
        for f in &beside {
            let to = folder.join(f);
            if let Some(p) = to.parent() {
                std::fs::create_dir_all(p).map_err(err)?;
            }
            std::fs::copy(dir.join(f), &to).map_err(|e| AppError::new(format!("{f}: {e}")))?;
        }
        let copy = folder.join(&model_name);
        std::fs::write(&copy, recheck_model(model_text, r, &preset)?).map_err(err)?;
        let results = folder.join("results");
        let plots = updated_plots(&files, &sub.parts, &r.part);
        let again: Vec<String> = match run(&copy, RECHECK, &results, None, plots) {
            Ok(()) => final_values(&results),
            Err(e) => {
                out.push(json!({ "part": r.part, "run": r.run, "error": e.message }));
                continue;
            }
        };
        let same = again.len() == r.finals.len()
            && again
                .iter()
                .zip(&r.finals)
                .all(|(a, b)| classroom::same_literal(a, b));
        let seed = r
            .settings
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(classroom::SEED))
            .map(|(_, v)| v.clone());
        // What the run varied, and the measures by name, so the comparison reads.
        let setting = r
            .settings
            .iter()
            .find(|(n, _)| !n.eq_ignore_ascii_case(classroom::SEED))
            .map(|(n, v)| format!("{n} = {v}"));
        let labels = measure_labels(model_text, Some(&preset));
        let measures: Vec<String> = preset
            .metrics
            .iter()
            .map(|m| measure_name(&labels, m))
            .collect();
        out.push(json!({
            "part": r.part, "run": r.run, "seed": seed, "same": same, "setting": setting,
            "measures": measures, "submitted": r.finals, "again": again,
        }));
    }
    // An observation part's snapshots, each from its seed and settings to its tick, replaying
    // what changed since setup, on the engine it was taken on.
    for sub in &sub.parts {
        let Some(o) = files
            .get(&format!("{}/{}", sub.results, classroom::OBSERVATION_FILE))
            .and_then(|b| serde_json::from_slice::<Observation>(b).ok())
        else {
            continue;
        };
        for (i, s) in o.snapshots.iter().enumerate().take(per_part.max(1)) {
            let engine = if s.engine == "native" {
                "Logos's own engine"
            } else {
                "NetLogo"
            };
            if let Some(why) = s.not_replayable() {
                out.push(json!({
                    "part": sub.part, "run": i + 1, "snapshot": s.name, "engine": engine,
                    "error": format!("changed during the run: not re-runnable ({why})"),
                }));
                continue;
            }
            let s = &match own.snapshot(s) {
                Ok(s) => s,
                Err(why) => {
                    out.push(json!({
                        "part": sub.part, "run": i + 1, "snapshot": s.name, "engine": engine,
                        "refused": true, "error": refusal(&why),
                    }));
                    continue;
                }
            };
            let folder = root.join(format!("snap-{}-{i}", folder_name(&sub.part)));
            std::fs::create_dir_all(&folder).map_err(err)?;
            for f in &beside {
                let to = folder.join(f);
                if let Some(p) = to.parent() {
                    std::fs::create_dir_all(p).map_err(err)?;
                }
                let _ = std::fs::copy(dir.join(f), &to);
            }
            let copy = folder.join(&model_name);
            let again = match snapshot_again(&copy, model_text, s, run) {
                Ok(values) => values,
                Err(e) => {
                    out.push(json!({ "part": sub.part, "run": i + 1, "snapshot": s.name, "engine": engine, "error": e.message }));
                    continue;
                }
            };
            let shown: Vec<String> = s.monitors.iter().map(|m| m.text.clone()).collect();
            let measures: Vec<String> = s.monitors.iter().map(|m| m.label.clone()).collect();
            let precisions: Vec<Option<i64>> = s.monitors.iter().map(|m| m.precision).collect();
            let same = again.len() == s.monitors.len()
                && again
                    .iter()
                    .zip(&s.monitors)
                    .all(|(a, m)| classroom::same_shown(&m.text, a, m.precision));
            out.push(json!({
                "part": sub.part, "run": i + 1, "snapshot": s.name, "seed": s.seed.map(|x| x.to_string()),
                "engine": engine, "same": same, "measures": measures, "submitted": shown, "again": again,
                "precisions": precisions,
            }));
        }
    }
    // An experiment part's pictures: each is of a run the submission recorded, with that
    // run's settings and seed; up to `per_part` of them are run again from it to their tick, on
    // the engine they were taken on, and their monitors compared.
    for sub in &sub.parts {
        let Some(pictures) = files
            .get(&format!("{}/{}", sub.results, classroom::PICTURES_FILE))
            .and_then(|b| serde_json::from_slice::<Vec<Snapshot>>(b).ok())
        else {
            continue;
        };
        let recorded = recorded_settings(&files, &sub.results);
        let stop_tick = Preset::get(settings.doc(), &sub.part).map_or(0, |p| p.stop_tick);
        for (i, s) in pictures.iter().enumerate() {
            let engine = if s.engine == "native" {
                "Logos's own engine"
            } else {
                "NetLogo"
            };
            let number = s.run.unwrap_or(0);
            let seed = s.seed.map(|x| x.to_string());
            match recorded.get(&number) {
                None => {
                    out.push(json!({
                        "part": sub.part, "picture": true, "run": number, "snapshot": s.name, "seed": seed, "engine": engine,
                        "error": format!("the submission has no run {number} for this picture"),
                    }));
                    continue;
                }
                Some(settings) if !classroom::picture_of_run(s, settings) => {
                    out.push(json!({
                        "part": sub.part, "picture": true, "run": number, "snapshot": s.name, "seed": seed, "engine": engine,
                        "error": format!("its seed or settings aren't those run {number} recorded"),
                    }));
                    continue;
                }
                Some(_) => {}
            }
            if i >= per_part.max(1) {
                out.push(json!({
                    "part": sub.part, "picture": true, "run": number, "snapshot": s.name, "seed": seed, "engine": engine,
                    "seedChecked": true,
                }));
                continue;
            }
            let s = &match own.snapshot(s) {
                Ok(s) => s,
                Err(why) => {
                    out.push(json!({
                        "part": sub.part, "picture": true, "run": number, "snapshot": s.name, "seed": seed, "engine": engine,
                        "refused": true, "error": refusal(&why),
                    }));
                    continue;
                }
            };
            let folder = root.join(format!("pic-{}-{i}", folder_name(&sub.part)));
            std::fs::create_dir_all(&folder).map_err(err)?;
            for f in &beside {
                let to = folder.join(f);
                if let Some(p) = to.parent() {
                    std::fs::create_dir_all(p).map_err(err)?;
                }
                let _ = std::fs::copy(dir.join(f), &to);
            }
            let copy = folder.join(&model_name);
            // A picture at the end runs to the run's own end: the part's stop, or the model's.
            let to = Snapshot {
                tick: if s.end { stop_tick as f64 } else { s.tick },
                ..s.clone()
            };
            let again = match snapshot_again(&copy, model_text, &to, run) {
                Ok(values) => values,
                Err(e) => {
                    out.push(json!({ "part": sub.part, "picture": true, "run": number, "snapshot": s.name, "engine": engine, "error": e.message }));
                    continue;
                }
            };
            let shown: Vec<String> = s.monitors.iter().map(|m| m.text.clone()).collect();
            let measures: Vec<String> = s.monitors.iter().map(|m| m.label.clone()).collect();
            let precisions: Vec<Option<i64>> = s.monitors.iter().map(|m| m.precision).collect();
            let same = again.len() == s.monitors.len()
                && again
                    .iter()
                    .zip(&s.monitors)
                    .all(|(a, m)| classroom::same_shown(&m.text, a, m.precision));
            out.push(json!({
                "part": sub.part, "picture": true, "run": number, "snapshot": s.name, "seed": seed, "seedChecked": true,
                "engine": engine, "same": same, "measures": measures, "submitted": shown, "again": again,
                "precisions": precisions,
            }));
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    Ok(json!({ "runs": out }))
}

/// What the check says of something in a submission it doesn't run again, and why.
fn refusal(why: &str) -> String {
    format!("not run again: {why}. The check runs only the open model's own code.")
}

/// Runs an experiment of a model copy into a results folder, on the engine named (`native` or
/// `netlogo`, else as the settings ask), with plot updates or without, and returns when it has
/// finished.
pub type RunCopy<'a> = dyn Fn(&Path, &str, &Path, Option<&str>, bool) -> AppResult<()> + 'a;

/// The first run's last measurements in a results folder, as text; empty when there are none.
fn final_values(results: &Path) -> Vec<String> {
    ResultsDir::open(results)
        .and_then(|d| d.saved_runs())
        .ok()
        .and_then(|runs| runs.into_iter().next())
        .and_then(|r| r.measurements.last().cloned())
        .map(|m| m.values.iter().map(|c| c.text.clone()).collect())
        .unwrap_or_default()
}

/// Whether the part's submitted results were made with plot updates on, as their record says:
/// plot code can change what is measured, so its runs are made again the same way.
fn updated_plots(
    files: &std::collections::BTreeMap<String, Vec<u8>>,
    parts: &[package::SubmittedPart],
    part: &str,
) -> bool {
    parts
        .iter()
        .find(|p| p.part == part)
        .and_then(|p| {
            files.get(&format!(
                "{}/{}",
                p.results,
                logos_experiment::results::EXPERIMENT_FILE
            ))
        })
        .and_then(|b| serde_json::from_slice::<Json>(b).ok())
        .is_some_and(|v| v["updatePlots"] == true)
}

/// Runs a snapshot again in `copy`, a file to write beside what the model reads, and gives its
/// monitors' values. Plot updates are on, as they are on the Interface tab.
fn snapshot_again(
    copy: &Path,
    model_text: &str,
    s: &Snapshot,
    run: &RunCopy<'_>,
) -> AppResult<Vec<String>> {
    std::fs::write(copy, snapshot_model(model_text, s)?).map_err(err)?;
    let results = copy.with_file_name("results");
    let engine = (!s.engine.is_empty()).then_some(s.engine.as_str());
    run(copy, RECHECK, &results, engine, true)?;
    let mut values = final_values(&results);
    if !asks_ticks(s) {
        return Ok(values);
    }
    // A model that doesn't count ticks gives none, and a snapshot of it says tick 0 however long
    // it had run.
    if values.pop().is_none_or(|t| t.parse::<f64>().is_err()) && at_setup(s) {
        return Err(AppError::new(
            "the model doesn't count ticks, so the snapshot's moment can't be found again",
        ));
    }
    Ok(values)
}

/// Whether a snapshot is of the model as `setup` left it.
fn at_setup(s: &Snapshot) -> bool {
    !s.end && s.tick <= 0.0
}

/// Whether a snapshot's re-run measures `ticks` after the snapshot's monitors: an experiment
/// needs something to measure, and at tick 0 the tick says whether the model counts them.
fn asks_ticks(s: &Snapshot) -> bool {
    s.monitors.is_empty() || at_setup(s)
}

/// The model text with an experiment that runs a snapshot again: its settings and seed at
/// setup, its setup code, go with what changed since setup replayed at its ticks, to the
/// snapshot's tick, recording every monitor's reporter. The model's `startup` runs first, as
/// it did when the model was opened: an experiment doesn't run it itself. All of the snapshot's
/// text runs as code, so one from a submission comes here through [`OwnCode::snapshot`].
pub fn snapshot_model(model_text: &str, s: &Snapshot) -> AppResult<String> {
    let mut n = logos_nlogox::Nlogox::parse(model_text.to_owned()).map_err(err)?;
    let Some(first) = s.settings.first() else {
        return Err(AppError::new(format!("{} records no settings", s.name)));
    };
    let mut constants: Vec<classroom::LockedValue> = s.settings[1..].to_vec();
    if let Some(seed) = s.seed {
        constants.push(classroom::LockedValue {
            name: classroom::SEED.into(),
            value: seed.to_string(),
        });
    }
    let mut metrics: Vec<String> = s.monitors.iter().map(|m| m.reporter.clone()).collect();
    if asks_ticks(s) {
        metrics.push("ticks".into());
    }
    let spec = classroom::OneFactor {
        name: RECHECK.into(),
        parameter: first.name.clone(),
        values: vec![first.value.clone()],
        repetitions: 1,
        stop_tick: s.tick.max(0.0) as u64,
        metrics,
        setup: s.setup.clone(),
        go: s.replay_go(),
        // `run` and `carefully`, because a model without `startup` has nothing to run, and an
        // error in one leaves the model open.
        pre_experiment: "carefully [ run \"startup\" ] [ ]".into(),
        // A stop at tick 0 can't be a time limit, where 0 means none.
        exit_condition: if at_setup(s) { "true" } else { "" }.into(),
        constants,
    };
    classroom::add_one_factor(&mut n, &spec).map_err(AppError::new)?;
    Ok(n.into_text())
}

#[cfg(test)]
mod tests;
