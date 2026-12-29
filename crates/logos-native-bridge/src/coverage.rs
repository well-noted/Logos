//! The Models Library sweep: how far the native engine gets with
//! each model. A model is opened, its setup button runs once after `random-seed 42`, and its go
//! button runs up to 100 times, or until it stops itself. Each model runs in a process of its
//! own (the `coverage` example's `--one` option calls [`run_one`]), so a model that never ends,
//! or that ends its process with a stack overflow, is recorded and the sweep goes on.
//!
//! The setup button is the first once button whose commands start with `setup`, else one
//! labeled New or New Game, else the buttons labeled as steps 1 and 2 pressed in turn (a
//! forever one until it stops), else a procedure named `setup` ([`buttons`]); the go button
//! is the first forever button, else a procedure named `go`. A button for turtles, patches or
//! links runs as `ask turtles [ ... ]` and the like, which is not NetLogo's own scheduling of
//! an agent forever button.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use logos_bridge_client::{Bridge, BridgeConfig};
use logos_engine_native::Model;
use logos_experiment::native::build_model;
use logos_nlogox::Nlogox;
use logos_nlogox::widgets::{AgentKind, WidgetData};
use logos_syntax::Language;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::label::{EngineLabel, Label, classify};
use crate::model_file::ModelFile;

/// The NetLogo version the sweeps compare with.
pub const NETLOGO: &str = "7.0.4";

/// The seed every model starts from, as in the conformance suite.
pub const SEED: u32 = 42;

/// What happened to one model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    /// Setup ran, and go ran its iterations or stopped itself.
    Runs,
    /// Setup ran; the model has no go button or procedure.
    RunsWithoutGo,
    /// The model uses primitives or extensions the native engine lacks.
    Unsupported,
    /// Opening the model, `startup`, setup or go failed with an error.
    Error,
    /// The model didn't finish within the time limit.
    Timeout,
    /// The process ended without a result (a stack overflow, for example).
    Crash,
}

impl Verdict {
    pub fn describe(self) -> &'static str {
        match self {
            Verdict::Runs => "Runs",
            Verdict::RunsWithoutGo => "Runs (no go)",
            Verdict::Unsupported => "Unsupported",
            Verdict::Error => "Error",
            Verdict::Timeout => "Time limit",
            Verdict::Crash => "Crash",
        }
    }
}

/// One model's result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    /// The model's file, relative to the folder swept, with `/` between folders.
    pub model: String,
    pub verdict: Verdict,
    /// Extensions the model's code declares.
    pub extensions: Vec<String>,
    /// Primitives the model's code uses that the native engine lacks, lower case. An
    /// extension the primitive table doesn't have is listed as `name:`.
    pub missing: Vec<String>,
    /// The commands run as setup and as go.
    pub setup: Option<String>,
    pub go: Option<String>,
    /// Iterations of go that finished, and the tick counter at the end (none before
    /// `reset-ticks`).
    pub iterations: u32,
    pub ticks: Option<f64>,
    /// Whether go stopped itself before its last iteration.
    pub stopped: bool,
    /// Where the model was when it failed or ran out of time: `open`, `startup`, `setup` or
    /// `go 12`.
    pub stage: Option<String>,
    pub error: Option<String>,
    pub millis: u64,
}

impl Outcome {
    pub fn new(model: String, verdict: Verdict) -> Outcome {
        Outcome {
            model,
            verdict,
            extensions: Vec::new(),
            missing: Vec::new(),
            setup: None,
            go: None,
            iterations: 0,
            ticks: None,
            stopped: false,
            stage: None,
            error: None,
            millis: 0,
        }
    }
}

/// What the sweep presses, as the observer's commands: setup once, then `until_stopped` until
/// it stops, then go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Buttons {
    pub setup: Option<String>,
    /// A forever button that is part of setup, pressed until it stops itself.
    pub until_stopped: Option<String>,
    pub go: Option<String>,
}

/// The most times the sweep runs a forever button that is part of setup ([`Buttons`]) before
/// it goes on to go.
pub const SETUP_PRESSES: u32 = 10_000;

/// The buttons a model's setup and go are ([`Buttons`]). Go is the first forever button. Setup
/// is the first other button whose code starts with `setup`; failing that, one labeled New or
/// New Game (Pac-Man, Tetris); failing that, the buttons labeled as the first two steps ("1
/// clear", then "2  cityscape", a forever button pressed until it stops, in Tijuana
/// Bordertowns); failing that, a `setup` procedure.
pub fn buttons(nlogox: &Nlogox, model: &Model) -> Buttons {
    let as_observer = |source: &str, kind: &AgentKind| {
        let source = source.trim();
        match kind {
            AgentKind::Observer => source.to_owned(),
            AgentKind::Turtle => format!("ask turtles [ {source} ]"),
            AgentKind::Patch => format!("ask patches [ {source} ]"),
            AgentKind::Link => format!("ask links [ {source} ]"),
        }
    };
    let mut setup = None;
    let mut new_game = None;
    let mut steps: [Option<(String, bool)>; 2] = [None, None];
    let mut go = None;
    for w in nlogox.typed_widgets() {
        if let WidgetData::Button {
            source,
            forever,
            agent_kind,
            ..
        } = &w.data
        {
            if source.trim().is_empty() {
                continue;
            }
            let label = w
                .display
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            // "1  clear", "2. release": the step's number, then a space or a full stop.
            let step = label
                .split_once([' ', '.'])
                .and_then(|(n, _)| n.parse::<usize>().ok())
                .filter(|n| (1..=2).contains(n));
            if let Some(n) = step
                && steps[n - 1].is_none()
            {
                steps[n - 1] = Some((as_observer(source, agent_kind), *forever));
            }
            if *forever {
                if go.is_none() {
                    go = Some(as_observer(source, agent_kind));
                }
            } else if setup.is_none() && {
                let lower = source.trim().to_ascii_lowercase();
                // Boxplot Example opens its R graphics device with "activate-...".
                lower.starts_with("setup") || lower.starts_with("activate-")
            } {
                setup = Some(as_observer(source, agent_kind));
            } else if new_game.is_none() && (label == "new" || label == "new game") {
                new_game = Some(as_observer(source, agent_kind));
            }
        }
    }
    let mut until_stopped = None;
    let steps = match steps {
        [Some((first, _)), Some((second, forever))] if Some(&second) != go.as_ref() => {
            if forever {
                until_stopped = Some(second);
                Some(first)
            } else {
                Some(format!("{first}\n{second}"))
            }
        }
        _ => None,
    };
    if setup.is_some() || new_game.is_some() {
        until_stopped = None;
    }
    let setup = setup.or(new_game).or(steps);
    let procedure = |name: &str| {
        model
            .program()
            .procedure(name)
            .is_some()
            .then(|| name.to_owned())
    };
    Buttons {
        setup: setup.or_else(|| procedure("setup")),
        until_stopped,
        go: go.or_else(|| procedure("go")),
    }
}

/// Opens `file` and runs it as the module's header says. `stage` is told where the model is
/// before each step, so a parent process that stops it knows. `known_extensions` are the
/// extensions the primitive table has.
pub fn run_one(
    language: &Arc<Language>,
    file: &Path,
    name: String,
    iterations: u32,
    known_extensions: &BTreeSet<String>,
    stage: &mut dyn FnMut(&str),
) -> Outcome {
    let start = Instant::now();
    let finish = |mut out: Outcome| {
        out.millis = start.elapsed().as_millis() as u64;
        out
    };
    let mut out = Outcome::new(name, Verdict::Error);
    let Some(mut prepared) = prepare(language, file, known_extensions, &mut out, stage) else {
        return finish(out);
    };
    if set_up(&mut prepared, &mut out, true, stage).is_err() {
        return finish(out);
    }
    let Prepared { model, buttons, .. } = &mut prepared;
    let Some(go) = &buttons.go else {
        out.verdict = Verdict::RunsWithoutGo;
        out.stage = None;
        out.ticks = model.world().ticks();
        return finish(out);
    };
    for i in 1..=iterations {
        match press(model, &mut out, &format!("go {i}"), go, stage) {
            Ok(stopped) => {
                out.iterations = i;
                if stopped {
                    out.stopped = i < iterations;
                    break;
                }
            }
            Err(Failed) => {
                out.ticks = model.world().ticks();
                return finish(out);
            }
        }
    }
    out.verdict = Verdict::Runs;
    out.stage = None;
    out.ticks = model.world().ticks();
    finish(out)
}

/// A model opened for the sweep, with the buttons it presses.
pub struct Prepared {
    pub model: Model,
    pub buttons: Buttons,
    pub has_startup: bool,
}

/// What a run with no window gives the model, so models that ask questions or take a picture of
/// the view run in a sweep: answers to the `user-*` dialogs that need no one (OK to a message,
/// "1" typed, yes, the first choice, a new file in the temporary folder, no existing file
/// chosen), the picture of the view the app would draw, and the Python `LOGOS_TEST_PYTHON`
/// names for `py:setup`. The default of a run with a real user is unchanged: this is only for
/// the sweep and the coverage report.
fn headless_host(model: &mut Model, text: &str, file: &Path) {
    use logos_engine_native::PythonSetting;
    use logos_engine_native::eval::{UserAnswer, UserRequest};
    let mut counter = 0u32;
    let folder = std::env::temp_dir();
    model.set_user_dialog(Some(Box::new(move |request| match request {
        UserRequest::Message(_) => UserAnswer::Ok,
        UserRequest::Input(_) => UserAnswer::Text("1".into()),
        UserRequest::YesOrNo(_) => UserAnswer::YesOrNo(true),
        // A sweep never sends text to a provider.
        UserRequest::LlmServer(..) => UserAnswer::YesOrNo(false),
        UserRequest::OneOf(..) => UserAnswer::Choice(0),
        UserRequest::File => UserAnswer::Path(None),
        UserRequest::NewFile => {
            counter += 1;
            let name = format!("logos-sweep-{}-{counter}.txt", std::process::id());
            UserAnswer::Path(Some(folder.join(name).display().to_string()))
        }
        UserRequest::Directory => UserAnswer::Path(Some(folder.display().to_string())),
    })));
    if let Ok(model_file) = ModelFile::read(Some(file), text.to_owned()) {
        let renderer = crate::render::Renderer::new(&model_file);
        model.set_view_exporter(Some(Box::new(move |world, perspective, path| {
            let (width, height, rgba) = renderer.render(world, None, perspective);
            crate::render::write_png(path, width, height, &rgba)
        })));
    }
    if let Some(python) = std::env::var("LOGOS_TEST_PYTHON")
        .ok()
        .filter(|p| !p.trim().is_empty())
    {
        model.set_python(PythonSetting {
            settings: Some(python),
            ..PythonSetting::default()
        });
    }
}

/// Opens `file` and finds its buttons. When the model can't open, or uses primitives the
/// engine lacks, `out` says so and there is nothing to run.
pub fn prepare(
    language: &Arc<Language>,
    file: &Path,
    known_extensions: &BTreeSet<String>,
    out: &mut Outcome,
    stage: &mut dyn FnMut(&str),
) -> Option<Prepared> {
    stage("open");
    out.stage = Some("open".into());
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) => {
            out.error = Some(e.to_string());
            return None;
        }
    };
    let nlogox = match Nlogox::parse(text.clone()) {
        Ok(n) => n,
        Err(e) => {
            out.error = Some(e.to_string());
            return None;
        }
    };
    if let Ok(code) = nlogox.code() {
        out.extensions = logos_syntax::structure_of([code.as_str()])
            .extensions
            .into_iter()
            .map(|e| e.to_ascii_lowercase())
            .collect();
    }
    let unknown: Vec<String> = out
        .extensions
        .iter()
        .filter(|e| !known_extensions.contains(*e))
        .map(|e| format!("{e}:"))
        .collect();
    let model = match build_model(language, file, SEED) {
        Ok(m) => m,
        Err(e) => {
            out.error = Some(e.to_string());
            if !unknown.is_empty() {
                out.verdict = Verdict::Unsupported;
                out.missing = unknown;
            }
            return None;
        }
    };
    let mut model = model;
    headless_host(&mut model, &text, file);
    let missing: BTreeSet<String> = model
        .unsupported()
        .iter()
        .map(|u| u.name.to_ascii_lowercase())
        .chain(unknown)
        .collect();
    let buttons = buttons(&nlogox, &model);
    out.setup = match (&buttons.setup, &buttons.until_stopped) {
        (Some(s), Some(u)) => Some(format!(
            "{s}
{u} (until it stops)"
        )),
        _ => buttons.setup.clone(),
    };
    out.go = buttons.go.clone();
    if !missing.is_empty() {
        out.verdict = Verdict::Unsupported;
        out.missing = missing.into_iter().collect();
        out.stage = None;
        return None;
    }
    let has_startup = model.program().procedure("startup").is_some();
    Some(Prepared {
        model,
        buttons,
        has_startup,
    })
}

/// Commands failed; what failed is in the [`Outcome`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Failed;

/// Runs `startup` (when `startup` is true and the model has the procedure), `random-seed`,
/// then the setup buttons. A failure is in `out`.
pub fn set_up(
    prepared: &mut Prepared,
    out: &mut Outcome,
    startup: bool,
    stage: &mut dyn FnMut(&str),
) -> Result<(), Failed> {
    let Prepared {
        model,
        buttons,
        has_startup,
    } = prepared;
    if startup && *has_startup {
        press(model, out, "startup", "startup", stage)?;
    }
    press(model, out, "setup", &format!("random-seed {SEED}"), stage)?;
    if let Some(setup) = &buttons.setup {
        press(model, out, "setup", setup, stage)?;
    }
    if let Some(more) = &buttons.until_stopped {
        for _ in 0..SETUP_PRESSES {
            if press(model, out, "setup", more, stage)? {
                break;
            }
        }
    }
    Ok(())
}

/// Runs commands at a stage; true if they stopped. A failure is in `out`.
pub fn press(
    model: &mut Model,
    out: &mut Outcome,
    name: &str,
    commands: &str,
    stage: &mut dyn FnMut(&str),
) -> Result<bool, Failed> {
    stage(name);
    out.stage = Some(name.to_owned());
    model.run(commands).map_err(|e| {
        out.error = Some(e.to_string());
        Failed
    })
}

/// NetLogo's primitive table with every bundled extension that loads headless, written to
/// `out`. Returns a line for the report saying what it holds.
pub fn netlogo_table(home: &Path, out: &Path) -> Result<String, String> {
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            // The source tree this was built from; none in a release package, which carries no path of
            // the computer that built it (`cargo xtask release-build`).
            const CHECKOUT: Option<&str> = match option_env!("LOGOS_PACKAGED") {
                None => Some(env!("CARGO_MANIFEST_DIR")),
                Some(_) => None,
            };
            // Without a checkout the path stays empty, and starting the bridge says so.
            CHECKOUT
                .map(|c| Path::new(c).join("../../bridge/build/libs/logos-bridge-0.0.0.jar"))
                .unwrap_or_default()
        });
    let bridge =
        Bridge::spawn(&BridgeConfig::new(home.into(), NETLOGO, jar)).map_err(|e| e.to_string())?;
    let timeout = Duration::from_secs(120);
    let mut table = bridge
        .call("engine.primitives", json!({ "extensions": [] }), timeout)
        .map_err(|e| e.to_string())?;
    let mut loaded = Vec::new();
    let mut failed = Vec::new();
    // NetLogo keeps the extensions it ships in `extensions/.bundled`.
    let mut names: Vec<String> = [home.join("extensions/.bundled"), home.join("extensions")]
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flat_map(|entries| entries.flatten())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    names.dedup();
    for name in names {
        match bridge.call(
            "engine.primitives",
            json!({ "extensions": [name.clone()] }),
            timeout,
        ) {
            Ok(t) => {
                let rows: Vec<Json> = t["primitives"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|p| p["extension"].as_str() == Some(name.as_str()))
                    .cloned()
                    .collect();
                if let Some(all) = table["primitives"].as_array_mut() {
                    all.extend(rows);
                }
                loaded.push(name);
            }
            Err(e) => {
                eprintln!("extension {name} did not load: {e}");
                failed.push(name);
            }
        }
    }
    let _ = bridge.shutdown();
    std::fs::write(out, serde_json::to_vec(&table).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let mut note = format!(
        "NetLogo {NETLOGO}'s own, asked through the bridge, with the bundled extensions {}",
        loaded.join(", ")
    );
    if !failed.is_empty() {
        note.push_str(&format!(
            " (not loaded headless, so their models count as unsupported: {})",
            failed.join(", ")
        ));
    }
    // The library extensions NetLogo didn't give come from Logos's own table
    // (`logos_syntax::builtin::with_extensions`).
    let added: Vec<String> = logos_syntax::builtin::extension_names()
        .into_iter()
        .filter(|e| !loaded.contains(e) && !failed.contains(e))
        .collect();
    if !added.is_empty() {
        note.push_str(&format!(
            ", and from Logos's own table the library extensions {}",
            added.join(", ")
        ));
    }
    Ok(note)
}

/// The language a sweep compiles models with, and the extensions it has: from the primitive
/// table [`netlogo_table`] wrote, or Logos's own without one.
pub fn language(table: Option<&Path>) -> Result<(Arc<Language>, BTreeSet<String>), String> {
    let Some(table) = table else {
        return Ok((logos_syntax::builtin::language(), BTreeSet::new()));
    };
    let text = std::fs::read_to_string(table).map_err(|e| e.to_string())?;
    let json: Json = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    // The extensions NetLogo's table has, and those the native engine adds to it
    // (`logos_syntax::builtin::with_extensions`: the library extensions).
    let known: BTreeSet<String> = json["primitives"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["extension"].as_str().map(str::to_owned))
        .chain(logos_syntax::builtin::extension_names())
        .collect();
    let language =
        logos_experiment::native::language_from_file(table).map_err(|e| e.to_string())?;
    Ok((language, known))
}

/// What the sweep ran on, for the report's header.
#[derive(Debug, Clone, Default)]
pub struct SweepInfo {
    /// The folder swept, as the report should name it.
    pub models: String,
    /// Where the primitive table came from.
    pub table: String,
    pub iterations: u32,
    pub timeout_secs: u64,
    pub date: String,
    /// The command that makes the report again.
    pub command: String,
}

/// The ranked lists and the table of every model, as `docs/native-coverage.md`.
/// `verified` names the models (as in [`Outcome::model`]) the conformance suite compares
/// with NetLogo's recordings.
/// The report's hand-written section: what the primitives that need NetLogo's window do on
/// the native engine.
const NOTES: &str = include_str!("coverage-notes.md");

pub fn report(outcomes: &[Outcome], info: &SweepInfo, verified: &BTreeSet<String>) -> String {
    let mut out = String::new();
    let mut counts: BTreeMap<Verdict, usize> = BTreeMap::new();
    for o in outcomes {
        *counts.entry(o.verdict).or_default() += 1;
    }
    let _ = writeln!(out, "# Native engine coverage\n");
    let _ = writeln!(
        out,
        "Generated by `{}` on {}. Each model in {} ({} models) was opened on the native engine, \
         `random-seed {SEED}` and its setup button were run, then its go button up to {} times \
         (or until it stopped itself), in a process of its own with a limit of {} seconds. \
         Primitive table: {}.\n",
        info.command,
        info.date,
        info.models,
        outcomes.len(),
        info.iterations,
        info.timeout_secs,
        info.table
    );
    let _ = writeln!(
        out,
        "The setup button is the first once button whose commands start with `setup` (else one \
         labeled New or New Game, else the buttons labeled as steps 1 and 2 pressed in turn, a \
         forever one until it stops, else a procedure named `setup`); the go button is the first \
         forever button (else a procedure named `go`). A turtle, patch or link button runs as \
         `ask turtles [ ... ]` and the like, which is not NetLogo's scheduling of an agent \
         forever button. \"Runs\" says only that nothing failed; where a recording of NetLogo \
         exists (the conformance suite, marked \"Verified\"), `docs/conformance-report.md` \
         compares every snapshot bit for bit.\n"
    );
    let _ = writeln!(out, "## Summary\n");
    let _ = writeln!(out, "| Result | Models |\n| :--- | ---: |");
    for (v, n) in &counts {
        let _ = writeln!(out, "| {} | {n} |", v.describe());
    }
    let _ = writeln!(out, "| Total | {} |\n", outcomes.len());
    let mut labels: BTreeMap<Label, usize> = BTreeMap::new();
    for o in outcomes {
        *labels.entry(label_of(o, verified).label).or_default() += 1;
    }
    let _ = writeln!(out, "## Engine labels\n");
    let _ = writeln!(
        out,
        "Every model gets one label, as `logos check` and the Project page show it: Verified (a \
         conformance model whose file is unchanged since it was recorded from NetLogo), \
         Supported (the native engine has every primitive it uses, not compared with NetLogo) \
         or NetLogo only (it uses a primitive or extension the engine lacks).\n"
    );
    let _ = writeln!(out, "| Label | Models |\n| :--- | ---: |");
    for label in [Label::Verified, Label::Supported, Label::NetLogoOnly] {
        let _ = writeln!(
            out,
            "| {} | {} |",
            label.name(),
            labels.get(&label).copied().unwrap_or(0)
        );
    }
    let _ = writeln!(out, "| Total | {} |\n", outcomes.len());

    // Missing primitives: core ones ranked by the models that use them, extensions apart.
    let mut core: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut extensions: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for o in outcomes
        .iter()
        .filter(|o| o.verdict == Verdict::Unsupported)
    {
        let core_missing: Vec<&str> = o
            .missing
            .iter()
            .map(String::as_str)
            .filter(|m| !m.contains(':'))
            .collect();
        let ext_missing: BTreeSet<String> = o
            .missing
            .iter()
            .filter_map(|m| m.split_once(':').map(|(e, _)| e.to_owned()))
            .collect();
        let alone = core_missing.len() + ext_missing.len() == 1;
        for m in &core_missing {
            let e = core.entry(m).or_default();
            e.0 += 1;
            e.1 += usize::from(alone);
        }
        for x in ext_missing {
            let e = extensions.entry(x).or_default();
            e.0 += 1;
            e.1 += usize::from(alone);
        }
    }
    let mut ranked: Vec<(&str, (usize, usize))> = core.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let _ = writeln!(out, "## Missing primitives, ranked\n");
    let _ = writeln!(
        out,
        "Core primitives the native engine lacks, by the number of models that use them. \"Only \
         blocker\" counts the models that need nothing else to run.\n"
    );
    let _ = writeln!(
        out,
        "| Primitive | Models that use it | Only blocker |\n| :--- | ---: | ---: |"
    );
    for (name, (n, alone)) in &ranked {
        let _ = writeln!(out, "| `{name}` | {n} | {alone} |");
    }
    let mut ranked_ext: Vec<(String, (usize, usize))> = extensions.into_iter().collect();
    ranked_ext.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let _ = writeln!(out, "\n## Extensions the models need\n");
    let _ = writeln!(
        out,
        "| Extension | Models that use it | Only blocker |\n| :--- | ---: | ---: |"
    );
    for (name, (n, alone)) in &ranked_ext {
        let _ = writeln!(out, "| `{name}` | {n} | {alone} |");
    }

    // What the primitives that need NetLogo's window do natively.
    let _ = writeln!(out, "\n{}", NOTES.trim_end());
    let _ = writeln!(out, "\n## Every model\n");
    let _ = writeln!(
        out,
        "| Model | Label | Result | Missing, or what failed | Go iterations | Ticks | Seconds |\n\
         | :--- | :--- | :--- | :--- | ---: | ---: | ---: |"
    );
    let mut sorted: Vec<&Outcome> = outcomes.iter().collect();
    sorted.sort_by(|a, b| a.model.cmp(&b.model));
    for o in sorted {
        let result = o.verdict.describe();
        let label = label_of(o, verified).label.name();
        let detail = match o.verdict {
            Verdict::Unsupported => o
                .missing
                .iter()
                .map(|m| format!("`{m}`"))
                .collect::<Vec<_>>()
                .join(", "),
            Verdict::Runs if o.stopped => "stopped itself".into(),
            Verdict::Runs | Verdict::RunsWithoutGo => String::new(),
            _ => {
                let stage = o.stage.as_deref().unwrap_or("");
                let error = o.error.as_deref().unwrap_or("");
                cell(&format!("{stage}: {error}"))
            }
        };
        let ticks = o.ticks.map(|t| format!("{t}")).unwrap_or_default();
        let _ = writeln!(
            out,
            "| {} | {label} | {result} | {detail} | {} | {ticks} | {:.1} |",
            cell(&o.model),
            o.iterations,
            o.millis as f64 / 1000.0
        );
    }
    out
}

/// A model's engine label: Verified when it is in `verified` (the models whose files carry a
/// conformance recording's hash), else by the primitives the native engine lacks.
pub fn label_of(o: &Outcome, verified: &BTreeSet<String>) -> EngineLabel {
    classify(verified.contains(&o.model), &o.missing)
}

/// Text for a table cell: one line, no `|`, at most 160 characters.
fn cell(text: &str) -> String {
    let one_line: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('|', "\\|");
    if one_line.chars().count() > 160 {
        let cut: String = one_line.chars().take(157).collect();
        format!("{cut}...")
    } else {
        one_line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(model: &str, verdict: Verdict, missing: &[&str]) -> Outcome {
        let mut o = Outcome::new(model.into(), verdict);
        o.missing = missing.iter().map(|m| (*m).to_owned()).collect();
        o
    }

    #[test]
    fn the_report_ranks_missing_primitives_and_extensions() {
        let outcomes = vec![
            outcome("a.nlogox", Verdict::Unsupported, &["tie", "random-gamma"]),
            outcome("b.nlogox", Verdict::Unsupported, &["tie"]),
            outcome(
                "c.nlogox",
                Verdict::Unsupported,
                &["gis:load-dataset", "gis:envelope-of"],
            ),
            outcome("d.nlogox", Verdict::Runs, &[]),
        ];
        let verified = BTreeSet::from(["d.nlogox".to_owned()]);
        let text = report(&outcomes, &SweepInfo::default(), &verified);
        assert!(text.contains("| `tie` | 2 | 1 |"), "{text}");
        assert!(text.contains("| `random-gamma` | 1 | 0 |"), "{text}");
        assert!(text.contains("| `gis` | 1 | 1 |"), "{text}");
        assert!(text.contains("| Unsupported | 3 |"), "{text}");
        assert!(text.contains("| d.nlogox | Verified | Runs |"), "{text}");
        assert!(
            text.contains("| a.nlogox | NetLogo only | Unsupported |"),
            "{text}"
        );
        assert!(text.contains("| Verified | 1 |"), "{text}");
        assert!(text.contains("| Supported | 0 |"), "{text}");
        assert!(text.contains("| NetLogo only | 3 |"), "{text}");
        let tie = text.find("`tie` | 2").unwrap();
        let gamma = text.find("`random-gamma` | 1").unwrap();
        assert!(tie < gamma, "ranked by models: {text}");
    }

    fn buttons_of(code: &str, widgets: &str) -> Buttons {
        let file = Nlogox::parse(format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<model version=\"NetLogo 7.0.4\">\n\
             <code><![CDATA[{code}]]></code>\n<widgets>{widgets}</widgets>\n<info></info>\n\
             </model>"
        ))
        .unwrap();
        let topology = logos_engine_native::Topology::new((-2, 2), (-2, 2), true, true).unwrap();
        let model = Model::new(
            logos_syntax::builtin::language(),
            &[code],
            &logos_engine_native::Interface::default(),
            topology,
            0,
        )
        .unwrap();
        buttons(&file, &model)
    }

    fn button(label: &str, forever: bool, code: &str) -> String {
        format!(
            "<button x=\"0\" y=\"0\" width=\"10\" height=\"10\" forever=\"{forever}\" \
             kind=\"Observer\" display=\"{label}\">{code}</button>"
        )
    }

    #[test]
    fn an_activate_button_is_the_setup_of_a_model_without_one() {
        // Boxplot Example opens its R graphics device with "activate-...", then idles.
        let code = "to activate-device end to r-idle end";
        let widgets = button("a", false, "activate-device") + &button("idle", true, "r-idle");
        let got = buttons_of(code, &widgets);
        assert_eq!(got.setup.as_deref(), Some("activate-device"));
        assert_eq!(got.go.as_deref(), Some("r-idle"));
    }

    #[test]
    fn setup_is_the_models_own_first_button() {
        // Pac-Man and Tetris start with New; play before it fails in NetLogo too (`if dead?`
        // on a global still 0).
        let code = "to new reset-ticks end to play tick end to setup end";
        let widgets = button("Play", true, "play") + &button("New", false, "new");
        assert_eq!(
            buttons_of(code, &widgets),
            Buttons {
                setup: Some("new".into()),
                until_stopped: None,
                go: Some("play".into())
            }
        );
        // Tijuana Bordertowns: "1  clear" resets the ticks that "2  cityscape" (`setup`, a
        // forever button its go needs to have stopped) advances, then "3  go".
        let widgets = button("3  go", true, "go")
            + &button("2  cityscape", true, "setup")
            + &button("1  clear", false, "clear-all reset-ticks");
        let code = "to setup tick end to go tick end";
        assert_eq!(
            buttons_of(code, &widgets),
            Buttons {
                setup: Some("clear-all reset-ticks".into()),
                until_stopped: Some("setup".into()),
                go: Some("go".into())
            }
        );
        // Once buttons for both steps run one after the other.
        let widgets = button("3  go", true, "go")
            + &button("2  build", false, "build")
            + &button("1  clear", false, "clear-all reset-ticks");
        let code = "to build tick end to go tick end";
        assert_eq!(
            buttons_of(code, &widgets),
            Buttons {
                setup: Some("clear-all reset-ticks\nbuild".into()),
                until_stopped: None,
                go: Some("go".into())
            }
        );
        // A setup button comes first, and without one a `setup` procedure.
        let widgets = button("1. transcribe", false, "a")
            + &button("2. release", false, "b")
            + &button("setup", false, "setup")
            + &button("go", true, "go");
        let code = "to setup end to go end to a end to b end";
        assert_eq!(buttons_of(code, &widgets).setup, Some("setup".into()));
        assert_eq!(
            buttons_of(code, &button("go", true, "go")).setup,
            Some("setup".into())
        );
    }

    #[test]
    fn cells_are_one_short_line() {
        assert_eq!(cell("a |\n b"), "a \\| b");
        assert_eq!(cell(&"x".repeat(200)).chars().count(), 160);
    }
}
