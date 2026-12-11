//! Compare engines: whether the native engine gives a model NetLogo's
//! results. One experiment runs on both engines with each of its combinations of settings at
//! N seeds (1 to N, the same on both), and each reporter's final value, and each run's length,
//! is compared between the engines by the statistical gate of the conformance suite (
//! [`logos_engine_native::gate`]): the two-sample Kolmogorov-Smirnov test, at a level of 1%
//! over all the reporters compared (Bonferroni).
//!
//! A run's final value is the last row it measured: with "measure runs at every step", the
//! series' value at the run's last tick. Runs are as long as the experiment makes them (its time
//! limit, its stop condition or the model's own `stop`), not the 25 iterations of the
//! conformance gate, which have little power. The experiment's
//! repetitions are replaced by the seeds: a copy of it with N repetitions runs from a file of
//! its own, and each repetition of a combination is seeded with its seed. An experiment
//! that sets `random-seed` itself has those values set aside in the copy: BehaviorSpace sets
//! them after the comparison's seed, so every repetition would otherwise run at the
//! experiment's own seed and the N seeds would be N copies of one run.
//!
//! The report also counts the runs that were identical on both engines, bit for bit (every
//! measured row's text and the run's end), which the native engine gives a model it runs as
//! NetLogo does. The verdict is the gate's alone: over 20 seeds it finds large differences,
//! not small ones.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use logos_bridge_client::Bridge;
use logos_bridge_client::protocol::{LabRunEnd, LabRunResult, LoadedExperiment, NlValue, Setting};
use logos_engine_native::gate::{self, GATE_LEVEL};
use logos_syntax::Language;
use serde::Serialize;

use crate::runner::{
    ExperimentOutcome, ExperimentSource, RunHooks, RunOptions, RunOutcome, RunStart, RunnerError,
};

/// The seeds a comparison runs unless asked for another number.
pub const DEFAULT_SEEDS: usize = 20;
/// The fewest seeds a comparison runs: with fewer, no p-value can fall under the gate's level.
pub const MIN_SEEDS: usize = 5;

/// How to compare.
pub struct CompareOptions<'a> {
    /// Seeds per combination of the experiment's settings, [`MIN_SEEDS`] to
    /// [`gate::MAX_SAMPLE`].
    pub seeds: usize,
    /// Runs at the same time on each engine.
    pub workers: usize,
    /// When set, no new runs start and the comparison ends as cancelled.
    pub cancel: Option<&'a AtomicBool>,
}

/// Which engine a run or a sample comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    NetLogo,
    Native,
}

impl Engine {
    pub fn name(self) -> &'static str {
        match self {
            Engine::NetLogo => "NetLogo",
            Engine::Native => "the native engine",
        }
    }
}

/// How far a comparison has got: `done` of `total` runs on `engine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Progress {
    pub engine: Engine,
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum CompareError {
    #[error("{0}")]
    Setup(String),
    #[error("on {}: {}", .0.name(), .1)]
    Run(Engine, RunnerError),
    #[error("the comparison was stopped before its runs finished")]
    Cancelled,
}

// ------------------------------------------------------------------- the seeded experiment

/// The experiment with N repetitions, in a file of its own that is removed when this is
/// dropped, and the seed of each repetition.
pub struct Seeded {
    pub source: ExperimentSource,
    pub seeds: Vec<i64>,
    /// The values of the experiment's own `random-seed` variable, set aside in the copy.
    pub set_aside: Vec<String>,
    dir: PathBuf,
}

impl Drop for Seeded {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Copies the experiment of `source` with `seeds` repetitions into a BehaviorSpace file of its
/// own, which both engines read.
pub fn seeded(source: &ExperimentSource, seeds: usize) -> Result<Seeded, CompareError> {
    if !(MIN_SEEDS..=gate::MAX_SAMPLE).contains(&seeds) {
        return Err(CompareError::Setup(format!(
            "the number of seeds must be from {MIN_SEEDS} to {}",
            gate::MAX_SAMPLE
        )));
    }
    let path = source.file.as_ref().unwrap_or(&source.model);
    let xml = std::fs::read_to_string(path)
        .map_err(|e| CompareError::Setup(format!("cannot read {}: {e}", path.display())))?;
    let element = experiment_element(&xml, &source.name)?;
    let (element, set_aside) = without_seed_variable(element)?;
    let element = with_repetitions(&element, seeds);
    let dir = std::env::temp_dir().join(format!(
        "logos-compare-{}-{}",
        std::process::id(),
        crate::native::time_seed()
    ));
    std::fs::create_dir_all(&dir)
        .map_err(|e| CompareError::Setup(format!("cannot make {}: {e}", dir.display())))?;
    let file = dir.join("experiment.xml");
    let seeded = Seeded {
        source: ExperimentSource {
            model: source.model.clone(),
            name: source.name.clone(),
            file: Some(file.clone()),
        },
        seeds: (1..=seeds as i64).collect(),
        set_aside,
        dir,
    };
    std::fs::write(
        &file,
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<experiments>\n{element}\n</experiments>\n"
        ),
    )
    .map_err(|e| CompareError::Setup(format!("cannot write {}: {e}", file.display())))?;
    Ok(seeded)
}

/// The text of the experiment called `name`, from its start tag to its end tag.
fn experiment_element<'a>(xml: &'a str, name: &str) -> Result<&'a str, CompareError> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut start = None;
    loop {
        let before = reader.buffer_position() as usize;
        match reader.read_event() {
            Ok(Event::Start(e)) if e.name().as_ref() == b"experiment" && start.is_none() => {
                let named = e.attributes().flatten().any(|a| {
                    a.key.as_ref() == b"name"
                        && a.unescape_value().is_ok_and(|v| v.as_ref() == name)
                });
                if named {
                    start = Some(before);
                }
            }
            Ok(Event::End(e)) if e.name().as_ref() == b"experiment" => {
                if let Some(s) = start {
                    return Ok(&xml[s..reader.buffer_position() as usize]);
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(CompareError::Setup(format!(
                    "cannot read the experiments: {e}"
                )));
            }
            _ => {}
        }
    }
    Err(CompareError::Setup(format!("no experiment named {name}")))
}

/// The element without its value sets of `random-seed` (in its constants and its
/// sub-experiments), and the values they gave, as BehaviorSpace writes them. The comparison's
/// seeds replace them: BehaviorSpace sets the variable after the run's seed.
fn without_seed_variable(element: &str) -> Result<(String, Vec<String>), CompareError> {
    use quick_xml::events::{BytesStart, Event};
    let is_seed = |e: &BytesStart| {
        e.attributes().flatten().any(|a| {
            a.key.as_ref() == b"variable"
                && a.unescape_value()
                    .is_ok_and(|v| v.trim().eq_ignore_ascii_case("random-seed"))
        })
    };
    let attr = |e: &BytesStart, name: &[u8]| -> String {
        e.attributes()
            .flatten()
            .find(|a| a.key.as_ref() == name)
            .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
            .unwrap_or_default()
    };
    let bad = |e: quick_xml::Error| CompareError::Setup(format!("cannot read the experiment: {e}"));
    let mut reader = quick_xml::Reader::from_str(element);
    let mut cut: Vec<(usize, usize)> = Vec::new();
    let mut values = Vec::new();
    // Inside a seed's value set: where it started and the element's name.
    let mut open: Option<(usize, Vec<u8>)> = None;
    loop {
        let before = reader.buffer_position() as usize;
        match reader.read_event().map_err(bad)? {
            Event::Start(e) if open.is_none() => {
                let name = e.name().as_ref().to_vec();
                if (name == b"enumeratedValueSet" || name == b"steppedValueSet") && is_seed(&e) {
                    if name == b"steppedValueSet" {
                        values.push(stepped_label(
                            &attr(&e, b"first"),
                            &attr(&e, b"step"),
                            &attr(&e, b"last"),
                        ));
                    }
                    open = Some((before, name));
                }
            }
            Event::Empty(e) => {
                let name = e.name().as_ref().to_vec();
                if open.is_some() {
                    if name == b"value" {
                        values.push(attr(&e, b"value"));
                    }
                } else if (name == b"enumeratedValueSet" || name == b"steppedValueSet")
                    && is_seed(&e)
                {
                    if name == b"steppedValueSet" {
                        values.push(stepped_label(
                            &attr(&e, b"first"),
                            &attr(&e, b"step"),
                            &attr(&e, b"last"),
                        ));
                    }
                    cut.push((before, reader.buffer_position() as usize));
                }
            }
            Event::Start(e) if e.name().as_ref() == b"value" => values.push(attr(&e, b"value")),
            Event::End(e) => {
                if let Some((start, name)) = &open
                    && e.name().as_ref() == name.as_slice()
                {
                    cut.push((*start, reader.buffer_position() as usize));
                    open = None;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let mut out = String::with_capacity(element.len());
    let mut at = 0;
    for (start, end) in cut {
        out.push_str(&element[at..start]);
        at = end;
    }
    out.push_str(&element[at..]);
    if values.is_empty() {
        return Ok((out, values));
    }
    // A sub-experiment that set only the seed is now empty, and would run the constants once
    // more: it goes, and so does `<subExperiments>` once none is left.
    let out = drop_empty(&out, b"subExperiment").map_err(bad)?;
    let out = drop_empty(&out, b"subExperiments").map_err(bad)?;
    Ok((out, values))
}

/// `element` without the elements called `name` that hold nothing but white space.
fn drop_empty(element: &str, name: &[u8]) -> Result<String, quick_xml::Error> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_str(element);
    let mut cut: Vec<(usize, usize)> = Vec::new();
    // The start of an element called `name`, while nothing but white space followed it.
    let mut open: Option<usize> = None;
    loop {
        let before = reader.buffer_position() as usize;
        match reader.read_event()? {
            Event::Start(e) => open = (e.name().as_ref() == name).then_some(before),
            Event::Empty(e) => {
                if e.name().as_ref() == name {
                    cut.push((before, reader.buffer_position() as usize));
                }
                open = None;
            }
            Event::Text(t) if t.iter().all(u8::is_ascii_whitespace) => {}
            Event::End(e) => {
                if let Some(start) = open.take()
                    && e.name().as_ref() == name
                {
                    cut.push((start, reader.buffer_position() as usize));
                }
            }
            Event::Eof => break,
            _ => open = None,
        }
    }
    let mut out = String::with_capacity(element.len());
    let mut at = 0;
    for (start, end) in cut {
        out.push_str(&element[at..start]);
        at = end;
    }
    out.push_str(&element[at..]);
    Ok(out)
}

fn stepped_label(first: &str, step: &str, last: &str) -> String {
    format!("{first} to {last} by {step}")
}

/// The element with its `repetitions` attribute set to `n`.
fn with_repetitions(element: &str, n: usize) -> String {
    let tag_end = element.find('>').unwrap_or(element.len());
    let tag = &element[..tag_end];
    if let Some(at) = tag.find("repetitions=") {
        let value_start = at + "repetitions=".len();
        let quote = &tag[value_start..value_start + 1];
        if let Some(len) = tag[value_start + 1..].find(quote) {
            let value_end = value_start + 1 + len + 1;
            return format!(
                "{}repetitions=\"{n}\"{}",
                &element[..at],
                &element[value_end..]
            );
        }
    }
    format!(
        "<experiment repetitions=\"{n}\"{}",
        &element["<experiment".len()..]
    )
}

/// A combination of an experiment's settings: each variable's name and value as BehaviorSpace
/// writes it.
pub type Combination = Vec<(String, String)>;

fn combination(settings: &[Setting]) -> Combination {
    settings
        .iter()
        .map(|s| (s.name.clone(), s.cell.text.clone()))
        .collect()
}

/// Seeds each run with its repetition's seed and reports progress.
struct Seeding<'a> {
    engine: Engine,
    seeds: &'a [i64],
    seed_of: Mutex<BTreeMap<u64, i64>>,
    total: AtomicUsize,
    done: AtomicUsize,
    progress: &'a (dyn Fn(Progress) + Sync),
}

/// Each run's repetition of its combination, from 0, in run-number order.
fn repetitions(experiment: &LoadedExperiment) -> Vec<(u64, Combination, usize)> {
    let mut seen: BTreeMap<Combination, usize> = BTreeMap::new();
    experiment
        .runs
        .iter()
        .enumerate()
        .map(|(i, settings)| {
            let c = combination(settings);
            let rep = seen.entry(c.clone()).or_default();
            let out = (i as u64 + 1, c, *rep);
            *rep += 1;
            out
        })
        .collect()
}

impl RunHooks for Seeding<'_> {
    fn started(&self, experiment: &LoadedExperiment, runs: &[u64]) {
        let mut seeds = self.seed_of.lock().unwrap();
        for (run, _, rep) in repetitions(experiment) {
            if let Some(&s) = self.seeds.get(rep) {
                seeds.insert(run, s);
            }
        }
        self.total.store(runs.len(), Ordering::SeqCst);
        (self.progress)(Progress {
            engine: self.engine,
            done: 0,
            total: runs.len(),
        });
    }
    fn before_run(&self, _worker: usize, run: u64) -> Result<RunStart, String> {
        Ok(RunStart {
            seed: self.seed_of.lock().unwrap().get(&run).copied(),
        })
    }
    fn done(&self, _e: &LoadedExperiment, _o: &RunOutcome) {
        let done = self.done.fetch_add(1, Ordering::SeqCst) + 1;
        (self.progress)(Progress {
            engine: self.engine,
            done,
            total: self.total.load(Ordering::SeqCst),
        });
    }
}

fn hooks<'a>(
    engine: Engine,
    seeded: &'a Seeded,
    progress: &'a (dyn Fn(Progress) + Sync),
) -> Seeding<'a> {
    Seeding {
        engine,
        seeds: &seeded.seeds,
        seed_of: Mutex::new(BTreeMap::new()),
        total: AtomicUsize::new(0),
        done: AtomicUsize::new(0),
        progress,
    }
}

fn run_options<'a>(options: &CompareOptions<'a>) -> RunOptions<'a> {
    RunOptions {
        workers: options.workers.max(1),
        cancel: options.cancel,
        ..RunOptions::default()
    }
}

fn cancelled(options: &CompareOptions) -> bool {
    options.cancel.is_some_and(|c| c.load(Ordering::SeqCst))
}

/// The seeded experiment on the native engine (as NetLogo runs a model: no parallel mode).
pub fn run_seeded_native(
    language: &Arc<Language>,
    seeded: &Seeded,
    options: &CompareOptions,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<ExperimentOutcome, CompareError> {
    let hooks = hooks(Engine::Native, seeded, progress);
    let outcome =
        crate::native::run_native(language, &seeded.source, &run_options(options), &hooks)
            .map_err(|e| CompareError::Run(Engine::Native, e))?;
    if cancelled(options) {
        return Err(CompareError::Cancelled);
    }
    Ok(outcome)
}

/// The seeded experiment on NetLogo, through `bridge`.
pub fn run_seeded_netlogo(
    bridge: &Bridge,
    seeded: &Seeded,
    options: &CompareOptions,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<ExperimentOutcome, CompareError> {
    let hooks = hooks(Engine::NetLogo, seeded, progress);
    let outcome = crate::runner::run_on(&[bridge], &seeded.source, &run_options(options), &hooks)
        .map_err(|e| CompareError::Run(Engine::NetLogo, e))?;
    if cancelled(options) {
        return Err(CompareError::Cancelled);
    }
    Ok(outcome)
}

/// Runs the experiment on both engines at the same seeds and compares them: the native engine
/// first, which says at once if the model uses a primitive it lacks, then NetLogo.
pub fn compare_engines(
    bridge: &Bridge,
    language: &Arc<Language>,
    source: &ExperimentSource,
    options: &CompareOptions,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<Report, CompareError> {
    let missing = crate::native::unsupported_primitives(language, &source.model)
        .map_err(|e| CompareError::Setup(e.to_string()))?;
    if !missing.is_empty() {
        return Err(CompareError::Setup(format!(
            "the native engine doesn't support {} yet, so it can't run this model",
            missing.join(", ")
        )));
    }
    let seeded = seeded(source, options.seeds)?;
    let native = run_seeded_native(language, &seeded, options, progress)?;
    let netlogo = run_seeded_netlogo(bridge, &seeded, options, progress)?;
    let mut report =
        compare_outcomes(&netlogo, &native, &seeded.seeds).map_err(CompareError::Setup)?;
    report.set_aside_seeds = seeded.set_aside.clone();
    Ok(report)
}

// --------------------------------------------------------------------------- the report

/// What the gate found for one reporter at one combination of settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    /// The distributions don't differ at the gate's level.
    Same,
    /// They differ: the p-value is under the gate's threshold.
    Different,
    /// Every run on both engines gave the same value; not a test.
    Constant,
    /// The values aren't numbers (lists, strings, agents), so the test doesn't apply; the note
    /// says whether the two engines gave the same values.
    NotCompared,
}

/// A sample's mean and standard deviation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Summary {
    pub mean: f64,
    pub sd: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReporterResult {
    /// The metric as the experiment writes it, or [`RUN_LENGTH`].
    pub reporter: String,
    /// The combination of settings, empty when the experiment varies nothing.
    pub settings: Combination,
    pub outcome: Outcome,
    /// The Kolmogorov-Smirnov statistic and its p-value, when tested.
    pub statistic: Option<f64>,
    pub p_value: Option<f64>,
    pub netlogo: Option<Summary>,
    pub native: Option<Summary>,
    pub note: Option<String>,
}

/// The name a run's length (its steps) has in the report.
pub const RUN_LENGTH: &str = "run length (steps)";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub experiment: String,
    pub seeds: Vec<i64>,
    pub combinations: usize,
    /// Runs on each engine: combinations times seeds.
    pub runs: usize,
    pub level: f64,
    /// The p-value under which a reporter differs: the level divided by the tests.
    pub threshold: f64,
    pub tests: usize,
    pub different: usize,
    /// Runs that were the same on both engines bit for bit.
    pub identical_runs: usize,
    /// Runs that failed (BehaviorSpace abandoned them), on NetLogo and natively.
    pub failed_runs: (usize, usize),
    pub reporters: Vec<ReporterResult>,
    /// True when no reporter differs.
    pub same: bool,
    pub verdict: String,
    pub seconds: (f64, f64),
    /// The values of the experiment's own `random-seed` variable, which the comparison set
    /// aside for its seeds; empty when it has none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub set_aside_seeds: Vec<String>,
}

/// A final value: a number (true and false as 1 and 0, a failed metric or a run with no row as
/// not a number) or the text of a value that isn't one.
#[derive(Debug, Clone, PartialEq)]
enum Final {
    Number(f64),
    Text(String),
}

fn final_value(run: &LabRunResult, metric: usize) -> Final {
    let Some(cell) = run.measurements.last().and_then(|m| m.values.get(metric)) else {
        return Final::Number(f64::NAN);
    };
    match &cell.value {
        Ok(NlValue::Number(n)) => Final::Number(*n),
        Ok(NlValue::Boolean(b)) => Final::Number(f64::from(u8::from(*b))),
        Ok(_) => Final::Text(cell.text.clone()),
        Err(_) => Final::Number(f64::NAN),
    }
}

/// The runs of an outcome by combination, each in repetition order.
fn by_combination(outcome: &ExperimentOutcome) -> BTreeMap<Combination, Vec<&LabRunResult>> {
    let mut order: BTreeMap<u64, Combination> = BTreeMap::new();
    for (run, c, _) in repetitions(&outcome.experiment) {
        order.insert(run, c);
    }
    let mut out: BTreeMap<Combination, Vec<&LabRunResult>> = BTreeMap::new();
    for r in &outcome.runs {
        let c = order
            .get(&r.result.run_number)
            .cloned()
            .unwrap_or_else(|| combination(&r.result.settings));
        out.entry(c).or_default().push(&r.result);
    }
    out
}

fn identical(a: &LabRunResult, b: &LabRunResult) -> bool {
    let rows = |r: &LabRunResult| -> Vec<(u64, Vec<String>)> {
        r.measurements
            .iter()
            .map(|m| (m.step, m.values.iter().map(|c| c.text.clone()).collect()))
            .collect()
    };
    a.reason == b.reason && a.steps == b.steps && rows(a) == rows(b) && a.errors == b.errors
}

/// Compares the two engines' runs of one seeded experiment.
pub fn compare_outcomes(
    netlogo: &ExperimentOutcome,
    native: &ExperimentOutcome,
    seeds: &[i64],
) -> Result<Report, String> {
    let ours = by_combination(native);
    let theirs = by_combination(netlogo);
    if ours.keys().ne(theirs.keys()) {
        return Err(
            "the two engines ran different combinations of the experiment's settings".into(),
        );
    }
    let metrics = &netlogo.experiment.metrics;
    if metrics != &native.experiment.metrics {
        return Err("the two engines read different metrics from the experiment".into());
    }
    let mut reporters = Vec::new();
    let mut identical_runs = 0;
    let mut runs = 0;
    for (combo, a_runs) in &theirs {
        let b_runs = &ours[combo];
        if a_runs.len() != b_runs.len() {
            return Err(format!(
                "{} runs on NetLogo and {} natively for one combination of settings",
                a_runs.len(),
                b_runs.len()
            ));
        }
        runs += a_runs.len();
        identical_runs += a_runs
            .iter()
            .zip(b_runs)
            .filter(|(a, b)| identical(a, b))
            .count();
        let steps = |rs: &[&LabRunResult]| -> Vec<Final> {
            rs.iter().map(|r| Final::Number(r.steps as f64)).collect()
        };
        let mut quantities = vec![(
            RUN_LENGTH.to_owned(),
            steps(&a_runs[..]),
            steps(&b_runs[..]),
        )];
        for (i, m) in metrics.iter().enumerate() {
            let values = |rs: &[&LabRunResult]| -> Vec<Final> {
                rs.iter().map(|r| final_value(r, i)).collect()
            };
            quantities.push((m.clone(), values(&a_runs[..]), values(&b_runs[..])));
        }
        for (reporter, a, b) in quantities {
            reporters.push(test_one(reporter, combo.clone(), &a, &b));
        }
    }
    let tests = reporters.iter().filter(|r| r.p_value.is_some()).count();
    let threshold = GATE_LEVEL / tests.max(1) as f64;
    for r in &mut reporters {
        if let Some(p) = r.p_value {
            r.outcome = if p < threshold {
                Outcome::Different
            } else {
                Outcome::Same
            };
        }
    }
    let different = reporters
        .iter()
        .filter(|r| r.outcome == Outcome::Different)
        .count();
    let unlike_texts = reporters
        .iter()
        .filter(|r| r.outcome == Outcome::NotCompared && r.note.as_deref() == Some(TEXTS_DIFFER))
        .count();
    let failed = |o: &ExperimentOutcome| {
        o.runs
            .iter()
            .filter(|r| r.result.reason == LabRunEnd::Failed)
            .count()
    };
    let n = seeds.len();
    let verdict = if different > 0 {
        format!(
            "The engines differ: {different} of the {tests} reporters tested have different \
             distributions on NetLogo and on the native engine (p under {threshold:.2e}, the 1% \
             level over {tests} tests). The native engine doesn't give this model NetLogo's results."
        )
    } else if tests == 0 {
        format!(
            "The engines agree: every reporter had the same value in every run on both engines \
             ({identical_runs} of {runs} runs identical bit for bit)."
        )
    } else {
        format!(
            "The engines agree: no reporter's distribution differs at the 1% level over {tests} \
             tests, with {n} seeds; {identical_runs} of {runs} runs were identical bit for bit. \
             {n} seeds find large differences; a small one can pass."
        )
    };
    let verdict = if unlike_texts > 0 {
        format!(
            "{verdict} {unlike_texts} reporter(s) whose values aren't numbers gave different values \
             on the two engines; the test doesn't apply to them."
        )
    } else {
        verdict
    };
    Ok(Report {
        experiment: netlogo.experiment.name.clone(),
        seeds: seeds.to_vec(),
        combinations: theirs.len(),
        runs,
        level: GATE_LEVEL,
        threshold,
        tests,
        different,
        identical_runs,
        failed_runs: (failed(netlogo), failed(native)),
        reporters,
        same: different == 0,
        verdict,
        seconds: (netlogo.elapsed.as_secs_f64(), native.elapsed.as_secs_f64()),
        set_aside_seeds: Vec::new(),
    })
}

const TEXTS_DIFFER: &str = "not numbers; the two engines gave different values";

fn test_one(reporter: String, settings: Combination, a: &[Final], b: &[Final]) -> ReporterResult {
    let numbers = |v: &[Final]| -> Option<Vec<f64>> {
        v.iter()
            .map(|x| match x {
                Final::Number(n) => Some(*n),
                Final::Text(_) => None,
            })
            .collect()
    };
    let summary = |v: &[f64]| {
        let (mean, sd) = gate::mean_sd(v);
        Summary { mean, sd }
    };
    let mut result = ReporterResult {
        reporter,
        settings,
        outcome: Outcome::Constant,
        statistic: None,
        p_value: None,
        netlogo: None,
        native: None,
        note: None,
    };
    match (numbers(a), numbers(b)) {
        (Some(x), Some(y)) => {
            result.netlogo = Some(summary(&x));
            result.native = Some(summary(&y));
            if gate::all_the_same(&x, &y) {
                result.note = Some("the same in every run on both engines".into());
            } else {
                let t = gate::ks_test(&x, &y);
                result.statistic = Some(t.statistic);
                result.p_value = Some(t.p_value);
                // Decided once every test's p-value is known.
                result.outcome = Outcome::Same;
            }
        }
        _ => {
            let mut x: Vec<String> = a.iter().map(text).collect();
            let mut y: Vec<String> = b.iter().map(text).collect();
            let same_runs = x == y;
            x.sort();
            y.sort();
            result.outcome = Outcome::NotCompared;
            result.note = Some(
                if same_runs {
                    "not numbers; the same values in every run on both engines"
                } else if x == y {
                    "not numbers; the same values on both engines, in other runs"
                } else {
                    TEXTS_DIFFER
                }
                .into(),
            );
        }
    }
    result
}

fn text(v: &Final) -> String {
    match v {
        Final::Number(n) => logos_engine_native::dump::number(*n),
        Final::Text(t) => t.clone(),
    }
}

impl Report {
    /// The report as lines of text, for the terminal.
    pub fn text(&self) -> String {
        let seeds = match (self.seeds.first(), self.seeds.last()) {
            (Some(a), Some(b)) => format!("{} seeds ({a} to {b})", self.seeds.len()),
            _ => "no seeds".into(),
        };
        let mut out = format!(
            "Compare engines: experiment {}, {seeds}, {} combination{} of settings: {} runs on each engine \
             ({:.1} s on NetLogo, {:.1} s natively).\n",
            self.experiment,
            self.combinations,
            if self.combinations == 1 { "" } else { "s" },
            self.runs,
            self.seconds.0,
            self.seconds.1,
        );
        if !self.set_aside_seeds.is_empty() {
            out += &format!(
                "The experiment's own random-seed values ({}) were set aside for these seeds.\n",
                self.set_aside_seeds.join(", ")
            );
        }
        let fmt = |s: Option<Summary>| match s {
            Some(s) if s.mean.is_finite() => format!("{:.4} (sd {:.4})", s.mean, s.sd),
            Some(_) => "failed runs".into(),
            None => "-".into(),
        };
        let mut last: Option<&Combination> = None;
        for r in &self.reporters {
            if self.combinations > 1 && last != Some(&r.settings) {
                let s: Vec<String> = r
                    .settings
                    .iter()
                    .map(|(k, v)| format!("{k} = {v}"))
                    .collect();
                out += &format!("  With {}:\n", s.join(", "));
                last = Some(&r.settings);
            }
            let word = match r.outcome {
                Outcome::Same => "same",
                Outcome::Different => "DIFFERENT",
                Outcome::Constant => "same",
                Outcome::NotCompared => "not tested",
            };
            out += &format!("  {word:<10} {}\n", r.reporter);
            match (r.statistic, r.p_value) {
                (Some(ks), Some(p)) => {
                    out += &format!(
                        "             NetLogo {}, native {}; KS {ks:.2}, p {p:.2e}\n",
                        fmt(r.netlogo),
                        fmt(r.native)
                    )
                }
                _ => {
                    if let Some(n) = &r.note {
                        out += &format!("             {n}\n");
                    }
                }
            }
        }
        if self.failed_runs != (0, 0) {
            out += &format!(
                "Failed runs: {} on NetLogo, {} natively.\n",
                self.failed_runs.0, self.failed_runs.1
            );
        }
        out += &self.verdict;
        out.push('\n');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_experiment_is_copied_with_the_seeds_as_repetitions() {
        let xml = r#"<model><experiments>
  <experiment name="a &amp; b" repetitions="3" timeLimit="5"><setup>setup</setup></experiment>
  <experiment name="other" sequentialRunOrder="true"><go>go</go></experiment>
</experiments></model>"#;
        let a = experiment_element(xml, "a & b").unwrap();
        assert!(a.starts_with("<experiment name=\"a &amp; b\"") && a.ends_with("</experiment>"));
        assert_eq!(
            with_repetitions(a, 20),
            r#"<experiment name="a &amp; b" repetitions="20" timeLimit="5"><setup>setup</setup></experiment>"#
        );
        // Without the attribute (one repetition), it is added.
        let other = experiment_element(xml, "other").unwrap();
        assert_eq!(
            with_repetitions(other, 7),
            r#"<experiment repetitions="7" name="other" sequentialRunOrder="true"><go>go</go></experiment>"#
        );
        assert!(experiment_element(xml, "missing").is_err());
    }

    /// A sweep that crosses `random-seed` 1 to 5 with a slider: BehaviorSpace sets the
    /// variable after the comparison's seed, so its 5 seeds were 5 copies of one run. The copy
    /// leaves the variable out, wherever it is set, and says which values it set aside.
    #[test]
    fn the_experiments_own_seed_variable_is_set_aside() {
        let xml = r#"<model><experiments>
  <experiment name="sweep" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="50">
    <setup>setup</setup>
    <go>go</go>
    <metrics>
      <metric>count rabbits</metric>
    </metrics>
    <constants>
      <enumeratedValueSet variable="number">
        <value value="100"></value>
        <value value="150"></value>
        <value value="200"></value>
      </enumeratedValueSet>
      <enumeratedValueSet variable="RANDOM-SEED">
        <value value="1"></value>
        <value value="2"></value>
      </enumeratedValueSet>
    </constants>
    <subExperiments>
      <subExperiment>
        <steppedValueSet variable="random-seed" first="3" step="1" last="5"></steppedValueSet>
      </subExperiment>
      <subExperiment>
        <steppedValueSet variable="random-seed" first="7" step="1" last="8"/>
      </subExperiment>
    </subExperiments>
  </experiment>
</experiments></model>"#;
        let element = experiment_element(xml, "sweep").unwrap();
        let (out, set_aside) = without_seed_variable(element).unwrap();
        assert_eq!(set_aside, ["1", "2", "3 to 5 by 1", "7 to 8 by 1"]);
        assert!(!out.to_lowercase().contains("random-seed"), "{out}");
        let wrapped = format!(
            "<model><experiments>{}</experiments></model>",
            with_repetitions(&out, 5)
        );
        let e = crate::behaviorspace::find_experiment(&wrapped, "sweep").unwrap();
        assert_eq!(e.repetitions, 5);
        assert_eq!(e.variables.len(), 1);
        assert_eq!(e.variables[0].values, ["100", "150", "200"]);
        // The sub-experiments set only the seed, so they go: 3 combinations, 5 seeds each.
        assert!(e.sub_experiments.is_empty(), "{out}");
        assert!(!out.contains("subExperiment"), "{out}");
        assert_eq!(e.runs().len(), 15);
        // Without a seed variable the element is left as it was.
        let plain = experiment_element(xml, "sweep")
            .unwrap()
            .replace("RANDOM-SEED", "other")
            .replace("random-seed", "other");
        let (same, none) = without_seed_variable(&plain).unwrap();
        assert_eq!(same, plain);
        assert!(none.is_empty());
    }
}
