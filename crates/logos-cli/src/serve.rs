//! `logos serve`: the local API without the app. It serves one folder,
//! reads and edits its files on disk, and runs models and experiments on its own bridge.
//! Sessions may do what `--allow` grants without asking; there is no one to approve anything
//! else. The AI switches don't apply: this is a terminal command.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use logos_api::Server;
use logos_api::server::Config;
use logos_bridge_client::protocol::{RunEnd, RunOptions, RunStreams, WorkspaceId};
use logos_bridge_client::{Bridge, BridgeConfig, find_netlogo_home};
use logos_capabilities::engine::{
    Access, ApplyResult, CommandResult, ExperimentProgress, Observed, RunRequest, RunResult,
};
use logos_capabilities::host::{ModelEdit, edit_file};
use logos_capabilities::native_engine::ExperimentRunner;
use logos_capabilities::reading::{self, ModelNames};
use logos_capabilities::{
    ActivityEntry, CallError, Category, Engine, ErrorKind, Host, Layer, Permissions,
};
use logos_experiment::results::ResultsDir;
use logos_nlogox::Nlogox;
use logos_project::Project;
use logos_project::check::Environment;
use logos_protocol::ModelError;
use logos_protocol::experiment::LabRunEnd;
use logos_syntax::Language;
use serde_json::Value;

pub const USAGE: &str = "  logos serve [FOLDER] [--allow CATEGORIES] [--no-netlogo]

  serve          serve the local API for the model in FOLDER (default: the current folder)
                 until Ctrl-C, for scripts, the Python client and the MCP server. Writes
                 its port and a new token to Logos's configuration folder (api/)
    --allow C      what sessions may do besides reading, without asking, as a comma list
                   of edit, run, experiment, spend, network (default: nothing; reads only,
                   and runs none of the model's code)
    --no-netlogo   don't start NetLogo: models can be read and edited but not run, and code
                   is parsed with Logos's own primitive table, so names in procedures aren't
                   resolved in code that uses extensions";

/// How long a run or command may take before the engine gives up waiting.
const LONG: Duration = Duration::from_secs(24 * 60 * 60);

pub fn run(args: &[&str]) -> Result<(), String> {
    let mut folder = PathBuf::from(".");
    let mut allowed: Vec<Category> = Vec::new();
    let mut netlogo = true;
    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "--allow" => {
                i += 1;
                let list = args.get(i).ok_or("--allow needs a list")?;
                allowed = parse_categories(list)?;
            }
            "--no-netlogo" => netlogo = false,
            a if a.starts_with("--") => return Err(format!("unknown option {a}\n\n{USAGE}")),
            a => folder = PathBuf::from(a),
        }
        i += 1;
    }
    let folder = std::path::absolute(&folder).map_err(|e| e.to_string())?;
    if !folder.is_dir() {
        return Err(format!("{} is not a folder", folder.display()));
    }
    let layer = Arc::new(headless_layer(&folder, netlogo, "logos serve"));
    let dir = logos_api::connection::folder().ok_or("no configuration folder for Logos")?;
    let grants = allowed.clone();
    let mut server = Server::start(
        layer,
        Config {
            host: "serve".into(),
            connection_dir: dir,
            folder: Some(folder.clone()),
            admit: Box::new(move |h| {
                let local = logos_api::local_clients::check(
                    logos_api::local_clients::folder().as_deref(),
                    h.key.as_deref(),
                )?;
                Ok(Permissions {
                    granted: Some(grants.clone()),
                    local: local.map(|c| c.id),
                    ..Permissions::default()
                })
            }),
            on_change: None,
        },
    )
    .map_err(|e| format!("cannot start the service: {e}"))?;
    let allowed_text = if allowed.is_empty() {
        "reads only".to_owned()
    } else {
        format!(
            "reads, and {}",
            allowed
                .iter()
                .map(|c| c.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    println!(
        "Serving {} at ws://{} ({allowed_text}).\nConnection file: {}\nPress Ctrl-C to stop.",
        folder.display(),
        server.addr(),
        server.connection_file().display()
    );
    let (tx, rx) = std::sync::mpsc::channel();
    ctrlc::set_handler(move || {
        let _ = tx.send(());
    })
    .map_err(|e| e.to_string())?;
    let _ = rx.recv();
    server.stop();
    println!("Stopped.");
    Ok(())
}

/// A layer on the files in `folder` and, unless `netlogo` is false, its own bridge: what
/// `logos serve` serves and what `logos mcp` uses when the app isn't running. `label` starts
/// the Activity lines it writes to standard error.
pub(crate) fn headless_layer(folder: &Path, netlogo: bool, label: &'static str) -> Layer {
    let project = Project::open(folder).ok();
    // The project's `[engine] kind`: the native engine runs through its own bridge, in
    // this process, with the primitive table LOGOS_PRIMITIVES names or the conformance
    // recorder saved, or else Logos's own. It needs no NetLogo, so `--no-netlogo`
    // doesn't stop it.
    let native = project
        .as_ref()
        .and_then(|p| p.engine_kind().ok().flatten())
        == Some(logos_project::EngineKind::Native);
    let engine = if native {
        match BridgeEngine::native(folder) {
            Ok(e) => Some(Box::new(e)),
            Err(e) => {
                eprintln!("{label}: {e}; models can be read and edited but not run");
                None
            }
        }
    } else if netlogo {
        match BridgeEngine::start(folder, project.as_ref()) {
            Ok(e) => Some(Box::new(e)),
            Err(e) => {
                eprintln!("{label}: {e}; models can be read and edited but not run");
                None
            }
        }
    } else {
        None
    };
    Layer::new(Box::new(ServeHost {
        label,
        machine: ServeEnv {
            project_id: project.as_ref().and_then(Project::id),
        },
        activity: Mutex::new(Vec::new()),
        engine,
    }))
}

pub(crate) fn parse_categories(list: &str) -> Result<Vec<Category>, String> {
    list.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "read")
        .map(|s| {
            Ok(match s {
                "edit" => Category::Edit,
                "run" => Category::Run,
                "experiment" => Category::Experiment,
                "spend" => Category::Spend,
                "network" => Category::Network,
                other => return Err(format!("unknown category {other}")),
            })
        })
        .collect()
}

/// This machine's Python, secrets and NetLogo installs. The credential store is opened for
/// each question and never asks for a passphrase: a server has no one to ask, so the
/// encrypted file store needs `LOGOS_SECRETS_PASSPHRASE`, and otherwise only the
/// environment counts.
struct ServeEnv {
    project_id: Option<String>,
}

impl Environment for ServeEnv {
    fn run_python(&self, interpreter: &str, args: &[&str]) -> Option<String> {
        // Arguments as a list, never joined into one string.
        let out = Command::new(interpreter).args(args).output().ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn has_secret(&self, name: &str) -> bool {
        let no_prompt = |_new: bool| {
            Err(logos_secrets::SecretsError::File(
                "no passphrase for the secrets file".into(),
            ))
        };
        match logos_secrets::open_store(&no_prompt) {
            Ok(store) => logos_secrets::resolve(
                store.as_ref(),
                self.project_id.as_deref(),
                &[name.to_owned()],
            )
            .is_ok_and(|r| r.contains_key(name)),
            Err(_) => std::env::var_os(name).is_some_and(|v| !v.is_empty()),
        }
    }

    fn netlogo_home(&self, version: &str) -> Option<PathBuf> {
        find_netlogo_home(version)
    }
}

/// The engine a served project runs on: NetLogo through a bridge, or the native engine.
/// The files on disk, this machine's secrets and Python, and the engine.
struct ServeHost {
    label: &'static str,
    machine: ServeEnv,
    activity: Mutex<Vec<ActivityEntry>>,
    engine: Option<Box<BridgeEngine>>,
}

impl Host for ServeHost {
    fn text(&self, path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    fn language(&self, extensions: &[String]) -> Option<Arc<Language>> {
        let netlogo = self.engine.as_ref().and_then(|e| e.language(extensions));
        // Without NetLogo's table (no NetLogo, or `engine.primitives` failed), code without
        // extensions gets Logos's own, which has no extensions' primitives. It isn't
        // kept, so NetLogo's is asked for again on the next call.
        netlogo.or_else(|| extensions.is_empty().then(logos_syntax::builtin::language))
    }

    fn compile(&self, model: &Path, code: &str) -> Option<Vec<ModelError>> {
        self.engine.as_ref()?.check(model, code)
    }

    fn environment(&self, _project_dir: &Path) -> Box<dyn Environment + '_> {
        // The served folder is the one project; its id was read at start.
        Box::new(ServeEnv {
            project_id: self.machine.project_id.clone(),
        })
    }

    /// The record the app writes when the user grants data access.
    fn confirmations(&self) -> Option<std::path::PathBuf> {
        logos_secrets::config_dir()
    }

    fn edit_model(
        &self,
        model: &Path,
        _actor: &str,
        edit: ModelEdit,
    ) -> Result<(String, String), CallError> {
        edit_file(model, edit)
    }

    fn record(&self, entry: ActivityEntry) {
        eprintln!(
            "{}: {} {} {:?}: {}",
            self.label, entry.actor, entry.capability, entry.outcome, entry.summary
        );
        let mut a = self.activity.lock().unwrap();
        a.push(entry);
        let extra = a.len().saturating_sub(1000);
        a.drain(..extra);
    }

    fn activity(&self) -> Vec<ActivityEntry> {
        self.activity.lock().unwrap().clone()
    }

    fn engine(&self) -> Option<&dyn Engine> {
        self.engine.as_ref().map(|e| e.as_ref() as &dyn Engine)
    }
}

/// An experiment started as a `logos run` child process.
struct Started {
    child: Child,
    folder: PathBuf,
    stop_asked: bool,
}

/// NetLogo, or the native engine, through one bridge: an interactive workspace per model,
/// opened on first use.
/// Bridge operations run one at a time, so the output a command prints is collected from the
/// notifications that come before its response, with nothing else interleaved.
struct BridgeEngine {
    bridge: Bridge,
    one_at_a_time: Mutex<()>,
    workspaces: Mutex<HashMap<PathBuf, WorkspaceId>>,
    /// The workspaces whose `startup` has run ([`BridgeEngine::running`]).
    started: Mutex<HashSet<WorkspaceId>>,
    tables: Mutex<HashMap<Vec<String>, Arc<Language>>>,
    procs: Procs,
    next_id: AtomicU64,
}

fn engine_error(e: impl std::fmt::Display) -> CallError {
    CallError::new(ErrorKind::Engine, e.to_string())
}

impl BridgeEngine {
    fn start(folder: &Path, project: Option<&Project>) -> Result<BridgeEngine, String> {
        let version = project
            .and_then(Project::engine)
            .and_then(|e| e.strip_prefix("netlogo-").map(str::to_owned))
            .unwrap_or_else(|| "7.0.4".into());
        let home = find_netlogo_home(&version).ok_or_else(|| {
            format!("NetLogo {version} not found; install it or set LOGOS_NETLOGO_HOME")
        })?;
        let jar = crate::check::bridge_jar().ok_or(
            "bridge jar not found; build it (cd bridge; .\\gradlew.bat jar) or set LOGOS_BRIDGE_JAR",
        )?;
        let mut config = BridgeConfig::new(home, &version, jar);
        if let Some(p) = project {
            config.env = crate::run::secret_env(p)?;
        }
        let bridge = Bridge::spawn(&config).map_err(|e| e.to_string())?;
        Ok(BridgeEngine {
            bridge,
            one_at_a_time: Mutex::new(()),
            workspaces: Mutex::new(HashMap::new()),
            started: Mutex::new(HashSet::new()),
            tables: Mutex::new(HashMap::new()),
            procs: Procs::new(folder, false),
            next_id: AtomicU64::new(1),
        })
    }

    /// The native engine through its own bridge, in this process: the same
    /// workspaces and calls as NetLogo's, with no NetLogo or Java. Experiments run as
    /// `logos run --engine native`.
    fn native(folder: &Path) -> Result<BridgeEngine, String> {
        let bridge = logos_native_bridge::start().map_err(|e| e.to_string())?;
        Ok(BridgeEngine {
            bridge,
            one_at_a_time: Mutex::new(()),
            workspaces: Mutex::new(HashMap::new()),
            started: Mutex::new(HashSet::new()),
            tables: Mutex::new(HashMap::new()),
            procs: Procs::new(folder, true),
            next_id: AtomicU64::new(1),
        })
    }

    /// The model's workspace, opened on first use, for checking its code: opening it runs none
    /// of the model.
    fn workspace(&self, model: &Path) -> Result<WorkspaceId, CallError> {
        let key = logos_lsp::program::normalize(model);
        if let Some(w) = self.workspaces.lock().unwrap().get(&key) {
            return Ok(*w);
        }
        let opened = self.bridge.open(&key).map_err(engine_error)?;
        self.workspaces
            .lock()
            .unwrap()
            .insert(key, opened.workspace);
        Ok(opened.workspace)
    }

    /// The model's workspace, for a call that uses the running model: its `startup` has run,
    /// as in NetLogo's window once a model is open. It runs here, before the first such call,
    /// and not for a check of the code, which sessions may ask for without being allowed to
    /// run the model.
    fn running(&self, model: &Path) -> Result<WorkspaceId, CallError> {
        let w = self.workspace(model)?;
        if !self.started.lock().unwrap().insert(w) {
            return Ok(w);
        }
        // A model that doesn't compile has no program to ask for; the call itself says why.
        let has_startup = self.bridge.program(w).is_ok_and(|p| {
            p.procedures
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case("startup"))
        });
        if has_startup && let Err(e) = self.bridge.command_with_timeout(w, "startup", LONG) {
            // The model is open all the same, as in NetLogo's window.
            eprintln!("{}: startup stopped with an error: {e}", model.display());
        }
        Ok(w)
    }

    /// What the model printed since the last call, for this workspace.
    fn drain_output(&self, workspace: WorkspaceId) -> String {
        let mut out = String::new();
        while let Some(n) = self.bridge.try_notification() {
            if n.method == "workspace.output"
                && n.params.get("workspace").and_then(Value::as_u64) == Some(workspace.0)
            {
                out.push_str(n.params.get("text").and_then(Value::as_str).unwrap_or(""));
            }
        }
        out
    }

    /// The reporters' values in a workspace.
    fn ask(&self, w: WorkspaceId, reporters: &[String]) -> Result<Vec<Observed>, CallError> {
        let names: Vec<&str> = reporters.iter().map(String::as_str).collect();
        let r = self.bridge.observe(w, &names).map_err(engine_error)?;
        Ok(reporters
            .iter()
            .zip(r.values)
            .map(|(reporter, v)| match v {
                Ok(v) => Observed {
                    reporter: reporter.clone(),
                    value: Some(logos_protocol::display::display(&v, None)),
                    error: None,
                },
                Err(e) => Observed {
                    reporter: reporter.clone(),
                    value: None,
                    error: Some(e.message),
                },
            })
            .collect())
    }

    fn ticks(&self, workspace: WorkspaceId) -> Option<f64> {
        self.bridge.observe(workspace, &[]).ok()?.ticks
    }

    fn language(&self, extensions: &[String]) -> Option<Arc<Language>> {
        if let Some(t) = self.tables.lock().unwrap().get(extensions) {
            return Some(t.clone());
        }
        let _one = self.one_at_a_time.lock().unwrap();
        let names: Vec<&str> = extensions.iter().map(String::as_str).collect();
        let table = self.bridge.primitives(&names).ok()?;
        let lang = Arc::new(Language::from_table(&table).ok()?);
        self.tables
            .lock()
            .unwrap()
            .insert(extensions.to_vec(), lang.clone());
        Some(lang)
    }

    fn check(&self, model: &Path, code: &str) -> Option<Vec<ModelError>> {
        let _one = self.one_at_a_time.lock().unwrap();
        let w = self.workspace(model).ok()?;
        Some(self.bridge.check(w, code).ok()?.errors)
    }

    fn model_code(model: &Path) -> Result<(String, Vec<String>), CallError> {
        let text = std::fs::read_to_string(model)
            .map_err(|e| CallError::not_found(format!("cannot read {}: {e}", model.display())))?;
        let globals = logos_lsp::program::interface_globals(&text);
        let code = Nlogox::parse(text)
            .map_err(|e| CallError::failed(e.to_string()))?
            .code()
            .map_err(|e| CallError::failed(e.to_string()))?;
        Ok((code, globals))
    }
}

impl Engine for BridgeEngine {
    fn command(
        &self,
        model: &Path,
        command: &str,
        _actor: &str,
    ) -> Result<CommandResult, CallError> {
        let _one = self.one_at_a_time.lock().unwrap();
        let w = self.running(model)?;
        self.drain_output(w);
        let done = self.bridge.command_with_timeout(w, command, LONG);
        let output = self.drain_output(w);
        done.map_err(engine_error)?;
        Ok(CommandResult {
            output,
            ticks: self.ticks(w),
        })
    }

    fn run(&self, model: &Path, r: &RunRequest, _actor: &str) -> Result<RunResult, CallError> {
        let _one = self.one_at_a_time.lock().unwrap();
        let w = self.running(model)?;
        self.drain_output(w);
        let options = RunOptions {
            stop_when: r.until.clone(),
            ..RunOptions::default()
        };
        let run = self
            .bridge
            .run_with(w, &r.command, r.ticks, &RunStreams::default(), &options)
            .map_err(engine_error)?;
        let finished = self
            .bridge
            .wait_run_finished(w, run, LONG)
            .map_err(engine_error)?;
        Ok(RunResult {
            iterations: finished.iterations,
            reason: match finished.reason {
                RunEnd::Completed => "ticks",
                RunEnd::Condition => "condition",
                RunEnd::Stopped => "stopped",
                RunEnd::Halted => "halted",
                RunEnd::Error => "error",
            }
            .into(),
            ticks: finished.ticks,
            error: finished.error.map(|e| {
                e.get("message")
                    .and_then(Value::as_str)
                    .map(String::from)
                    .unwrap_or_else(|| e.to_string())
            }),
            output: self.drain_output(w),
        })
    }

    fn observe(
        &self,
        model: &Path,
        reporters: &[String],
        access: Access,
    ) -> Result<Vec<Observed>, CallError> {
        let _one = self.one_at_a_time.lock().unwrap();
        match access {
            Access::Run => self.ask(self.running(model)?, reporters),
            Access::Read => {
                let w = self.workspace(model)?;
                // A model that doesn't compile has no program, and no names to read.
                let names = self
                    .bridge
                    .program(w)
                    .map(|p| ModelNames::of_program(&p))
                    .unwrap_or_default();
                reading::observe(reporters, &names, |r| self.ask(w, r))
            }
        }
    }

    fn snapshot(&self, model: &Path, access: Access) -> Result<Vec<u8>, CallError> {
        // NetLogo's own PNG of its own drawing. `export-view` draws no random numbers.
        let _one = self.one_at_a_time.lock().unwrap();
        let w = match access {
            Access::Run => self.running(model)?,
            Access::Read => self.workspace(model)?,
        };
        let file = std::env::temp_dir().join(format!(
            "logos-serve-{}-{}.png",
            std::process::id(),
            self.next_id.fetch_add(1, Ordering::Relaxed)
        ));
        let command = format!(
            "export-view {}",
            logos_nlogox::widgets::netlogo_string(&file.to_string_lossy())
        );
        self.bridge
            .command_with_timeout(w, &command, LONG)
            .map_err(engine_error)?;
        self.drain_output(w);
        let png = std::fs::read(&file).map_err(engine_error);
        let _ = std::fs::remove_file(&file);
        png
    }

    fn apply(&self, model: &Path, dry_run: bool, _actor: &str) -> Result<ApplyResult, CallError> {
        let _one = self.one_at_a_time.lock().unwrap();
        let w = self.running(model)?;
        let (code, globals) = Self::model_code(model)?;
        let errors = self.bridge.check(w, &code).map_err(engine_error)?.errors;
        if !errors.is_empty() {
            return Ok(ApplyResult {
                applied: false,
                losses: Vec::new(),
                errors: errors.into_iter().map(|e| e.message).collect(),
            });
        }
        let r = self
            .bridge
            .recompile(w, &code, dry_run, Some(&globals))
            .map_err(engine_error)?;
        Ok(ApplyResult {
            applied: r.applied,
            losses: r
                .losses
                .iter()
                .map(|l| format!("{} {}", l.kind, l.name.to_lowercase()))
                .collect(),
            errors: Vec::new(),
        })
    }

    fn experiment_start(
        &self,
        model: &Path,
        experiment: &str,
        workers: Option<usize>,
        resume: bool,
        actor: &str,
    ) -> Result<String, CallError> {
        self.procs.start(model, experiment, workers, resume, actor)
    }

    fn experiment_progress(&self, id: &str) -> Result<ExperimentProgress, CallError> {
        self.procs.progress(id)
    }

    fn experiment_stop(&self, id: &str) -> Result<(), CallError> {
        self.procs.stop(id)
    }
}

/// Experiments as `logos run` child processes, on NetLogo or, with `native`, on the native
/// engine; the same results folders either way.
struct Procs {
    folder: PathBuf,
    native: bool,
    experiments: Mutex<HashMap<String, Started>>,
    next_id: AtomicU64,
}

impl Procs {
    fn new(folder: &Path, native: bool) -> Procs {
        Procs {
            folder: folder.to_path_buf(),
            native,
            experiments: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
        }
    }

    fn start(
        &self,
        model: &Path,
        experiment: &str,
        workers: Option<usize>,
        resume: bool,
        _actor: &str,
    ) -> Result<String, CallError> {
        // The same program as `logos run`, so the results are the same; arguments as a
        // list.
        let exe = std::env::current_exe().map_err(engine_error)?;
        let model_dir = model.parent().unwrap_or(&self.folder).to_path_buf();
        let (args, folder): (Vec<String>, PathBuf) = if resume {
            let folder =
                logos_experiment::results::newest(&model_dir, experiment).ok_or_else(|| {
                    CallError::not_found(format!(
                        "experiment {experiment} has no results to resume"
                    ))
                })?;
            (
                vec![
                    "run".into(),
                    "--resume".into(),
                    folder.to_string_lossy().into(),
                ],
                folder,
            )
        } else {
            let folder = model_dir.join("results").join(format!(
                "{}-{}",
                crate::run::folder_name(experiment),
                chrono::Local::now().format("%Y%m%d-%H%M%S")
            ));
            (
                vec![
                    "run".into(),
                    experiment.into(),
                    model_dir.to_string_lossy().into(),
                    "--out".into(),
                    folder.to_string_lossy().into(),
                ],
                folder,
            )
        };
        let mut args = args;
        if self.native && !resume {
            args.push("--engine".into());
            args.push("native".into());
        }
        if let Some(n) = workers {
            args.push("--workers".into());
            args.push(n.to_string());
        }
        let log = folder.with_extension("log");
        std::fs::create_dir_all(folder.parent().unwrap_or(&self.folder)).map_err(engine_error)?;
        let out = std::fs::File::create(&log).map_err(engine_error)?;
        let err = out.try_clone().map_err(engine_error)?;
        let child = Command::new(exe)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err)
            .spawn()
            .map_err(engine_error)?;
        let id = format!("e{}", self.next_id.fetch_add(1, Ordering::Relaxed));
        self.experiments.lock().unwrap().insert(
            id.clone(),
            Started {
                child,
                folder,
                stop_asked: false,
            },
        );
        Ok(id)
    }

    fn progress(&self, id: &str) -> Result<ExperimentProgress, CallError> {
        let mut all = self.experiments.lock().unwrap();
        let e = all
            .get_mut(id)
            .ok_or_else(|| CallError::not_found(format!("no experiment {id}")))?;
        let status = e.child.try_wait().map_err(engine_error)?;
        let (total, done, failed) = match ResultsDir::open(&e.folder) {
            Ok(r) => {
                let runs = r.saved_runs().unwrap_or_default();
                let failed = runs
                    .iter()
                    .filter(|r| r.reason == LabRunEnd::Failed)
                    .count() as u64;
                (r.meta.run_count, runs.len() as u64, failed)
            }
            Err(_) => (0, 0, 0),
        };
        let state = match status {
            None if e.stop_asked => "stopping",
            None => "running",
            Some(_) if e.stop_asked => "stopped",
            Some(s) if s.success() => "finished",
            Some(_) => "failed",
        };
        Ok(ExperimentProgress {
            state: state.into(),
            done,
            failed,
            total,
            results: e
                .folder
                .strip_prefix(&self.folder)
                .unwrap_or(&e.folder)
                .to_string_lossy()
                .replace('\\', "/"),
        })
    }

    fn stop(&self, id: &str) -> Result<(), CallError> {
        let mut all = self.experiments.lock().unwrap();
        let e = all
            .get_mut(id)
            .ok_or_else(|| CallError::not_found(format!("no experiment {id}")))?;
        e.stop_asked = true;
        // Runs in progress aren't saved; resuming runs them again.
        e.child.kill().map_err(engine_error)?;
        let _ = e.child.wait();
        Ok(())
    }
}

impl ExperimentRunner for Procs {
    fn start(
        &self,
        model: &Path,
        experiment: &str,
        workers: Option<usize>,
        resume: bool,
        actor: &str,
    ) -> Result<String, CallError> {
        Procs::start(self, model, experiment, workers, resume, actor)
    }

    fn progress(&self, id: &str) -> Result<ExperimentProgress, CallError> {
        Procs::progress(self, id)
    }

    fn stop(&self, id: &str) -> Result<(), CallError> {
        Procs::stop(self, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories() {
        assert_eq!(
            parse_categories("read, edit,run").unwrap(),
            [Category::Edit, Category::Run]
        );
        assert!(parse_categories("edit,delete").is_err());
        assert!(parse_categories("").unwrap().is_empty());
    }
}
