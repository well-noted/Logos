//! The `ls` (LevelSpace) extension's primitives: child models, each a model
//! of its own on the native engine, made from a file and run from the parent. What each
//! primitive does is LevelSpace's documentation and the answers NetLogo 7.0.4 with its bundled
//! LevelSpace gives (`crates/logos-native-bridge/tests/ls.rs`); facts from research into the
//! extension's source (no code taken) say so where they are used.
//!
//! The children run headless and one after another. NetLogo runs them on threads of their own,
//! but each has its own generator, so the results are the same; a list of children reports its
//! first error, in the list's order, after all of them ran, as NetLogo's does. Interactive
//! children (`ls:create-interactive-models`) are headless here, as in NetLogo run headless, so
//! `ls:show` and its kin change nothing. What a child prints goes to the parent's output.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::code::Node;
use crate::compile::CompileError;
use crate::eval::{Env, Error, Exec, Flow, Machine, Result};
use crate::model::{Model, ModelError};
use crate::rng::Draws;
use crate::value::Value;

use super::Prim;

/// An `ls:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LsOp {
    Let,
    Ask,
    Of,
    Report,
    With,
    CreateModels,
    CreateInteractiveModels,
    NameOf,
    SetName,
    Close,
    Models,
    ModelExists,
    Reset,
    PathOf,
    Show,
    Hide,
    ShowAll,
    HideAll,
    UsesLevelSpace,
    RandomSeed,
    Assign,
}

const NAMES: &[(&str, LsOp)] = &[
    ("ls:let", LsOp::Let),
    ("ls:ask", LsOp::Ask),
    ("ls:of", LsOp::Of),
    ("ls:report", LsOp::Report),
    ("ls:with", LsOp::With),
    ("ls:create-models", LsOp::CreateModels),
    (
        "ls:create-interactive-models",
        LsOp::CreateInteractiveModels,
    ),
    ("ls:name-of", LsOp::NameOf),
    ("ls:set-name", LsOp::SetName),
    ("ls:close", LsOp::Close),
    ("ls:models", LsOp::Models),
    ("ls:model-exists?", LsOp::ModelExists),
    ("ls:reset", LsOp::Reset),
    ("ls:path-of", LsOp::PathOf),
    ("ls:show", LsOp::Show),
    ("ls:hide", LsOp::Hide),
    ("ls:show-all", LsOp::ShowAll),
    ("ls:hide-all", LsOp::HideAll),
    ("ls:uses-level-space?", LsOp::UsesLevelSpace),
    ("ls:random-seed", LsOp::RandomSeed),
    ("ls:assign", LsOp::Assign),
];

impl LsOp {
    /// The `ls:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<LsOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| *n)
            .expect("every op has a name")
    }

    /// Whether the compiler gives it the `ls:let` variables in scope as its last argument.
    pub fn reads_lets(self) -> bool {
        matches!(self, LsOp::Ask | LsOp::Of | LsOp::Report | LsOp::With)
    }
}

/// Why a child model couldn't be made from a file.
#[derive(Debug, Clone, PartialEq)]
pub enum ChildError {
    /// The file isn't there (or can't be read).
    Missing,
    /// It isn't a model, or its code doesn't compile: the message.
    Model(String),
}

/// Makes a model from a file for LevelSpace, as the host opens models
/// ([`crate::Model::set_model_opener`]).
pub type ModelOpener = Arc<dyn Fn(&Path) -> std::result::Result<Model, ChildError> + Send + Sync>;

/// The opener a model keeps.
#[derive(Clone)]
pub struct Opener(pub ModelOpener);

impl fmt::Debug for Opener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Opener")
    }
}

/// A child model and what LevelSpace keeps about it.
struct Child {
    model: Box<Model>,
    /// The name `ls:set-name` gave it.
    name: Option<String>,
    /// The file it was made from.
    path: PathBuf,
}

impl Child {
    /// Its name: the one given, else its file's name.
    fn name(&self) -> String {
        self.name.clone().unwrap_or_else(|| {
            self.path
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
    }
}

/// LevelSpace's state in a model: its children by number, and the number the next one gets.
#[derive(Default)]
pub struct LevelSpace {
    models: BTreeMap<i64, Child>,
    counter: i64,
}

impl LevelSpace {
    /// Each child model, in the order of their numbers.
    pub(crate) fn each_model(&mut self, mut f: impl FnMut(&mut Model)) {
        for child in self.models.values_mut() {
            f(&mut child.model);
        }
    }
}

impl fmt::Debug for LevelSpace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "LevelSpace({} models, next {})",
            self.models.len(),
            self.counter
        )
    }
}

/// An error of the extension, which NetLogo shows with this prefix.
fn failed(message: impl Into<String>) -> Error {
    Error::runtime(format!("Extension exception: {}", message.into()))
}

/// Whether a child's value may come back to the parent: no agents or agentsets, in lists too.
fn reportable(v: &Value) -> bool {
    match v {
        Value::Turtle(_) | Value::Patch(_) | Value::Link(_) | Value::AgentSet(_) => false,
        Value::List(items) => items.iter().all(reportable),
        _ => true,
    }
}

/// The Java class of a value the extension can't give a child as an `ls:let` variable, which
/// it names in its error; `None` for a number, true or false, text, a list or nobody (research
/// into the extension's source: its arguments go as one list, so they can be anything).
fn not_passable(v: &Value) -> Option<&'static str> {
    match v {
        Value::Number(_)
        | Value::Boolean(_)
        | Value::String(_)
        | Value::List(_)
        | Value::Nobody => None,
        Value::Turtle(_) => Some("org.nlogo.agent.Turtle2D"),
        Value::Patch(_) => Some("org.nlogo.agent.Patch2D"),
        Value::Link(_) => Some("org.nlogo.agent.Link"),
        Value::AgentSet(_) => Some("org.nlogo.agent.ArrayAgentSet"),
        _ => Some("java.lang.Object"),
    }
}

/// A file that couldn't be opened, as Java's exception names it with its reason.
fn missing_file(path: &Path) -> String {
    let shown = path.display().to_string();
    if cfg!(windows) {
        format!(
            "{} (The system cannot find the file specified)",
            shown.replace('/', "\\")
        )
    } else {
        format!("{shown} (No such file or directory)")
    }
}

/// A child's error as the extension reports it: with the child's number and name. NetLogo's
/// runtime errors also say where in the child's code they happened, with the child's call
/// stack, which the native engine doesn't give.
fn child_error(id: i64, name: &str, e: ModelError) -> Error {
    match e {
        ModelError::Runtime(Error::Halted) => Error::Halted,
        ModelError::Runtime(Error::Runtime(m)) => {
            failed(format!("Model {id} ({name}) encountered an error:\n\n{m}"))
        }
        ModelError::Compile(CompileError::Syntax(errors)) if !errors.is_empty() => failed(format!(
            "Model {id} ({name}) encountered an error: {}",
            errors[0].message
        )),
        other => failed(format!("Model {id} ({name}) encountered an error: {other}")),
    }
}

impl Machine<'_> {
    fn ls_state(&mut self) -> &mut LevelSpace {
        self.io.ls.get_or_insert_with(Default::default)
    }

    fn ls_child(&mut self, id: i64) -> &mut Child {
        self.ls_state()
            .models
            .get_mut(&id)
            .expect("a child checked to exist")
    }

    /// Fails as the extension does unless every child exists.
    fn ls_check(&mut self, ids: &[i64]) -> Result<()> {
        let ls = self.ls_state();
        match ids.iter().find(|id| !ls.models.contains_key(id)) {
            Some(missing) => Err(failed(format!("There is no model with ID {missing}"))),
            None => Ok(()),
        }
    }

    /// Model numbers from a list's items, each a number's whole part.
    fn ls_numbers(&self, items: &[Value]) -> Result<Vec<i64>> {
        items
            .iter()
            .map(|item| match item {
                Value::Number(n) => Ok(n.trunc() as i64),
                other => Err(failed(format!(
                    "Expected a model ID but got: {}",
                    crate::dump::dump(self.world, other, false)
                ))),
            })
            .collect()
    }

    /// The children an input names: a number or a list of numbers, each a child that exists;
    /// and whether it was a list.
    fn ls_ids(
        &mut self,
        prim: Prim,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<(Vec<i64>, bool)> {
        let (ids, list) = match self.arg(args, i, env)? {
            Value::Number(n) => (vec![n.trunc() as i64], false),
            Value::List(items) => (self.ls_numbers(&items.to_vec())?, true),
            other => return Err(self.type_error(prim, "a number or list", &other)),
        };
        self.ls_check(&ids)?;
        Ok((ids, list))
    }

    /// The `ls:let` variables in scope, which the compiler gives as the last argument.
    fn ls_lets(&self, args: &[Node], env: Env) -> Vec<(Arc<str>, Value)> {
        match args.last() {
            Some(Node::Scope(scope)) => scope
                .iter()
                .map(|(name, slot)| (name.clone(), self.local(*slot, env)))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The extension's arguments: the inputs from `from` on, but not the `ls:let` scope.
    fn ls_inputs(&mut self, args: &[Node], from: usize, env: Env) -> Result<Vec<Value>> {
        let end = match args.last() {
            Some(Node::Scope(_)) => args.len() - 1,
            _ => args.len(),
        };
        (from..end).map(|i| self.arg(args, i, env)).collect()
    }

    /// Moves what a child printed to the parent's output.
    fn ls_output(&mut self, id: i64) {
        let text = std::mem::take(&mut self.ls_child(id).model.io.output);
        if !text.is_empty() {
            self.io.print(&text, false);
        }
    }

    /// Whether the children the code runs draw from copies of their generators: where the code
    /// doesn't draw from the parent's own (`with-local-randomness`, a plot, a reading of the
    /// model), as NetLogo's do (research into the extension's source; measured for plots and
    /// readings, nested children too:
    /// `crates/logos-experiment/tests/levelspace_readings.rs`).
    fn children_draw_copies(&self) -> bool {
        self.io.local_randomness > 0 || self.io.plotting || self.io.generator_copied
    }

    /// Runs commands (or a reporter) in a child with inputs by name; its error as the extension
    /// reports it. Where [`Machine::children_draw_copies`], the child draws from a copy of its
    /// generator.
    fn ls_call(
        &mut self,
        id: i64,
        body: &str,
        reporter: bool,
        inputs: &[(&str, Value)],
    ) -> Result<Value> {
        let local = self.children_draw_copies();
        let child = self.ls_child(id);
        let name = child.name();
        let ran = child
            .model
            .call_text(body, reporter, inputs, local)
            .map_err(|e| child_error(id, &name, e));
        self.ls_output(id);
        ran
    }

    /// Runs a code block in children, each in turn: as an anonymous command (or reporter)
    /// given the extension's arguments, with the `ls:let` variables in scope (research into the
    /// extension's source). All run; the first error, in their order, is reported after.
    /// A reporter's values may hold no agents.
    fn ls_run(
        &mut self,
        ids: &[i64],
        code: &str,
        reporter: bool,
        lets: &[(Arc<str>, Value)],
        arguments: &[Value],
    ) -> Result<Vec<Value>> {
        let names: Vec<String> = (0..arguments.len())
            .map(|i| format!("__lsarg{i}"))
            .collect();
        let body = format!(
            "({} [ {code}]{})",
            if reporter { "runresult" } else { "run" },
            names.iter().map(|n| format!(" {n}")).collect::<String>()
        );
        let mut inputs: Vec<(&str, Value)> = lets.iter().map(|(n, v)| (&**n, v.clone())).collect();
        inputs.extend(
            names
                .iter()
                .map(String::as_str)
                .zip(arguments.iter().cloned()),
        );
        let unpassable = lets.iter().find_map(|(_, v)| not_passable(v));
        let mut results = Vec::with_capacity(ids.len());
        let mut first_error = None;
        for &id in ids {
            let ran = match unpassable {
                Some(class) => {
                    let name = self.ls_child(id).name();
                    Err(failed(format!(
                        "Model {id} ({name}) encountered an error: {class}"
                    )))
                }
                None => self.ls_call(id, &body, reporter, &inputs),
            };
            let ran = ran.and_then(|v| {
                if reporter && !reportable(&v) {
                    let name = self.ls_child(id).name();
                    Err(failed(format!(
                        "Model {id} ({name}) encountered an error: You cannot report agents or agentsets from LevelSpace models."
                    )))
                } else {
                    Ok(v)
                }
            });
            match ran {
                Ok(v) => results.push(v),
                Err(Error::Halted) => return Err(Error::Halted),
                Err(e) => {
                    results.push(Value::Nobody);
                    first_error.get_or_insert(e);
                }
            }
        }
        match first_error {
            Some(e) => Err(e),
            None => Ok(results),
        }
    }

    /// `ls:random-seed` and `ls:show-all` passed on to a child: in one that uses LevelSpace the
    /// code runs; in another, a seed seeds its generator (not where the children draw from
    /// copies, where NetLogo seeds a copy) and the rest does nothing.
    fn ls_pass_on(&mut self, id: i64, body: &str, inputs: &[(&str, Value)]) -> Result<()> {
        if self.ls_child(id).model.uses_extension("ls") {
            self.ls_call(id, body, false, inputs)?;
        } else if let Some((_, Value::Number(seed))) = inputs.first()
            && !self.children_draw_copies()
        {
            let seed = *seed as i32 as u32;
            self.ls_child(id).model.world_mut().rng().set_seed(seed);
        }
        Ok(())
    }

    /// `ls:create-models` and `ls:create-interactive-models` (headless here): each child is made
    /// from the file, its generator seeded with the parent's next number and the child given
    /// the next model number (research into the extension's source), then the optional
    /// commands run with its number.
    fn ls_create(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<()> {
        let n = self.number_arg(prim, args, 0, env)?.trunc() as i64;
        let file = self.string_arg(prim, args, 1, env)?;
        let commands = match args.get(2) {
            Some(_) => Some(self.closure_arg(prim, args, 2, env)?),
            None => None,
        };
        let path = self.path(&file);
        for _ in 0..n.max(0) {
            let opener = self
                .io
                .model_opener
                .clone()
                .ok_or_else(|| failed("this program can't open models for LevelSpace"))?;
            let mut model = (opener.0)(&path).map_err(|e| match e {
                ChildError::Missing => failed(missing_file(&path)),
                ChildError::Model(message) => failed(message),
            })?;
            model.io.model_opener = Some(opener);
            model.io.halt = self.io.halt.clone();
            // The child has machine code when its parent does, whatever a model that doesn't
            // say would get: the parent's host chose for both. A child that can't be
            // compiled again keeps the code it opened with.
            let _ = model.set_netlogo_let_quirk(self.program.netlogo_let_quirk);
            #[cfg(feature = "jit")]
            let _ = model.set_jit(self.program.jit != 0);
            let seed = self.world.rng().next_bits(32);
            model.world_mut().rng().set_seed(seed);
            let ls = self.ls_state();
            let id = ls.counter;
            ls.counter += 1;
            ls.models.insert(
                id,
                Child {
                    model: Box::new(model),
                    name: None,
                    path: path.clone(),
                },
            );
            if let Some(c) = &commands {
                self.run_closure(c, &[Value::Number(id as f64)], env)?;
            }
        }
        Ok(())
    }

    pub(crate) fn exec_ls(&mut self, op: LsOp, args: &[Node], env: Env) -> Exec {
        let prim = Prim::Ls(op);
        match op {
            // The compiler makes `ls:let` a variable of its own (`compile.rs`).
            LsOp::Let => {}
            LsOp::Ask => {
                let (ids, _) = self.ls_ids(prim, args, 0, env)?;
                let code = self.string_arg(prim, args, 1, env)?;
                let arguments = self.ls_inputs(args, 2, env)?;
                let lets = self.ls_lets(args, env);
                self.ls_run(&ids, &code, false, &lets, &arguments)?;
            }
            LsOp::CreateModels | LsOp::CreateInteractiveModels => {
                self.ls_create(prim, args, env)?
            }
            LsOp::SetName => {
                let id = self.number_arg(prim, args, 0, env)?.trunc() as i64;
                let name = self.string_arg(prim, args, 1, env)?;
                self.ls_check(&[id])?;
                self.ls_child(id).name = Some(name.to_string());
            }
            LsOp::Close => {
                let (ids, _) = self.ls_ids(prim, args, 0, env)?;
                let ls = self.ls_state();
                for id in ids {
                    ls.models.remove(&id);
                }
            }
            LsOp::Reset => self.io.ls = Some(Box::default()),
            LsOp::Show | LsOp::Hide => {
                self.ls_ids(prim, args, 0, env)?;
            }
            LsOp::ShowAll | LsOp::HideAll => {
                let (ids, _) = self.ls_ids(prim, args, 0, env)?;
                let body = if op == LsOp::ShowAll {
                    "ls:show-all ls:models"
                } else {
                    "ls:hide-all ls:models"
                };
                for id in ids {
                    self.ls_pass_on(id, body, &[])?;
                }
            }
            LsOp::RandomSeed => {
                let n = self.number_arg(prim, args, 0, env)?.trunc();
                if !(-2_147_483_648.0..=2_147_483_647.0).contains(&n) {
                    return Err(failed(format!(
                        "{} is not in the allowable range for random seeds (-2147483648 to 2147483647)",
                        crate::dump::number(n)
                    )));
                }
                self.world.rng().set_seed(n as i64 as i32 as u32);
                let ids: Vec<i64> = self.ls_state().models.keys().copied().collect();
                for id in ids {
                    // Each child in turn gets the parent's next number (research into the
                    // extension's source).
                    let seed = self.world.rng().next_bits(32) as i32;
                    self.ls_pass_on(
                        id,
                        "ls:random-seed seed",
                        &[("seed", Value::Number(f64::from(seed)))],
                    )?;
                }
            }
            LsOp::Assign => {
                let (ids, _) = self.ls_ids(prim, args, 0, env)?;
                let global = self.string_arg(prim, args, 1, env)?;
                let value = self.arg(args, 2, env)?;
                let body = format!("set {global} __ls-assign-var");
                let mut first_error = None;
                for id in ids {
                    match self.ls_call(id, &body, false, &[("__ls-assign-var", value.clone())]) {
                        Ok(_) => {}
                        Err(Error::Halted) => return Err(Error::Halted),
                        Err(e) => {
                            first_error.get_or_insert(e);
                        }
                    }
                }
                if let Some(e) = first_error {
                    return Err(e);
                }
            }
            _ => {
                return Err(failed(format!(
                    "{} is a reporter, not a command",
                    op.name()
                )));
            }
        }
        Ok(Flow::Next)
    }

    pub(crate) fn eval_ls(&mut self, op: LsOp, args: &[Node], env: Env) -> Result<Value> {
        let prim = Prim::Ls(op);
        Ok(match op {
            LsOp::Of | LsOp::Report => {
                // `[ code ] ls:of models`, `ls:report models [ code ] arguments...`.
                let (ids_at, code_at) = if op == LsOp::Of { (1, 0) } else { (0, 1) };
                let (ids, list) = self.ls_ids(prim, args, ids_at, env)?;
                let code = self.string_arg(prim, args, code_at, env)?;
                let arguments = if op == LsOp::Report {
                    self.ls_inputs(args, 2, env)?
                } else {
                    Vec::new()
                };
                let lets = self.ls_lets(args, env);
                let values = self.ls_run(&ids, &code, true, &lets, &arguments)?;
                if list {
                    Value::list(values)
                } else {
                    values.into_iter().next().unwrap_or(Value::Nobody)
                }
            }
            LsOp::With => {
                let models = self.list_arg(prim, args, 0, env)?;
                let code = self.string_arg(prim, args, 1, env)?;
                let lets = self.ls_lets(args, env);
                let ids = self.ls_numbers(&models.to_vec())?;
                self.ls_check(&ids)?;
                let values = self.ls_run(&ids, &code, true, &lets, &[])?;
                let mut kept = Vec::new();
                for ((m, &id), v) in models.iter().zip(&ids).zip(values) {
                    match v {
                        Value::Boolean(true) => kept.push(m.clone()),
                        Value::Boolean(false) => {}
                        other => {
                            let name = self.ls_child(id).name();
                            return Err(failed(format!(
                                "ls:with expected a true/false value from {name}, but got {} instead.",
                                crate::dump::dump(self.world, &other, false)
                            )));
                        }
                    }
                }
                Value::list(kept)
            }
            LsOp::NameOf | LsOp::PathOf | LsOp::UsesLevelSpace => {
                let (ids, list) = self.ls_ids(prim, args, 0, env)?;
                let values: Vec<Value> = ids
                    .iter()
                    .map(|&id| {
                        let child = self.ls_child(id);
                        match op {
                            LsOp::NameOf => Value::string(&child.name()),
                            LsOp::PathOf => Value::string(&child.path.display().to_string()),
                            _ => Value::Boolean(child.model.uses_extension("ls")),
                        }
                    })
                    .collect();
                if list {
                    Value::list(values)
                } else {
                    values.into_iter().next().unwrap_or(Value::Nobody)
                }
            }
            LsOp::Models => Value::list(
                self.ls_state()
                    .models
                    .keys()
                    .map(|&id| Value::Number(id as f64))
                    .collect(),
            ),
            LsOp::ModelExists => {
                let id = self.number_arg(prim, args, 0, env)?.trunc() as i64;
                Value::Boolean(self.ls_state().models.contains_key(&id))
            }
            _ => {
                return Err(failed(format!(
                    "{} is a command, not a reporter",
                    op.name()
                )));
            }
        })
    }
}
