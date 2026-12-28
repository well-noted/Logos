//! Capabilities that run the model and its experiments, through the host's [`Engine`]. Reads
//! of model values go through NetLogo's observation path, which never changes a run.
//! Experiment results are read from the results folders `logos run` and the app write.

use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{CallError, Capability, Category, Context, ErrorKind, Preview};

/// What the caller of a read may do with the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Only read it: none of its code may run.
    Read,
    /// Run it, with or without asking the user first.
    Run,
}

impl Access {
    /// What `session` may do: a session that can't be allowed to run the model only reads.
    fn of(session: &crate::Session) -> Access {
        match crate::policy::decide(session, &[Category::Run]) {
            crate::policy::Decision::Refuse => Access::Read,
            crate::policy::Decision::Allow | crate::policy::Decision::Ask => Access::Run,
        }
    }
}

/// NetLogo, as the host provides it: the app's run bridge and interactive workspaces, or a
/// bridge `logos serve` starts. Each model has one interactive workspace, opened on first use.
pub trait Engine: Send + Sync {
    /// Runs NetLogo commands in the model's interactive workspace, on the main random number
    /// generator, between iterations if a run is going on.
    fn command(&self, model: &Path, command: &str, actor: &str)
    -> Result<CommandResult, CallError>;

    /// Runs `command` (a forever button's commands) for `ticks` iterations, or until `until`
    /// reports true, or until the model stops itself, and waits for the end.
    fn run(&self, model: &Path, request: &RunRequest, actor: &str) -> Result<RunResult, CallError>;

    /// Evaluates reporters without changing the run. With [`Access::Read`] it runs none of the
    /// model's code: `startup` doesn't run first, and only the reporters
    /// [`crate::reading`] allows are asked.
    fn observe(
        &self,
        model: &Path,
        reporters: &[String],
        access: Access,
    ) -> Result<Vec<Observed>, CallError>;

    /// The view as NetLogo draws it, as a PNG. With [`Access::Read`], `startup` doesn't run
    /// first.
    fn snapshot(&self, model: &Path, access: Access) -> Result<Vec<u8>, CallError>;

    /// Installs the model's current code in its workspace, as NetLogo's Check button does
    /// with `dry_run`, only says what would happen.
    fn apply(&self, model: &Path, dry_run: bool, actor: &str) -> Result<ApplyResult, CallError>;

    /// Starts a BehaviorSpace experiment on worker workspaces; with `resume`, continues the
    /// newest results folder of that experiment. Returns an id for its progress.
    fn experiment_start(
        &self,
        model: &Path,
        experiment: &str,
        workers: Option<usize>,
        resume: bool,
        actor: &str,
    ) -> Result<String, CallError>;

    /// Starts the experiment with `design` as its design table, writing results to `out_dir`:
    /// one wave of a calibration (`experiment.calibrate`). Returns an id for its progress.
    fn experiment_start_design(
        &self,
        _model: &Path,
        _experiment: &str,
        _design: &logos_experiment::design::Design,
        _out_dir: &Path,
        _actor: &str,
    ) -> Result<String, CallError> {
        Err(CallError::new(
            ErrorKind::Engine,
            "this engine can't run a calibration; open the model in the Logos app",
        ))
    }

    fn experiment_progress(&self, id: &str) -> Result<ExperimentProgress, CallError>;

    /// Stops starting new runs and stops the runs in progress after their current step.
    fn experiment_stop(&self, id: &str) -> Result<(), CallError>;
}

fn engine<'a>(cx: &'a Context) -> Result<&'a dyn Engine, CallError> {
    cx.host.engine().ok_or_else(|| {
        CallError::new(
            ErrorKind::Engine,
            "no NetLogo engine is available here; open the model in the Logos app, or check \
             that NetLogo 7.0.4 is installed",
        )
    })
}

pub(crate) fn entries() -> Vec<crate::Entry> {
    vec![
        crate::entry::<WorkspaceCommand>(),
        crate::entry::<WorkspaceRun>(),
        crate::entry::<WorkspaceObserve>(),
        crate::entry::<WorkspaceSnapshot>(),
        crate::entry::<WorkspaceApply>(),
        crate::entry::<ExperimentStart>(),
        crate::entry::<ExperimentProgressCap>(),
        crate::entry::<ExperimentStop>(),
        crate::entry::<ExperimentResults>(),
        crate::entry::<ExperimentRun>(),
    ]
}

// ------------------------------------------------------------------------------- workspace

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// NetLogo commands, as typed in the Command Center's observer line (`setup`).
    pub command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CommandResult {
    /// What the commands printed (`print`, `show`, `output-print`).
    pub output: String,
    /// The tick counter afterwards, if ticks have started.
    pub ticks: Option<f64>,
}

pub struct WorkspaceCommand;

impl Capability for WorkspaceCommand {
    const NAME: &'static str = "workspace.command";
    const DESCRIPTION: &'static str = "Runs NetLogo commands in the model's interactive workspace, as the Command Center does (for example setup).";
    const CATEGORIES: &'static [Category] = &[Category::Run];
    type Params = CommandParams;
    type Output = CommandResult;

    fn call(cx: &Context, p: CommandParams) -> Result<CommandResult, CallError> {
        let model = cx.model(p.model.as_deref())?;
        engine(cx)?.command(&model, &p.command, &cx.session.actor.label())
    }

    fn summary(p: &CommandParams) -> String {
        format!("Run in the model: {}", p.command)
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunRequest {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The commands each iteration runs, as a forever button's (default `go`).
    #[serde(default = "go")]
    pub command: String,
    /// How many iterations at most.
    pub ticks: Option<u64>,
    /// A reporter checked after each iteration; the run ends when it reports true.
    pub until: Option<String>,
}

fn go() -> String {
    "go".into()
}

fn run_must_end(p: &RunRequest) -> Result<(), CallError> {
    if p.ticks.is_none() && p.until.is_none() {
        return Err(CallError::new(
            ErrorKind::InvalidParams,
            "give ticks, until, or both, so the run ends",
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    pub iterations: u64,
    /// `ticks`, `condition`, `stopped` (the model stopped itself), or `error`.
    pub reason: String,
    pub ticks: Option<f64>,
    /// NetLogo's message when the run ended with an error.
    pub error: Option<String>,
    /// What the model printed during the run.
    #[serde(default)]
    pub output: String,
}

pub struct WorkspaceRun;

impl Capability for WorkspaceRun {
    const NAME: &'static str = "workspace.run";
    const DESCRIPTION: &'static str = "Runs the model like a forever button for a number of iterations or until a reporter is true, and waits for the end.";
    const CATEGORIES: &'static [Category] = &[Category::Run];
    type Params = RunRequest;
    type Output = RunResult;

    fn call(cx: &Context, p: RunRequest) -> Result<RunResult, CallError> {
        run_must_end(&p)?;
        let model = cx.model(p.model.as_deref())?;
        engine(cx)?.run(&model, &p, &cx.session.actor.label())
    }

    fn summary(p: &RunRequest) -> String {
        let limit = match (&p.ticks, &p.until) {
            (Some(t), Some(u)) => format!("{t} iterations or until {u}"),
            (Some(t), None) => format!("{t} iterations"),
            (None, Some(u)) => format!("until {u}"),
            (None, None) => "until it stops".into(),
        };
        format!("Run {} for {limit}", p.command)
    }

    fn preview(_: &Context, p: &RunRequest) -> Result<Preview, CallError> {
        // Checked before the card, so no one is asked to approve a call that would fail.
        run_must_end(p)?;
        Ok(Preview {
            summary: Self::summary(p),
            change: None,
        })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ObserveParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// NetLogo reporters (`count turtles`, `mean [energy] of sheep`).
    pub reporters: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Observed {
    pub reporter: String,
    /// The value as NetLogo prints it, when the reporter ran.
    pub value: Option<String>,
    /// NetLogo's message, when it didn't.
    pub error: Option<String>,
}

pub struct WorkspaceObserve;

impl Capability for WorkspaceObserve {
    const NAME: &'static str = "workspace.observe";
    const DESCRIPTION: &'static str = "Reports the values of NetLogo reporters in the model's interactive workspace without changing the run. A session that may only read can use the model's variables and breeds and the NetLogo reporters that only read, but not the model's procedures or extensions.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = ObserveParams;
    type Output = Vec<Observed>;

    fn call(cx: &Context, p: ObserveParams) -> Result<Vec<Observed>, CallError> {
        let model = cx.model(p.model.as_deref())?;
        engine(cx)?.observe(&model, &p.reporters, Access::of(&cx.session))
    }
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// The view as a PNG file, in base64.
    pub png_base64: String,
}

pub struct WorkspaceSnapshot;

impl Capability for WorkspaceSnapshot {
    const NAME: &'static str = "workspace.snapshot";
    const DESCRIPTION: &'static str = "Returns the view as NetLogo draws it, as a PNG.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = crate::read::ModelParams;
    type Output = Snapshot;

    fn call(cx: &Context, p: crate::read::ModelParams) -> Result<Snapshot, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let png = engine(cx)?.snapshot(&model, Access::of(&cx.session))?;
        Ok(Snapshot {
            png_base64: base64(&png),
        })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ApplyParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// Only report what applying would do.
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ApplyResult {
    /// Whether the code was installed (false for a dry run or a compile error).
    pub applied: bool,
    /// What the running model loses: variables whose values go, breeds whose agents die.
    pub losses: Vec<String>,
    /// NetLogo's compile errors, if the code doesn't compile.
    pub errors: Vec<String>,
}

pub struct WorkspaceApply;

impl Capability for WorkspaceApply {
    const NAME: &'static str = "workspace.apply";
    const DESCRIPTION: &'static str = "Installs the model's current code in its running workspace, as NetLogo's Check button does; a dry run reports what the model would lose.";
    const CATEGORIES: &'static [Category] = &[Category::Run];
    type Params = ApplyParams;
    type Output = ApplyResult;

    fn call(cx: &Context, p: ApplyParams) -> Result<ApplyResult, CallError> {
        let model = cx.model(p.model.as_deref())?;
        engine(cx)?.apply(&model, p.dry_run, &cx.session.actor.label())
    }

    fn summary(p: &ApplyParams) -> String {
        if p.dry_run {
            "Check what applying the code would do".into()
        } else {
            "Apply the code to the running model".into()
        }
    }

    fn preview(cx: &Context, p: &ApplyParams) -> Result<Preview, CallError> {
        // The card says what applying would lose, from the dry run.
        let model = cx.model(p.model.as_deref())?;
        let dry = engine(cx)?.apply(&model, true, &cx.session.actor.label())?;
        Ok(Preview {
            summary: if dry.losses.is_empty() {
                "Apply the code to the running model".into()
            } else {
                format!(
                    "Apply the code to the running model, which loses: {}",
                    dry.losses.join("; ")
                )
            },
            change: None,
        })
    }
}

// ------------------------------------------------------------------------------- experiments

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StartParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The BehaviorSpace experiment's name.
    pub experiment: String,
    /// Parallel workspaces; the experiment's setting if left out.
    pub workers: Option<usize>,
    /// Continue the newest results folder of this experiment, skipping finished runs.
    #[serde(default)]
    pub resume: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Started {
    /// For `experiment.progress` and `experiment.stop`.
    pub id: String,
}

pub struct ExperimentStart;

impl Capability for ExperimentStart {
    const NAME: &'static str = "experiment.start";
    const DESCRIPTION: &'static str = "Starts a BehaviorSpace experiment on parallel workspaces, or resumes its newest results; results go to the project's results folder.";
    const CATEGORIES: &'static [Category] = &[Category::Experiment];
    type Params = StartParams;
    type Output = Started;

    fn call(cx: &Context, p: StartParams) -> Result<Started, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let id = engine(cx)?.experiment_start(
            &model,
            &p.experiment,
            p.workers,
            p.resume,
            &cx.session.actor.label(),
        )?;
        Ok(Started { id })
    }

    fn summary(p: &StartParams) -> String {
        let workers = p
            .workers
            .map(|w| format!(" with {w} workers"))
            .unwrap_or_default();
        format!(
            "{} experiment {}{workers}",
            if p.resume { "Resume" } else { "Run" },
            p.experiment
        )
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IdParams {
    /// The id `experiment.start` returned.
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExperimentProgress {
    /// `running`, `stopping`, `finished`, `stopped` or `failed`.
    pub state: String,
    pub done: u64,
    pub failed: u64,
    pub total: u64,
    /// The results folder.
    pub results: String,
}

pub struct ExperimentProgressCap;

impl Capability for ExperimentProgressCap {
    const NAME: &'static str = "experiment.progress";
    const DESCRIPTION: &'static str =
        "Reports a started experiment's state and how many runs are done, failed and left.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = IdParams;
    type Output = ExperimentProgress;

    fn call(cx: &Context, p: IdParams) -> Result<ExperimentProgress, CallError> {
        engine(cx)?.experiment_progress(&p.id)
    }
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Stopped {
    pub summary: String,
}

pub struct ExperimentStop;

impl Capability for ExperimentStop {
    const NAME: &'static str = "experiment.stop";
    const DESCRIPTION: &'static str = "Stops a started experiment: no new runs start, and runs in progress stop after their current step. It can be resumed.";
    const CATEGORIES: &'static [Category] = &[Category::Experiment];
    type Params = IdParams;
    type Output = Stopped;

    fn summary(p: &IdParams) -> String {
        format!("Stop experiment {}", p.id)
    }

    fn call(cx: &Context, p: IdParams) -> Result<Stopped, CallError> {
        engine(cx)?.experiment_stop(&p.id)?;
        Ok(Stopped {
            summary: format!("Stopped experiment {}", p.id),
        })
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResultsParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// Only this experiment's results; all experiments' if left out.
    pub experiment: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResultsFolder {
    /// Relative to the project folder.
    pub folder: String,
    pub experiment: String,
    /// When the folder was created (local time, RFC 3339).
    pub created: String,
    pub runs: u64,
    /// Runs saved so far.
    pub finished: u64,
    /// `results.parquet`, written when every run has finished, relative to the project folder.
    pub parquet: Option<String>,
    /// BehaviorSpace table output, relative to the project folder.
    pub table: Option<String>,
}

pub struct ExperimentResults;

impl Capability for ExperimentResults {
    const NAME: &'static str = "experiment.results";
    const DESCRIPTION: &'static str = "Lists the model's experiment results folders, oldest first, with run counts and the Parquet and table files.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = ResultsParams;
    type Output = Vec<ResultsFolder>;

    fn call(cx: &Context, p: ResultsParams) -> Result<Vec<ResultsFolder>, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let project = model.parent().unwrap_or(Path::new("")).to_path_buf();
        let mut out = Vec::new();
        for dir in results_folders(&project) {
            let Ok(r) = logos_experiment::results::ResultsDir::open(&dir) else {
                continue;
            };
            if p.experiment
                .as_ref()
                .is_some_and(|e| *e != r.meta.experiment)
            {
                continue;
            }
            let rel = |q: &Path| {
                q.strip_prefix(&project)
                    .unwrap_or(q)
                    .to_string_lossy()
                    .replace('\\', "/")
            };
            let file = |name: &str| {
                let f = dir.join(name);
                f.is_file().then(|| rel(&f))
            };
            let finished = std::fs::read_dir(dir.join(logos_experiment::results::RUNS_DIR))
                .map(|d| {
                    d.filter_map(Result::ok)
                        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
                        .count() as u64
                })
                .unwrap_or(0);
            out.push(ResultsFolder {
                folder: rel(&dir),
                experiment: r.meta.experiment.clone(),
                created: r.meta.created.clone(),
                runs: r.meta.run_count,
                finished,
                parquet: file(logos_experiment::results::PARQUET_FILE),
                table: file(logos_experiment::results::TABLE_FILE),
            });
        }
        out.sort_by(|a, b| a.created.cmp(&b.created));
        Ok(out)
    }
}

/// The folders under `<project>/results` that hold an experiment's results.
fn results_folders(project: &Path) -> Vec<PathBuf> {
    let base = project.join("results");
    let Ok(d) = std::fs::read_dir(&base) else {
        return Vec::new();
    };
    d.filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.join(logos_experiment::results::EXPERIMENT_FILE).is_file())
        .collect()
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// The results folder, as `experiment.results` lists it.
    pub folder: String,
    /// The run number, from 1.
    pub run: u64,
}

pub struct ExperimentRun;

impl Capability for ExperimentRun {
    const NAME: &'static str = "experiment.run";
    const DESCRIPTION: &'static str = "Reads one finished run of an experiment: its run record (engine, files and their hashes, seed, parameters, how it ended) and its measurements.";
    const CATEGORIES: &'static [Category] = &[Category::Read];
    type Params = RunParams;
    type Output = Value;

    fn call(cx: &Context, p: RunParams) -> Result<Value, CallError> {
        let model = cx.model(p.model.as_deref())?;
        let project = model.parent().unwrap_or(Path::new(""));
        let folder = cx.resolve(&project.join(&p.folder).to_string_lossy())?;
        if !folder.starts_with(logos_lsp::program::normalize(&project.join("results"))) {
            return Err(CallError::new(
                ErrorKind::InvalidParams,
                "folder must be a results folder of the model's project",
            ));
        }
        let file = folder
            .join(logos_experiment::results::RUNS_DIR)
            .join(format!("{:06}.json", p.run));
        let text = std::fs::read_to_string(&file).map_err(|_| {
            CallError::not_found(format!("run {} of {} hasn't finished", p.run, p.folder))
        })?;
        serde_json::from_str(&text).map_err(|e| CallError::failed(e.to_string()))
    }
}

/// Standard base64 with padding.
fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        s.push(A[(n >> 18) as usize & 63] as char);
        s.push(A[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 {
            A[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        s.push(if c.len() > 2 {
            A[n as usize & 63] as char
        } else {
            '='
        });
    }
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64() {
        assert_eq!(super::base64(b""), "");
        assert_eq!(super::base64(b"f"), "Zg==");
        assert_eq!(super::base64(b"fo"), "Zm8=");
        assert_eq!(super::base64(b"foo"), "Zm9v");
        assert_eq!(super::base64(b"foobar"), "Zm9vYmFy");
    }
}
