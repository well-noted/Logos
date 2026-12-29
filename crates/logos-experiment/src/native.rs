//! Running a BehaviorSpace experiment on the native engine.
//!
//! The same schedule as [`crate::runner`]: runs go to workers as they become free, runs the
//! caller already has are skipped, no new runs start after a cancel or a refusal from the
//! hooks, and the pre-experiment commands run in the first worker before any run and the
//! post-experiment commands after the last. A run's outcome is a [`LabRunResult`] and the
//! experiment a [`LoadedExperiment`], so the hooks, the results folder and the table are the
//! ones the bridge's runs use and the columns, the step each row is measured at and the text
//! of each cell are the same.
//!
//! How a run goes: the variables are set, then setup runs; the stop condition is checked before
//! the first step and after every step, and the run ends when it reports true, when the time
//! limit is reached, or when `go` runs `stop` (that step is not counted and not measured).
//! With "measure runs at every step" the metrics are measured after setup and after
//! each step; with a metrics condition, whenever it reports true at those times; otherwise
//! once, when the run ends. Checked against NetLogo 7.0.4 on six experiments of the Fire model
//! (every step, at the end, a metrics condition, the stop condition, a time limit and `go`
//! stopping itself): the tables are identical (`tests/native.rs`, `fire_experiments_match_netlogo`).
//! Metrics, the stop condition and the metrics condition run on a clone of the main random
//! number generator, so measuring never changes a run. A workspace is reused for many
//! runs, so a model whose setup doesn't clear the world carries state from one run to the
//! next.
//!
//! A model that uses a primitive the native engine lacks can't run here: the runner
//! says which, so the caller can run it on NetLogo.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Barrier, Mutex};
use std::time::Instant;

use logos_bridge_client::protocol::{
    Cell, LabError, LabRunEnd, LabRunResult, LoadedExperiment, Measurement, NlValue, Setting,
    WorldDimensions,
};
use logos_engine_native::dump::{dump, number};
use logos_engine_native::{Interface, Model, Parallel, Topology, Value};
pub use logos_engine_native::{ParallelMode, PythonSetting};
use logos_nlogox::Nlogox;
use logos_syntax::Language;

use crate::behaviorspace::{Experiment, ExperimentError, RunSettings, find_experiment_full};
use crate::runner::{
    ExperimentOutcome, ExperimentSource, RunHooks, RunOptions, RunOutcome, RunnerError,
};

/// Why the native engine can't run something.
#[derive(Debug, thiserror::Error)]
pub enum NativeError {
    #[error(transparent)]
    Experiment(#[from] ExperimentError),
    #[error("cannot read {path}: {why}")]
    Read { path: String, why: String },
    #[error("{0}")]
    Model(String),
    /// Primitives the model uses that the engine doesn't have.
    #[error("the native engine doesn't support {} yet", .0.join(", "))]
    Unsupported(Vec<String>),
    #[error("no primitive table: {0}")]
    NoPrimitiveTable(String),
    /// Some sub-experiment leaves a variable unset, which NetLogo gives no value in its runs.
    #[error(
        "experiment `{experiment}` doesn't set {variable} in every sub-experiment. NetLogo \
         leaves it with no value in the others, which the native engine can't do: run it on \
         NetLogo (--engine netlogo)"
    )]
    UnsetVariable {
        experiment: String,
        variable: String,
    },
}

impl From<NativeError> for RunnerError {
    fn from(e: NativeError) -> RunnerError {
        match e {
            NativeError::UnsetVariable { .. } => RunnerError::NativeEngine(e.to_string()),
            _ => RunnerError::Compile(e.to_string()),
        }
    }
}

// ---------------------------------------------------------------------------- opening a model

/// Where the native engine's primitive table comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrimitiveTable {
    /// A file: the one `LOGOS_PRIMITIVES` names, or NetLogo's table saved by the conformance
    /// recorder.
    File(PathBuf),
    /// Logos's own table, written from the NetLogo Dictionary.
    BuiltIn,
}

impl PrimitiveTable {
    /// The language the table gives.
    pub fn language(&self) -> Result<Arc<Language>, NativeError> {
        match self {
            PrimitiveTable::File(path) => language_from_file(path),
            PrimitiveTable::BuiltIn => Ok(logos_syntax::builtin::language()),
        }
    }
}

/// The primitive table for a project in `start`: the file `LOGOS_PRIMITIVES` names; else
/// NetLogo's table saved by the conformance recorder, in `start` or a folder above it;
/// else Logos's own, so the native engine needs no NetLogo.
pub fn find_primitive_table(start: &Path) -> PrimitiveTable {
    if let Some(path) = std::env::var_os("LOGOS_PRIMITIVES") {
        return PrimitiveTable::File(path.into());
    }
    start
        .ancestors()
        .map(|d| d.join("corpus/reference/conformance/primitives.json"))
        .find(|p| p.is_file())
        .map_or(PrimitiveTable::BuiltIn, PrimitiveTable::File)
}

/// Reads the primitive table from a file: a `primitives` dump from the recorder, or the
/// bridge's `engine.primitives` result alone.
pub fn language_from_file(path: &Path) -> Result<Arc<Language>, NativeError> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        NativeError::NoPrimitiveTable(format!("cannot read {}: {e}", path.display()))
    })?;
    let json: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| NativeError::NoPrimitiveTable(e.to_string()))?;
    let table = json
        .get("primitives")
        .filter(|p| p.is_object())
        .unwrap_or(&json);
    let table: logos_bridge_client::protocol::PrimitivesResult =
        serde_json::from_value(table.clone())
            .map_err(|e| NativeError::NoPrimitiveTable(e.to_string()))?;
    language_from_table(&table)
}

/// The language from a primitive table NetLogo gave (`engine.primitives`).
pub fn language_from_table(
    table: &logos_bridge_client::protocol::PrimitivesResult,
) -> Result<Arc<Language>, NativeError> {
    Language::from_table(&logos_syntax::builtin::with_extensions(table.clone()))
        .map(Arc::new)
        .map_err(NativeError::NoPrimitiveTable)
}

/// The interface's globals and plots ([`logos_interface::interface`]).
pub fn interface(model: &Nlogox) -> Result<Interface, NativeError> {
    logos_interface::interface(model).map_err(NativeError::Model)
}

/// The world the model's view shows ([`logos_interface::topology`]).
pub fn topology(model: &Nlogox) -> Result<Topology, NativeError> {
    logos_interface::topology(model).map_err(NativeError::Model)
}

fn read_file(path: &Path) -> Result<String, NativeError> {
    std::fs::read_to_string(path).map_err(|e| NativeError::Read {
        path: path.display().to_string(),
        why: e.to_string(),
    })
}

/// The model's code, then each file its `__includes` names, read from the model's folder,
/// then the procedures its System Dynamics diagram adds ([`crate::sdm`]): the sources
/// `Model::new` takes.
pub fn read_sources(file: &Path, nlogox: &Nlogox) -> Result<Vec<String>, NativeError> {
    let code = nlogox
        .code()
        .map_err(|e| NativeError::Model(e.to_string()))?;
    let mut sources = vec![code.clone()];
    for include in logos_syntax::structure_of([code.as_str()]).includes {
        sources.push(read_file(
            &file.parent().unwrap_or(Path::new(".")).join(include),
        )?);
    }
    sources.extend(crate::sdm::source(nlogox));
    Ok(sources)
}

/// A model built from its file before `startup` runs: its code and included files, the
/// interface's values and the view's world, with the model's folder as the one file names are
/// found in, as NetLogo does. It is built even when it uses primitives the engine lacks: those
/// fail when they run, and `Model::unsupported` lists them. The generator starts from `seed`.
pub fn build_model(language: &Arc<Language>, file: &Path, seed: u32) -> Result<Model, NativeError> {
    let nlogox = Nlogox::parse(read_file(file)?).map_err(|e| NativeError::Model(e.to_string()))?;
    let sources = read_sources(file, &nlogox)?;
    let sources: Vec<&str> = sources.iter().map(String::as_str).collect();
    let mut model = Model::new(
        language.clone(),
        &sources,
        &interface(&nlogox)?,
        topology(&nlogox)?,
        seed,
    )
    .map_err(|e| NativeError::Model(e.to_string()))?;
    model.set_directory(file.parent().unwrap_or(Path::new(".")));
    model.world_mut().set_patch_size(patch_size(&nlogox));
    model.set_shapes(turtle_shape_names(&nlogox));
    model.set_link_shapes(link_shape_names(&nlogox));
    model.set_resources(nlogox.resources().unwrap_or_default());
    model.set_model_opener(Some(child_model_opener(language.clone())));
    // A HubNet activity's clients get the file's client interface, and the primitives that
    // send to a client widget check its tag against it, as in the app's workspace.
    let activity = file
        .file_stem()
        .map_or_else(|| "Untitled".into(), |s| s.to_string_lossy().into_owned());
    model.set_hubnet_interface(
        logos_hubnet::Interface::of(&nlogox, &activity),
        view_font_size(&nlogox),
    );
    Ok(model)
}

/// How the `ls` extension's `ls:create-models` opens a child model: as [`build_model`], with
/// the same primitive table; a file it can't read is missing, and a model whose code doesn't
/// compile gives the compiler's message, as NetLogo's LevelSpace reports them.
pub fn child_model_opener(language: Arc<Language>) -> logos_engine_native::ModelOpener {
    use logos_engine_native::{ChildError, ModelError, compile::CompileError};
    Arc::new(move |file: &Path| {
        let text = std::fs::read_to_string(file).map_err(|_| ChildError::Missing)?;
        let nlogox = Nlogox::parse(text).map_err(|e| ChildError::Model(e.to_string()))?;
        let sources = read_sources(file, &nlogox).map_err(|e| ChildError::Model(e.to_string()))?;
        let sources: Vec<&str> = sources.iter().map(String::as_str).collect();
        let interface = interface(&nlogox).map_err(|e| ChildError::Model(e.to_string()))?;
        let topology = topology(&nlogox).map_err(|e| ChildError::Model(e.to_string()))?;
        let mut model = Model::new(language.clone(), &sources, &interface, topology, 0).map_err(
            |e| match e {
                ModelError::Compile(CompileError::Syntax(errors)) if !errors.is_empty() => {
                    ChildError::Model(errors[0].message.clone())
                }
                other => ChildError::Model(other.to_string()),
            },
        )?;
        model.set_directory(file.parent().unwrap_or(Path::new(".")));
        model.world_mut().set_patch_size(patch_size(&nlogox));
        model.set_shapes(turtle_shape_names(&nlogox));
        model.set_link_shapes(link_shape_names(&nlogox));
        model.set_resources(nlogox.resources().unwrap_or_default());
        Ok(model)
    })
}

use logos_interface::view_font_size;
pub use logos_interface::{link_shape_names, patch_size, turtle_shape_names};

/// A model as NetLogo opens it: [`runnable_model`], then `startup` if it has one.
pub fn open_model(language: &Arc<Language>, file: &Path, seed: u32) -> Result<Model, NativeError> {
    let mut model = runnable_model(language, file, seed)?;
    run_startup(&mut model)?;
    Ok(model)
}

/// Runs the model's `startup`, if it has one.
pub fn run_startup(model: &mut Model) -> Result<(), NativeError> {
    if model.program().procedure("startup").is_some() {
        model
            .run("startup")
            .map_err(|e| NativeError::Model(e.to_string()))?;
    }
    Ok(())
}

/// A model as headless BehaviorSpace opens it for an experiment: [`build_model`], refused when
/// it uses primitives the engine lacks. Its `startup` doesn't run (NetLogo 7.0.4, measured:
/// `tests/startup.rs`).
pub fn runnable_model(
    language: &Arc<Language>,
    file: &Path,
    seed: u32,
) -> Result<Model, NativeError> {
    let model = build_model(language, file, seed)?;
    let missing: BTreeSet<String> = model
        .unsupported()
        .iter()
        .map(|u| u.name.to_ascii_lowercase())
        .collect();
    if !missing.is_empty() {
        return Err(NativeError::Unsupported(missing.into_iter().collect()));
    }
    Ok(model)
}

/// The primitives a model's code uses that the native engine lacks; empty when it can run
/// there.
pub fn unsupported_primitives(
    language: &Arc<Language>,
    file: &Path,
) -> Result<Vec<String>, NativeError> {
    match runnable_model(language, file, 0) {
        Ok(_) => Ok(Vec::new()),
        Err(NativeError::Unsupported(names)) => Ok(names),
        Err(e) => Err(e),
    }
}

/// A seed for a generator when no one asked for one, from the clock, as an unseeded NetLogo
/// session's is.
pub fn time_seed() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u32)
        .unwrap_or(1)
}

// ------------------------------------------------------------------------------ loading

/// Reads an experiment as BehaviorSpace does and lists its runs, without running anything.
pub fn load_experiment(
    source: &ExperimentSource,
) -> Result<(LoadedExperiment, Experiment), NativeError> {
    let path = source.file.as_ref().unwrap_or(&source.model);
    let xml = std::fs::read_to_string(path).map_err(|e| NativeError::Read {
        path: path.display().to_string(),
        why: e.to_string(),
    })?;
    let experiment = find_experiment_full(&xml, &source.name)?;
    let nlogox =
        Nlogox::parse(
            std::fs::read_to_string(&source.model).map_err(|e| NativeError::Read {
                path: source.model.display().to_string(),
                why: e.to_string(),
            })?,
        )
        .map_err(|e| NativeError::Model(e.to_string()))?;
    let (min_x, max_x, min_y, max_y, _, _) =
        logos_interface::open::view(&nlogox).map_err(NativeError::Model)?;
    // World settings (`min-pxcor` and the like) change the world a run opens; the native
    // engine fixes it when the model opens.
    for v in &experiment.variables {
        if is_world_setting(&v.name) {
            return Err(NativeError::Model(format!(
                "experiment {} sets {}, which the native engine doesn't change between runs yet",
                experiment.name, v.name
            )));
        }
    }
    // NetLogo's runs hold no value at all for a variable only other sub-experiments set,
    // and the engine has no such value: whatever it left there would give different numbers.
    let only_some_set = &experiment.variables[experiment.constants..];
    if let Some(v) = only_some_set.iter().find(|v| {
        experiment
            .sub_experiments
            .iter()
            .any(|sub| sub.iter().all(|s| s.name != v.name))
    }) {
        return Err(NativeError::UnsetVariable {
            experiment: experiment.name.clone(),
            variable: v.name.clone(),
        });
    }
    let runs = experiment
        .runs()
        .iter()
        .map(|r| {
            r.values
                .iter()
                .map(|(name, literal)| Setting {
                    name: name.clone(),
                    cell: literal_cell(literal),
                })
                .collect()
        })
        .collect();
    let loaded = LoadedExperiment {
        id: 1,
        name: experiment.name.clone(),
        repetitions: experiment.repetitions,
        sequential_run_order: experiment.sequential_run_order,
        run_metrics_every_step: experiment.run_metrics_every_step,
        run_metrics_condition: experiment.run_metrics_condition.clone(),
        time_limit: experiment.time_limit,
        exit_condition: experiment.exit_condition.clone(),
        pre_experiment: experiment.pre_experiment.clone(),
        setup: experiment.setup.clone(),
        go: experiment.go.clone(),
        post_run: experiment.post_run.clone(),
        post_experiment: experiment.post_experiment.clone(),
        metrics: experiment
            .metrics
            .iter()
            .filter(|m| !m.trim_start().starts_with(';'))
            .cloned()
            .collect(),
        variables: experiment
            .variables
            .iter()
            .map(|v| v.name.clone())
            .collect(),
        runs,
        world_dimensions: WorldDimensions {
            min_pxcor: min_x.into(),
            max_pxcor: max_x.into(),
            min_pycor: min_y.into(),
            max_pycor: max_y.into(),
        },
    };
    Ok((loaded, experiment))
}

fn is_world_setting(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "min-pxcor" | "max-pxcor" | "min-pycor" | "max-pycor" | "world-width" | "world-height"
    )
}

/// A setting's value from the NetLogo literal the experiment gives it.
fn literal_cell(literal: &str) -> Cell {
    let t = literal.trim();
    if let Ok(n) = t.parse::<f64>() {
        return Cell {
            value: Ok(NlValue::Number(n)),
            text: number(n),
        };
    }
    match t {
        "true" | "false" => Cell {
            value: Ok(NlValue::Boolean(t == "true")),
            text: t.to_owned(),
        },
        _ => match t.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            Some(s) => Cell {
                value: Ok(NlValue::String(s.to_owned())),
                text: s.to_owned(),
            },
            None => Cell {
                value: Ok(NlValue::Other(t.to_owned())),
                text: t.to_owned(),
            },
        },
    }
}

// ------------------------------------------------------------------------------ one run

fn lab_error(e: &logos_engine_native::ModelError) -> LabError {
    LabError {
        kind: "RuntimePrimitiveException".into(),
        message: e.to_string(),
    }
}

fn is_unsupported(e: &logos_engine_native::ModelError) -> bool {
    // "... is not supported by the native engine yet", or the same with what a device
    // extension needs.
    e.to_string()
        .contains("is not supported by the native engine")
}

/// Whether an error from a run on the native engine is one NetLogo would not give: the engine
/// lacks what the model reached (a primitive, an extension's value or file format, a view
/// outside the app). Every such error names the native engine; the app then offers to reopen
/// the model on NetLogo, and `logos run` says how to rerun it there.
pub fn is_native_gap(message: &str) -> bool {
    message.to_ascii_lowercase().contains("native engine")
}

pub use logos_interface::observe;

fn to_nl(world: &logos_engine_native::World, v: &Value) -> NlValue {
    match v {
        Value::Number(n) => NlValue::Number(*n),
        Value::Boolean(b) => NlValue::Boolean(*b),
        Value::String(s) => NlValue::String(s.to_string()),
        Value::List(items) => NlValue::List(items.iter().map(|i| to_nl(world, i)).collect()),
        Value::Nobody => NlValue::Nobody,
        other => NlValue::Other(dump(world, other, false)),
    }
}

fn measure(model: &mut Model, metrics: &[String]) -> Vec<Cell> {
    metrics
        .iter()
        .map(|m| match observe(model, m) {
            Ok(v) => Cell {
                text: dump(model.world(), &v, false),
                value: Ok(to_nl(model.world(), &v)),
            },
            Err(e) => Cell {
                text: "<RuntimePrimitiveException>".into(),
                value: Err(lab_error(&e)),
            },
        })
        .collect()
}

/// A condition's answer: true, false, or an error that abandons the run, as BehaviorSpace's
/// does for a reporter that reports something else.
fn condition(model: &mut Model, reporter: &str, what: &str) -> Result<bool, LabError> {
    match observe(model, reporter) {
        Ok(Value::Boolean(b)) => Ok(b),
        Ok(other) => Err(LabError {
            kind: "ExperimentError".into(),
            message: format!(
                "the {what} must report true or false, not {}",
                dump(model.world(), &other, true)
            ),
        }),
        Err(e) => Err(lab_error(&e)),
    }
}

/// How often a run in progress reports its steps.
const PROGRESS_EVERY: std::time::Duration = std::time::Duration::from_millis(250);

/// One run of the experiment in `model`. `on_progress` hears the steps made and the
/// milliseconds since the start: after the first step, then every [`PROGRESS_EVERY`] at most.
fn run_once(
    model: &mut Model,
    e: &LoadedExperiment,
    settings: &RunSettings,
    seed: Option<i64>,
    stop_asked: &dyn Fn() -> bool,
    on_progress: &dyn Fn(u64, f64),
) -> LabRunResult {
    let started = Instant::now();
    let mut reported = started;
    let mut errors = Vec::new();
    let mut measurements: Vec<Measurement> = Vec::new();
    let mut steps = 0u64;
    let cells: Vec<Setting> = settings
        .values
        .iter()
        .map(|(name, literal)| Setting {
            name: name.clone(),
            cell: literal_cell(literal),
        })
        .collect();
    let finish = |reason, steps, measurements, errors: Vec<LabError>| LabRunResult {
        run_number: settings.run_number,
        settings: cells.clone(),
        reason,
        steps,
        measurements,
        errors,
        elapsed_millis: started.elapsed().as_secs_f64() * 1000.0,
        raw: serde_json::Value::Null,
    };
    let fail = |why: LabError, errors: Vec<LabError>| {
        let mut errors = errors;
        errors.push(why);
        finish(LabRunEnd::Failed, 0, Vec::new(), errors)
    };

    // What `behaviorspace-run-number` and `behaviorspace-experiment-name` report.
    model.set_behaviorspace(Some((settings.run_number, e.name.clone())));
    if let Some(seed) = seed
        && let Err(err) = model.run(&format!("random-seed {seed}"))
    {
        return fail(lab_error(&err), errors);
    }
    // The run's variables, the experiment's own `random-seed` among them.
    for (name, literal) in &settings.values {
        let command = if name.eq_ignore_ascii_case("random-seed") {
            format!("random-seed {literal}")
        } else {
            // BehaviorSpace abandons a run whose variable the model doesn't have.
            if model.world().global_index(name).is_none() {
                let missing = LabError {
                    kind: "FailedException".into(),
                    message: format!("Global variable does not exist:\n{name}"),
                };
                return fail(missing, errors);
            }
            format!("set {name} {literal}")
        };
        if let Err(err) = model.run(&command) {
            return fail(lab_error(&err), errors);
        }
    }

    let every = e.run_metrics_every_step;
    let conditional = !e.run_metrics_condition.trim().is_empty();
    let has_exit = !e.exit_condition.trim().is_empty();

    // Setup, then the measurement at step 0 and the first check of the stop condition. A runtime
    // error in setup is listed and the run goes on, as in NetLogo.
    if !e.setup.trim().is_empty()
        && let Err(err) = model.run(&e.setup)
    {
        if is_unsupported(&err) {
            return fail(lab_error(&err), errors);
        }
        errors.push(lab_error(&err));
    }
    // A metric that fails is `<RuntimePrimitiveException>` in its cell and is listed in the
    // run's errors, each time it fails.
    let measure_now = |model: &mut Model,
                       steps: u64,
                       measurements: &mut Vec<Measurement>,
                       errors: &mut Vec<LabError>| {
        let values = measure(model, &e.metrics);
        errors.extend(
            values
                .iter()
                .filter_map(|c| c.value.as_ref().err().cloned()),
        );
        measurements.push(Measurement {
            step: steps,
            values,
        });
    };
    let when_to_measure = |model: &mut Model| -> Result<bool, LabError> {
        if every {
            Ok(true)
        } else if conditional {
            condition(model, &e.run_metrics_condition, "metrics condition")
        } else {
            Ok(false)
        }
    };
    match when_to_measure(model) {
        Ok(true) => measure_now(model, steps, &mut measurements, &mut errors),
        Ok(false) => {}
        Err(err) => return fail(err, errors),
    }
    loop {
        if stop_asked() {
            return finish(LabRunEnd::Halted, steps, measurements, errors);
        }
        if has_exit {
            match condition(model, &e.exit_condition, "stop condition") {
                Ok(true) => break,
                Ok(false) => {}
                Err(err) => return fail(err, errors),
            }
        }
        if e.time_limit > 0 && steps >= e.time_limit {
            break;
        }
        let stopped = match model.run(&e.go) {
            Ok(stopped) => stopped,
            Err(err) if is_unsupported(&err) => return fail(lab_error(&err), errors),
            Err(err) => {
                // A runtime error in go is listed and the run goes on, as in NetLogo.
                errors.push(lab_error(&err));
                false
            }
        };
        // The step whose `go` ran `stop` is neither counted nor measured, as in NetLogo.
        if stopped {
            break;
        }
        steps += 1;
        if steps == 1 || reported.elapsed() >= PROGRESS_EVERY {
            reported = Instant::now();
            on_progress(steps, started.elapsed().as_secs_f64() * 1000.0);
        }
        match when_to_measure(model) {
            Ok(true) => measure_now(model, steps, &mut measurements, &mut errors),
            Ok(false) => {}
            Err(err) => return fail(err, errors),
        }
    }
    // Unless every step was measured, the metrics are measured when the run ends, at the step
    // it ended on, if a metrics condition has not just measured them there.
    if !every && measurements.last().map(|m| m.step) != Some(steps) {
        measure_now(model, steps, &mut measurements, &mut errors);
    }
    if !e.post_run.trim().is_empty()
        && let Err(err) = model.run(&e.post_run)
    {
        errors.push(lab_error(&err));
    }
    finish(LabRunEnd::Completed, steps, measurements, errors)
}

// ----------------------------------------------------------------------------- JSON form

fn value_json(v: &NlValue) -> serde_json::Value {
    use serde_json::{Value as Json, json};
    match v {
        NlValue::Number(n) => serde_json::Number::from_f64(*n)
            .map(Json::Number)
            .unwrap_or_else(|| json!({ "display": number(*n) })),
        NlValue::Boolean(b) => Json::Bool(*b),
        NlValue::String(s) => Json::String(s.clone()),
        NlValue::List(items) => Json::Array(items.iter().map(value_json).collect()),
        NlValue::Nobody => json!({ "nobody": true }),
        NlValue::Other(text) => json!({ "display": text }),
        // The runner makes no other kinds.
        other => json!({ "display": format!("{other:?}") }),
    }
}

fn cell_json(cell: &Cell) -> serde_json::Value {
    use serde_json::json;
    match &cell.value {
        Ok(v) => json!({ "value": value_json(v), "text": cell.text }),
        Err(e) => json!({ "error": { "type": e.kind, "message": e.message }, "text": cell.text }),
    }
}

/// A run's result in the bridge's JSON (PROTOCOL.md 5.4), which the results folder keeps and
/// [`LabRunResult::from_json`] reads back when a run is resumed.
fn result_json(r: &LabRunResult) -> serde_json::Value {
    use serde_json::{Map, Value as Json, json};
    let reason = match r.reason {
        LabRunEnd::Completed => "completed",
        LabRunEnd::Halted => "halted",
        LabRunEnd::Failed => "failed",
    };
    json!({
        "runNumber": r.run_number,
        "settings": r.settings.iter().map(|s| {
            let mut o = match cell_json(&s.cell) { Json::Object(o) => o, _ => Map::new() };
            o.insert("name".into(), Json::String(s.name.clone()));
            Json::Object(o)
        }).collect::<Vec<_>>(),
        "reason": reason,
        "steps": r.steps,
        "measurements": r.measurements.iter().map(|m| json!({
            "step": m.step,
            "values": m.values.iter().map(cell_json).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "errors": r.errors.iter().map(|e| json!({ "type": e.kind, "message": e.message })).collect::<Vec<_>>(),
        "elapsedMillis": r.elapsed_millis,
    })
}

// ---------------------------------------------------------------------------- the schedule

/// Runs an experiment on the native engine, with `options.workers` workers, each with a model
/// of its own on a thread with a large stack (the interpreter recurses as NetLogo's
/// procedures do). `tick` updates the plots only with `options.update_plots`, in the
/// experiment's own commands before and after the runs too, as in headless BehaviorSpace.
pub fn run_native(
    language: &Arc<Language>,
    source: &ExperimentSource,
    options: &RunOptions,
    hooks: &dyn RunHooks,
) -> Result<ExperimentOutcome, RunnerError> {
    let started = Instant::now();
    let (loaded, experiment) = load_experiment(source)?;
    let all_runs = experiment.runs();
    // Fails at once, naming the primitives, if the model can't run here.
    runnable_model(language, &source.model, 0)?;

    let todo: Vec<u64> = (1..=all_runs.len() as u64)
        .filter(|r| !options.skip.contains(r))
        .collect();
    hooks.started(&loaded, &todo);
    let workers = options.workers.max(1).min(todo.len().max(1));
    let acceleration = Acceleration::new(&options.native, workers, hooks);

    let queue = Mutex::new(todo.iter().copied());
    let results: Mutex<Vec<RunOutcome>> = Mutex::new(Vec::with_capacity(todo.len()));
    let first_error: Mutex<Option<RunnerError>> = Mutex::new(None);
    let stopped_because: Mutex<Option<String>> = Mutex::new(None);
    let pre_error: Mutex<Option<LabError>> = Mutex::new(None);
    let cancelled = || options.cancel.is_some_and(|c| c.load(Ordering::SeqCst));
    let ready = Barrier::new(workers);

    let models: Vec<Option<Model>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|worker| {
                let (queue, results, first_error) = (&queue, &results, &first_error);
                let (stopped_because, pre_error, ready) = (&stopped_because, &pre_error, &ready);
                let (loaded, all_runs, acceleration) = (&loaded, &all_runs, &acceleration);
                std::thread::Builder::new()
                    .stack_size(512 << 20)
                    .spawn_scoped(scope, move || {
                        let env = hooks.python_env(worker);
                        let opened = runnable_model(language, &source.model, time_seed())
                            .and_then(|mut m| acceleration.apply(&mut m, &env).map(|()| m));
                        // Every worker reaches the barrier, so none waits for one that failed.
                        let mut model = match opened {
                            Ok(mut m) => {
                                m.set_plot_updates(options.update_plots);
                                Some(m)
                            }
                            Err(e) => {
                                first_error.lock().unwrap().get_or_insert(e.into());
                                None
                            }
                        };
                        if worker == 0
                            && let Some(m) = model.as_mut()
                            && !loaded.pre_experiment.trim().is_empty()
                            && let Err(e) = m.run(&loaded.pre_experiment)
                        {
                            *pre_error.lock().unwrap() = Some(lab_error(&e));
                        }
                        ready.wait();
                        let mut m = model?;
                        m.set_halt(hooks.halt());
                        loop {
                            if first_error.lock().unwrap().is_some()
                                || cancelled()
                                || stopped_because.lock().unwrap().is_some()
                            {
                                break;
                            }
                            let Some(run_number) = queue.lock().unwrap().next() else {
                                break;
                            };
                            let start = match hooks.before_run(worker, run_number) {
                                Ok(s) => s,
                                Err(why) => {
                                    stopped_because.lock().unwrap().get_or_insert(why);
                                    break;
                                }
                            };
                            let settings = &all_runs[run_number as usize - 1];
                            let stop_asked = || cancelled() || hooks.should_stop(worker);
                            let progress =
                                |steps, millis| hooks.progress(worker, run_number, steps, millis);
                            let mut result = run_once(
                                &mut m,
                                loaded,
                                settings,
                                start.seed,
                                &stop_asked,
                                &progress,
                            );
                            result.raw = result_json(&result);
                            let outcome = RunOutcome { result, worker };
                            hooks.done(loaded, &outcome);
                            results.lock().unwrap().push(outcome);
                        }
                        Some(m)
                    })
                    .expect("a thread for the worker")
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });

    if let Some(e) = first_error.into_inner().unwrap() {
        return Err(e);
    }
    acceleration.report(&models, hooks);
    let mut runs = results.into_inner().unwrap();
    runs.sort_by_key(|r| r.result.run_number);
    let ran: BTreeSet<u64> = runs.iter().map(|r| r.result.run_number).collect();
    let not_started: Vec<u64> = todo.into_iter().filter(|r| !ran.contains(r)).collect();

    // The post-experiment commands run in the first worker after the last run, unless the
    // experiment was cut short.
    let halted = runs.iter().any(|r| r.result.reason == LabRunEnd::Halted);
    let mut post_error = None;
    if not_started.is_empty()
        && !halted
        && !loaded.post_experiment.trim().is_empty()
        && let Some(Some(mut first)) = models.into_iter().next()
        && let Err(e) = first.run(&loaded.post_experiment)
    {
        post_error = Some(lab_error(&e));
    }
    Ok(ExperimentOutcome {
        experiment: loaded,
        runs,
        not_started,
        stopped_because: stopped_because.into_inner().unwrap(),
        pre_experiment_error: pre_error.into_inner().unwrap(),
        post_experiment_error: post_error,
        elapsed: started.elapsed(),
    })
}

// ------------------------------------------------------------ parallel mode and the GPU

/// How the native engine runs each model's code: parallel mode and GPU
/// diffusion, both off by default; and the Pythons the `py` extension uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeOptions {
    /// Parallel mode, when on. The exact mode gives NetLogo's results; the fast mode gives
    /// results that are the same on any number of threads but differ from NetLogo's wherever
    /// agents draw random numbers.
    pub parallel: Option<ParallelMode>,
    /// `diffuse` and `diffuse4` on a GPU, with the same results as on the CPU. Without the
    /// `gpu` feature, or without a GPU that passes the engine's check, they stay on the CPU
    /// and the log says why.
    pub gpu: bool,
    /// Hot procedures compiled to machine code as they run, with the same results: on unless
    /// someone turned it off, where [`jit_default`] is. Asked for in a build without the `jit`
    /// feature, or where machine code can't be made, the models run as they would without it
    /// and the log says why.
    pub jit: bool,
    /// NetLogo 7.0.4's reporter input bug: an anonymous reporter's input with the name of a
    /// `let` from a block that has ended reads that `let`. On, as in NetLogo, unless turned
    /// off; the results record which ([`crate::provenance::Provenance::netlogo_let_quirk`]).
    pub netlogo_let_quirk: bool,
    /// The project's Python and Logos's, which `py:python3` reports before NetLogo's search.
    pub python: PythonSetting,
}

impl Default for NativeOptions {
    fn default() -> Self {
        NativeOptions {
            parallel: None,
            gpu: false,
            jit: jit_default(),
            netlogo_let_quirk: true,
            python: PythonSetting::default(),
        }
    }
}

/// Whether machine code is on for a run whose project, settings and command line don't say:
/// on in a build with it, under x86-64 Windows and Linux (`LOGOS_JIT=0` turns it off, for
/// tests and tools).
pub fn jit_default() -> bool {
    Model::jit_default()
}

/// What each worker's model is given: parallel mode's settings, and the GPU, opened once for
/// the experiment and shared; and the Pythons for `py`.
struct Acceleration {
    parallel: Option<Parallel>,
    /// Whether each model is asked for machine code.
    jit: bool,
    netlogo_let_quirk: bool,
    python: PythonSetting,
    #[cfg(feature = "gpu")]
    gpu: Option<Arc<logos_engine_native::gpu::Gpu>>,
}

impl Acceleration {
    /// Works out the threads and opens the GPU, and says so in the log. Each run's asks may
    /// use the processors left over by the runs at once.
    fn new(options: &NativeOptions, workers: usize, hooks: &dyn RunHooks) -> Acceleration {
        let parallel = options.parallel.map(|mode| {
            let processors = std::thread::available_parallelism().map_or(1, |n| n.get());
            let threads = (processors / workers).max(1);
            let what = match mode {
                ParallelMode::Exact => {
                    "asks whose agents draw no random numbers run on several threads, and the \
                     results are NetLogo's"
                }
                ParallelMode::Fast => {
                    "asks whose agents are independent run on several threads, each agent \
                     drawing from a generator of its own: the results are reproducible but \
                     differ from NetLogo's wherever agents draw random numbers"
                }
            };
            let mut line = format!(
                "Parallel mode ({}): {what}. Each run's asks use up to {threads} thread{}.",
                mode.as_str(),
                if threads == 1 { "" } else { "s" }
            );
            if threads == 1 {
                line += &format!(
                    " With {workers} runs at once on {processors} processors that is one \
                     thread, as without parallel mode; fewer runs at once leave each more."
                );
            }
            hooks.note(&line);
            Parallel {
                mode,
                ..Parallel::threads(threads)
            }
        });
        #[cfg(feature = "gpu")]
        let gpu = if options.gpu {
            use logos_engine_native::gpu::{Gpu, GpuOptions};
            match Gpu::new(GpuOptions::default()) {
                Ok(gpu) => {
                    let a = gpu.adapter();
                    hooks.note(&format!(
                        "GPU diffusion on {} ({}, {}{}): diffuse and diffuse4 in worlds of {} \
                         patches or more; the results are the same as on the CPU.",
                        a.name,
                        a.backend,
                        a.kind,
                        if a.driver.is_empty() {
                            String::new()
                        } else {
                            format!(", driver {}", a.driver)
                        },
                        gpu.options().min_patches
                    ));
                    Some(gpu)
                }
                Err(e) => {
                    hooks.note(&format!(
                        "GPU diffusion is off: {e}. Diffusion runs on the CPU."
                    ));
                    None
                }
            }
        } else {
            None
        };
        #[cfg(not(feature = "gpu"))]
        if options.gpu {
            hooks.note(
                "GPU diffusion is off: this build of Logos has no GPU support (the gpu \
                 feature). Diffusion runs on the CPU.",
            );
        }
        let jit = options.jit
            && match Model::jit_available() {
                Ok(()) => {
                    hooks.note(
                        "Machine code: procedures that run often are compiled to machine code \
                         as they run; the results are the same.",
                    );
                    true
                }
                Err(why) => {
                    hooks.note(&format!("Machine code is off: {why}."));
                    false
                }
            };
        if !options.netlogo_let_quirk {
            hooks.note(
                "NetLogo's reporter input bug is off: an anonymous reporter's input reads the \
                 value it is given, even where an ended let has its name, so results can differ \
                 from NetLogo's.",
            );
        }
        Acceleration {
            parallel,
            jit,
            netlogo_let_quirk: options.netlogo_let_quirk,
            python: options.python.clone(),
            #[cfg(feature = "gpu")]
            gpu,
        }
    }

    fn apply(&self, model: &mut Model, env: &[(String, String)]) -> Result<(), NativeError> {
        model
            .set_parallel(self.parallel)
            .map_err(|e| NativeError::Model(e.to_string()))?;
        #[cfg(feature = "gpu")]
        if let Some(gpu) = &self.gpu {
            model.set_gpu(Some(gpu.clone()));
        }
        let mut python = self.python.clone();
        python.env.extend(env.iter().cloned());
        model.set_python(python);
        model
            .set_netlogo_let_quirk(self.netlogo_let_quirk)
            .map_err(NativeError::Model)?;
        // Asked for both ways: a model that isn't told has machine code or not by the
        // engine's default.
        model.set_jit(self.jit).map_err(NativeError::Model)?;
        Ok(())
    }

    /// What parallel mode and the GPU did in the workers' models, for the log.
    fn report(&self, models: &[Option<Model>], hooks: &dyn RunHooks) {
        let models: Vec<&Model> = models.iter().flatten().collect();
        if self.jit {
            let mut all = logos_engine_native::JitReport::default();
            for r in models.iter().filter_map(|m| m.jit_report()) {
                all.functions += r.functions;
                all.bytes += r.bytes;
                all.micros += r.micros;
                all.native_parts += r.native_parts;
                all.closure_calls += r.closure_calls;
                all.left_as_closures += r.left_as_closures;
            }
            hooks.note(&jit_line(&all));
        }
        if self.parallel.is_some() {
            let mut all = logos_engine_native::ParallelStats::default();
            for s in models.iter().filter_map(|m| m.parallel_stats()) {
                all.independent_asks += s.independent_asks;
                all.threaded_asks += s.threaded_asks;
                all.redone_asks += s.redone_asks;
                for (reason, n) in s.dependent_asks {
                    *all.dependent_asks.entry(reason).or_default() += n;
                }
            }
            let dependent: u64 = all.dependent_asks.values().sum();
            let mut line = format!(
                "Parallel mode: {} asks ran their agents independently, {} of them on more \
                 than one thread, and {dependent} ran as NetLogo runs them",
                all.independent_asks, all.threaded_asks
            );
            if let Some((reason, n)) = all.dependent_asks.iter().max_by_key(|(_, n)| **n) {
                line += &format!(", most often because the ask {reason} ({n} asks)");
            }
            line.push('.');
            if all.redone_asks > 0 {
                line += &format!(
                    " {} asks drew random numbers the engine had not foreseen and ran again \
                     as NetLogo runs them.",
                    all.redone_asks
                );
            }
            hooks.note(&line);
        }
        #[cfg(feature = "gpu")]
        if let Some(gpu) = &self.gpu {
            let mut on_gpu = 0;
            let mut reasons = [0u64; 4];
            let mut last_error = None;
            for s in models.iter().filter_map(|m| m.gpu_stats()) {
                on_gpu += s.on_gpu;
                reasons[0] += s.few_patches;
                reasons[1] += s.large_values;
                reasons[2] += s.large_worlds;
                reasons[3] += s.failed;
                last_error = s.last_error.or(last_error);
            }
            let why = [
                format!(
                    "in worlds of fewer than {} patches",
                    gpu.options().min_patches
                ),
                "with a value of 2^1020 or more in size, infinite or not a number".to_owned(),
                "in worlds too large for the GPU".to_owned(),
                format!(
                    "after an error from the GPU{}",
                    last_error.map_or(String::new(), |e| format!(" (the last: {e})"))
                ),
            ];
            let on_cpu: Vec<String> = reasons
                .iter()
                .zip(why)
                .filter(|(n, _)| **n > 0)
                .map(|(n, why)| format!("{n} {why}"))
                .collect();
            hooks.note(&format!(
                "GPU diffusion on {}: {on_gpu} diffusions on the GPU and {} on the CPU{}.",
                gpu.adapter().name,
                reasons.iter().sum::<u64>(),
                if on_cpu.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", on_cpu.join("; "))
                }
            ));
        }
    }
}

/// What machine code was made, for the log: how much, and how much of the code it was made
/// from still runs as closures.
pub fn jit_line(r: &logos_engine_native::JitReport) -> String {
    if r.functions == 0 {
        return format!(
            "Machine code: none was made; no procedure ran often enough with enough in it to \
             compile ({} stayed closures).",
            r.left_as_closures
        );
    }
    let parts = r.native_parts + r.closure_calls;
    format!(
        "Machine code: {} functions made ({} KB, {} ms). In them {} of {} parts run as machine \
         code and {} fall back to the engine's closures; {} more bodies stayed closures.",
        r.functions,
        r.bytes.div_ceil(1024),
        r.micros.div_ceil(1000),
        r.native_parts,
        parts,
        r.closure_calls,
        r.left_as_closures
    )
}

// ---------------------------------------------------------------------- choosing the engine

/// What [`select`] decided.
pub struct Selection {
    /// The native engine's language when the experiment runs there; `None` for NetLogo.
    pub native: Option<Arc<Language>>,
    /// Why a model that asked for the native engine runs on NetLogo.
    pub fallback: Option<String>,
}

/// Decides which engine runs a model's experiments. `want_native` says the project or
/// the user asked for the native engine; `insist` that the choice was an explicit one (an
/// option, or the engine earlier results were made on), which is refused rather than
/// replaced when the model can't run there. `needs_netlogo` names what the run needs from
/// NetLogo's own engine, if anything (the language model calls).
pub fn select(
    want_native: bool,
    insist: bool,
    project_dir: &Path,
    model: &Path,
    needs_netlogo: Option<&str>,
) -> Result<Selection, String> {
    if !want_native {
        return Ok(Selection {
            native: None,
            fallback: None,
        });
    }
    let tried = || -> Result<Arc<Language>, String> {
        if let Some(what) = needs_netlogo {
            return Err(format!("{what} need NetLogo's Python extension"));
        }
        let language = find_primitive_table(project_dir)
            .language()
            .map_err(|e| e.to_string())?;
        let missing = unsupported_primitives(&language, model).map_err(|e| e.to_string())?;
        if missing.is_empty() {
            Ok(language)
        } else {
            Err(format!(
                "the native engine doesn't support {} yet",
                missing.join(", ")
            ))
        }
    };
    match tried() {
        Ok(language) => Ok(Selection {
            native: Some(language),
            fallback: None,
        }),
        Err(why) if !insist => Ok(Selection {
            native: None,
            fallback: Some(why),
        }),
        Err(why) => Err(why),
    }
}

/// What a run records as the engine's version when the native engine ran it, so results made
/// on one engine are never resumed on the other. Parallel mode's fast mode changes the
/// results and is part of it; the exact mode and the GPU don't, and aren't.
pub fn version_label(options: &NativeOptions) -> String {
    let fast = if options.parallel == Some(ParallelMode::Fast) {
        "-parallel-fast"
    } else {
        ""
    };
    format!("native-{}{fast}", env!("CARGO_PKG_VERSION"))
}

/// Whether results were made on the native engine, from the version they recorded.
pub fn is_native_version(label: &str) -> bool {
    label.starts_with("native-")
}

/// Whether results were made on the native engine in parallel mode's fast mode, from the
/// version they recorded ([`version_label`]).
pub fn is_fast_parallel_version(label: &str) -> bool {
    is_native_version(label) && label.ends_with("-parallel-fast")
}
