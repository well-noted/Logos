//! Experiments: the model's BehaviorSpace experiments, the Logos-only
//! settings file, running an experiment into a results folder, and reading results.
//!
//! Running follows `logos run` step for step: the same results folder
//! (`experiment.json`, one file per run with its run record, `table.csv`, `results.parquet`),
//! the same provenance, and resume. The experiment runs in its own bridge, started with the
//! project's secrets as environment variables, as `logos run` does.
//!
//! The orchestration repeats what `crates/logos-cli/src/run.rs` does, so a change to one
//! belongs in the other too.

pub(crate) mod calibrate;
pub(crate) mod classroom;
pub(crate) mod compare;
pub(crate) mod importdoc;
pub(crate) mod printpdf;
pub(crate) mod walkthroughs;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use logos_bridge_client::protocol::LabRunEnd;
use logos_bridge_client::{Bridge, BridgeConfig, EnvValue};
use logos_experiment::behaviorspace::{find_experiment_full, parse_experiments_full};
use logos_experiment::llm::{Llm, Recorded, WithLlm};
use logos_experiment::measuring::{self, MeasuringCheck};
use logos_experiment::provenance::{HashedFile, Provenance, RunRecord};
use logos_experiment::results::{ResultsDir, RunMeta};
use logos_experiment::runner::{ExperimentSource, RunHooks, RunOptions, RunStart, run_on};
use logos_project::{EngineKind, PROJECT_FILE, ParallelSetting, Project, Role};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use toml_edit::{DocumentMut, Item, Table, value};

use crate::session::{AppError, AppResult, Emit};

fn err(e: impl std::fmt::Display) -> AppError {
    AppError::new(e.to_string())
}

// ------------------------------------------------------------------- the model's experiments

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentView {
    pub name: String,
    pub repetitions: u64,
    pub sequential_run_order: bool,
    pub run_metrics_every_step: bool,
    pub setup: String,
    pub go: String,
    pub time_limit: u64,
    pub exit_condition: String,
    pub metrics: Vec<String>,
    /// (name, values as NetLogo literals).
    pub variables: Vec<(String, Vec<String>)>,
    pub run_count: usize,
    pub settings: LogosSettings,
    /// The elements inside the `<experiment>`, in order; fields whose element is missing
    /// can't be edited.
    pub parts: Vec<String>,
    /// The value sets as written (stepped ones unexpanded), for the editor.
    pub value_sets: Vec<logos_nlogox::ValueSet>,
    /// Swept values that can't change a run under some settings of the others, from the code.
    pub ineffective: Vec<logos_experiment::effects::Finding>,
}

/// The model's code and the files it includes (`__includes [ "a.nls" ]`), read from its
/// folder, for reading what the code does with a variable.
pub fn code_sources(model: &Path, model_text: &str) -> Vec<String> {
    let code = logos_nlogox::Nlogox::parse(model_text)
        .ok()
        .and_then(|n| n.code().ok())
        .unwrap_or_default();
    let dir = model.parent().unwrap_or(Path::new("."));
    let mut out = vec![code.clone()];
    let lower = code.to_ascii_lowercase();
    if let Some(at) = lower.find("__includes")
        && let (Some(a), Some(b)) = (lower[at..].find('['), lower[at..].find(']'))
        && a < b
    {
        for name in code[at + a + 1..at + b].split('"').skip(1).step_by(2) {
            if let Ok(t) = std::fs::read_to_string(dir.join(name)) {
                out.push(t);
            }
        }
    }
    out
}

/// What [`logos_experiment::effects::ineffective`] finds for `e` in the model's code.
fn findings(
    sources: &[String],
    e: &logos_experiment::Experiment,
) -> Vec<logos_experiment::effects::Finding> {
    let refs: Vec<&str> = sources.iter().map(String::as_str).collect();
    logos_experiment::effects::ineffective(&refs, e)
}

/// Experiments stored in the model, with their Logos-only settings.
pub fn list(model: &Path, model_text: &str) -> AppResult<Vec<ExperimentView>> {
    let file = SettingsFile::load(model);
    let nlogox = logos_nlogox::Nlogox::parse(model_text).ok();
    let sources = code_sources(model, model_text);
    // Read fully: pre-experiment, post-run and post-experiment commands and a metrics
    // condition don't change an experiment's runs, and NetLogo's library models have them
    // (Wolf Sheep Predation's seven). One experiment Logos can't read leaves the others
    // listed; each is found by name.
    let all = match parse_experiments_full(model_text) {
        Ok(all) => all,
        Err(_) => {
            let names: Vec<String> = nlogox
                .as_ref()
                .map(|n| {
                    n.experiment_elements()
                        .iter()
                        .filter_map(|el| n.attribute_value(el, "name"))
                        .collect()
                })
                .unwrap_or_default();
            names
                .iter()
                .filter_map(|name| find_experiment_full(model_text, name).ok())
                .collect()
        }
    };
    Ok(all
        .into_iter()
        .map(|e| {
            let i = nlogox
                .as_ref()
                .and_then(|n| n.experiment_index(&e.name))
                .unwrap_or(usize::MAX);
            let settings = file.get(&e.name);
            let base_rows = e
                .variables
                .iter()
                .map(|v| v.values.len())
                .product::<usize>()
                .max(1);
            // A design's rows run as sub-experiments, each crossed with the values of the
            // experiment's variables the design doesn't set.
            let crossed = e
                .variables
                .iter()
                .filter(|v| {
                    !settings
                        .design
                        .ranges
                        .iter()
                        .any(|r| r.name.eq_ignore_ascii_case(&v.name))
                })
                .map(|v| v.values.len())
                .product::<usize>()
                .max(1);
            let ineffective = findings(&sources, &e);
            let run_count = if settings.design.is_active() {
                settings.design.row_count(base_rows) * crossed * (e.repetitions.max(1) as usize)
            } else if settings.skip_ineffective && !ineffective.is_empty() {
                logos_experiment::effects::kept_rows(&e, &ineffective)
                    .1
                    .len()
                    * (e.repetitions.max(1) as usize)
            } else {
                e.runs().len()
            };
            ExperimentView {
                parts: nlogox
                    .as_ref()
                    .map(|n| n.experiment_parts(i))
                    .unwrap_or_default(),
                value_sets: nlogox
                    .as_ref()
                    .map(|n| n.experiment_value_sets(i))
                    .unwrap_or_default(),
                ineffective,
                run_count,
                settings,
                name: e.name,
                repetitions: e.repetitions,
                sequential_run_order: e.sequential_run_order,
                run_metrics_every_step: e.run_metrics_every_step,
                setup: e.setup,
                go: e.go,
                time_limit: e.time_limit,
                exit_condition: e.exit_condition,
                metrics: e.metrics,
                variables: e
                    .variables
                    .into_iter()
                    .map(|v| (v.name, v.values))
                    .collect(),
            }
        })
        .collect())
}

// --------------------------------------------------------------- Logos-only settings

/// Settings BehaviorSpace doesn't have, per experiment.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LogosSettings {
    pub workers: usize,
    /// Off by default, as in headless BehaviorSpace.
    pub update_plots: bool,
    /// `parquet` and `table`; Parquet and NetLogo's table are both always written.
    pub outputs: Vec<String>,
    /// Recording, budgets and caching of language model calls.
    #[serde(default)]
    pub llm: logos_llm::LlmSettings,
    /// Sampling design beyond full factorial.
    #[serde(default)]
    pub design: logos_experiment::design::Design,
    #[serde(default)]
    pub analysis: logos_capabilities::notebook::AnalysisConfig,
    /// Choosers and switches the researcher marked as structural: variants of how the model is
    /// built (update order, neighborhood, self-play), swept like a paradigm and reported apart
    /// from the parameters.
    #[serde(default)]
    pub structural: Vec<String>,
    /// Leave out the runs that only repeat others because a swept value has no effect there.
    #[serde(default)]
    pub skip_ineffective: bool,
    /// The hypothesis, reasoning and answers written for the experiment.
    #[serde(default)]
    pub notes: logos_experiment::classroom::Notes,
    /// The instructor's preset the experiment was made from, whose locked sliders it keeps.
    /// Saving settings never takes the link away.
    #[serde(default)]
    pub preset: Option<String>,
    /// In an experiment made from a part where the student chooses, the setting they chose to
    /// vary. Saving settings never takes it away.
    #[serde(default)]
    pub chosen: Option<String>,
    /// The preset's locked settings the person unlocked ("Enable anyway"), and when. Read
    /// from the file; saving settings leaves them as they are.
    #[serde(default)]
    pub unlocked: Vec<logos_experiment::classroom::Unlock>,
}

pub fn default_workers() -> usize {
    let n = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    (n * 3 / 4).max(1)
}

impl Default for LogosSettings {
    fn default() -> Self {
        LogosSettings {
            workers: default_workers(),
            update_plots: false,
            outputs: vec!["parquet".into(), "table".into()],
            llm: logos_llm::LlmSettings::default(),
            design: logos_experiment::design::Design::default(),
            analysis: logos_capabilities::notebook::AnalysisConfig::default(),
            structural: Vec::new(),
            skip_ineffective: false,
            notes: Default::default(),
            preset: None,
            chosen: None,
            unlocked: Vec::new(),
        }
    }
}

/// `<model name>.experiments.toml` next to the model. Unknown keys are kept.
pub struct SettingsFile {
    path: PathBuf,
    doc: DocumentMut,
}

pub const SETTINGS_FORMAT: i64 = 1;

pub fn settings_path(model: &Path) -> PathBuf {
    let stem = model
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "model".into());
    model.with_file_name(format!("{stem}.experiments.toml"))
}

impl SettingsFile {
    pub fn load(model: &Path) -> SettingsFile {
        let path = settings_path(model);
        let doc = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| t.parse::<DocumentMut>().ok())
            .unwrap_or_default();
        SettingsFile { path, doc }
    }

    pub fn get(&self, experiment: &str) -> LogosSettings {
        let mut s = LogosSettings::default();
        let Some(t) = self
            .doc
            .get("experiments")
            .and_then(|e| e.get(experiment))
            .and_then(Item::as_table_like)
        else {
            return s;
        };
        if let Some(w) = t.get("workers").and_then(Item::as_integer)
            && w > 0
        {
            s.workers = w as usize;
        }
        if let Some(b) = t.get("update_plots").and_then(Item::as_bool) {
            s.update_plots = b;
        }
        if let Some(a) = t.get("outputs").and_then(Item::as_array) {
            s.outputs = a
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
        }
        if let Some(a) = t.get("structural").and_then(Item::as_array) {
            s.structural = a
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
        }
        if let Some(b) = t.get("skip_ineffective").and_then(Item::as_bool) {
            s.skip_ineffective = b;
        }
        s.llm = logos_llm::LlmSettings::from_doc(&self.doc, experiment);
        s.design = logos_experiment::design::Design::from_doc(&self.doc, experiment);
        s.analysis = logos_capabilities::notebook::AnalysisConfig::from_doc(&self.doc, experiment);
        s.notes = logos_experiment::classroom::Notes::from_doc(&self.doc, experiment);
        s.preset = logos_experiment::classroom::preset_of(&self.doc, experiment);
        s.chosen = logos_experiment::classroom::chosen_of(&self.doc, experiment);
        s.unlocked = logos_experiment::classroom::unlocks_of(&self.doc, experiment);
        s
    }

    pub fn doc(&self) -> &DocumentMut {
        &self.doc
    }

    pub fn doc_mut(&mut self) -> &mut DocumentMut {
        &mut self.doc
    }

    pub fn set(&mut self, experiment: &str, s: &LogosSettings) {
        if !self.doc.contains_key("format") {
            self.doc["format"] = value(SETTINGS_FORMAT);
        }
        if !self.doc.contains_key("experiments") {
            let mut t = Table::new();
            t.set_implicit(true);
            self.doc["experiments"] = Item::Table(t);
        }
        let exps = self.doc["experiments"].as_table_mut().expect("a table");
        if !exps.contains_key(experiment) {
            exps.insert(experiment, Item::Table(Table::new()));
        }
        let t = exps[experiment].as_table_mut().expect("a table");
        t["workers"] = value(s.workers as i64);
        t["update_plots"] = value(s.update_plots);
        let mut a = toml_edit::Array::new();
        for o in &s.outputs {
            a.push(o.as_str());
        }
        t["outputs"] = value(a);
        if !s.structural.is_empty() || t.contains_key("structural") {
            let mut a = toml_edit::Array::new();
            for v in &s.structural {
                a.push(v.as_str());
            }
            t["structural"] = value(a);
        }
        if s.skip_ineffective || t.contains_key("skip_ineffective") {
            t["skip_ineffective"] = value(s.skip_ineffective);
        }
        if let Some(p) = &s.preset {
            t["preset"] = value(p.as_str());
        }
        if let Some(c) = &s.chosen {
            t["chosen"] = value(c.as_str());
        }
        let has_llm = t.contains_key("llm");
        let has_design = t.contains_key("design");
        let has_analysis = t.contains_key("analysis");
        if s.analysis != logos_capabilities::notebook::AnalysisConfig::default() || has_analysis {
            s.analysis.to_doc(&mut self.doc, experiment);
        }
        if s.llm != logos_llm::LlmSettings::default() || has_llm {
            s.llm.to_doc(&mut self.doc, experiment);
        }
        if s.design != logos_experiment::design::Design::default() || has_design {
            let mut d = s.design.clone();
            if d.is_active() && d.table.is_empty() {
                d.table = d.generate().unwrap_or_default();
            }
            d.to_doc(&mut self.doc, experiment);
        }
        s.notes.to_doc(&mut self.doc, experiment);
    }

    pub fn save(&self) -> std::io::Result<()> {
        crate::settings::write_atomically(&self.path, self.doc.to_string().as_bytes())
    }
}

/// Saves an experiment's Logos-only settings; lists the file in `logos.toml` when the folder
/// is a project.
pub fn save_settings(model: &Path, experiment: &str, s: &LogosSettings) -> AppResult<()> {
    let mut f = SettingsFile::load(model);
    f.set(experiment, s);
    save_file(model, &f)
}

/// Saves the settings file; lists it in `logos.toml` when the folder is a project.
pub fn save_file(model: &Path, f: &SettingsFile) -> AppResult<()> {
    f.save().map_err(err)?;
    if let Some(dir) = model.parent()
        && dir.join(PROJECT_FILE).is_file()
        && let Ok(mut p) = Project::open(dir)
    {
        let name = settings_path(model)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if p.files().is_ok_and(|fs| !fs.iter().any(|f| f.path == name)) {
            let _ = p.set_file(&logos_project::FileEntry::new(&name, Role::Config));
            let _ = p.save();
        }
    }
    Ok(())
}

// ------------------------------------------------------------------------------ running

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunRow {
    pub run: u64,
    pub settings: Vec<(String, String)>,
    /// `running`, `done`, `failed`, `stopped` or `waiting`.
    pub status: String,
    pub steps: u64,
    pub seconds: f64,
    pub worker: Option<usize>,
    pub errors: Vec<String>,
    /// Language model calls, tokens and estimated cost, when recorded.
    pub llm_calls: Option<u64>,
    pub llm_tokens: Option<u64>,
    pub llm_cost: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudyView {
    pub id: u64,
    pub name: String,
    /// The model the runs are of, so a panel showing another model's runs can name it.
    pub model: PathBuf,
    /// The steps each run stops at, from the experiment's time limit; 0 when it has none.
    pub time_limit: u64,
    /// Stop now was asked for: the runs in progress are abandoned, not finished.
    pub stopped_now: bool,
    pub out_dir: PathBuf,
    /// `starting`, `running`, `stopping`, `finished`, `stopped` or `failed`.
    pub state: String,
    pub total: usize,
    pub done: usize,
    pub failed: usize,
    pub workers: usize,
    pub elapsed: f64,
    pub runs: Vec<RunRow>,
    pub error: Option<String>,
    pub parquet: Option<PathBuf>,
    pub resumed: usize,
    /// `record` or `replay` when the runs' language model calls go through the proxy.
    pub llm: Option<String>,
    /// For a replay: whether every run gave the recorded results, or which didn't.
    pub replay_result: Option<String>,
    /// `netlogo` or `native`: the engine the runs go on.
    pub engine: String,
    /// Why a model that asked for the native engine runs on NetLogo.
    pub engine_note: Option<String>,
    /// When a run on the native engine stopped where NetLogo would not: why, and whether
    /// NetLogo was found to run the experiment instead.
    pub netlogo_offer: Option<crate::netlogo::fallback::NetLogoOffer>,
    /// On the native engine: how parallel mode runs and which GPU diffuses, or why none
    /// does, and at the end what each did.
    pub engine_log: Vec<String>,
    /// Whether measuring changes a run, once the check before the runs is done.
    pub measuring: Option<MeasuringCheck>,
    /// The check as a sentence for the run page.
    pub measuring_sentence: Option<String>,
}

struct Study {
    view: Mutex<StudyView>,
    cancel: AtomicBool,
    /// Stop now: NetLogo's processes are ended, and the native engine's code halts.
    kill: AtomicBool,
    halt: Arc<AtomicBool>,
    started: Instant,
    /// When each run in progress was first seen running, so its time keeps moving while a
    /// step goes on without reporting.
    run_started: Mutex<BTreeMap<u64, Instant>>,
}

#[derive(Default)]
pub struct Studies {
    next: AtomicU64,
    all: Mutex<BTreeMap<u64, Arc<Study>>>,
}

fn recorded_path(project_dir: &Path, path: &Path) -> String {
    match path.strip_prefix(project_dir) {
        Ok(rel) => rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

/// The engine and the files the runs depend on, as `logos run` records them.
fn provenance(
    project: Option<&Project>,
    project_dir: &Path,
    model: &Path,
    engine: &(String, String, String),
    netlogo_version: &str,
    secrets: Vec<String>,
    netlogo_let_quirk: Option<bool>,
) -> AppResult<Provenance> {
    let mut files = vec![HashedFile::new(
        &recorded_path(project_dir, model),
        "model",
        model,
    )];
    let toml = project_dir.join(PROJECT_FILE);
    if toml.is_file() {
        files.push(HashedFile::new(PROJECT_FILE, "project", &toml));
    }
    if let Some(p) = project {
        for f in p.files().map_err(err)? {
            if f.role == Role::Output {
                continue;
            }
            files.push(HashedFile::new(
                &f.path,
                f.role.as_str(),
                &project_dir.join(&f.path),
            ));
            if let Some(d) = &f.dictionary {
                files.push(HashedFile::new(d, "dictionary", &project_dir.join(d)));
            }
        }
    }
    files.dedup_by(|a, b| a.path == b.path);
    Ok(Provenance {
        logos_version: env!("CARGO_PKG_VERSION").to_owned(),
        netlogo_version: netlogo_version.to_owned(),
        engine: None,
        tool: None,
        tool_version: None,
        netlogo_let_quirk,
        bridge_version: engine.0.clone(),
        java_version: engine.1.clone(),
        java_vendor: engine.2.clone(),
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
        files,
        secrets,
    }
    .with_engine())
}

/// A folder name for an experiment: letters, digits, `-` and `_`.
fn folder_name(experiment: &str) -> String {
    let s: String = experiment
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() { "experiment".into() } else { s }
}

/// The values of the project's secrets for the bridge. Fails if a required one has none.
/// The keys the Logos LLM bridge needs for its settings, found like the project's
/// secrets: at project scope, then user scope, then in the environment.
fn bridge_keys(dir: &Path) -> Vec<String> {
    logos_llm::bridge::BridgeSettings::load(dir)
        .ok()
        .flatten()
        .map(|s| s.key_names())
        .unwrap_or_default()
}

fn secret_env(
    project: Option<&Project>,
    passphrase: Option<&str>,
) -> AppResult<Vec<(String, EnvValue)>> {
    let Some(project) = project else {
        return Ok(Vec::new());
    };
    let declared = project.secrets().map_err(err)?;
    let mut names: Vec<String> = declared
        .required
        .iter()
        .chain(&declared.optional)
        .cloned()
        .chain(bridge_keys(project.dir()))
        .collect();
    names.sort_unstable();
    names.dedup();
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let store = crate::workspace::project::open_store(passphrase).map_err(err)?;
    let found =
        logos_secrets::resolve(store.as_ref(), project.id().as_deref(), &names).map_err(err)?;
    if let Some(missing) = declared.required.iter().find(|n| !found.contains_key(*n)) {
        return Err(AppError::new(format!(
            "The required secret {missing} has no value. Set it in Secrets first."
        )));
    }
    Ok(found
        .into_iter()
        .map(|(n, (v, _))| (n, EnvValue(v.reveal().to_owned())))
        .collect())
}

pub struct StartRequest {
    pub model: PathBuf,
    pub experiment: String,
    pub settings: LogosSettings,
    /// A results folder to resume, instead of starting a new one.
    pub resume: Option<PathBuf>,
    /// A recorded results folder to replay into a new one.
    pub replay: Option<PathBuf>,
    /// Where a new results folder goes, instead of `results/<experiment>-<time>` (calibration
    /// waves go inside their calibration's folder).
    pub out_dir: Option<PathBuf>,
    /// NetLogo's bridge configuration, for runs on NetLogo; `None` when NetLogo wasn't found,
    /// which a run on the native engine doesn't need.
    pub config: Option<BridgeConfig>,
    pub passphrase: Option<String>,
    /// The engine the user's settings ask for, which the project's `[engine] kind` replaces;
    /// `None` is NetLogo.
    pub engine: Option<EngineKind>,
    /// Run on NetLogo whatever the project and the settings say: the user asked after a run
    /// on the native engine stopped, or reopened the model on NetLogo.
    pub on_netlogo: bool,
    /// Parallel mode and GPU diffusion on the native engine as the user's settings ask,
    /// which the project's `[engine] parallel` and `gpu` replace; `None` is off.
    pub parallel: Option<ParallelSetting>,
    pub gpu: Option<bool>,
    /// Machine code on the native engine as Settings has it, which the project's
    /// `[engine] jit` replaces; `None` is the engine's default
    /// (`logos_experiment::native::jit_default`).
    pub jit: Option<bool>,
    /// NetLogo's reporter input bug on the native engine as Settings has it; `None` is on.
    pub netlogo_let_quirk: Option<bool>,
    /// Logos's Python from Settings, which the `py` extension uses on the native engine when
    /// the project names none.
    pub python: Option<String>,
}

impl Studies {
    pub fn get(&self, id: u64) -> AppResult<StudyView> {
        let all = self.all.lock().unwrap();
        let s = all
            .get(&id)
            .ok_or_else(|| AppError::new(format!("no experiment run {id}")))?;
        let mut v = s.view.lock().unwrap().clone();
        if matches!(v.state.as_str(), "running" | "starting" | "stopping") {
            v.elapsed = s.started.elapsed().as_secs_f64();
            let mut started = s.run_started.lock().unwrap();
            for r in v.runs.iter_mut().filter(|r| r.status == "running") {
                let since = started.entry(r.run).or_insert_with(Instant::now);
                r.seconds = r.seconds.max(since.elapsed().as_secs_f64());
            }
        }
        Ok(v)
    }

    /// Every experiment run started in this session, the most recent first.
    pub fn all(&self) -> Vec<StudyView> {
        let ids: Vec<u64> = self.all.lock().unwrap().keys().rev().copied().collect();
        ids.into_iter().filter_map(|id| self.get(id).ok()).collect()
    }

    pub fn stop(&self, id: u64) -> AppResult<()> {
        let all = self.all.lock().unwrap();
        let s = all
            .get(&id)
            .ok_or_else(|| AppError::new(format!("no experiment run {id}")))?;
        s.cancel.store(true, Ordering::SeqCst);
        let mut v = s.view.lock().unwrap();
        if v.state == "running" {
            v.state = "stopping".into();
        }
        Ok(())
    }

    /// Stops at once, for runs whose step doesn't end: the runs in progress are lost, the
    /// finished ones kept. NetLogo's processes are ended; on the native engine the code in
    /// progress halts at its next statement.
    pub fn stop_now(&self, id: u64) -> AppResult<()> {
        self.stop(id)?;
        let all = self.all.lock().unwrap();
        let s = all
            .get(&id)
            .ok_or_else(|| AppError::new(format!("no experiment run {id}")))?;
        s.kill.store(true, Ordering::SeqCst);
        s.halt.store(true, Ordering::SeqCst);
        s.view.lock().unwrap().stopped_now = true;
        Ok(())
    }

    pub fn start(self: &Arc<Self>, req: StartRequest, emit: Emit) -> AppResult<u64> {
        let id = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let project_dir = req
            .model
            .parent()
            .ok_or_else(|| AppError::new("the model has no folder"))?
            .to_path_buf();
        let out_dir = match (&req.resume, &req.out_dir) {
            (Some(d), _) | (None, Some(d)) => d.clone(),
            (None, None) => project_dir.join("results").join(format!(
                "{}-{}{}",
                folder_name(&req.experiment),
                if req.replay.is_some() { "replay-" } else { "" },
                chrono::Local::now().format("%Y%m%d-%H%M%S")
            )),
        };
        let study = Arc::new(Study {
            view: Mutex::new(StudyView {
                id,
                name: req.experiment.clone(),
                model: req.model.clone(),
                time_limit: 0,
                stopped_now: false,
                out_dir: out_dir.clone(),
                state: "starting".into(),
                total: 0,
                done: 0,
                failed: 0,
                workers: req.settings.workers,
                elapsed: 0.0,
                runs: Vec::new(),
                error: None,
                parquet: None,
                resumed: 0,
                llm: None,
                replay_result: None,
                engine: "netlogo".into(),
                engine_note: None,
                netlogo_offer: None,
                engine_log: Vec::new(),
                measuring: None,
                measuring_sentence: None,
            }),
            cancel: AtomicBool::new(false),
            kill: AtomicBool::new(false),
            halt: Arc::new(AtomicBool::new(false)),
            started: Instant::now(),
            run_started: Mutex::default(),
        });
        self.all.lock().unwrap().insert(id, study.clone());
        std::thread::Builder::new()
            .name(format!("logos-study-{id}"))
            .spawn(move || {
                let notify = |s: &Study| {
                    let v = s.view.lock().unwrap().clone();
                    emit(
                        "study",
                        json!({ "id": v.id, "state": v.state, "done": v.done, "total": v.total }),
                    );
                };
                let result = run_study(&study, req, &project_dir, &out_dir, &notify, &emit);
                {
                    let mut v = study.view.lock().unwrap();
                    v.elapsed = study.started.elapsed().as_secs_f64();
                    match result {
                        Ok(state) => v.state = state,
                        // The ended processes' calls fail; the finished runs are saved, and
                        // Resume runs the rest.
                        Err(_) if study.kill.load(Ordering::SeqCst) => v.state = "stopped".into(),
                        Err(e) => {
                            v.state = "failed".into();
                            v.error = Some(e.message);
                        }
                    }
                    for r in v.runs.iter_mut().filter(|r| r.status == "running") {
                        r.status = "waiting".into();
                    }
                }
                notify(&study);
            })
            .map_err(err)?;
        Ok(id)
    }
}

/// Where the measuring checks made for a project's models are kept.
fn measuring_file(project_dir: &Path) -> PathBuf {
    project_dir.join("results").join("measuring-checks.json")
}

/// Starts every run of the check from the same seed.
struct Seeded;

impl RunHooks for Seeded {
    fn before_run(&self, _worker: usize, _run: u64) -> Result<RunStart, String> {
        Ok(RunStart {
            seed: Some(measuring::SEED),
        })
    }
}

/// An experiment's hooks: [`WithLlm`]'s, and on the native engine, the environment each
/// worker's Python starts with. With language model calls recorded or replayed, that is the
/// worker's own proxy's settings and the project's secrets, as `logos run` gives it.
struct StudyHooks<'a> {
    with_llm: WithLlm<'a>,
    python_env: Vec<Vec<(String, String)>>,
    halt: Arc<AtomicBool>,
}

impl RunHooks for StudyHooks<'_> {
    fn started(&self, e: &logos_bridge_client::protocol::LoadedExperiment, runs: &[u64]) {
        self.with_llm.started(e, runs)
    }

    fn before_run(&self, worker: usize, run: u64) -> Result<RunStart, String> {
        self.with_llm.before_run(worker, run)
    }

    fn should_stop(&self, worker: usize) -> bool {
        self.with_llm.should_stop(worker)
    }

    #[cfg(feature = "llm-and-publishing")]
    fn netlogo_rewrite(
        &self,
        worker: usize,
        model: &Path,
    ) -> Result<Option<logos_experiment::llm::Rewrite>, String> {
        self.with_llm.netlogo_rewrite(worker, model)
    }

    fn progress(&self, worker: usize, run: u64, steps: u64, elapsed_millis: f64) {
        self.with_llm.progress(worker, run, steps, elapsed_millis)
    }

    fn done(
        &self,
        e: &logos_bridge_client::protocol::LoadedExperiment,
        o: &logos_experiment::RunOutcome,
    ) {
        self.with_llm.done(e, o)
    }

    fn note(&self, line: &str) {
        self.with_llm.note(line)
    }

    fn python_env(&self, worker: usize) -> Vec<(String, String)> {
        self.python_env.get(worker).cloned().unwrap_or_default()
    }

    fn halt(&self) -> Option<Arc<AtomicBool>> {
        Some(self.halt.clone())
    }
}

/// Runs [`measuring::plan`]'s experiments on the engine the
/// experiment runs on, or takes the check kept for the same code and metrics.
fn measuring_check(
    native: Option<&Arc<logos_syntax::Language>>,
    bridge: Option<&Bridge>,
    model: &Path,
    experiment: &str,
    project_dir: &Path,
) -> MeasuringCheck {
    let engine = if native.is_some() {
        "native"
    } else {
        "netlogo"
    };
    let text = std::fs::read_to_string(model).unwrap_or_default();
    let code = logos_nlogox::Nlogox::parse(text.clone())
        .ok()
        .and_then(|n| n.code().ok())
        .unwrap_or_default();
    let base = match logos_experiment::behaviorspace::find_experiment_full(&text, experiment) {
        Ok(b) => b,
        Err(e) => return MeasuringCheck::skipped("", engine, e.to_string()),
    };
    let key = measuring::check_key(&code, engine, &base);
    let file = measuring_file(project_dir);
    let mut kept: Vec<MeasuringCheck> = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    if let Some(k) = kept.iter().find(|k| k.key == key) {
        return k.clone();
    }
    if base.metrics.is_empty() {
        return MeasuringCheck::skipped(&key, engine, "the experiment has no metrics");
    }
    let plan = measuring::plan(&base);
    let setup = std::env::temp_dir().join(format!(
        "logos-measuring-{}-{}.xml",
        std::process::id(),
        chrono::Local::now().timestamp_millis()
    ));
    if let Err(e) = std::fs::write(&setup, &plan.xml) {
        return MeasuringCheck::skipped(&key, engine, e.to_string());
    }
    let run = |name: &str| -> Result<logos_bridge_client::protocol::LabRunResult, String> {
        let source = ExperimentSource {
            model: model.to_path_buf(),
            name: name.to_owned(),
            file: Some(setup.clone()),
        };
        let options = RunOptions::default();
        let outcome = match (native, bridge) {
            (Some(language), _) => {
                logos_experiment::native::run_native(language, &source, &options, &Seeded)
            }
            (None, Some(b)) => run_on(&[b], &source, &options, &Seeded),
            (None, None) => return Err("no engine to run it on".into()),
        }
        .map_err(|e| e.to_string())?;
        outcome
            .runs
            .into_iter()
            .next()
            .map(|o| o.result)
            .ok_or_else(|| "a run of the check didn't run".into())
    };
    let (outcome, steps, culprits, note) = measuring::judge(&plan, &run);
    let _ = std::fs::remove_file(&setup);
    let check = MeasuringCheck {
        outcome,
        seed: measuring::SEED,
        steps,
        culprits,
        note,
        key,
        checked: chrono::Local::now().to_rfc3339(),
        engine: engine.to_owned(),
    };
    // A check that couldn't run is tried again next time.
    if check.outcome != "skipped" {
        kept.retain(|k| k.key != check.key);
        kept.push(check.clone());
        let start = kept.len().saturating_sub(100);
        if let Some(dir) = file.parent()
            && std::fs::create_dir_all(dir).is_ok()
            && let Ok(t) = serde_json::to_string_pretty(&kept[start..])
        {
            let _ = crate::settings::write_atomically(&file, t.as_bytes());
        }
    }
    check
}

/// What every stage of [`run_study`] reads: the study the run page shows, its request and its
/// folders, and how to tell the page.
struct StudyRun<'a> {
    study: &'a Study,
    req: &'a StartRequest,
    project_dir: &'a Path,
    out_dir: &'a Path,
    notify: &'a (dyn Fn(&Study) + Sync),
    emit: &'a Emit,
}

/// The results folder and its table, set up when the runner has loaded the experiment.
struct StudyOutput {
    results: ResultsDir,
    table: logos_experiment::table::TableWriter<std::io::BufWriter<std::fs::File>>,
}

/// Runs the experiment; returns the final state (`finished` or `stopped`).
///
/// The stages, in order: the project and the inputs it resumes or replays, the language model
/// proxy, the engine, NetLogo's bridges, the provenance check, the files that narrow the runs,
/// the measuring check, the runs themselves, and what the run page shows at the end.
fn run_study(
    study: &Study,
    req: StartRequest,
    project_dir: &Path,
    out_dir: &Path,
    notify: &(dyn Fn(&Study) + Sync),
    emit: &Emit,
) -> AppResult<String> {
    let study_run = StudyRun {
        study,
        req: &req,
        project_dir,
        out_dir,
        notify,
        emit,
    };
    let project = study_run.project()?;
    let resume = open_results(req.resume.as_deref())?;
    let saved = match &resume {
        Some(r) => r.saved_runs().map_err(err)?,
        None => Vec::new(),
    };
    let have_netlogo = req.config.is_some();
    let mut config = req
        .config
        .clone()
        .unwrap_or_else(|| BridgeConfig::new(PathBuf::new(), "7.0.4", PathBuf::new()));
    config.env = secret_env(project.as_ref(), req.passphrase.as_deref())?;
    let secret_names: Vec<String> = config.env.iter().map(|(n, _)| n.clone()).collect();
    // Language model calls: recorded, budgeted and cached through a proxy per
    // worker, each worker with its own NetLogo process, or replayed.
    let replay = open_results(req.replay.as_deref())?;
    let recorded = replay
        .as_ref()
        .map(Recorded::open)
        .transpose()
        .map_err(AppError::new)?;
    let replay_runs = recorded.as_ref().map(Recorded::runs);
    let workers = req.settings.workers.max(1);
    let (controls, llm) = study_run.start_llm(&config, resume.as_ref(), recorded, workers)?;
    let earlier = resume.as_ref().or(replay.as_ref());
    let (native, native_options) =
        study_run.choose_engine(project.as_ref(), earlier, have_netlogo)?;
    let bridge_count = if native.is_some() {
        0
    } else if llm.is_some() {
        workers
    } else {
        1
    };
    let bridges = start_bridges(&config, llm.as_ref(), bridge_count)?;
    let (netlogo_version, identity) = engine_identity(&bridges, &config, &native_options);
    let provenance = provenance(
        project.as_ref(),
        project_dir,
        &req.model,
        &identity,
        &netlogo_version,
        if native.is_some() {
            Vec::new()
        } else {
            secret_names
        },
        native.is_some().then_some(native_options.netlogo_let_quirk),
    )?;
    if let Some(e) = inputs_changed(earlier, &provenance, replay.is_some()) {
        for b in bridges {
            let _ = b.shutdown();
        }
        return Err(e);
    }
    let leave_out_file = study_run.leave_out_file()?;
    let design_setup_file = study_run.design_setup_file()?;
    let active_design = req
        .settings
        .design
        .is_active()
        .then(|| req.settings.design.clone());
    // The design's variables and table, to tell which row each run ran.
    let design_rows: Option<(Vec<String>, Vec<Vec<f64>>)> = active_design.as_ref().map(|d| {
        (
            d.ranges.iter().map(|r| r.name.clone()).collect(),
            d.rows().unwrap_or_default(),
        )
    });
    // Before a new experiment's runs, whether measuring changes a run, once per change
    // to the model's code and the experiment's metrics.
    let measuring = if resume.is_some() || replay.is_some() {
        None
    } else {
        Some(study_run.check_measuring(llm.is_some(), native.as_ref(), bridges.first()))
    };
    let source = ExperimentSource {
        model: req.model.clone(),
        name: req.experiment.clone(),
        file: design_setup_file.clone().or(leave_out_file.clone()),
    };
    let mut skip: std::collections::BTreeSet<u64> = saved.iter().map(|r| r.run_number).collect();
    if let (Some(runs), Some(r)) = (&replay_runs, &replay) {
        // A replay runs the runs there are recordings of.
        skip.extend((1..=r.meta.run_count).filter(|n| !runs.contains(n)));
    }
    let options = RunOptions {
        workers,
        update_plots: req.settings.update_plots,
        skip,
        cancel: Some(&study.cancel),
        native: native_options,
        ..RunOptions::default()
    };
    let output: Mutex<Option<StudyOutput>> = Mutex::new(None);
    let failure: Mutex<Option<String>> = Mutex::new(None);
    let fail = |e: String| {
        failure.lock().unwrap().get_or_insert(e);
        study.cancel.store(true, Ordering::SeqCst);
    };
    let resume_meta = resume.as_ref().map(|r| r.meta.clone());
    let update_plots = req.settings.update_plots;

    // Steps of the runs in progress come from the bridge's experiment.progress notifications
    // so the table moves while the runs go on.
    let finished = AtomicBool::new(false);
    let refs: Vec<&Bridge> = bridges.iter().collect();
    let outcome = std::thread::scope(|scope| {
        for b in &refs {
            let finished = &finished;
            scope.spawn(move || watch_progress(b, study, finished, notify));
        }
        let with_llm = WithLlm {
            llm: llm.as_ref(),
            on_error: &fail,
            on_note: &|line| {
                study.view.lock().unwrap().engine_log.push(line.to_owned());
                notify(study);
            },
            // On the native engine, the steps of the runs in progress.
            on_progress: &|run, steps, millis| {
                {
                    let mut v = study.view.lock().unwrap();
                    if let Some(row) = v.runs.iter_mut().find(|r| r.run == run)
                        && (row.status == "running" || row.status == "waiting")
                    {
                        row.status = "running".into();
                        row.steps = steps;
                        row.seconds = millis / 1000.0;
                    }
                }
                notify(study);
            },
            on_started: &|e, runs| {
                let setup = || -> Result<StudyOutput, String> {
                    let results = match &resume_meta {
                        Some(meta) => {
                            meta.check(e).map_err(|e| e.to_string())?;
                            ResultsDir::open(out_dir).map_err(|e| e.to_string())?
                        }
                        None => ResultsDir::create(
                            out_dir,
                            RunMeta {
                                experiment: e.name.clone(),
                                model: req.model.clone(),
                                project: project_dir.to_path_buf(),
                                setup_file: design_setup_file.clone().or(leave_out_file.clone()),
                                netlogo_version: netlogo_version.clone(),
                                run_count: e.runs.len() as u64,
                                variables: e.variables.clone(),
                                metrics: e.metrics.clone(),
                                update_plots,
                                created: chrono::Local::now().to_rfc3339(),
                                provenance: Some(provenance.clone()),
                                measuring: measuring.clone(),
                            },
                        )
                        .map_err(|e| e.to_string())?,
                    };
                    let table = results.start_table(e, &saved).map_err(|e| e.to_string())?;
                    // Runs made for an assignment keep where they deviated from it.
                    if resume_meta.is_none() {
                        crate::experiments::classroom::record_assignment(
                            &req.model, out_dir, &e.name,
                        )?;
                    }
                    Ok(StudyOutput { results, table })
                };
                match setup() {
                    Ok(o) => *output.lock().unwrap() = Some(o),
                    Err(msg) => fail(msg),
                }
                let mut v = study.view.lock().unwrap();
                v.state = "running".into();
                v.total = e.runs.len();
                v.time_limit = e.time_limit;
                v.resumed = saved.len();
                v.done = saved.len();
                v.workers = options.workers.min(runs.len()).max(1);
                v.runs = run_rows(e, &saved);
                // The runner starts runs in order on its workers; mark the first ones running.
                let workers = v.workers;
                for r in v
                    .runs
                    .iter_mut()
                    .filter(|r| r.status == "waiting")
                    .take(workers)
                {
                    r.status = "running".into();
                }
                drop(v);
                notify(study);
            },
            on_done: &|_, o| {
                let r = &o.result;
                let halted = r.reason == LabRunEnd::Halted;
                let summary = llm.as_ref().and_then(|l| l.summary(r.run_number));
                let cost = controls.as_ref().and_then(|c| {
                    let calls = logos_llm::Store::new(out_dir).load(r.run_number).ok()?;
                    let costs: Vec<f64> = calls.iter().filter_map(|x| c.cost(x)).collect();
                    (!costs.is_empty()).then(|| costs.iter().sum())
                });
                if !halted && let Some(out) = output.lock().unwrap().as_mut() {
                    let record = run_record(
                        o,
                        summary.as_ref(),
                        active_design.as_ref(),
                        design_rows.as_ref(),
                        &provenance,
                    );
                    let saved = out.results.save_run(r, &record).map_err(|e| e.to_string());
                    let written = out.table.write_run(r).map_err(|e| e.to_string());
                    if let Err(e) = saved.and(written) {
                        fail(e);
                    }
                }
                // A run the native engine couldn't go on with where NetLogo would: no more
                // runs start, and the run page offers to run the experiment on NetLogo.
                if native.is_some()
                    && !halted
                    && let Some(offer) = r
                        .errors
                        .iter()
                        .find_map(|e| crate::netlogo::fallback::offer(&e.message, have_netlogo))
                {
                    fail(format!(
                        "The native engine stopped at run {}: {}",
                        r.run_number, offer.reason
                    ));
                    study
                        .view
                        .lock()
                        .unwrap()
                        .netlogo_offer
                        .get_or_insert(offer);
                }
                let mut v = study.view.lock().unwrap();
                show_run_done(&mut v, o, summary.as_ref(), cost);
                // The next waiting run is now on a worker, unless the run is being stopped.
                if !study.cancel.load(Ordering::SeqCst)
                    && let Some(next) = v.runs.iter_mut().find(|x| x.status == "waiting")
                {
                    next.status = "running".into();
                }
                drop(v);
                notify(study);
            },
        };
        let hooks = StudyHooks {
            with_llm,
            // Each native worker's Python reaches its own proxy, as each NetLogo process does.
            python_env: match (&native, &llm) {
                (Some(_), Some(l)) => (0..workers)
                    .map(|w| {
                        l.bridge_env(w, &config.env)
                            .into_iter()
                            .map(|(k, v)| (k, v.0))
                            .collect()
                    })
                    .collect(),
                _ => Vec::new(),
            },
            halt: study.halt.clone(),
        };
        let outcome = match &native {
            Some(language) => {
                logos_experiment::native::run_native(language, &source, &options, &hooks)
            }
            None => run_on(&refs, &source, &options, &hooks),
        };
        finished.store(true, Ordering::SeqCst);
        outcome
    });
    if let Some(l) = &llm
        && let Err(e) = l.finish()
    {
        fail(e);
    }
    drop(refs);
    for b in bridges {
        let _ = b.shutdown();
    }
    let outcome = outcome.map_err(|e| AppError::new(e.to_string()))?;
    if let Some(e) = failure.into_inner().unwrap() {
        return Err(AppError::new(e));
    }
    let Some(out) = output.into_inner().unwrap() else {
        return Err(AppError::new("the results folder was not set up"));
    };
    study_run.finish(&outcome, out, llm.as_ref(), replay_runs.as_deref())
}

/// A results folder named in the request: one to resume or one to replay.
fn open_results(dir: Option<&Path>) -> AppResult<Option<ResultsDir>> {
    match dir {
        Some(d) => Ok(Some(ResultsDir::open(d).map_err(err)?)),
        None => Ok(None),
    }
}

impl StudyRun<'_> {
    /// The model's project. Without logos.toml, the project `logos run` assumes, so both record
    /// the same inputs.
    fn project(&self) -> AppResult<Option<Project>> {
        if self.project_dir.join(PROJECT_FILE).is_file() {
            Ok(Some(Project::open(self.project_dir).map_err(err)?))
        } else {
            Ok(self.req.model.file_name().and_then(|m| {
                logos_project::detect::detected_project(self.project_dir, &m.to_string_lossy()).ok()
            }))
        }
    }

    /// The language model proxy, when the runs' calls are recorded, budgeted, cached or replayed,
    /// or only counted for a model that likely calls a language model; with the controls that
    /// price and budget recorded calls.
    fn start_llm(
        &self,
        config: &BridgeConfig,
        resume: Option<&ResultsDir>,
        recorded: Option<Recorded>,
        workers: usize,
    ) -> AppResult<(Option<Arc<logos_llm::Controls>>, Option<Llm>)> {
        let mut llm_settings = self.req.settings.llm.clone();
        // A resumed experiment that was recording goes on recording.
        llm_settings.record |=
            resume.is_some_and(|r| r.path().join(logos_llm::record::LLM_DIR).is_dir());
        let config_dir = logos_secrets::config_dir();
        let controls = (llm_settings.needs_proxy() && recorded.is_none()).then(|| {
            let prices = config_dir
                .as_ref()
                .map(|d| logos_llm::Prices::load(&d.join("llm-prices.toml")))
                .unwrap_or_default();
            let study_id = self.study.view.lock().unwrap().id;
            let emit = self.emit.clone();
            let currency = prices.currency.clone();
            let priced = prices.clone();
            Arc::new(logos_llm::Controls::new(
                llm_settings.clone(),
                prices,
                Some(Box::new(
                    move |c: &logos_llm::CallRecord, u: &logos_llm::Usage| {
                        emit(
                            "llm-call",
                            json!({ "study": study_id, "run": c.run, "provider": c.provider,
                                "model": c.model, "tokens": c.tokens, "cost": priced.cost(c),
                                "cached": c.cached, "usage": u, "currency": currency }),
                        );
                    },
                )),
            ))
        });
        let llm = if llm_settings.needs_proxy() || recorded.is_some() {
            let helper = config_dir.as_ref().map(|d| d.join("python"));
            Some(
                Llm::start(
                    workers,
                    self.out_dir,
                    &config.env,
                    recorded,
                    controls.clone(),
                    helper.as_deref(),
                )
                .map_err(AppError::new)?,
            )
        } else if logos_experiment::llm::likely_calls_language_model(
            self.project_dir,
            &self.req.model,
        ) {
            // A model that calls a language model counts the calls and tokens of every run,
            // recorded or not; nothing is stored and nothing about the run changes.
            let helper = config_dir.as_ref().map(|d| d.join("python"));
            Some(
                Llm::start_counting(workers, self.out_dir, &config.env, helper.as_deref())
                    .map_err(AppError::new)?,
            )
        } else {
            None
        };
        self.study.view.lock().unwrap().llm = llm.as_ref().map(|l| l.mode().to_owned());
        Ok((controls, llm))
    }

    /// The engine the runs go on, and the native engine's options.
    ///
    /// The engine: the one earlier results were made on, else NetLogo when the user
    /// asked for it after a native run stopped, else the project's `[engine] kind`, else
    /// the user's setting, else NetLogo. A model the native engine can't run runs on
    /// NetLogo, unless earlier results were made on the native engine. Language model calls
    /// are recorded, budgeted and replayed on either engine.
    fn choose_engine(
        &self,
        project: Option<&Project>,
        earlier: Option<&ResultsDir>,
        have_netlogo: bool,
    ) -> AppResult<(
        Option<Arc<logos_syntax::Language>>,
        logos_experiment::native::NativeOptions,
    )> {
        let req = self.req;
        let from_results = earlier
            .and_then(|r| r.meta.provenance.as_ref())
            .map(|p| logos_experiment::native::is_native_version(&p.netlogo_version));
        let project_kind = match project {
            Some(p) => p.engine_kind().map_err(err)?,
            None => None,
        };
        let want_native = from_results.unwrap_or_else(|| {
            !req.on_netlogo && project_kind.or(req.engine).unwrap_or_default() == EngineKind::Native
        });
        let selection = logos_experiment::native::select(
            want_native,
            from_results == Some(true),
            self.project_dir,
            &req.model,
            None,
        )
        .map_err(AppError::new)?;
        let native = selection.native;
        {
            let mut v = self.study.view.lock().unwrap();
            v.engine = if native.is_some() {
                "native"
            } else {
                "netlogo"
            }
            .into();
            // The run page names the engine from `engine` and `engine_note`; the log is for
            // what else there is to say (parallel mode, the GPU).
            v.engine_note = selection.fallback;
        }
        // Parallel mode and the GPU: for parallel mode the mode earlier results were
        // made in, else the project's `[engine]` keys, else the user's settings, else off.
        let fast_results = earlier
            .and_then(|r| r.meta.provenance.as_ref())
            .is_some_and(|p| {
                logos_experiment::native::is_fast_parallel_version(&p.netlogo_version)
            });
        let parallel = if fast_results {
            ParallelSetting::Fast
        } else {
            project
                .and_then(|p| p.engine_parallel().ok().flatten())
                .or(req.parallel)
                .unwrap_or_default()
        };
        // Machine code as someone chose it: the project, then Settings. `None` is the default.
        let jit_chosen = project
            .and_then(|p| p.engine_jit().ok().flatten())
            .or(req.jit);
        // NetLogo's reporter input bug: as earlier results had it, else Settings, else on.
        let netlogo_let_quirk = earlier
            .and_then(|r| r.meta.provenance.as_ref()?.netlogo_let_quirk)
            .or(req.netlogo_let_quirk)
            .unwrap_or(true);
        let native_options = logos_experiment::native::NativeOptions {
            netlogo_let_quirk,
            parallel: match parallel {
                ParallelSetting::Off => None,
                ParallelSetting::Exact => Some(logos_experiment::native::ParallelMode::Exact),
                ParallelSetting::Fast => Some(logos_experiment::native::ParallelMode::Fast),
            },
            gpu: project
                .and_then(|p| p.engine_gpu().ok().flatten())
                .or(req.gpu)
                .unwrap_or(false),
            jit: jit_chosen.unwrap_or_else(logos_experiment::native::jit_default),
            python: crate::settings::python_setting(
                crate::assistant::confirmations().as_deref(),
                Some(self.project_dir),
                req.python.clone(),
            ),
        };
        // Said only for what someone asked for: machine code that is on by default isn't.
        if native.is_none()
            && (native_options.parallel.is_some() || native_options.gpu || jit_chosen == Some(true))
        {
            self.study.view.lock().unwrap().engine_log.push(
                "Parallel mode, GPU diffusion and machine code are for the native engine; these runs are on NetLogo without them."
                    .into(),
            );
        }
        if native.is_none() && !netlogo_let_quirk {
            self.study.view.lock().unwrap().engine_log.push(
                "NetLogo's reporter input bug can only be turned off on the native engine; these runs are on NetLogo, which has it."
                    .into(),
            );
        }
        if native.is_none() && !have_netlogo {
            return Err(AppError::new(
                "This run needs NetLogo, which wasn't found: install NetLogo 7.0.4, or choose its \
                 folder on the start screen.",
            ));
        }
        Ok((native, native_options))
    }

    /// Swept values with no effect: recorded with the results, and their repeats left out when
    /// the settings say so (a design runs its own rows instead). The setup file of the rows
    /// kept, when some are left out.
    fn leave_out_file(&self) -> AppResult<Option<PathBuf>> {
        let (req, out_dir) = (self.req, self.out_dir);
        if req.settings.design.is_active() {
            return Ok(None);
        }
        let model_xml = std::fs::read_to_string(&req.model).map_err(err)?;
        // Read fully: the runs go from the model itself, where NetLogo and the native engine
        // run its pre-experiment and post-run commands.
        let e = find_experiment_full(&model_xml, &req.experiment).map_err(err)?;
        let found = findings(&code_sources(&req.model, &model_xml), &e);
        if found.is_empty() {
            return Ok(None);
        }
        std::fs::create_dir_all(out_dir).map_err(err)?;
        // The file of kept rows carries no pre-experiment or post-run commands, so an
        // experiment with them runs every row.
        let left_out = req.settings.skip_ineffective && !e.has_hooks();
        let record = json!({ "findings": found, "leftOut": left_out, "runCount": e.runs().len() });
        std::fs::write(
            out_dir.join(logos_experiment::effects::RECORD_FILE),
            serde_json::to_string_pretty(&record).map_err(err)?,
        )
        .map_err(err)?;
        if !left_out {
            return Ok(None);
        }
        let (names, rows) = logos_experiment::effects::kept_rows(&e, &found);
        let xml = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<experiments>\n{}\n</experiments>\n",
            logos_experiment::design::experiment_xml_with_rows(&e, &names, &rows)
        );
        let path = out_dir.join("leave-out-setup.xml");
        std::fs::write(&path, xml).map_err(err)?;
        Ok(Some(path))
    }

    /// The setup file of an active design's rows.
    fn design_setup_file(&self) -> AppResult<Option<PathBuf>> {
        let (req, out_dir) = (self.req, self.out_dir);
        if !req.settings.design.is_active() {
            return Ok(None);
        }
        let model_xml = std::fs::read_to_string(&req.model).map_err(err)?;
        let base_exp =
            logos_experiment::behaviorspace::find_experiment(&model_xml, &req.experiment)
                .map_err(err)?;
        let xml = logos_experiment::design::setup_file_xml(&base_exp, &req.settings.design)
            .map_err(AppError::new)?;
        std::fs::create_dir_all(out_dir).map_err(err)?;
        let path = out_dir.join("design-setup.xml");
        std::fs::write(&path, xml).map_err(err)?;
        Ok(Some(path))
    }

    /// Whether measuring changes a run, shown on the run page while it is checked. Not with
    /// language model calls, which the check would make again.
    fn check_measuring(
        &self,
        calls_llm: bool,
        native: Option<&Arc<logos_syntax::Language>>,
        bridge: Option<&Bridge>,
    ) -> MeasuringCheck {
        let study = self.study;
        {
            let mut v = study.view.lock().unwrap();
            v.engine_log
                .push("Checking that measuring doesn't change the run…".into());
        }
        (self.notify)(study);
        let check = if calls_llm {
            MeasuringCheck::skipped(
                "",
                if native.is_some() {
                    "native"
                } else {
                    "netlogo"
                },
                "the model's language model calls would be made again",
            )
        } else {
            measuring_check(
                native,
                bridge,
                &self.req.model,
                &self.req.experiment,
                self.project_dir,
            )
        };
        {
            let mut v = study.view.lock().unwrap();
            v.engine_log.pop();
            v.measuring_sentence = Some(check.sentence());
            v.measuring = Some(check.clone());
        }
        (self.notify)(study);
        check
    }

    /// After the runs: errors of the experiment's own commands, runs a budget left unstarted, a
    /// replay's comparison, and the Parquet file once every run is saved. Returns `finished` or
    /// `stopped`.
    fn finish(
        &self,
        outcome: &logos_experiment::runner::ExperimentOutcome,
        out: StudyOutput,
        llm: Option<&Llm>,
        replay_runs: Option<&[u64]>,
    ) -> AppResult<String> {
        let study = self.study;
        drop(out.table);
        let saved_now = out.results.saved_runs().map_err(err)?;
        let mut extra = Vec::new();
        for (when, e) in [
            ("pre-experiment", &outcome.pre_experiment_error),
            ("post-experiment", &outcome.post_experiment_error),
        ] {
            if let Some(e) = e {
                extra.push(format!(
                    "Error in the {when} commands: {}: {}",
                    e.kind, e.message
                ));
            }
        }
        if let Some(why) = &outcome.stopped_because {
            logos_experiment::llm::write_skipped(self.out_dir, &outcome.not_started, why)
                .map_err(err)?;
            extra.push(format!(
                "Stopped starting runs: {why}. {} run(s) not started; Resume runs them.",
                outcome.not_started.len()
            ));
        }
        // A replay is identical only when every recorded run was replayed.
        let incomplete = replay_runs.and_then(|recorded| {
            let done: Vec<u64> = saved_now.iter().map(|r| r.run_number).collect();
            logos_experiment::llm::incomplete_replay(
                recorded,
                &done,
                outcome.stopped_because.as_deref(),
            )
        });
        if let Some(l) = llm
            && l.mode() == "replay"
        {
            let differing = l.differing.lock().unwrap().clone();
            study.view.lock().unwrap().replay_result = Some(if let Some(why) = &incomplete {
                why.clone()
            } else if differing.is_empty() {
                "identical".into()
            } else {
                format!(
                    "different results in run {}",
                    differing
                        .iter()
                        .map(u64::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            });
        }
        if !extra.is_empty() {
            study.view.lock().unwrap().error = Some(extra.join("\n"));
        }
        if let Some(why) = incomplete {
            return Err(AppError::new(why));
        }
        if replay_runs.is_some() {
            // A replay of the recorded runs: no Parquet of the whole experiment unless all ran.
            if saved_now.len() < outcome.experiment.runs.len() {
                return Ok("finished".into());
            }
        } else if saved_now.len() < outcome.experiment.runs.len() {
            return Ok("stopped".into());
        }
        let parquet = out
            .results
            .write_parquet(&outcome.experiment)
            .map_err(err)?;
        study.view.lock().unwrap().parquet = Some(parquet);
        Ok("finished".into())
    }
}

/// One NetLogo bridge per worker that needs one, each reaching its own language model proxy.
/// A bridge that doesn't start shuts down the ones already started.
fn start_bridges(config: &BridgeConfig, llm: Option<&Llm>, count: usize) -> AppResult<Vec<Bridge>> {
    let mut bridges: Vec<Bridge> = Vec::new();
    for w in 0..count {
        let mut c = config.clone();
        if let Some(l) = llm {
            c.env = l.bridge_env(w, &config.env);
        }
        match Bridge::spawn(&c) {
            Ok(b) => bridges.push(b),
            Err(e) => {
                for b in bridges {
                    let _ = b.shutdown();
                }
                return Err(AppError::new(format!("the bridge didn't start: {e}")));
            }
        }
    }
    Ok(bridges)
}

/// The engine's version label and its identity (bridge, Java and Java vendor) for the
/// provenance: NetLogo's from its bridge's hello, or the native engine's.
fn engine_identity(
    bridges: &[Bridge],
    config: &BridgeConfig,
    native_options: &logos_experiment::native::NativeOptions,
) -> (String, (String, String, String)) {
    match bridges.first() {
        Some(bridge) => {
            let hello = bridge.hello();
            (
                hello
                    .netlogo_version
                    .clone()
                    .unwrap_or_else(|| config.netlogo_version.clone()),
                (
                    hello.bridge_version.clone(),
                    hello.java_version.clone(),
                    hello.java_vendor.clone(),
                ),
            )
        }
        None => (
            logos_experiment::native::version_label(native_options),
            ("native".to_owned(), "none".to_owned(), "none".to_owned()),
        ),
    }
}

/// Why earlier results can't be resumed or replayed: their inputs differ from these.
fn inputs_changed(
    earlier: Option<&ResultsDir>,
    provenance: &Provenance,
    replay: bool,
) -> Option<AppError> {
    let then = earlier.and_then(|r| r.meta.provenance.as_ref())?;
    let changed = then.differences(provenance);
    if changed.is_empty() {
        return None;
    }
    Some(AppError::new(format!(
        "These results were made with different inputs, so they can't be {}: {}.",
        if replay { "replayed" } else { "resumed" },
        changed.join("; ")
    )))
}

/// The run page's rows when the runs start; runs saved earlier (a resumed experiment) are done.
fn run_rows(
    e: &logos_bridge_client::protocol::LoadedExperiment,
    saved: &[logos_bridge_client::protocol::LabRunResult],
) -> Vec<RunRow> {
    e.runs
        .iter()
        .enumerate()
        .map(|(i, settings)| {
            let n = i as u64 + 1;
            let prior = saved.iter().find(|r| r.run_number == n);
            RunRow {
                run: n,
                settings: settings
                    .iter()
                    .map(|s| (s.name.clone(), s.cell.text.clone()))
                    .collect(),
                status: if prior.is_some() {
                    "done".into()
                } else {
                    "waiting".into()
                },
                steps: prior.map_or(0, |r| r.steps),
                seconds: prior.map_or(0.0, |r| r.elapsed_millis / 1000.0),
                worker: None,
                errors: Vec::new(),
                llm_calls: None,
                llm_tokens: None,
                llm_cost: None,
            }
        })
        .collect()
}

/// The record saved with a finished run: when it ran and on which worker, its seeds, its
/// language model calls, the design row it ran, and the provenance.
fn run_record(
    o: &logos_experiment::runner::RunOutcome,
    summary: Option<&(Option<i64>, logos_experiment::provenance::LlmRun)>,
    design: Option<&logos_experiment::design::Design>,
    design_rows: Option<&(Vec<String>, Vec<Vec<f64>>)>,
    provenance: &Provenance,
) -> RunRecord {
    let r = &o.result;
    let ended = chrono::Local::now();
    let started = ended - chrono::Duration::milliseconds(r.elapsed_millis.round() as i64);
    RunRecord {
        run_number: r.run_number,
        started: started.to_rfc3339_opts(chrono::SecondsFormat::Millis, false),
        ended: ended.to_rfc3339_opts(chrono::SecondsFormat::Millis, false),
        worker: o.worker,
        random_seed: r
            .settings
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case("random-seed"))
            .map(|s| s.cell.text.clone()),
        seed: summary.and_then(|(seed, _)| *seed),
        llm: summary.map(|(_, l)| l.clone()),
        design: design.map(|d| {
            let settings = r
                .settings
                .iter()
                .map(|s| (s.name.as_str(), s.cell.text.as_str()));
            let row = design_rows
                .and_then(|(names, table)| {
                    logos_experiment::design::row_of_settings(names, table, settings)
                })
                .unwrap_or_else(|| d.design_row_of(r.run_number, 1, true));
            logos_experiment::provenance::DesignRun {
                method: d.method.as_str().to_owned(),
                row,
            }
        }),
        provenance: provenance.clone(),
    }
}

/// A finished run on the run page: its row's status, steps, time, worker, language model calls
/// and errors, and the counts of done and failed runs.
fn show_run_done(
    v: &mut StudyView,
    o: &logos_experiment::runner::RunOutcome,
    summary: Option<&(Option<i64>, logos_experiment::provenance::LlmRun)>,
    cost: Option<f64>,
) {
    let r = &o.result;
    let halted = r.reason == LabRunEnd::Halted;
    if let Some(row) = v.runs.iter_mut().find(|x| x.run == r.run_number) {
        row.status = if halted {
            "stopped".into()
        } else if r.reason == LabRunEnd::Failed {
            "failed".into()
        } else {
            "done".into()
        };
        row.steps = r.steps;
        row.seconds = r.elapsed_millis / 1000.0;
        row.worker = Some(o.worker);
        if let Some((_, l)) = summary {
            row.llm_calls = Some(l.calls);
            row.llm_tokens = Some(l.input_tokens + l.output_tokens);
            row.llm_cost = cost;
        }
        row.errors = r
            .errors
            .iter()
            .map(|e| format!("{}: {}", e.kind, e.message.lines().next().unwrap_or("")))
            .collect();
    }
    if !halted {
        v.done += 1;
        if r.reason == LabRunEnd::Failed || !r.errors.is_empty() {
            v.failed += 1;
        }
    }
}

/// Shows each run's steps from `experiment.progress` until `finished` is set.
fn watch_progress(
    bridge: &Bridge,
    study: &Study,
    finished: &AtomicBool,
    notify: &(dyn Fn(&Study) + Sync),
) {
    let mut last_notify = std::time::Instant::now();
    let mut killed = false;
    while !finished.load(Ordering::SeqCst) {
        if !killed && study.kill.load(Ordering::SeqCst) {
            killed = true;
            bridge.kill();
        }
        let Some(n) = bridge.next_notification(std::time::Duration::from_millis(200)) else {
            continue;
        };
        if n.method != "experiment.progress" {
            continue;
        }
        let Ok(p) = serde_json::from_value::<logos_protocol::ExperimentProgress>(n.params) else {
            continue;
        };
        {
            let mut v = study.view.lock().unwrap();
            if let Some(row) = v.runs.iter_mut().find(|r| r.run == p.run_number)
                && (row.status == "running" || row.status == "waiting")
            {
                row.status = "running".into();
                row.steps = p.steps;
                row.seconds = p.elapsed_millis / 1000.0;
            }
        }
        if last_notify.elapsed() >= std::time::Duration::from_millis(250) {
            last_notify = std::time::Instant::now();
            notify(study);
        }
    }
}

// ------------------------------------------------------------------------------- results

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PastRun {
    pub dir: PathBuf,
    pub experiment: String,
    pub created: String,
    pub run_count: u64,
    pub saved: usize,
    pub complete: bool,
}

/// Results folders under the project's `results/` folder, newest first.
pub fn past(model: &Path) -> Vec<PastRun> {
    let Some(dir) = model.parent().map(|d| d.join("results")) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<PastRun> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let r = ResultsDir::open(&e.path()).ok()?;
            let saved = r.saved_runs().map(|s| s.len()).unwrap_or(0);
            Some(PastRun {
                dir: e.path(),
                experiment: r.meta.experiment.clone(),
                created: r.meta.created.clone(),
                run_count: r.meta.run_count,
                saved,
                complete: saved as u64 >= r.meta.run_count
                    && e.path()
                        .join(logos_experiment::results::PARQUET_FILE)
                        .is_file(),
            })
        })
        .collect();
    out.sort_by(|a, b| b.created.cmp(&a.created));
    out
}

/// The rows the run page's chart gets in all, over every run.
const CHART_ROWS: usize = 20_000;

/// A results folder's table: column names and up to `limit` rows, values as text, and the
/// runs with their settings and records. For the chart, every run's rows: each run's last row
/// (`finals`), and each run's rows thinned to an even spread of steps when the runs together
/// have more than [`CHART_ROWS`] (`chartRows`, with `chartPerRun` the most kept of a run then).
pub fn read_results(dir: &Path, limit: usize) -> AppResult<Json> {
    let r = ResultsDir::open(dir).map_err(err)?;
    let parquet = dir.join(logos_experiment::results::PARQUET_FILE);
    // While the runs go on there is no Parquet file yet: the finished runs' rows instead.
    let table = if parquet.is_file() {
        let rb = logos_experiment::parquet::read_parquet(&parquet).map_err(err)?;
        Some((rb.columns, rb.rows))
    } else {
        finished_rows(&r)
    };
    let (columns, rows, total, finals, chart, per_run) = if let Some((columns, all_rows)) = table {
        let total = all_rows.len();
        let to_json = |row: &Vec<Option<logos_bridge_client::protocol::NlValue>>| -> Vec<Json> {
            row.iter()
                .map(|v| match v {
                    None => Json::Null,
                    Some(logos_bridge_client::protocol::NlValue::Number(n)) => json!(n),
                    Some(v) => Json::String(crate::values::display(v, None)),
                })
                .collect()
        };
        let rows: Vec<Vec<Json>> = all_rows.iter().take(limit).map(to_json).collect();
        // Each run's rows in step order, from every row, which the first `limit` rows may not
        // reach.
        let col = |name: &str| columns.iter().position(|c| c == name);
        let number =
            |row: &[Option<logos_bridge_client::protocol::NlValue>], i: usize| match row.get(i) {
                Some(Some(logos_bridge_client::protocol::NlValue::Number(n))) => Some(*n),
                _ => None,
            };
        let mut by_run: std::collections::BTreeMap<i64, Vec<(f64, usize)>> = Default::default();
        if let (Some(run), Some(step)) = (col("[run number]"), col("[step]")) {
            for (i, row) in all_rows.iter().enumerate() {
                if let (Some(r), Some(s)) = (number(row, run), number(row, step)) {
                    by_run.entry(r as i64).or_default().push((s, i));
                }
            }
        }
        for rows in by_run.values_mut() {
            rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        let finals: Vec<Vec<Json>> = by_run
            .values()
            .filter_map(|rows| rows.last().map(|(_, i)| to_json(&all_rows[*i])))
            .collect();
        let keep = (CHART_ROWS / by_run.len().max(1)).max(30);
        let per_run = by_run
            .values()
            .any(|rows| rows.len() > keep)
            .then_some(keep);
        let chart: Vec<Vec<Json>> = by_run
            .values()
            .flat_map(|rows| thin(rows.len(), keep).map(|k| to_json(&all_rows[rows[k].1])))
            .collect();
        (columns, rows, total, finals, chart, per_run)
    } else {
        (Vec::new(), Vec::new(), 0, Vec::new(), Vec::new(), None)
    };
    let runs: Vec<Json> = r
        .saved()
        .map_err(err)?
        .into_iter()
        .map(|s| {
            json!({
                "run": s.result.run_number,
                "steps": s.result.steps,
                "seconds": s.result.elapsed_millis / 1000.0,
                "reason": format!("{:?}", s.result.reason),
                "settings": s.result.settings.iter().map(|x| (x.name.clone(), x.cell.text.clone())).collect::<Vec<_>>(),
                "errors": s.result.errors.iter().map(|e| format!("{}: {}", e.kind, e.message)).collect::<Vec<_>>(),
                "record": s.record,
            })
        })
        .collect();
    let input_checks = input_checks(&r.meta, &columns, &chart);
    let agreement = llm_agreement(dir, &runs);
    Ok(json!({
        "meta": r.meta,
        // No Parquet file yet: the rows are the finished runs'.
        "partial": !parquet.is_file(),
        "columns": columns,
        "rows": rows,
        "totalRows": total,
        "finals": finals,
        "chartRows": chart,
        "chartPerRun": per_run,
        "runs": runs,
        "measuringSentence": r.meta.measuring.as_ref().map(|m| m.sentence()),
        "inputChecks": input_checks,
        "llmAgreement": agreement,
    }))
}

/// A results table: column names and, per row, each column's value (`None` for null).
type ResultsTable = (
    Vec<String>,
    Vec<Vec<Option<logos_bridge_client::protocol::NlValue>>>,
);

/// The finished runs' rows, in the Parquet file's columns (`[run number]`, the variables,
/// `[step]`, the metrics), for results whose runs are still going on. `None` when no run has
/// finished.
fn finished_rows(r: &ResultsDir) -> Option<ResultsTable> {
    use logos_bridge_client::protocol::NlValue;
    let mut runs = r.saved_runs().ok()?;
    if runs.is_empty() {
        return None;
    }
    runs.sort_by_key(|x| x.run_number);
    let cell = |c: &logos_bridge_client::protocol::Cell| match &c.value {
        Ok(v) => Some(v.clone()),
        Err(_) => Some(NlValue::String(c.text.clone())),
    };
    let mut columns = vec!["[run number]".to_owned()];
    columns.extend(r.meta.variables.iter().cloned());
    columns.push("[step]".to_owned());
    columns.extend(r.meta.metrics.iter().cloned());
    let mut rows = Vec::new();
    for run in &runs {
        let settings: Vec<Option<NlValue>> = r
            .meta
            .variables
            .iter()
            .map(|name| {
                run.settings
                    .iter()
                    .find(|s| s.name.eq_ignore_ascii_case(name))
                    .and_then(|s| cell(&s.cell))
            })
            .collect();
        for m in &run.measurements {
            let mut row = vec![Some(NlValue::Number(run.run_number as f64))];
            row.extend(settings.iter().cloned());
            row.push(Some(NlValue::Number(m.step as f64)));
            row.extend(m.values.iter().map(cell));
            rows.push(row);
        }
    }
    Some((columns, rows))
}

/// How often the language model agents' decisions agreed with a baseline
/// for the run record: the experiment's lines and each run's, when the notebook
/// analysis has measured it.
fn llm_agreement(dir: &Path, runs: &[Json]) -> Option<Json> {
    let a = logos_llm::agreement::Agreement::read(dir)?;
    let by_run: serde_json::Map<String, Json> = runs
        .iter()
        .filter_map(|r| r["run"].as_u64())
        .map(|run| (run.to_string(), json!(a.lines(Some(run)))))
        .collect();
    Some(json!({
        "agentType": a.agent_type,
        "decisions": a.decisions,
        "lines": a.lines(None),
        "byRun": by_run,
    }))
}

/// The data check of each input file the runs read, for those with
/// something to say: its flags, kept to the ones whose period overlaps the runs when the
/// results record the file's time column (a `year` metric, say), and whether the file has
/// changed since the runs.
fn input_checks(
    meta: &logos_experiment::results::RunMeta,
    columns: &[String],
    rows: &[Vec<Json>],
) -> Vec<Json> {
    let Some(p) = &meta.provenance else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for f in p.files.iter().filter(|f| f.role == "input") {
        let Ok(preview) = crate::workspace::data::preview(&meta.model, &f.path) else {
            continue;
        };
        let Some(audit) = preview.audit.filter(|a| !a.flags.is_empty()) else {
            continue;
        };
        let changed = f.sha256.as_deref().is_some_and(|h| {
            logos_experiment::provenance::hash_file(&meta.project.join(&f.path))
                .is_ok_and(|now| now != h)
        });
        // The runs' range of the file's time column, when the results record it.
        let range = audit.time_column.as_ref().and_then(|tc| {
            let i = columns.iter().position(|c| c == tc)?;
            let v: Vec<f64> = rows.iter().filter_map(|r| r.get(i)?.as_f64()).collect();
            let lo = v.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            (lo <= hi).then_some((lo, hi))
        });
        let flags: Vec<&logos_project::audit::AuditFlag> = audit
            .flags
            .iter()
            .filter(|fl| match (range, &fl.period) {
                (Some((lo, hi)), Some((a, b))) => match (a.parse::<f64>(), b.parse::<f64>()) {
                    (Ok(a), Ok(b)) => a <= hi && b >= lo,
                    _ => true,
                },
                _ => true,
            })
            .collect();
        if flags.is_empty() {
            continue;
        }
        out.push(json!({
            "path": f.path,
            "changed": changed,
            "timeColumn": audit.time_column,
            "columns": audit.columns,
            "overlap": range,
            "flags": flags,
            "moreConstant": audit.more_constant,
        }));
    }
    out
}

/// At most `keep` of `n` places, evenly spread, the first and the last among them.
fn thin(n: usize, keep: usize) -> impl Iterator<Item = usize> {
    let take = n.min(keep.max(2));
    let mut last = None;
    (0..take).filter_map(move |j| {
        let k = if take <= 1 {
            0
        } else {
            (j * (n - 1) + (take - 1) / 2) / (take - 1)
        };
        (last != Some(k)).then(|| {
            last = Some(k);
            k
        })
    })
}

#[cfg(test)]
mod tests;
