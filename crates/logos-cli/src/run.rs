//! `logos run`: run a BehaviorSpace experiment.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use logos_bridge_client::protocol::LoadedExperiment;
use logos_bridge_client::{Bridge, BridgeConfig, ClientError, EnvValue, find_netlogo_home};
use logos_experiment::native::{NativeOptions, ParallelMode};
use logos_experiment::provenance::{HashedFile, Provenance, RunRecord};
use logos_experiment::results::{ResultsDir, RunMeta};
use logos_experiment::runner::{
    ExperimentOutcome, ExperimentSource, RunHooks, RunOptions, RunOutcome, RunStart, RunnerError,
    run_on,
};
use logos_project::{EngineKind, PROJECT_FILE, ParallelSetting, Project, Role};
use logos_syntax::Language;

pub const USAGE: &str =
    "  logos run EXPERIMENT [FOLDER] [--workers N] [--setup-file FILE] [--out DIR]
            [--update-plots] [--engine KIND] [--parallel MODE] [--gpu | --no-gpu]
            [--jit | --no-jit] [--netlogo-let-quirk | --no-netlogo-let-quirk]
            [--record-llm] [--llm-cache] [--budget-tokens N]
            [--budget-cost X] [--calls-per-minute PROVIDER=N,...] [--strict]
  logos run --resume DIR [--workers N] [--parallel MODE] [--gpu | --no-gpu]
            [--jit | --no-jit]
  logos run --replay DIR [--workers N] [--out DIR]

  run            run a BehaviorSpace experiment of the model in FOLDER (default: the current
                 folder). Writes a results folder: table.csv (NetLogo's table output) as
                 runs finish, one file per finished run, and results.parquet at the end.
                 Ctrl-C stops the runs in progress after their current step; press it
                 again to quit at once.
    --workers N      runs at the same time (default: three quarters of the processors, as in
                     NetLogo)
    --setup-file F   read the experiment from a BehaviorSpace XML file instead of the model
    --out DIR        the results folder (default: FOLDER/results/EXPERIMENT-DATE-TIME)
    --update-plots   update plots during runs (off by default, as in headless NetLogo)
    --engine KIND    netlogo (the default) or native: which engine runs the model. Without it
                     the project's [engine] kind in logos.toml. A model the native engine
                     can't run yet (a primitive it lacks) runs on NetLogo, and the run says
                     why, unless --engine native was given: then the run is refused
    --parallel MODE  parallel mode on the native engine: off, exact or fast. exact runs the
                     asks whose agents draw no random numbers on several threads and gives
                     NetLogo's results. fast also runs the asks whose agents draw on several
                     threads, each agent drawing from a generator of its own: the results
                     are reproducible but differ from NetLogo's wherever agents draw, and
                     they are recorded as the fast mode's. Without it the project's [engine]
                     parallel in logos.toml (or the mode the resumed results were made in),
                     else off
    --gpu, --no-gpu  run diffuse and diffuse4 on a GPU on the native engine, with the same
                     results as on the CPU, or not. Without them the project's [engine] gpu,
                     else not. The run says which GPU it used, or why it used none
    --jit, --no-jit  compile the procedures that run often to machine code as they run, on
                     the native engine, with the same results, or not. Without them the
                     project's [engine] jit, else on under 64-bit Intel and AMD Windows and
                     Linux and off elsewhere. The run says how much was compiled and how
                     much still ran as before, or why none was
    --netlogo-let-quirk, --no-netlogo-let-quirk
                     on the native engine, give NetLogo 7.0.4's bug, or not: an anonymous
                     reporter's input with the name of a let from a block that has ended
                     reads that let instead of its value. Without them on, as NetLogo does
                     (or as the resumed results had it). The results record which
    --strict         exit with status 1 when any run finished with runtime errors, after
                     printing and writing everything as usual. Without it such a run still
                     exits 0, as NetLogo's BehaviorSpace does; the errors are counted in the
                     output and listed in table.csv and experiment.json either way
    --resume DIR     finish an interrupted experiment: run only the runs DIR doesn't have.
                     Refused if the engine, the model or an input file changed since
    --record-llm     record the model's language model calls with each run (in DIR/llm),
                     and seed each run so it can be replayed. Each worker gets its own
                     recording proxy (on NetLogo, its own NetLogo process)
    --replay DIR     run the runs recorded in DIR again, answering every language model
                     call from the recording, with the recorded seeds; stops at a call that
                     differs from the recording, and reports runs whose results differ
    --llm-cache      answer identical requests within the experiment from earlier answers
                     (for development runs; recorded in each run record)
    --budget-tokens N, --budget-cost X
                     start no further runs once N tokens or an estimated cost of X are used;
                     prices come from llm-prices.toml in Logos's configuration folder
    --max-llm-calls N, --max-llm-tokens N
                     a limit on one run's `llm:` calls (NetLogo's LLM extension on the
                     native engine) or tokens: the call that would pass it is not sent and
                     the run stops with an error naming the limit. Default: no limit.
                     (--budget-tokens is for the whole experiment and starts no further
                     runs; it doesn't stop a run in progress)
    --allow-llm-host HOST[:PORT]
                     a server a model's `llm:` calls may send text to (repeat for each;
                     the variable LOGOS_LLM_ALLOW_HOSTS, comma separated, adds more). The
                     computer's own servers need no allowing. A call to any other server
                     fails and names the flag; a replay (--replay) sends nothing
    --calls-per-minute P=N
                     at most N calls a minute to provider P (anthropic, openai, google,
                     ollama); calls wait for their turn
                     Budgets, the cache and the calls-per-minute limit record the calls too.
                     The experiment's [experiments.NAME.llm] settings in the model's
                     .experiments.toml apply, and these options override them";

struct Args {
    experiment: Option<String>,
    dir: PathBuf,
    workers: Option<usize>,
    setup_file: Option<PathBuf>,
    out: Option<PathBuf>,
    update_plots: bool,
    engine: Option<EngineKind>,
    parallel: Option<ParallelSetting>,
    gpu: Option<bool>,
    jit: Option<bool>,
    netlogo_let_quirk: Option<bool>,
    resume: Option<PathBuf>,
    record_llm: bool,
    replay: Option<PathBuf>,
    llm_cache: bool,
    budget_tokens: Option<u64>,
    budget_cost: Option<f64>,
    calls_per_minute: Vec<(String, u32)>,
    max_llm_calls: Option<u64>,
    max_llm_tokens: Option<u64>,
    allow_llm_hosts: Vec<String>,
    strict: bool,
}

fn parse(args: &[&str]) -> Result<Args, String> {
    let mut experiment = None;
    let mut dir = None;
    let mut workers = None;
    let mut setup_file = None;
    let mut out = None;
    let mut update_plots = false;
    let mut engine = None;
    let mut parallel = None;
    let mut gpu = None;
    let mut jit = None;
    let mut netlogo_let_quirk = None;
    let mut resume = None;
    let mut record_llm = false;
    let mut replay = None;
    let mut llm_cache = false;
    let mut budget_tokens = None;
    let mut budget_cost = None;
    let mut max_llm_calls = None;
    let mut max_llm_tokens = None;
    let mut allow_llm_hosts: Vec<String> = Vec::new();
    let mut calls_per_minute = Vec::new();
    let mut strict = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .map(|s| s.to_string())
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match *a {
            "--workers" => {
                let n: usize = value("--workers")?
                    .parse()
                    .map_err(|_| "--workers needs a number".to_owned())?;
                if n == 0 {
                    return Err("--workers must be at least 1".into());
                }
                workers = Some(n);
            }
            "--setup-file" => setup_file = Some(PathBuf::from(value("--setup-file")?)),
            "--out" => out = Some(PathBuf::from(value("--out")?)),
            "--resume" => resume = Some(PathBuf::from(value("--resume")?)),
            "--update-plots" => update_plots = true,
            "--engine" => {
                let k = value("--engine")?;
                engine = Some(
                    EngineKind::parse(&k)
                        .ok_or_else(|| format!("--engine is netlogo or native, not {k}"))?,
                );
            }
            "--parallel" => {
                let m = value("--parallel")?;
                parallel = Some(
                    ParallelSetting::parse(&m)
                        .ok_or_else(|| format!("--parallel is off, exact or fast, not {m}"))?,
                );
            }
            "--gpu" => gpu = Some(true),
            "--no-gpu" => gpu = Some(false),
            "--jit" => jit = Some(true),
            "--no-jit" => jit = Some(false),
            "--netlogo-let-quirk" => netlogo_let_quirk = Some(true),
            "--no-netlogo-let-quirk" => netlogo_let_quirk = Some(false),
            "--record-llm" => record_llm = true,
            "--llm-cache" => llm_cache = true,
            "--strict" => strict = true,
            "--budget-tokens" => {
                budget_tokens = Some(
                    value("--budget-tokens")?
                        .parse()
                        .map_err(|_| "--budget-tokens needs a number".to_owned())?,
                )
            }
            "--allow-llm-host" => allow_llm_hosts.push(value("--allow-llm-host")?.to_owned()),
            "--max-llm-calls" => {
                max_llm_calls = Some(
                    value("--max-llm-calls")?
                        .parse()
                        .map_err(|_| "--max-llm-calls needs a whole number".to_owned())?,
                )
            }
            "--max-llm-tokens" => {
                max_llm_tokens = Some(
                    value("--max-llm-tokens")?
                        .parse()
                        .map_err(|_| "--max-llm-tokens needs a whole number".to_owned())?,
                )
            }
            "--budget-cost" => {
                budget_cost = Some(
                    value("--budget-cost")?
                        .parse()
                        .map_err(|_| "--budget-cost needs a number".to_owned())?,
                )
            }
            "--calls-per-minute" => {
                for part in value("--calls-per-minute")?.split(',') {
                    let (p, n) = part
                        .split_once('=')
                        .ok_or("--calls-per-minute takes PROVIDER=N, for example anthropic=50")?;
                    let n: u32 = n
                        .trim()
                        .parse()
                        .map_err(|_| format!("--calls-per-minute: {n} isn't a number"))?;
                    calls_per_minute.push((p.trim().to_owned(), n));
                }
            }
            "--replay" => replay = Some(PathBuf::from(value("--replay")?)),
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            s if experiment.is_none() => experiment = Some(s.to_owned()),
            s if dir.is_none() => dir = Some(PathBuf::from(s)),
            s => return Err(format!("unexpected argument {s}")),
        }
    }
    if replay.is_some() {
        if experiment.is_some()
            || setup_file.is_some()
            || update_plots
            || resume.is_some()
            || record_llm
        {
            return Err(
                "--replay takes the experiment and its settings from the recorded results; \
                 only --workers and --out can be given with it"
                    .into(),
            );
        }
    } else if resume.is_some() {
        if experiment.is_some() || setup_file.is_some() || out.is_some() || update_plots {
            return Err(
                "--resume takes the experiment and its settings from the results folder; \
                 only --workers, --parallel, --gpu and --jit can be given with it"
                    .into(),
            );
        }
    } else if experiment.is_none() {
        return Err("name the experiment to run".into());
    }
    Ok(Args {
        experiment,
        dir: dir.unwrap_or_else(|| PathBuf::from(".")),
        workers,
        setup_file,
        out,
        update_plots,
        engine,
        parallel,
        gpu,
        jit,
        netlogo_let_quirk,
        resume,
        record_llm,
        replay,
        llm_cache,
        budget_tokens,
        budget_cost,
        calls_per_minute,
        max_llm_calls,
        max_llm_tokens,
        allow_llm_hosts,
        strict,
    })
}

/// NetLogo's default number of BehaviorSpace threads: three quarters of the processors.
fn default_workers() -> usize {
    let n = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    (n * 3 / 4).max(1)
}

/// A folder name for an experiment: letters, digits, `-` and `_`; anything else becomes `_`.
pub(crate) fn folder_name(experiment: &str) -> String {
    let s: String = experiment
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() { "experiment".into() } else { s }
}

/// The keys the Logos LLM bridge needs for its settings, found like the project's
/// secrets: at project scope, then user scope, then in the environment.
fn bridge_keys(dir: &Path) -> Vec<String> {
    logos_llm::bridge::BridgeSettings::load(dir)
        .ok()
        .flatten()
        .map(|s| s.key_names())
        .unwrap_or_default()
}

/// The names of the secrets the project declares, with the keys its language model settings
/// read.
fn declared_secret_names(project: &Project) -> Result<Vec<String>, String> {
    let declared = project.secrets().map_err(|e| e.to_string())?;
    let mut names: Vec<String> = declared
        .required
        .iter()
        .chain(&declared.optional)
        .cloned()
        .chain(bridge_keys(project.dir()))
        .collect();
    names.sort_unstable();
    names.dedup();
    Ok(names)
}

/// The values of the project's secrets, as environment variables for the bridge.
/// Fails if a required secret has no value.
pub(crate) fn secret_env(project: &Project) -> Result<Vec<(String, EnvValue)>, String> {
    secrets_for_run(project, true)
}

/// [`secret_env`]; a replay sends nothing to a provider, so it does not need the required
/// secrets (`require` is false) and runs without them.
fn secrets_for_run(project: &Project, require: bool) -> Result<Vec<(String, EnvValue)>, String> {
    let names = declared_secret_names(project)?;
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let declared = project.secrets().map_err(|e| e.to_string())?;
    let store = crate::secrets::store_for_run()?;
    let found = logos_secrets::resolve(store.as_ref(), project.id().as_deref(), &names)
        .map_err(|e| e.to_string())?;
    if require && let Some(missing) = declared.required.iter().find(|n| !found.contains_key(*n)) {
        return Err(format!(
            "the required secret {missing} has no value; store it with `logos secrets set {missing}`"
        ));
    }
    Ok(found
        .into_iter()
        .map(|(name, (value, _))| (name, EnvValue(value.reveal().to_owned())))
        .collect())
}

/// A path as recorded: relative to the project folder with `/` separators when inside it,
/// otherwise absolute.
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

/// What a run records about the engine that ran it: NetLogo's bridge and Java, or the native
/// engine, which has neither.
struct EngineIdentity {
    bridge_version: String,
    java_version: String,
    java_vendor: String,
}

impl EngineIdentity {
    fn bridge(hello: &logos_bridge_client::protocol::HelloResult) -> EngineIdentity {
        EngineIdentity {
            bridge_version: hello.bridge_version.clone(),
            java_version: hello.java_version.clone(),
            java_vendor: hello.java_vendor.clone(),
        }
    }

    fn native() -> EngineIdentity {
        EngineIdentity {
            bridge_version: "native".into(),
            java_version: "none".into(),
            java_vendor: "none".into(),
        }
    }
}

/// The engine and the files a run depends on: the model, `logos.toml`, the experiments
/// file, and every project file the model reads or runs, with its data dictionary. Output
/// files are left out.
fn provenance(
    project: &Project,
    project_dir: &Path,
    model: &Path,
    setup_file: Option<&Path>,
    engine: &EngineIdentity,
    netlogo_version: &str,
    secrets: Vec<String>,
) -> Result<Provenance, String> {
    let mut files = vec![HashedFile::new(
        &recorded_path(project_dir, model),
        "model",
        model,
    )];
    let toml = project_dir.join(PROJECT_FILE);
    if toml.is_file() {
        files.push(HashedFile::new(PROJECT_FILE, "project", &toml));
    }
    if let Some(s) = setup_file {
        files.push(HashedFile::new(
            &recorded_path(project_dir, s),
            "experiments",
            s,
        ));
    }
    for f in project.files().map_err(|e| e.to_string())? {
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
    files.dedup_by(|a, b| a.path == b.path);
    Ok(Provenance {
        logos_version: env!("CARGO_PKG_VERSION").to_owned(),
        netlogo_version: netlogo_version.to_owned(),
        engine: None,
        tool: None,
        tool_version: None,
        netlogo_let_quirk: None,
        bridge_version: engine.bridge_version.clone(),
        java_version: engine.java_version.clone(),
        java_vendor: engine.java_vendor.clone(),
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
        files,
        secrets,
    }
    .with_engine())
}

fn open_project(dir: &Path) -> Result<Project, String> {
    if dir.join(PROJECT_FILE).exists() {
        Project::open(dir).map_err(|e| e.to_string())
    } else {
        crate::check::detected_project(dir)
    }
}

/// The project's Python for the `py` extension on the native engine: its `[python]
/// interpreter` when the user confirmed it in the app (one written outside the app is held,
/// never started). The command line has no Settings of its own; without one `py:python3`
/// finds a Python as NetLogo does.
fn project_python(project: &Project) -> logos_experiment::native::PythonSetting {
    use logos_project::confirmed::Interpreter;
    let mut python = logos_experiment::native::PythonSetting::default();
    match logos_project::confirmed::interpreter_for(logos_secrets::config_dir().as_deref(), project)
    {
        Interpreter::Confirmed(i) => {
            let named = Path::new(&i);
            python.project = Some(if named.is_relative() && named.components().count() > 1 {
                project.dir().join(named).display().to_string()
            } else {
                i
            });
        }
        Interpreter::Held(i) | Interpreter::Network(i) => python.held = Some(i),
        Interpreter::Path => {}
    }
    python
}

fn absolute(p: &Path) -> Result<PathBuf, String> {
    std::path::absolute(p).map_err(|e| format!("{}: {e}", p.display()))
}

/// Set by the first Ctrl-C; a second one quits at once.
static CANCEL: AtomicBool = AtomicBool::new(false);

fn install_ctrl_c() {
    let _ = ctrlc::set_handler(|| {
        if CANCEL.swap(true, Ordering::SeqCst) {
            eprintln!("\nQuitting. Runs in progress are lost; finished runs are saved.");
            std::process::exit(130);
        }
        eprintln!(
            "\nStopping after the current step of each run in progress. Press Ctrl-C again \
             to quit at once."
        );
    });
}

/// What `logos run` does around each run: the results folder, the table, run records and
/// progress lines, and with recording or replay on, the language model calls.
struct Hooks<'a> {
    out_dir: &'a Path,
    model: &'a Path,
    project_dir: &'a Path,
    setup_file: Option<&'a Path>,
    netlogo_version: &'a str,
    update_plots: bool,
    provenance: &'a Provenance,
    resume_meta: Option<RunMeta>,
    saved: &'a [logos_bridge_client::protocol::LabRunResult],
    workers: usize,
    /// Whether the runs are on the native engine.
    native: bool,
    llm: Option<&'a logos_experiment::llm::Llm>,
    /// For each native worker, its Python's proxy settings and the project's secrets.
    python_env: Vec<Vec<(String, String)>>,
    output: Mutex<Option<Output>>,
    failure: Mutex<Option<String>>,
    total: Mutex<usize>,
    done: Mutex<usize>,
}

struct Output {
    results: ResultsDir,
    table: logos_experiment::table::TableWriter<std::io::BufWriter<std::fs::File>>,
}

impl Hooks<'_> {
    fn fail(&self, e: String) {
        self.failure.lock().unwrap().get_or_insert(e);
        CANCEL.store(true, Ordering::SeqCst);
    }
}

impl RunHooks for Hooks<'_> {
    fn python_env(&self, worker: usize) -> Vec<(String, String)> {
        self.python_env.get(worker).cloned().unwrap_or_default()
    }

    fn started(&self, e: &LoadedExperiment, runs: &[u64]) {
        *self.total.lock().unwrap() = runs.len();
        if let Some(llm) = self.llm {
            llm.experiment_loaded(&e.variables);
        }
        let setup = || -> Result<Output, String> {
            let results = match &self.resume_meta {
                Some(meta) => {
                    meta.check(e).map_err(|e| e.to_string())?;
                    ResultsDir::open(self.out_dir).map_err(|e| e.to_string())?
                }
                None => ResultsDir::create(
                    self.out_dir,
                    RunMeta {
                        experiment: e.name.clone(),
                        model: self.model.to_owned(),
                        project: self.project_dir.to_owned(),
                        setup_file: self.setup_file.map(Path::to_owned),
                        netlogo_version: self.netlogo_version.to_owned(),
                        run_count: e.runs.len() as u64,
                        variables: e.variables.clone(),
                        metrics: e.metrics.clone(),
                        update_plots: self.update_plots,
                        created: chrono::Local::now().to_rfc3339(),
                        provenance: Some(self.provenance.clone()),
                        measuring: None,
                    },
                )
                .map_err(|e| e.to_string())?,
            };
            let table = results
                .start_table(e, self.saved)
                .map_err(|e| e.to_string())?;
            Ok(Output { results, table })
        };
        match setup() {
            Ok(o) => *self.output.lock().unwrap() = Some(o),
            Err(msg) => self.fail(msg),
        }
        if !self.saved.is_empty() {
            println!(
                "Resuming {}: {} of {} runs already done",
                e.name,
                self.saved.len(),
                e.runs.len()
            );
        }
        let what = match self.llm {
            Some(l) if l.mode() == "replay" => ", replaying the recorded language model calls",
            Some(l) if l.counts_only() => ", counting language model tokens",
            Some(_) => ", recording language model calls",
            None => "",
        };
        println!(
            "Running {}: {} runs on {} workspace(s){what}. Results: {}",
            e.name,
            runs.len(),
            self.workers.min(runs.len()).max(1),
            self.out_dir.display()
        );
    }

    fn before_run(&self, worker: usize, run: u64) -> Result<RunStart, String> {
        match self.llm {
            Some(llm) => Ok(RunStart {
                seed: llm.before_run(worker, run)?,
            }),
            None => Ok(RunStart::default()),
        }
    }

    fn should_stop(&self, worker: usize) -> bool {
        self.llm.is_some_and(|l| l.should_stop(worker))
    }

    // NetLogo's LLM extension, recorded on NetLogo through its configuration's addresses:
    // the recording's overlays for the worker's NetLogo.
    #[cfg(feature = "llm-and-publishing")]
    fn netlogo_rewrite(
        &self,
        worker: usize,
        model: &Path,
    ) -> Result<Option<logos_experiment::llm::Rewrite>, String> {
        self.llm
            .map_or(Ok(None), |l| l.netlogo_rewrite(worker, model))
    }

    fn note(&self, line: &str) {
        println!("{line}");
    }

    fn done(&self, e: &LoadedExperiment, o: &RunOutcome) {
        let r = &o.result;
        let (seed, llm) = match self.llm {
            Some(l) => match l.after_run(o.worker, r.run_number, r.raw.get("measurements")) {
                Ok((seed, summary)) => (seed, Some(summary)),
                Err(e) => {
                    self.fail(e);
                    (None, None)
                }
            },
            None => (None, None),
        };
        if let Some(m) = self.llm.and_then(|l| l.mismatch.lock().unwrap().clone()) {
            self.fail(format!("replay stopped: {m}"));
        }
        if r.reason == logos_bridge_client::protocol::LabRunEnd::Halted {
            println!(
                "  run {:>4}  stopped after {} steps; not saved",
                r.run_number, r.steps
            );
            return;
        }
        if let Some(out) = self.output.lock().unwrap().as_mut() {
            let ended = chrono::Local::now();
            let started = ended - chrono::Duration::milliseconds(r.elapsed_millis.round() as i64);
            let record = RunRecord {
                run_number: r.run_number,
                started: started.to_rfc3339_opts(chrono::SecondsFormat::Millis, false),
                ended: ended.to_rfc3339_opts(chrono::SecondsFormat::Millis, false),
                worker: o.worker,
                random_seed: r
                    .settings
                    .iter()
                    .find(|s| s.name.eq_ignore_ascii_case("random-seed"))
                    .map(|s| s.cell.text.clone()),
                seed,
                llm: llm.clone(),
                design: None,
                provenance: self.provenance.clone(),
            };
            let saved = out.results.save_run(r, &record).map_err(|e| e.to_string());
            let written = out.table.write_run(r).map_err(|e| e.to_string());
            if let Err(e) = saved.and(written) {
                self.fail(e);
            }
        }
        let n = {
            let mut d = self.done.lock().unwrap();
            *d += 1;
            *d
        };
        let calls = llm
            .as_ref()
            .map(|l| format!("  {} call(s)", l.calls))
            .unwrap_or_default();
        println!(
            "  run {:>4}  {:>5}/{}  {:>7} steps  {:>8.1} s{calls}{}",
            r.run_number,
            n,
            self.total.lock().unwrap(),
            r.steps,
            r.elapsed_millis / 1000.0,
            if r.errors.is_empty() {
                String::new()
            } else {
                format!("  {} error(s)", r.errors.len())
            }
        );
        for e in &r.errors {
            println!(
                "        {}: {}",
                e.kind,
                e.message.lines().next().unwrap_or("")
            );
        }
        // A run the native engine couldn't go on with where NetLogo would: no more runs
        // start, and the message says how to run the experiment on NetLogo.
        if self.native
            && let Some(gap) = r
                .errors
                .iter()
                .find(|x| logos_experiment::native::is_native_gap(&x.message))
        {
            self.fail(native_gap_message(
                r.run_number,
                &gap.message,
                self.model,
                &e.name,
            ));
        }
    }
}

/// Why `logos run` stopped when the native engine couldn't go on, and how to run the
/// experiment on NetLogo instead.
fn native_gap_message(run: u64, reason: &str, model: &Path, experiment: &str) -> String {
    format!(
        "the native engine stopped at run {run}: {}\nNetLogo runs this model. To run the \
         experiment there: logos run \"{}\" \"{experiment}\" --engine netlogo",
        reason.lines().next().unwrap_or("").trim(),
        model.display()
    )
}

pub fn run(args: &[&str]) -> Result<(), String> {
    let a = parse(args)?;
    let Origin {
        project_dir,
        model,
        experiment,
        setup_file,
        update_plots,
        resume,
        replay,
    } = Origin::of(&a)?;
    let recorded = replay
        .as_ref()
        .map(logos_experiment::llm::Recorded::open)
        .transpose()?;
    let replay_runs = recorded.as_ref().map(logos_experiment::llm::Recorded::runs);
    // A resumed experiment that was recording goes on recording.
    let record_llm = a.record_llm
        || resume
            .as_ref()
            .is_some_and(|r| r.path().join(logos_llm::record::LLM_DIR).is_dir());
    let project = open_project(&project_dir)?;
    let earlier = resume.as_ref().or(replay.as_ref());
    let (native, native_options) = choose_engine(&a, &project, &project_dir, &model, earlier)?;
    // Suggest the native engine only where `--engine native` would be taken: not for resumed
    // or replayed results, nor when the native engine was asked for and can't run the model.
    let suggest_native = earlier.is_none()
        && match a.engine {
            Some(engine) => engine == EngineKind::NetLogo,
            None => !matches!(project.engine_kind(), Ok(Some(EngineKind::Native))),
        };
    let (version, config, secret_names) =
        netlogo_config(&project, native.is_some(), replay.is_none(), suggest_native)?;
    let env: &[(String, EnvValue)] = config.as_ref().map(|c| c.env.as_slice()).unwrap_or(&[]);

    let out_dir = results_folder(
        &a,
        &project_dir,
        &experiment,
        resume.as_ref(),
        replay.is_some(),
    )?;
    let saved = match &resume {
        Some(r) => r.saved_runs().map_err(|e| e.to_string())?,
        None => Vec::new(),
    };
    let workers = a.workers.unwrap_or_else(default_workers);

    let llm_settings = llm_settings(&a, &model, &experiment, record_llm);
    let config_dir = logos_secrets::config_dir();
    let controls = (llm_settings.needs_proxy() && recorded.is_none()).then(|| {
        let prices = config_dir
            .as_ref()
            .map(|d| logos_llm::Prices::load(&d.join("llm-prices.toml")))
            .unwrap_or_default();
        std::sync::Arc::new(logos_llm::Controls::new(llm_settings.clone(), prices, None))
    });

    let recording = llm_settings.needs_proxy() || recorded.is_some();
    // A model that calls a language model counts the calls and tokens of every run, recorded
    // or not; the counting proxy stores nothing and changes nothing about the run.
    let counting = !recording
        && replay.is_none()
        && logos_experiment::llm::likely_calls_language_model(&project_dir, &model);
    let llm_on = recording || counting;
    // The native engine's Python gets the project's secrets as NetLogo's does, with its
    // worker's proxy (below), and their values are kept out of the recordings.
    let native_env = if native.is_some() && llm_on {
        secrets_for_run(&project, replay.is_none())?
    } else {
        Vec::new()
    };
    let env = if native.is_some() {
        &native_env[..]
    } else {
        env
    };
    // A replay sends nothing to a provider, but the model's client library may refuse to start
    // without a key: unset or empty keys get a placeholder, which nothing ever sends.
    let replay_env;
    let env = if replay.is_some() {
        replay_env = logos_experiment::llm::with_replay_placeholders(
            env,
            &declared_secret_names(&project)?,
            &|name| std::env::var(name).ok(),
        );
        &replay_env[..]
    } else {
        env
    };
    install_ctrl_c();
    // With recording or replay, each worker gets its own NetLogo process and proxy.
    let llm = if llm_on {
        let helper = config_dir.as_ref().map(|d| d.join("python"));
        Some(if counting {
            logos_experiment::llm::Llm::start_counting(workers, &out_dir, env, helper.as_deref())?
        } else {
            logos_experiment::llm::Llm::start(
                workers,
                &out_dir,
                env,
                recorded,
                controls.clone(),
                helper.as_deref(),
            )?
        })
    } else {
        None
    };
    let count = if native.is_some() {
        0
    } else if llm.is_some() {
        workers.max(1)
    } else {
        1
    };
    let bridges = start_bridges(config.as_ref(), llm.as_ref(), count, env)?;
    let (netlogo_version, identity) = match bridges.first() {
        Some(bridge) => (
            bridge
                .hello()
                .netlogo_version
                .clone()
                .unwrap_or_else(|| version.clone()),
            EngineIdentity::bridge(bridge.hello()),
        ),
        None => (
            logos_experiment::native::version_label(&native_options),
            EngineIdentity::native(),
        ),
    };
    let mut provenance = provenance(
        &project,
        &project_dir,
        &model,
        setup_file.as_deref(),
        &identity,
        &netlogo_version,
        secret_names,
    )?;
    provenance.netlogo_let_quirk = native.is_some().then_some(native_options.netlogo_let_quirk);
    if let Err(e) = same_inputs(resume.as_ref(), replay.as_ref(), &provenance) {
        for b in bridges {
            let _ = b.shutdown();
        }
        return Err(e);
    }
    let source = ExperimentSource {
        model: model.clone(),
        name: experiment.clone(),
        file: setup_file.clone(),
    };
    let options = RunOptions {
        workers,
        update_plots,
        skip: runs_to_skip(
            &saved,
            replay.as_ref().map_or(0, |r| r.meta.run_count),
            replay_runs.as_deref(),
        ),
        cancel: Some(&CANCEL),
        native: native_options,
        ..RunOptions::default()
    };
    let hooks = Hooks {
        out_dir: &out_dir,
        model: &model,
        project_dir: &project_dir,
        setup_file: setup_file.as_deref(),
        netlogo_version: &netlogo_version,
        update_plots,
        provenance: &provenance,
        resume_meta: resume.as_ref().map(|r| r.meta.clone()),
        saved: &saved,
        workers: if native.is_some() {
            workers
        } else {
            count.max(if llm.is_some() { 1 } else { workers })
        },
        native: native.is_some(),
        llm: llm.as_ref(),
        // Each native worker's Python reaches its own proxy, as each NetLogo process does.
        python_env: match (&native, &llm) {
            (Some(_), Some(l)) => (0..workers)
                .map(|w| {
                    l.bridge_env(w, env)
                        .into_iter()
                        .map(|(k, v)| (k, v.0))
                        .collect()
                })
                .collect(),
            _ => Vec::new(),
        },
        output: Mutex::new(None),
        failure: Mutex::new(None),
        total: Mutex::new(0),
        done: Mutex::new(0),
    };
    let refs: Vec<&Bridge> = bridges.iter().collect();
    let outcome = match &native {
        Some(language) => {
            println!("Running on the native engine.");
            logos_experiment::native::run_native(language, &source, &options, &hooks)
        }
        None => run_on(&refs, &source, &options, &hooks),
    };
    if let Some(l) = &llm
        && let Err(e) = l.finish()
    {
        hooks.fail(e);
    }
    drop(refs);
    for b in bridges {
        let _ = b.shutdown();
    }
    let outcome = outcome.map_err(describe_error)?;
    if let Some(e) = hooks.failure.into_inner().unwrap() {
        return Err(e);
    }
    for (when, e) in [
        ("pre-experiment", &outcome.pre_experiment_error),
        ("post-experiment", &outcome.post_experiment_error),
    ] {
        if let Some(e) = e {
            println!("Error in the {when} commands: {}: {}", e.kind, e.message);
        }
    }
    let Some(out) = hooks.output.into_inner().unwrap() else {
        return Err("the results folder was not set up".into());
    };
    drop(out.table);
    report_stopped(&outcome, &out_dir)?;
    // A replay succeeds only when every recorded run was replayed.
    let incomplete = match &replay_runs {
        Some(recorded) => {
            let done = out.results.saved_runs().map_err(|e| e.to_string())?;
            logos_experiment::llm::incomplete_replay(
                recorded,
                &done.iter().map(|r| r.run_number).collect::<Vec<_>>(),
                outcome.stopped_because.as_deref(),
            )
        }
        None => None,
    };
    report_llm_use(
        controls.as_deref(),
        llm.as_ref(),
        &out_dir,
        incomplete.is_none(),
    );
    if let Some(e) = incomplete {
        return Err(e);
    }
    let expected_saved = {
        let all = outcome.experiment.runs.len();
        all - options.skip.len().min(all) + saved.len()
    };
    let with_errors = report_results(
        &out.results,
        &outcome,
        expected_saved,
        replay.is_some(),
        &out_dir,
    )?;
    if a.strict && with_errors > 0 {
        return Err(format!(
            "{with_errors} run(s) finished with runtime errors (--strict)"
        ));
    }
    Ok(())
}

/// Where an experiment's settings come from: the project and the arguments for a new one,
/// the results folder for a resumed or replayed one.
struct Origin {
    project_dir: PathBuf,
    model: PathBuf,
    experiment: String,
    setup_file: Option<PathBuf>,
    update_plots: bool,
    /// The results being resumed.
    resume: Option<ResultsDir>,
    /// The results being replayed.
    replay: Option<ResultsDir>,
}

impl Origin {
    fn of(a: &Args) -> Result<Origin, String> {
        // A new experiment: everything from the project and the arguments. A resumed or
        // replayed one: everything from the results folder.
        let from_folder = a.resume.as_ref().or(a.replay.as_ref());
        let (project_dir, model, experiment, setup_file, update_plots, from) = match from_folder {
            Some(dir) => {
                let r = ResultsDir::open(dir).map_err(|e| e.to_string())?;
                let m = r.meta.clone();
                (
                    m.project,
                    m.model,
                    m.experiment,
                    m.setup_file,
                    m.update_plots,
                    Some(r),
                )
            }
            None => {
                let project = open_project(&a.dir)?;
                let model = absolute(&project.model_path().map_err(|e| e.to_string())?)?;
                let setup = a.setup_file.as_deref().map(absolute).transpose()?;
                (
                    absolute(&a.dir)?,
                    model,
                    a.experiment.clone().unwrap_or_default(),
                    setup,
                    a.update_plots,
                    None,
                )
            }
        };
        let (resume, replay) = if a.replay.is_some() {
            (None, from)
        } else {
            (from, None)
        };
        Ok(Origin {
            project_dir,
            model,
            experiment,
            setup_file,
            update_plots,
            resume,
            replay,
        })
    }
}

/// The engine and its options. `earlier` is the results being resumed or replayed.
fn choose_engine(
    a: &Args,
    project: &Project,
    project_dir: &Path,
    model: &Path,
    earlier: Option<&ResultsDir>,
) -> Result<(Option<Arc<Language>>, NativeOptions), String> {
    // The engine: the option, else the engine the results being resumed were made
    // on, else the project's `[engine] kind`, else NetLogo. A model the native engine can't
    // run runs on NetLogo, unless the option or the results insisted.
    let from_results = earlier.and_then(|r| {
        let p = r.meta.provenance.as_ref()?;
        Some(
            if logos_experiment::native::is_native_version(&p.netlogo_version) {
                EngineKind::Native
            } else {
                EngineKind::NetLogo
            },
        )
    });
    let asked = a
        .engine
        .or(from_results)
        .or(project.engine_kind().map_err(|e| e.to_string())?)
        .unwrap_or_default();
    let selection = logos_experiment::native::select(
        asked == EngineKind::Native,
        a.engine.is_some() || from_results.is_some(),
        project_dir,
        model,
        None,
    )?;
    if let Some(why) = &selection.fallback {
        println!("Running on NetLogo instead of the native engine: {why}.");
    }
    let native = selection.native;
    // Parallel mode and the GPU: the options, else for parallel mode the mode the
    // results being resumed were made in, else the project's `[engine]` keys, else off.
    let parallel = a
        .parallel
        .or(earlier.and_then(|r| {
            let p = r.meta.provenance.as_ref()?;
            logos_experiment::native::is_fast_parallel_version(&p.netlogo_version)
                .then_some(ParallelSetting::Fast)
        }))
        .or(project.engine_parallel().map_err(|e| e.to_string())?)
        .unwrap_or_default();
    let gpu = a
        .gpu
        .or(project.engine_gpu().map_err(|e| e.to_string())?)
        .unwrap_or(false);
    // Machine code as someone chose it: the command line, then the project. `None` is the
    // default.
    let jit_chosen = a.jit.or(project.engine_jit().map_err(|e| e.to_string())?);
    let jit = jit_chosen.unwrap_or_else(logos_experiment::native::jit_default);
    // NetLogo's reporter input bug: the command line, then what the results being resumed
    // or replayed had, else on.
    let netlogo_let_quirk = a
        .netlogo_let_quirk
        .or(earlier.and_then(|r| r.meta.provenance.as_ref()?.netlogo_let_quirk))
        .unwrap_or(true);
    let native_options = NativeOptions {
        netlogo_let_quirk,
        parallel: match parallel {
            ParallelSetting::Off => None,
            ParallelSetting::Exact => Some(ParallelMode::Exact),
            ParallelSetting::Fast => Some(ParallelMode::Fast),
        },
        gpu,
        jit,
        python: native_python(a, project),
    };
    // Said only for what someone asked for: machine code that is on by default isn't.
    if native.is_none() && (native_options.parallel.is_some() || gpu || jit_chosen == Some(true)) {
        println!(
            "Parallel mode, GPU diffusion and machine code are for the native engine; this experiment runs on NetLogo without them."
        );
    }
    if native.is_none() && !netlogo_let_quirk {
        println!(
            "NetLogo's reporter input bug can only be turned off on the native engine; this experiment runs on NetLogo, which has it."
        );
    }
    Ok((native, native_options))
}

/// The native engine's Python: the project's, with the limits and servers for `llm:` calls.
fn native_python(a: &Args, project: &Project) -> logos_experiment::native::PythonSetting {
    let mut python = project_python(project);
    // The native engine's own limit on one run's `llm:` calls and tokens.
    if let Some(n) = a.max_llm_calls {
        python
            .env
            .push(("LOGOS_LLM_MAX_CALLS".into(), n.to_string()));
    }
    if let Some(n) = a.max_llm_tokens {
        python
            .env
            .push(("LOGOS_LLM_MAX_TOKENS".into(), n.to_string()));
    }
    // The servers `llm:` may send to: `--allow-llm-host` and, for a script, the
    // variable of the same purpose. Nothing is asked without a window.
    let mut hosts = a.allow_llm_hosts.clone();
    if let Ok(v) = std::env::var("LOGOS_LLM_ALLOW_HOSTS") {
        hosts.extend(v.split(',').map(str::to_owned));
    }
    if !hosts.is_empty() {
        python
            .env
            .push(("LOGOS_LLM_ALLOW_HOSTS".into(), hosts.join(",")));
    }
    python
}

/// The project's NetLogo version and, when NetLogo runs the model, the bridge's settings with
/// the project's secrets and their names. A replay sends nothing to a provider, so it does not
/// need the required secrets (`require_secrets` is false).
fn netlogo_config(
    project: &Project,
    native: bool,
    require_secrets: bool,
    suggest_native: bool,
) -> Result<(String, Option<BridgeConfig>, Vec<String>), String> {
    let version = project
        .engine()
        .and_then(|e| e.strip_prefix("netlogo-").map(str::to_owned))
        .unwrap_or_else(|| "7.0.4".into());
    let (config, secret_names) = if native {
        (None, Vec::new())
    } else {
        let home = find_netlogo_home(&version).ok_or_else(|| {
            let missing = format!("NetLogo {version} not found");
            if suggest_native {
                format!(
                    "{missing}. To run on the native engine, which needs neither NetLogo nor \
                     Java, add --engine native to this command (or set kind = \"native\" under \
                     [engine] in logos.toml). To run on NetLogo, install it or set \
                     LOGOS_NETLOGO_HOME."
                )
            } else {
                format!("{missing}; install it or set LOGOS_NETLOGO_HOME")
            }
        })?;
        let jar = crate::check::bridge_jar().ok_or(
            "bridge jar not found; build it (cd bridge; .\\gradlew.bat jar) or set LOGOS_BRIDGE_JAR",
        )?;
        let mut config = BridgeConfig::new(home, &version, jar);
        config.env = secrets_for_run(project, require_secrets)?;
        let names: Vec<String> = config.env.iter().map(|(n, _)| n.clone()).collect();
        (Some(config), names)
    };
    Ok((version, config, secret_names))
}

/// The folder the results go in: the one being resumed, `--out`, or a new one in the
/// project's `results` folder. A new experiment never writes over earlier results.
fn results_folder(
    a: &Args,
    project_dir: &Path,
    experiment: &str,
    resume: Option<&ResultsDir>,
    replaying: bool,
) -> Result<PathBuf, String> {
    let out_dir = match (resume, &a.out) {
        (Some(r), _) => r.path().to_owned(),
        (None, Some(d)) => d.clone(),
        (None, None) => {
            logos_experiment::results::unused_path(project_dir.join("results").join(format!(
                "{}-{}{}",
                folder_name(experiment),
                if replaying { "replay-" } else { "" },
                chrono::Local::now().format("%Y%m%d-%H%M%S")
            )))
        }
    };
    if resume.is_none()
        && out_dir
            .join(logos_experiment::results::EXPERIMENT_FILE)
            .exists()
    {
        return Err(format!(
            "{} already holds results; resume them with --resume or choose another --out folder",
            out_dir.display()
        ));
    }
    Ok(out_dir)
}

/// The language model settings: the experiment's settings file, then the options.
fn llm_settings(
    a: &Args,
    model: &Path,
    experiment: &str,
    record_llm: bool,
) -> logos_llm::LlmSettings {
    let mut llm_settings = logos_llm::LlmSettings::load(model, experiment);
    llm_settings.record |= record_llm;
    llm_settings.cache |= a.llm_cache;
    if a.budget_tokens.is_some() {
        llm_settings.max_tokens = a.budget_tokens;
    }
    if a.budget_cost.is_some() {
        llm_settings.max_cost = a.budget_cost;
    }
    for (p, n) in &a.calls_per_minute {
        llm_settings.calls_per_minute.insert(p.clone(), *n);
    }
    llm_settings
}

/// Starts `count` NetLogo processes, each with its worker's proxy when `llm` is on. If one
/// fails, those already started are shut down.
fn start_bridges(
    config: Option<&BridgeConfig>,
    llm: Option<&logos_experiment::llm::Llm>,
    count: usize,
    env: &[(String, EnvValue)],
) -> Result<Vec<Bridge>, String> {
    let mut bridges = Vec::new();
    for w in 0..count {
        let mut c = config
            .cloned()
            .expect("a bridge config when NetLogo runs the model");
        if let Some(l) = llm {
            c.env = l.bridge_env(w, env);
        }
        match Bridge::spawn(&c) {
            Ok(b) => bridges.push(b),
            Err(e) => {
                for b in bridges {
                    let _ = b.shutdown();
                }
                return Err(format!("bridge failed to start: {e}"));
            }
        }
    }
    Ok(bridges)
}

/// Results resumed or replayed must have been made with the same inputs as `now`.
fn same_inputs(
    resume: Option<&ResultsDir>,
    replay: Option<&ResultsDir>,
    now: &Provenance,
) -> Result<(), String> {
    if let Some((then, what)) = resume
        .map(|r| (r, "resumed"))
        .or(replay.map(|r| (r, "replayed")))
        .and_then(|(r, what)| r.meta.provenance.as_ref().map(|p| (p, what)))
    {
        let changed = then.differences(now);
        if !changed.is_empty() {
            return Err(format!(
                "these results were made with different inputs, so they can't be {what}: {}",
                changed.join("; ")
            ));
        }
    }
    Ok(())
}

/// The runs not to run: those already saved, and in a replay those there are no recordings of
/// (of `all` the experiment has).
fn runs_to_skip(
    saved: &[logos_bridge_client::protocol::LabRunResult],
    all: u64,
    replay_runs: Option<&[u64]>,
) -> std::collections::BTreeSet<u64> {
    // A replay runs the runs there are recordings of.
    let mut skip: std::collections::BTreeSet<u64> = saved.iter().map(|r| r.run_number).collect();
    if let Some(runs) = replay_runs {
        skip.extend((1..=all).filter(|n| !runs.contains(n)));
    }
    skip
}

/// When the runs stopped early (a budget ran out), says why and lists the runs not started.
fn report_stopped(outcome: &ExperimentOutcome, out_dir: &Path) -> Result<(), String> {
    if let Some(why) = &outcome.stopped_because {
        println!(
            "Stopped starting runs: {why}. Not started: {} run(s); listed in {}",
            outcome.not_started.len(),
            out_dir.join(logos_experiment::llm::SKIPPED_FILE).display()
        );
        if let Err(e) = logos_experiment::llm::write_skipped(out_dir, &outcome.not_started, why) {
            return Err(format!("cannot list the skipped runs: {e}"));
        }
    }
    Ok(())
}

/// The language model's estimated cost, calls and tokens, and in a replay which runs gave
/// results different from the recording.
fn report_llm_use(
    controls: Option<&logos_llm::Controls>,
    llm: Option<&logos_experiment::llm::Llm>,
    out_dir: &Path,
    complete: bool,
) {
    if let Some(c) = controls {
        let u = c.usage();
        if u.cost > 0.0 || u.unpriced_calls > 0 {
            println!(
                "Estimated cost: {:.4} {}{}",
                u.cost,
                c.currency(),
                if u.unpriced_calls > 0 {
                    format!(
                        " ({} call(s) have no price in llm-prices.toml and aren't counted)",
                        u.unpriced_calls
                    )
                } else {
                    String::new()
                }
            );
        }
    }
    if let Some(l) = llm {
        if l.counts_only() {
            println!(
                "{}. Counts: {}",
                l.usage_line(),
                out_dir.join(logos_llm::USAGE_FILE).display()
            );
        } else {
            let t = logos_experiment::llm::totals(out_dir);
            println!(
                "Language model calls: {} ({} input and {} output tokens). Calls: {}",
                t.get("calls").unwrap_or(&0),
                t.get("input tokens").unwrap_or(&0),
                t.get("output tokens").unwrap_or(&0),
                out_dir.join(logos_llm::record::LLM_DIR).display()
            );
            if l.mode() == "record" {
                println!(
                    "Token counts by run, agent and tick: {}",
                    out_dir.join(logos_llm::USAGE_FILE).display()
                );
            }
        }
    }
    if let Some(l) = llm
        && l.mode() == "replay"
    {
        let differing = l.differing.lock().unwrap().clone();
        if differing.is_empty() {
            if complete {
                println!("Every replayed run gave the recorded results.");
            }
        } else {
            println!(
                "These replayed runs gave results different from the recording: {}",
                differing
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }
}

/// How the experiment ended: unfinished (with how to resume it), a partial replay, or done,
/// with the Parquet of the whole experiment written. Returns how many saved runs had runtime
/// errors. `expected_saved` is how many runs should
/// be saved: those not skipped, and those saved before.
fn report_results(
    results: &ResultsDir,
    outcome: &ExperimentOutcome,
    expected_saved: usize,
    replaying: bool,
    out_dir: &Path,
) -> Result<usize, String> {
    let saved_now = results.saved_runs().map_err(|e| e.to_string())?;
    let with_errors = saved_now.iter().filter(|r| !r.errors.is_empty()).count();
    let all = outcome.experiment.runs.len();
    if saved_now.len() < expected_saved.max(if replaying { 0 } else { all }) {
        println!(
            "Stopped with {} of {all} runs done. To finish: logos run --resume \"{}\"",
            saved_now.len(),
            out_dir.display()
        );
        return Ok(with_errors);
    }
    if replaying && saved_now.len() < all {
        // A replay of some runs: no Parquet of the whole experiment.
        println!(
            "{} run(s) replayed of the experiment's {all}; the others have no recording. Table: {}",
            saved_now.len(),
            out_dir
                .join(logos_experiment::results::TABLE_FILE)
                .display()
        );
        return Ok(with_errors);
    }
    let parquet = results
        .write_parquet(&outcome.experiment)
        .map_err(|e| e.to_string())?;
    println!(
        "{all} run(s) done in {:.1} s{}.\n  Table: {}\n  Parquet: {}",
        outcome.elapsed.as_secs_f64(),
        if with_errors > 0 {
            format!(", {with_errors} with runtime errors")
        } else {
            String::new()
        },
        out_dir
            .join(logos_experiment::results::TABLE_FILE)
            .display(),
        parquet.display()
    );
    Ok(with_errors)
}

/// Runner errors as the user should see them; an unknown experiment lists the ones there are.
fn describe_error(e: RunnerError) -> String {
    if let RunnerError::Client(ClientError::Rpc(rpc)) = &e
        && let Some(names) = rpc
            .data
            .as_ref()
            .and_then(|d| d.get("experiments"))
            .and_then(|n| n.as_array())
    {
        let names: Vec<&str> = names.iter().filter_map(|n| n.as_str()).collect();
        return if names.is_empty() {
            format!("{}; there are no experiments", rpc.message)
        } else {
            format!("{}; the experiments are: {}", rpc.message, names.join(", "))
        };
    }
    e.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_arguments() {
        let a = parse(&[
            "N3-limit1",
            "models/aa4",
            "--workers",
            "4",
            "--update-plots",
        ])
        .unwrap();
        assert_eq!(a.experiment.as_deref(), Some("N3-limit1"));
        assert_eq!(a.dir, PathBuf::from("models/aa4"));
        assert_eq!(a.workers, Some(4));
        assert!(a.update_plots);
        assert!(!a.strict);
        assert!(parse(&["e", "--strict"]).unwrap().strict);
        assert!(parse(&[]).is_err());
        assert!(parse(&["e", "--workers", "0"]).is_err());
        assert!(parse(&["e", "--bogus"]).is_err());
        let r = parse(&["--resume", "results/x", "--workers", "2"]).unwrap();
        assert_eq!(r.resume, Some(PathBuf::from("results/x")));
        assert!(r.experiment.is_none());
        assert!(parse(&["--resume", "results/x", "--out", "y"]).is_err());
        let p = parse(&["e", "--parallel", "fast", "--gpu"]).unwrap();
        assert_eq!(p.parallel, Some(ParallelSetting::Fast));
        assert_eq!(p.gpu, Some(true));
        let p = parse(&["--resume", "results/x", "--parallel", "exact", "--no-gpu"]).unwrap();
        assert_eq!(p.parallel, Some(ParallelSetting::Exact));
        assert_eq!(p.gpu, Some(false));
        assert!(parse(&["e", "--parallel", "8"]).is_err());
        assert_eq!(parse(&["e"]).unwrap().parallel, None);
        assert_eq!(parse(&["e"]).unwrap().jit, None);
        assert_eq!(parse(&["e", "--jit"]).unwrap().jit, Some(true));
        let p = parse(&["--resume", "results/x", "--no-jit"]).unwrap();
        assert_eq!(p.jit, Some(false));
    }

    #[test]
    fn netlogos_reporter_input_bug_is_chosen_on_the_command_line() {
        assert_eq!(parse(&["e"]).unwrap().netlogo_let_quirk, None);
        let p = parse(&["e", "--no-netlogo-let-quirk"]).unwrap();
        assert_eq!(p.netlogo_let_quirk, Some(false));
        let p = parse(&["--resume", "results/x", "--netlogo-let-quirk"]).unwrap();
        assert_eq!(p.netlogo_let_quirk, Some(true));
    }

    #[test]
    fn folder_names_are_safe() {
        assert_eq!(
            folder_name("Run metrics when count red > count white"),
            "Run_metrics_when_count_red___count_white"
        );
        assert_eq!(folder_name("N3-limit1"), "N3-limit1");
        assert_eq!(folder_name(""), "experiment");
    }
}
