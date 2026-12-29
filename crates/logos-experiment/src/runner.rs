//! Running a BehaviorSpace experiment through the bridge.
//!
//! The bridge reads the experiment with NetLogo's own loader and runs each run with NetLogo's
//! own BehaviorSpace code (PROTOCOL.md section 5.4), so variable settings, stop conditions,
//! metric timing and error handling are BehaviorSpace's. This module schedules the runs: it
//! opens workspaces in one bridge, runs the pre-experiment commands in the first, hands
//! runs to workspaces as they become free, skips runs the caller already has (resume), stops
//! starting runs when asked, and runs the post-experiment commands at the end. With several
//! bridges, each worker is a bridge of its own.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use logos_bridge_client::protocol::{LabError, LabRunResult, LoadedExperiment, WorkspaceId};
use logos_bridge_client::{Bridge, ClientError};

#[derive(Debug, thiserror::Error)]
pub enum RunnerError {
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error("the model has compile errors: {0}")]
    Compile(String),
    /// The native engine can't run the experiment.
    #[error("{0}")]
    NativeEngine(String),
    /// The model's language model calls can't be pointed at the recording proxy.
    #[cfg(feature = "llm-and-publishing")]
    #[error("{0}")]
    Recording(String),
}

/// Where the experiment comes from.
#[derive(Debug, Clone)]
pub struct ExperimentSource {
    pub model: PathBuf,
    pub name: String,
    /// A separate BehaviorSpace XML file (`--setup-file` in headless NetLogo); `None` reads
    /// the experiment from the model.
    pub file: Option<PathBuf>,
}

/// How to run it.
pub struct RunOptions<'a> {
    /// Number of workspaces (parallel runs). At least 1.
    pub workers: usize,
    /// Update plots during runs. Off by default, as in headless BehaviorSpace.
    pub update_plots: bool,
    /// Runs not to run, because their results already exist.
    pub skip: BTreeSet<u64>,
    /// When set, no new runs are started, and runs in progress are stopped after their current
    /// step (they end as halted and are not measured at the end).
    pub cancel: Option<&'a AtomicBool>,
    /// How long one run may take before the bridge is treated as hung.
    pub run_timeout: Duration,
    /// Parallel mode and GPU diffusion on the native engine; NetLogo's runs don't use them.
    pub native: crate::native::NativeOptions,
}

impl Default for RunOptions<'_> {
    fn default() -> Self {
        RunOptions {
            workers: 1,
            update_plots: false,
            skip: BTreeSet::new(),
            cancel: None,
            run_timeout: Duration::from_secs(7 * 24 * 3600),
            native: Default::default(),
        }
    }
}

/// A finished run and the workspace (0-based worker index) that ran it.
#[derive(Debug, Clone)]
pub struct RunOutcome {
    pub result: LabRunResult,
    pub worker: usize,
}

/// What `run_experiment` did.
#[derive(Debug, Clone)]
pub struct ExperimentOutcome {
    pub experiment: LoadedExperiment,
    /// Runs that ran, in run-number order.
    pub runs: Vec<RunOutcome>,
    /// Runs neither run nor skipped, because of `cancel`. Runs stopped by `cancel` are in
    /// `runs`, with reason `Halted`.
    pub not_started: Vec<u64>,
    /// Why runs were left unstarted when a hook refused to start one (a budget), as the
    /// hook gave it.
    pub stopped_because: Option<String>,
    pub pre_experiment_error: Option<LabError>,
    pub post_experiment_error: Option<LabError>,
    pub elapsed: Duration,
}

/// Loads an experiment in a new workspace to see its runs, then disposes the workspace.
pub fn load_experiment(
    bridge: &Bridge,
    source: &ExperimentSource,
) -> Result<LoadedExperiment, RunnerError> {
    let ws = open(bridge, &source.model)?;
    let loaded = bridge.experiment_load(ws, &source.name, source.file.as_deref());
    let _ = bridge.dispose(ws);
    let e = loaded?;
    let _ = bridge.experiment_close(e.id);
    Ok(e)
}

fn open(bridge: &Bridge, model: &Path) -> Result<WorkspaceId, RunnerError> {
    let opened = bridge.open(model)?;
    if !opened.compiled {
        let messages: Vec<String> = opened.errors.iter().map(|e| e.message.clone()).collect();
        let _ = bridge.dispose(opened.workspace);
        return Err(RunnerError::Compile(messages.join("; ")));
    }
    Ok(opened.workspace)
}

/// Installs the code and runs the commands [`RunHooks::netlogo_rewrite`] gives for `worker`.
#[cfg(feature = "llm-and-publishing")]
fn rewrite(
    bridge: &Bridge,
    ws: WorkspaceId,
    worker: usize,
    model: &Path,
    hooks: &dyn RunHooks,
) -> Result<(), RunnerError> {
    let Some(r) = hooks
        .netlogo_rewrite(worker, model)
        .map_err(RunnerError::Recording)?
    else {
        return Ok(());
    };
    bridge.recompile(ws, &r.source, false, None)?;
    for c in &r.commands {
        bridge.command(ws, c)?;
    }
    Ok(())
}

/// How a run starts, from [`RunHooks::before_run`].
#[derive(Debug, Clone, Default)]
pub struct RunStart {
    /// Seeds the main random number generator before setup.
    pub seed: Option<i64>,
}

/// What the caller does around each run: seeds, budgets, recording, and
/// stopping a run that departs from its recording. Called from the worker's thread.
pub trait RunHooks: Sync {
    /// Once the experiment is loaded, with the runs that will run.
    fn started(&self, _experiment: &LoadedExperiment, _runs: &[u64]) {}
    /// Before a run starts on `worker`. An error starts no more runs; its text is
    /// [`ExperimentOutcome::stopped_because`].
    fn before_run(&self, _worker: usize, _run: u64) -> Result<RunStart, String> {
        Ok(RunStart::default())
    }
    /// Asked while a run is in progress: true stops it after its current step.
    fn should_stop(&self, _worker: usize) -> bool {
        false
    }
    /// For a NetLogo workspace on `worker`, code to install in place of the model's and
    /// commands to run once, before the experiment loads: a recorded run points NetLogo's LLM
    /// extension at its proxy this way. `None`, the default, keeps the model as it is.
    #[cfg(feature = "llm-and-publishing")]
    fn netlogo_rewrite(
        &self,
        _worker: usize,
        _model: &Path,
    ) -> Result<Option<crate::llm::Rewrite>, String> {
        Ok(None)
    }
    /// While a run is in progress on the native engine: the steps it has made and the
    /// milliseconds since it started, a few times a second. (On NetLogo the bridge's
    /// `experiment.progress` notifications say the same.)
    fn progress(&self, _worker: usize, _run: u64, _steps: u64, _elapsed_millis: f64) {}
    /// After a run ends, before the next starts on that worker.
    fn done(&self, _experiment: &LoadedExperiment, _outcome: &RunOutcome) {}
    /// A line for the experiment's log: on the native engine, which GPU diffuses or why none
    /// does, how parallel mode runs, and at the end what each did.
    fn note(&self, _line: &str) {}
    /// On the native engine, variables added to the environment `py:setup` starts `worker`'s
    /// Python with: its own recording proxy's address, when language model calls are recorded
    /// or replayed. NetLogo's processes get theirs when they start.
    fn python_env(&self, _worker: usize) -> Vec<(String, String)> {
        Vec::new()
    }
    /// On the native engine, a flag that halts the code running in every worker at its next
    /// statement, as NetLogo's Halt does, for a run whose step doesn't end. `None`, the
    /// default, leaves runs to stop between steps.
    fn halt(&self) -> Option<std::sync::Arc<AtomicBool>> {
        None
    }
}

struct Closures<'a> {
    on_started: &'a (dyn Fn(&LoadedExperiment, &[u64]) + Sync),
    on_done: &'a (dyn Fn(&LoadedExperiment, &RunOutcome) + Sync),
}

impl RunHooks for Closures<'_> {
    fn started(&self, e: &LoadedExperiment, runs: &[u64]) {
        (self.on_started)(e, runs)
    }
    fn done(&self, e: &LoadedExperiment, o: &RunOutcome) {
        (self.on_done)(e, o)
    }
}

/// Runs an experiment. `on_started` is called once the experiment is loaded, with the runs
/// that will run; `on_done` as each run ends, from the thread that ran it.
pub fn run_experiment(
    bridge: &Bridge,
    source: &ExperimentSource,
    options: &RunOptions,
    on_started: &(dyn Fn(&LoadedExperiment, &[u64]) + Sync),
    on_done: &(dyn Fn(&LoadedExperiment, &RunOutcome) + Sync),
) -> Result<ExperimentOutcome, RunnerError> {
    run_on(
        &[bridge],
        source,
        options,
        &Closures {
            on_started,
            on_done,
        },
    )
}

/// Runs an experiment on one bridge, with `options.workers` workspaces in it, or on
/// several, one workspace and one run at a time in each (each worker's language model
/// calls then belong to its current run).
pub fn run_on(
    bridges: &[&Bridge],
    source: &ExperimentSource,
    options: &RunOptions,
    hooks: &dyn RunHooks,
) -> Result<ExperimentOutcome, RunnerError> {
    assert!(!bridges.is_empty(), "run_on needs a bridge");
    let started = Instant::now();
    let first = open(bridges[0], &source.model)?;
    #[cfg(feature = "llm-and-publishing")]
    if let Err(e) = rewrite(bridges[0], first, 0, &source.model, hooks) {
        let _ = bridges[0].dispose(first);
        return Err(e);
    }
    let mut workspaces = vec![(bridges[0], first)];
    let result = run_in(bridges, source, options, &mut workspaces, hooks, started);
    for (b, ws) in workspaces {
        let _ = b.dispose(ws);
    }
    result
}

fn run_in<'b>(
    bridges: &[&'b Bridge],
    source: &ExperimentSource,
    options: &RunOptions,
    workspaces: &mut Vec<(&'b Bridge, WorkspaceId)>,
    hooks: &dyn RunHooks,
    started: Instant,
) -> Result<ExperimentOutcome, RunnerError> {
    let (bridge, first) = workspaces[0];
    let experiment = bridge.experiment_load(first, &source.name, source.file.as_deref())?;
    let todo: Vec<u64> = (1..=experiment.runs.len() as u64)
        .filter(|r| !options.skip.contains(r))
        .collect();
    hooks.started(&experiment, &todo);

    // BehaviorSpace runs the pre-experiment commands in its first workspace before any run.
    let pre =
        bridge.experiment_command(first, experiment.id, "preExperiment", options.update_plots)?;

    let wanted = if bridges.len() > 1 {
        bridges.len()
    } else {
        options.workers
    };
    let workers = wanted.max(1).min(todo.len().max(1));
    for w in 1..workers {
        // Each further bridge loads the experiment in its own workspace.
        let b = bridges.get(w).copied().unwrap_or(bridge);
        let ws = open(b, &source.model)?;
        workspaces.push((b, ws));
        #[cfg(feature = "llm-and-publishing")]
        rewrite(b, ws, w, &source.model, hooks)?;
    }
    let mut ids = vec![experiment.id];
    for &(b, ws) in &workspaces[1..] {
        if std::ptr::eq(b, bridge) {
            ids.push(experiment.id);
        } else {
            ids.push(
                b.experiment_load(ws, &source.name, source.file.as_deref())?
                    .id,
            );
        }
    }
    let stopped_because: Mutex<Option<String>> = Mutex::new(None);

    let queue = Mutex::new(todo.iter().copied());
    let results = Mutex::new(Vec::with_capacity(todo.len()));
    let first_error: Mutex<Option<RunnerError>> = Mutex::new(None);
    let cancelled = || options.cancel.is_some_and(|c| c.load(Ordering::SeqCst));
    let experiment_ref = &experiment;

    let finished = AtomicUsize::new(0);
    let refused = || stopped_because.lock().unwrap().is_some();
    std::thread::scope(|scope| {
        // Stops the runs in progress when the caller cancels, and a run a hook wants stopped.
        let (finished_ref, all) = (&finished, workspaces.len());
        let pairs: &[(&Bridge, WorkspaceId)] = workspaces;
        scope.spawn(move || {
            let mut stopped = vec![false; pairs.len()];
            while finished_ref.load(Ordering::SeqCst) < all {
                if cancelled() {
                    for &(b, ws) in pairs {
                        let _ = b.stop(ws);
                    }
                    return;
                }
                for (w, &(b, ws)) in pairs.iter().enumerate() {
                    let stop = hooks.should_stop(w);
                    if stop && !stopped[w] {
                        let _ = b.stop(ws);
                    }
                    stopped[w] = stop;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        for (worker, &(bridge, ws)) in workspaces.iter().enumerate() {
            let (queue, results, first_error) = (&queue, &results, &first_error);
            let (finished, stopped_because, refused) = (&finished, &stopped_because, &refused);
            let experiment_id = ids[worker];
            scope.spawn(move || {
                loop {
                    if first_error.lock().unwrap().is_some() || cancelled() || refused() {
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
                    match bridge.experiment_run(
                        ws,
                        experiment_id,
                        run_number,
                        options.update_plots,
                        start.seed,
                        options.run_timeout,
                    ) {
                        Ok(result) => {
                            let outcome = RunOutcome { result, worker };
                            hooks.done(experiment_ref, &outcome);
                            results.lock().unwrap().push(outcome);
                        }
                        Err(e) => {
                            first_error.lock().unwrap().get_or_insert(e.into());
                            break;
                        }
                    }
                }
                finished.fetch_add(1, Ordering::SeqCst);
            });
        }
    });

    if let Some(e) = first_error.into_inner().unwrap() {
        return Err(e);
    }
    let mut runs = results.into_inner().unwrap();
    runs.sort_by_key(|r| r.result.run_number);
    let ran: BTreeSet<u64> = runs.iter().map(|r| r.result.run_number).collect();
    let not_started: Vec<u64> = todo.into_iter().filter(|r| !ran.contains(r)).collect();

    // And the post-experiment commands after the last, unless the experiment was cut short.
    let halted = runs
        .iter()
        .any(|r| r.result.reason == logos_bridge_client::protocol::LabRunEnd::Halted);
    let post = if not_started.is_empty() && !halted {
        bridge
            .experiment_command(first, experiment.id, "postExperiment", options.update_plots)?
            .error
    } else {
        None
    };
    let _ = bridge.experiment_close(experiment.id);
    for (&(b, _), &id) in workspaces.iter().zip(&ids) {
        if !std::ptr::eq(b, bridge) {
            let _ = b.experiment_close(id);
        }
    }
    Ok(ExperimentOutcome {
        experiment,
        runs,
        not_started,
        stopped_because: stopped_because.into_inner().unwrap(),
        pre_experiment_error: pre.error,
        post_experiment_error: post,
        elapsed: started.elapsed(),
    })
}
