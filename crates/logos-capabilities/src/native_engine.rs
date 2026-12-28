//! The native engine as the host's [`Engine`]: each model has one interactive
//! world, opened from its file on first use, that commands run in, runs go on, and reporters
//! read without changing the run.
//!
//! The native engine draws no view, so there is no snapshot. A model that uses a primitive the
//! engine lacks can't open here, and the error names it, so the host can run the model on
//! NetLogo instead. BehaviorSpace experiments run as the host starts them: `logos run
//! --engine native` as a child process for `logos serve`, or in the app's own runner; this
//! type only asks the host's [`ExperimentRunner`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use logos_engine_native::dump::dump;
use logos_engine_native::{Model, Value};
use logos_experiment::native::{observe, open_model, run_startup, runnable_model, time_seed};
use logos_syntax::Language;

use crate::engine::{
    Access, ApplyResult, CommandResult, Engine, ExperimentProgress, Observed, RunRequest, RunResult,
};
use crate::reading::{self, ModelNames};
use crate::{CallError, ErrorKind};

/// Starts, reports on and stops BehaviorSpace experiments on the native engine, where the host
/// keeps results folders (the same ones NetLogo's runs write).
pub trait ExperimentRunner: Send + Sync {
    fn start(
        &self,
        model: &Path,
        experiment: &str,
        workers: Option<usize>,
        resume: bool,
        actor: &str,
    ) -> Result<String, CallError>;

    fn progress(&self, id: &str) -> Result<ExperimentProgress, CallError>;

    fn stop(&self, id: &str) -> Result<(), CallError>;
}

/// The interpreter recurses as NetLogo's procedures do, so its calls need a large stack.
const STACK: usize = 512 << 20;

pub(crate) fn on_big_stack<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(scope, f)
            .expect("a thread for the engine")
            .join()
            .unwrap_or_else(|e| std::panic::resume_unwind(e))
    })
}

fn engine_error(e: impl std::fmt::Display) -> CallError {
    CallError::new(ErrorKind::Engine, e.to_string())
}

/// A model's world and how much of its output has been handed out.
struct Open {
    model: Model,
    seen: usize,
    /// Whether the model's `startup` has run: not while it has only been read.
    started: bool,
}

impl Open {
    fn names(&self) -> ModelNames {
        let layout = self.model.world().layout();
        ModelNames::new(
            [
                &layout.globals,
                &layout.turtles_own,
                &layout.patches_own,
                &layout.links_own,
            ]
            .into_iter()
            .chain(layout.breeds.iter().map(|b| &b.owns))
            .flatten(),
            // The first two are `turtles` and `links`, which every model has.
            layout
                .breeds
                .iter()
                .skip(2)
                .map(|b| (b.name.as_str(), b.singular.as_str(), b.is_link)),
            self.model
                .program()
                .procedures
                .iter()
                .map(|p| p.name.as_str()),
        )
    }

    /// What the model printed since the last call.
    fn new_output(&mut self) -> String {
        let all = self.model.output();
        let out = if all.len() >= self.seen {
            all[self.seen..].to_owned()
        } else {
            // `clear-all` emptied the output.
            all.to_owned()
        };
        self.seen = all.len();
        out
    }
}

pub struct NativeEngine {
    language: Arc<Language>,
    models: Mutex<HashMap<PathBuf, Arc<Mutex<Open>>>>,
    experiments: Arc<dyn ExperimentRunner>,
}

impl NativeEngine {
    pub fn new(language: Arc<Language>, experiments: Arc<dyn ExperimentRunner>) -> NativeEngine {
        NativeEngine {
            language,
            models: Mutex::new(HashMap::new()),
            experiments,
        }
    }

    /// NetLogo's primitive table the engine compiles with.
    pub fn language(&self) -> Arc<Language> {
        self.language.clone()
    }

    /// The model's world, opened on first use. Its `startup` runs before the first call that
    /// may run the model.
    fn open(&self, model: &Path, access: Access) -> Result<Arc<Mutex<Open>>, CallError> {
        let key = logos_lsp::program::normalize(model);
        let kept = self.models.lock().unwrap().get(&key).cloned();
        let open = match kept {
            Some(open) => open,
            None => {
                let opened = on_big_stack(|| runnable_model(&self.language, &key, time_seed()))
                    .map_err(engine_error)?;
                Arc::new(Mutex::new(Open {
                    model: opened,
                    seen: 0,
                    started: false,
                }))
            }
        };
        if access == Access::Run {
            let mut guard = open.lock().unwrap();
            let o: &mut Open = &mut guard;
            if !o.started {
                if let Err(e) = on_big_stack(|| run_startup(&mut o.model)) {
                    self.models.lock().unwrap().remove(&key);
                    return Err(engine_error(e));
                }
                o.started = true;
            }
        }
        self.models.lock().unwrap().insert(key, open.clone());
        Ok(open)
    }
}

impl Engine for NativeEngine {
    fn command(
        &self,
        model: &Path,
        command: &str,
        _actor: &str,
    ) -> Result<CommandResult, CallError> {
        let open = self.open(model, Access::Run)?;
        let mut guard = open.lock().unwrap();
        let open: &mut Open = &mut guard;
        let done = on_big_stack(|| open.model.run(command));
        let output = open.new_output();
        done.map_err(engine_error)?;
        Ok(CommandResult {
            output,
            ticks: open.model.world().ticks(),
        })
    }

    fn run(&self, model: &Path, r: &RunRequest, _actor: &str) -> Result<RunResult, CallError> {
        let open = self.open(model, Access::Run)?;
        let mut guard = open.lock().unwrap();
        let open: &mut Open = &mut guard;
        let (iterations, reason, error) = on_big_stack(|| {
            let mut iterations = 0u64;
            loop {
                if r.ticks.is_some_and(|t| iterations >= t) {
                    return (iterations, "ticks", None);
                }
                match open.model.run(&r.command) {
                    Ok(stopped) => {
                        iterations += 1;
                        if stopped {
                            return (iterations, "stopped", None);
                        }
                    }
                    Err(e) => return (iterations, "error", Some(e.to_string())),
                }
                if let Some(until) = &r.until {
                    match observe(&mut open.model, until) {
                        Ok(Value::Boolean(true)) => return (iterations, "condition", None),
                        Ok(Value::Boolean(false)) => {}
                        Ok(other) => {
                            let shown = dump(open.model.world(), &other, true);
                            return (
                                iterations,
                                "error",
                                Some(format!("the condition reported {shown}, not true or false")),
                            );
                        }
                        Err(e) => return (iterations, "error", Some(e.to_string())),
                    }
                }
            }
        });
        Ok(RunResult {
            iterations,
            reason: reason.into(),
            ticks: open.model.world().ticks(),
            error,
            output: open.new_output(),
        })
    }

    fn observe(
        &self,
        model: &Path,
        reporters: &[String],
        access: Access,
    ) -> Result<Vec<Observed>, CallError> {
        let open = self.open(model, access)?;
        let mut guard = open.lock().unwrap();
        let open: &mut Open = &mut guard;
        let names = open.names();
        let mut ask = |reporters: &[String]| {
            Ok(on_big_stack(|| {
                reporters
                    .iter()
                    .map(|reporter| match observe(&mut open.model, reporter) {
                        Ok(v) => Observed {
                            reporter: reporter.clone(),
                            value: Some(dump(open.model.world(), &v, true)),
                            error: None,
                        },
                        Err(e) => Observed {
                            reporter: reporter.clone(),
                            value: None,
                            error: Some(e.to_string()),
                        },
                    })
                    .collect()
            }))
        };
        match access {
            Access::Run => ask(reporters),
            Access::Read => reading::observe(reporters, &names, ask),
        }
    }

    fn snapshot(&self, _model: &Path, _access: Access) -> Result<Vec<u8>, CallError> {
        Err(CallError::new(
            ErrorKind::Engine,
            "the native engine draws no view yet; run the model on NetLogo to see it",
        ))
    }

    fn apply(&self, model: &Path, dry_run: bool, _actor: &str) -> Result<ApplyResult, CallError> {
        let key = logos_lsp::program::normalize(model);
        // The new code is installed by opening the model again from its file.
        let reopened = on_big_stack(|| open_model(&self.language, &key, time_seed()));
        let reopened = match reopened {
            Ok(m) => m,
            Err(e) => {
                return Ok(ApplyResult {
                    applied: false,
                    losses: Vec::new(),
                    errors: vec![e.to_string()],
                });
            }
        };
        let had = self.models.lock().unwrap().contains_key(&key);
        let losses = if had {
            vec!["the world (the native engine starts the model again)".to_owned()]
        } else {
            Vec::new()
        };
        if dry_run {
            return Ok(ApplyResult {
                applied: false,
                losses,
                errors: Vec::new(),
            });
        }
        self.models.lock().unwrap().insert(
            key,
            Arc::new(Mutex::new(Open {
                model: reopened,
                seen: 0,
                started: true,
            })),
        );
        Ok(ApplyResult {
            applied: true,
            losses,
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
        self.experiments
            .start(model, experiment, workers, resume, actor)
    }

    fn experiment_progress(&self, id: &str) -> Result<ExperimentProgress, CallError> {
        self.experiments.progress(id)
    }

    fn experiment_stop(&self, id: &str) -> Result<(), CallError> {
        self.experiments.stop(id)
    }
}
