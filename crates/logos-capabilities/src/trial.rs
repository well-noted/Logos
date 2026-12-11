//! `model.try_run`: the model tried as a person tries it after a change, in a world of its
//! own: setup, go a number of times, each other button once, then its monitors and the
//! reporters asked for read. Each step reports NetLogo's message when it fails. The world is
//! built on the native engine from the code Logos holds (the open buffer in the app),
//! and is thrown away after, so the model's own workspace and its run don't change. An
//! assistant tries its changes this way before it says they work.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use logos_engine_native::Model;
use logos_engine_native::dump::dump;
use logos_experiment::native::{
    child_model_opener, interface, link_shape_names, observe, patch_size, topology,
    turtle_shape_names,
};
use logos_nlogox::Nlogox;
use logos_nlogox::widgets::{AgentKind, WidgetData};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::engine::Observed;
use crate::native_engine::on_big_stack;
use crate::{CallError, Capability, Category, Context};

/// How long a trial may take in all, so a go that never stops doesn't hang the caller.
const TIME_LIMIT: Duration = Duration::from_secs(30);

/// The most of what the model prints that a trial returns.
const OUTPUT_LIMIT: usize = 4000;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TryParams {
    /// A `.nlogox` path relative to the session's model folder; the session's model if left
    /// out.
    pub model: Option<String>,
    /// How many times go runs after setup (default 10, at most 1000), unless it stops itself.
    pub go: Option<u32>,
    /// Reporters read at the end, to check the model does what it should
    /// (`mean [ topsoil ] of patches`, `count homesteads`).
    #[serde(default)]
    pub reporters: Vec<String>,
    /// The random seed (default 42), so a trial can be repeated.
    pub seed: Option<i32>,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Trial {
    /// Whether every step ran, and every monitor and reporter reported, with no error.
    pub ran: bool,
    pub steps: Vec<TrialStep>,
    /// The model's monitors, then the reporters asked for, at the end.
    pub reported: Vec<Observed>,
    /// What the model printed, cut to its first 4000 characters.
    pub output: String,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TrialStep {
    /// `build`, `startup`, `setup`, `go`, or `button` and its label.
    pub step: String,
    /// The commands run, as the observer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commands: Option<String>,
    /// For go, how many times it finished.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub iterations: Option<u32>,
    /// The tick counter afterwards, once ticks have started.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ticks: Option<f64>,
    /// Whether go stopped itself.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stopped: bool,
    /// NetLogo's message when the step failed, or that it ran out of time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl TrialStep {
    fn new(step: impl Into<String>, commands: Option<&str>) -> TrialStep {
        TrialStep {
            step: step.into(),
            commands: commands.map(str::to_owned),
            iterations: None,
            ticks: None,
            stopped: false,
            error: None,
        }
    }
}

pub struct ModelTryRun;

impl Capability for ModelTryRun {
    const NAME: &'static str = "model.try_run";
    const DESCRIPTION: &'static str = "Tries the model in a world of its own on the native engine, from the code as it is now: runs setup, go a number of times and each other button once, then reads the monitors and the reporters given, and says which step failed with NetLogo's message. The model's own world and run don't change. Use it after changing the code or building it from the flowchart, before saying the change works.";
    const CATEGORIES: &'static [Category] = &[Category::Run];
    type Params = TryParams;
    type Output = Trial;

    fn call(cx: &Context, p: TryParams) -> Result<Trial, CallError> {
        let path = cx.model(p.model.as_deref())?;
        let text = cx.host.text(&path).ok_or_else(|| {
            CallError::not_found(format!("cannot read {}", path.to_string_lossy()))
        })?;
        let nlogox = Nlogox::parse(text)
            .map_err(|e| CallError::failed(format!("not a model file NetLogo 7 can read: {e}")))?;
        let built = build(cx, &path, &nlogox, p.seed.unwrap_or(42) as u32);
        let mut model = match built {
            Ok(m) => m,
            Err(error) => {
                let mut step = TrialStep::new("build", None);
                step.error = Some(error);
                return Ok(Trial {
                    ran: false,
                    steps: vec![step],
                    reported: Vec::new(),
                    output: String::new(),
                });
            }
        };
        let go = p.go.unwrap_or(10).min(1000);
        Ok(on_big_stack(|| {
            trial(&mut model, &nlogox, go, &p.reporters)
        }))
    }

    fn summary(p: &TryParams) -> String {
        format!(
            "Try the model in a world of its own: setup, go {} times and each button",
            p.go.unwrap_or(10).min(1000)
        )
    }
}

/// The model's world, as `logos_experiment::native::build_model` builds it from its file, but
/// from the text Logos holds; the model's folder is the one file names are found in.
pub(crate) fn build(
    cx: &Context,
    path: &Path,
    nlogox: &Nlogox,
    seed: u32,
) -> Result<Model, String> {
    let code = nlogox.code().map_err(|e| e.to_string())?;
    let dir = path.parent().unwrap_or(Path::new("."));
    let structure = logos_syntax::structure_of([code.as_str()]);
    let mut sources = vec![code];
    for inc in &structure.includes {
        let text = cx
            .host
            .text(&dir.join(inc))
            .ok_or_else(|| format!("the included file {inc} can't be read"))?;
        sources.push(text);
    }
    sources.extend(logos_experiment::sdm::source(nlogox));
    let mut extensions: Vec<String> = structure
        .extensions
        .iter()
        .map(|e| e.to_ascii_lowercase())
        .collect();
    extensions.sort();
    let language = cx
        .host
        .language(&extensions)
        .unwrap_or_else(logos_syntax::builtin::language);
    let sources: Vec<&str> = sources.iter().map(String::as_str).collect();
    let interface = interface(nlogox).map_err(|e| e.to_string())?;
    let topology = topology(nlogox).map_err(|e| e.to_string())?;
    let mut model = on_big_stack(|| {
        Model::new(language.clone(), &sources, &interface, topology, seed)
            .map_err(|e| e.to_string())
    })?;
    let missing: Vec<String> = model
        .unsupported()
        .iter()
        .map(|u| u.name.to_ascii_lowercase())
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "the native engine doesn't have {} yet, so the model can't be tried here; try it \
             on NetLogo with workspace.command and workspace.run",
            missing.join(", ")
        ));
    }
    model.set_directory(dir);
    model.world_mut().set_patch_size(patch_size(nlogox));
    model.set_shapes(turtle_shape_names(nlogox));
    model.set_link_shapes(link_shape_names(nlogox));
    model.set_resources(nlogox.resources().unwrap_or_default());
    model.set_model_opener(Some(child_model_opener(language)));
    Ok(model)
}

/// A button's commands as the observer runs them, with its label.
pub(crate) struct Button {
    label: String,
    commands: String,
    forever: bool,
}

pub(crate) fn buttons(nlogox: &Nlogox) -> Vec<Button> {
    nlogox
        .typed_widgets()
        .into_iter()
        .filter_map(|w| match w.data {
            WidgetData::Button {
                source,
                forever,
                agent_kind,
                ..
            } if !source.trim().is_empty() => {
                let source = source.trim().to_owned();
                let commands = match agent_kind {
                    AgentKind::Observer => source.clone(),
                    AgentKind::Turtle => format!("ask turtles [ {source} ]"),
                    AgentKind::Patch => format!("ask patches [ {source} ]"),
                    AgentKind::Link => format!("ask links [ {source} ]"),
                };
                Some(Button {
                    label: w.display.filter(|d| !d.trim().is_empty()).unwrap_or(source),
                    commands,
                    forever,
                })
            }
            _ => None,
        })
        .collect()
}

/// The setup button (a button that isn't forever and starts with `setup`) and the go button
/// (the first forever button), by position.
fn setup_and_go(all: &[Button]) -> (Option<usize>, Option<usize>) {
    let setup = all
        .iter()
        .position(|b| !b.forever && b.commands.to_ascii_lowercase().starts_with("setup"));
    (setup, all.iter().position(|b| b.forever))
}

/// The commands that start a run and take one step, as a person would press them: the setup
/// and go buttons', or the `setup` and `go` procedures when there are no such buttons.
pub(crate) fn commands_of(model: &Model, all: &[Button]) -> (Option<String>, Option<String>) {
    let has = |name: &str| model.program().procedure(name).is_some();
    let (setup, go) = setup_and_go(all);
    (
        setup
            .map(|i| all[i].commands.clone())
            .or_else(|| has("setup").then(|| "setup".to_owned())),
        go.map(|i| all[i].commands.clone())
            .or_else(|| has("go").then(|| "go".to_owned())),
    )
}

fn trial(model: &mut Model, nlogox: &Nlogox, go: u32, reporters: &[String]) -> Trial {
    let halt = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    model.set_halt(Some(halt.clone()));
    let watch = {
        let (halt, done) = (halt.clone(), done.clone());
        std::thread::spawn(move || {
            let end = Instant::now() + TIME_LIMIT;
            while !done.load(Ordering::Relaxed) {
                if Instant::now() >= end {
                    halt.store(true, Ordering::Relaxed);
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        })
    };
    let failed = |e: logos_engine_native::ModelError| {
        if halt.load(Ordering::Relaxed) {
            format!(
                "it didn't finish within {} seconds, so it was halted",
                TIME_LIMIT.as_secs()
            )
        } else {
            e.to_string()
        }
    };

    let mut steps = Vec::new();
    let all = buttons(nlogox);
    let (setup, go_button) = setup_and_go(&all);
    let (setup_commands, go_commands) = commands_of(model, &all);
    let startup = model.program().procedure("startup").is_some();

    let mut run = |model: &mut Model, mut step: TrialStep, times: Option<u32>| -> bool {
        let commands = step.commands.clone().unwrap_or_default();
        let ok = match times {
            None => match model.run(&commands) {
                Ok(_) => true,
                Err(e) => {
                    step.error = Some(failed(e));
                    false
                }
            },
            Some(n) => {
                let mut done = 0;
                let mut ok = true;
                while done < n {
                    match model.run(&commands) {
                        Ok(stopped) => {
                            done += 1;
                            if stopped {
                                step.stopped = true;
                                break;
                            }
                        }
                        Err(e) => {
                            step.error = Some(format!("in time {}: {}", done + 1, failed(e)));
                            ok = false;
                            break;
                        }
                    }
                }
                step.iterations = Some(done);
                ok
            }
        };
        step.ticks = model.world().ticks();
        steps.push(step);
        ok
    };

    let mut ok = !startup || run(model, TrialStep::new("startup", Some("startup")), None);
    if ok && let Some(c) = &setup_commands {
        ok = run(model, TrialStep::new("setup", Some(c)), None);
    }
    // Go and the other buttons run only after setup did, as a person would press them.
    if ok && let Some(c) = &go_commands {
        run(model, TrialStep::new("go", Some(c)), Some(go));
    }
    if ok {
        for (i, b) in all.iter().enumerate() {
            if Some(i) == setup || Some(i) == go_button {
                continue;
            }
            let step = TrialStep::new(format!("button {}", b.label), Some(&b.commands));
            run(model, step, None);
        }
    }
    let mut ran = steps.iter().all(|s| s.error.is_none());

    let mut reported = Vec::new();
    let monitors = nlogox
        .typed_widgets()
        .into_iter()
        .filter_map(|w| match w.data {
            WidgetData::Monitor { source, .. } if !source.trim().is_empty() => Some(source),
            _ => None,
        });
    for reporter in monitors.chain(reporters.iter().cloned()) {
        let r = match observe(model, &reporter) {
            Ok(v) => Observed {
                value: Some(dump(model.world(), &v, true)),
                reporter,
                error: None,
            },
            Err(e) => Observed {
                error: Some(failed(e)),
                reporter,
                value: None,
            },
        };
        ran &= r.error.is_none();
        reported.push(r);
    }
    done.store(true, Ordering::Relaxed);
    let _ = watch.join();
    model.set_halt(None);
    let output: String = model.output().chars().take(OUTPUT_LIMIT).collect();
    Trial {
        ran,
        steps,
        reported,
        output,
    }
}
