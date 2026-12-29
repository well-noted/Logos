//! Turns the `logos-syntax` full parse (`parse_with`) into the executable tree of
//! [`crate::code`]. The parser has already decided what every name refers to and what each
//! bracketed block is (command block, reporter block, anonymous procedure or literal list), so
//! this step looks the names up in the world's [`Layout`], numbers the procedures, gives every
//! local variable a slot in a frame, and reads literals into values.
//!
//! A primitive the engine doesn't have yet compiles to a node that fails when it runs, and is
//! listed in [`Program::unsupported`] so the caller can open the model on NetLogo instead.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use logos_syntax::ast::{Procedure as AstProcedure, Structure};
use logos_syntax::{
    Context, Language, Owner, SyntaxElement, SyntaxError, SyntaxKind::*, SyntaxNode, SyntaxToken,
    Target, parse_with,
};

use crate::code::{
    AgentVar, Block, Lambda, LambdaBody, Node, Pattern, Place, Procedure, Program, Slot, Stmt,
    StmtKind, Unsupported,
};
use crate::prims::{self, Prim};
use crate::value::{BreedId, Value};
use crate::world::{Layout, PatchVar};

mod checks;
mod order;
mod rewrite;
mod shared_lets;
mod text;

use order::{ParseOrder, type_error_before_names};
use rewrite::rewrite;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum CompileError {
    /// The parser found errors; the first is in the message.
    #[error("{}", first_error(.0))]
    Syntax(Vec<SyntaxError>),
    #[error("{0}")]
    Invalid(String),
}

fn first_error(errors: &[SyntaxError]) -> String {
    errors
        .first()
        .map(|e| format!("{} (at {}..{})", e.message, e.span.start, e.span.end))
        .unwrap_or_default()
}

type Result<T> = std::result::Result<T, CompileError>;

fn invalid<T>(message: impl Into<String>) -> Result<T> {
    Err(CompileError::Invalid(message.into()))
}

/// What a compilation needs to know about the program around the code.
pub struct Scope<'a> {
    pub language: &'a Language,
    /// The declarations and procedures of the whole program, with names in upper case.
    pub structure: &'a Structure,
    /// The globals the interface's widgets define.
    pub interface_globals: &'a [String],
    pub layout: &'a Layout,
    /// The code is run by the observer (commands typed or a button, a reporter observed): the
    /// context NetLogo checks its primitives against ([`Lower::narrow`]). Otherwise any agent
    /// may run it.
    pub observer: bool,
    /// The code is text a program runs (`run`, `runresult`): NetLogo compiles it as it does any
    /// code, so its type errors are the compile ones.
    pub snippet: bool,
    /// The code is a model's own: NetLogo refuses to open a model whose code its compiler
    /// refuses (contexts, folded constants, input types), so these errors are raised for it as
    /// for code typed to the observer.
    pub model: bool,
    /// An anonymous reporter's input with the name of a `let` from a block that has ended reads
    /// that `let`, as in NetLogo 7.0.4 ([`shared_lets`]); off, it reads what it is given.
    pub netlogo_let_quirk: bool,
}

/// Compiles a program made of these sources (a model's code and its `__includes` files).
/// Procedures are numbered in the order of `scope.structure.procedures`, which is the order of
/// the sources and of the procedures in each.
pub fn compile(sources: &[&str], scope: &Scope) -> Result<Program> {
    let index = procedure_index(scope.structure);
    let mut by_name: HashMap<String, Procedure> = HashMap::new();
    let mut unsupported = Vec::new();
    for source in sources {
        let (procedures, mut missing) = compile_source(source, scope, &index)?;
        unsupported.append(&mut missing);
        for p in procedures {
            if by_name.contains_key(&p.name) {
                return invalid(format!("There is already a procedure called {}", p.name));
            }
            by_name.insert(p.name.clone(), p);
        }
    }
    let mut procedures = Vec::with_capacity(index.len());
    for (name, _, _) in &scope.structure.procedures {
        match by_name.remove(name) {
            Some(p) => procedures.push(p),
            None => return invalid(format!("the procedure {name} was not found in the sources")),
        }
    }
    Ok(Program {
        procedures,
        plots: Vec::new(),
        unsupported,
        netlogo_let_quirk: scope.netlogo_let_quirk,
        #[cfg(feature = "jit")]
        jit: 0,
    })
}

/// Compiles a source with one procedure in it, such as the commands run from a button or the
/// command center wrapped in `to ... end`, against a compiled program's procedures. The
/// procedure's own name must not be one of the program's.
pub fn compile_snippet(source: &str, scope: &Scope) -> Result<(Procedure, Vec<Unsupported>)> {
    let index = procedure_index(scope.structure);
    let (mut procedures, unsupported) = compile_source(source, scope, &index)?;
    match (procedures.pop(), procedures.is_empty()) {
        (Some(p), true) => Ok((p, unsupported)),
        _ => invalid("expected exactly one procedure"),
    }
}

fn procedure_index(structure: &Structure) -> HashMap<String, usize> {
    structure
        .procedures
        .iter()
        .enumerate()
        .map(|(i, (name, _, _))| (name.clone(), i))
        .collect()
}

fn compile_source(
    source: &str,
    scope: &Scope,
    index: &HashMap<String, usize>,
) -> Result<(Vec<Procedure>, Vec<Unsupported>)> {
    let context = Context {
        language: scope.language,
        structure: scope.structure,
        interface_globals: scope.interface_globals,
    };
    let full = parse_with(source, &context);
    // NetLogo reads the numbers before it parses anything: a whole number that doubles can't
    // hold exactly (more than 2^53) stops the compile whatever else is wrong (7.0.4, recorded).
    // A whole number with more digits than a long holds is judged by its low 64 bits
    // (`number_word_error`), so it can be "Illegal number format" as well.
    let mut number_errors = Vec::new();
    for element in full.parse.syntax().descendants_with_tokens() {
        if let SyntaxElement::Token(t) = element
            && t.kind() == NUMBER
            && t.text()
                .trim_start_matches('-')
                .bytes()
                .all(|b| b.is_ascii_digit())
            && let Some(message) = crate::prims::number_word_error(t.text())
        {
            let range = t.text_range();
            let error = SyntaxError {
                span: usize::from(range.start())..usize::from(range.end()),
                message,
            };
            if error.message.ends_with("as an integer in NetLogo") {
                return Err(CompileError::Syntax(vec![error]));
            }
            number_errors.push(error);
        }
    }
    let references: HashMap<usize, Target> = full
        .references
        .into_iter()
        .map(|r| (r.span.start, r.target))
        .collect();
    let mut lower = Lower::new(scope, index, references);
    // NetLogo's parser finds the errors of names, local variables and types as it reads the code,
    // so which comes first is a matter of where it is read ([`ParseOrder`]).
    // The order of errors by where the parser reads them is worked out for typed code only (a
    // model's own code gets the words of the first error it has).
    let typed = scope.observer || scope.snippet;
    let mut errors = full.parse.errors.clone();
    errors.extend(number_errors);
    // A word that starts like a number and isn't one has the error NetLogo's reader gives it: a
    // whole number above 2^53 is "too large to be represented exactly", stopping the compile as
    // above; one that doubles can't hold is "Number too large".
    for e in &mut errors {
        if e.message == "Illegal number format"
            && let Some(word) = source.get(e.span.clone())
            && let Some(message) = crate::prims::number_word_error(word)
        {
            if message.ends_with("as an integer in NetLogo") {
                return Err(CompileError::Syntax(vec![SyntaxError {
                    span: e.span.clone(),
                    message,
                }]));
            }
            e.message = message;
        }
    }
    if !errors.is_empty() || typed {
        let order = ParseOrder::of(&full.parse.syntax());
        let found = if typed {
            lower.first_type_error(&order)
        } else {
            None
        };
        if !errors.is_empty() {
            // The error of a statement a name that isn't defined cut short is already known to
            // come before that name; and the code read again with the names out of the way
            // gives the order its errors are met in.
            let reread = match found {
                None if typed => type_error_before_names(source, scope, index, &context, &errors),
                _ => None,
            };
            let (new, reread_order) = match reread {
                Some(r) => (r.error, Some(r.order)),
                None => (None, None),
            };
            let order = reread_order.as_ref().unwrap_or(&order);
            errors.sort_by_key(|e| order.error_rank(source, e));
            if let Some(error) = new {
                errors.insert(0, error);
            } else if let Some((rank, error)) = found
                && rank < order.error_rank(source, &errors[0])
            {
                errors.insert(0, error);
            }
            // NetLogo reads every character into words and numbers before it parses: the
            // first of what it refuses there (a character it doesn't allow, a number that
            // isn't one) is the first error of the code.
            if let Some(i) = (0..errors.len())
                .filter(|&i| {
                    matches!(
                        errors[i].message.as_str(),
                        "This non-standard character is not allowed."
                            | "Illegal number format"
                            | "Number too large"
                    )
                })
                .min_by_key(|&i| errors[i].span.start)
            {
                let bad = errors.remove(i);
                errors.insert(0, bad);
            }
            return Err(CompileError::Syntax(errors));
        }
        if let Some((_, error)) = found {
            return invalid(error.message);
        }
    }
    let file = full.parse.source_file();
    let mut procedures = Vec::new();
    for p in file.procedures() {
        procedures.push(lower.procedure(&p)?);
    }
    // NetLogo's constant folding comes after its check of contexts: an error of that one first.
    // A model's own code says where the error is, as NetLogo does; typed code has no place to show.
    if let Some((span, message)) = lower.ctx_error.take() {
        return if scope.model {
            at(span, message)
        } else {
            invalid(message)
        };
    }
    if let Some((span, message)) = lower.fold_error.take() {
        return if scope.model {
            at(span, message)
        } else {
            invalid(message)
        };
    }
    Ok((procedures, lower.unsupported))
}

/// The local variables of one frame: each definition, by where its name starts in the
/// source, and its slot.
#[derive(Default)]
struct Level {
    slots: HashMap<usize, u16>,
    size: u16,
}

struct Lower<'a> {
    /// The input the last type error was about.
    type_arg: std::cell::Cell<Option<usize>>,
    scope: &'a Scope<'a>,
    index: &'a HashMap<String, usize>,
    /// What each name refers to, by where it starts in the source.
    references: HashMap<usize, Target>,
    /// The frames in scope: the procedure's, then one for each enclosing anonymous procedure.
    levels: Vec<Level>,
    /// How many inputs the procedure being lowered has: the first slots of its frame.
    inputs: usize,
    /// The procedure's inputs and the `let` variables of its own frame defined so far, which
    /// text given to `run` and `runresult` can read ([`Node::Scope`]).
    visible: Vec<(Arc<str>, Slot)>,
    /// The `ls:let` variables defined so far, by name, which the code blocks of the `ls`
    /// extension's primitives can read ([`Node::Scope`]). The procedure's own code can't name
    /// them, as in NetLogo: their slots have no name in its scope.
    ls_lets: Vec<(Arc<str>, Slot)>,
    /// In a procedure where it shows, the `let`s that share a slot for their name as NetLogo's
    /// do, and the anonymous reporters' inputs that read it ([`shared_lets`]); with the slot
    /// given to each name so far.
    sharing: Option<shared_lets::Sharing>,
    shared_slots: Vec<(Arc<str>, Slot)>,
    unsupported: Vec<Unsupported>,
    /// What NetLogo's constant folding is run on, made when the first constant expression
    /// comes up ([`crate::fold`]).
    fold: Option<crate::fold::Scratch>,
    /// The first error of a constant expression, kept until the whole code has been checked
    /// for contexts.
    fold_error: Option<(Range<usize>, String)>,
    /// Where the application being lowered is, for the error a constant it folds raises.
    app_span: Range<usize>,
    /// The first error of a primitive that the agents running the code can't use, kept until the
    /// whole code has been lowered ([`Lower::narrow`]).
    ctx_error: Option<(Range<usize>, String)>,
    /// Who can run the code being lowered, narrowed by each primitive on the way
    /// ([`Lower::narrow`]): bits of [`OBSERVER`], [`TURTLE`], [`PATCH`] and [`LINK`].
    ctx: u8,
    /// Whether a `stop` has been lowered in the anonymous procedure being lowered (outside any
    /// inside it): [`Lambda::has_stop`].
    stop_seen: bool,
    /// The types of the inputs of the primitive whose inputs are about to be lowered.
    arg_types: Vec<String>,
    /// Whether the primitive whose inputs are about to be lowered is an extension's.
    ext_prim: bool,
    /// Whether the procedure being lowered is a reporter, and how many blocks another frame runs
    /// (`ask`, `carefully`) the code being lowered is in.
    in_reporter: bool,
    frame_blocks: u32,
    /// For the inputs just lowered by [`Lower::exprs_with`]: who the block given as that input
    /// is for, after the primitives and variables in it have narrowed who runs it
    /// ([`Lower::guard_target`]).
    arg_blocks: Vec<Option<u8>>,
    /// Set for the commands of an `ask` of agents of a kind the compiler can't tell, until
    /// [`Lower::exprs_with`] hands it to the block: the kinds the target can be.
    ask_kinds: Option<u8>,
    /// For the statements being lowered by [`Lower::statements`] when they are those commands.
    block_kinds: Option<u8>,
}

const OBSERVER: u8 = 8;
const TURTLE: u8 = 4;
const PATCH: u8 = 2;
const LINK: u8 = 1;
const ALL_AGENTS: u8 = 15;
/// Any agent but the observer: what runs the blocks given to an agentset of unknown kind.
const ANY_AGENT: u8 = TURTLE | PATCH | LINK;

/// `OTPL` with `-` for who can't, as NetLogo writes who can run a primitive.
fn agent_mask(class: &str) -> u8 {
    class
        .chars()
        .zip([OBSERVER, TURTLE, PATCH, LINK])
        .fold(0, |m, (c, bit)| if c == '-' { m } else { m | bit })
}

/// NetLogo's name for who they are: `turtle/patch`.
fn agent_names(mask: u8) -> String {
    [
        (OBSERVER, "observer"),
        (TURTLE, "turtle"),
        (PATCH, "patch"),
        (LINK, "link"),
    ]
    .iter()
    .filter(|(bit, _)| mask & bit != 0)
    .map(|(_, name)| *name)
    .collect::<Vec<_>>()
    .join("/")
}

fn node_span(n: &SyntaxNode) -> Range<usize> {
    let r = n.text_range();
    usize::from(r.start())..usize::from(r.end())
}

/// A compile error at a place in the code.
fn at<T>(span: Range<usize>, message: impl Into<String>) -> Result<T> {
    Err(CompileError::Syntax(vec![SyntaxError {
        span,
        message: message.into(),
    }]))
}

fn token_span(t: &SyntaxToken) -> Range<usize> {
    let r = t.text_range();
    usize::from(r.start())..usize::from(r.end())
}

fn token_start(t: &SyntaxToken) -> usize {
    usize::from(t.text_range().start())
}

/// A node's children and tokens without whitespace and comments.
fn parts(node: &SyntaxNode) -> Vec<SyntaxElement> {
    node.children_with_tokens()
        .filter(|e| !e.kind().is_trivia())
        .collect()
}

fn is_bracket(e: &SyntaxElement) -> bool {
    matches!(e.kind(), L_BRACKET | R_BRACKET)
}

/// A list literal as NetLogo writes its value in an anonymous procedure's text: `[1 2 [3 "x"]]`,
/// numbers as NetLogo writes them.
fn list_text(node: &SyntaxNode) -> String {
    let mut out = String::new();
    let tokens = node
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| !t.kind().is_trivia());
    for t in tokens {
        let text = t.text();
        if t.kind() != R_BRACKET && !out.is_empty() && !out.ends_with('[') {
            out.push(' ');
        }
        match t.kind() {
            L_BRACKET | R_BRACKET => out.push_str(text),
            STRING => out.push_str(text),
            _ => match text.parse::<f64>() {
                Ok(n) => out.push_str(&crate::dump::number(n)),
                Err(_) => out.push_str(&text.to_ascii_lowercase()),
            },
        }
    }
    out
}

impl<'a> Lower<'a> {
    fn new(
        scope: &'a Scope<'a>,
        index: &'a HashMap<String, usize>,
        references: HashMap<usize, Target>,
    ) -> Lower<'a> {
        Lower {
            type_arg: std::cell::Cell::new(None),
            scope,
            index,
            references,
            levels: Vec::new(),
            inputs: 0,
            visible: Vec::new(),
            ls_lets: Vec::new(),
            sharing: None,
            shared_slots: Vec::new(),
            unsupported: Vec::new(),
            fold: None,
            fold_error: None,
            app_span: 0..0,
            ctx_error: None,
            ctx: ALL_AGENTS,
            stop_seen: false,
            arg_types: Vec::new(),
            ext_prim: false,
            in_reporter: false,
            frame_blocks: 0,
            arg_blocks: Vec::new(),
            ask_kinds: None,
            block_kinds: None,
        }
    }
}

impl Lower<'_> {
    /// Whether the compile errors NetLogo raises for the code are raised: for code typed to the
    /// observer or observed, and for a model's own code.
    fn strict(&self) -> bool {
        self.scope.observer || self.scope.model
    }

    fn procedure(&mut self, p: &AstProcedure) -> Result<Procedure> {
        let name = p
            .name()
            .map(|t| t.text().to_ascii_uppercase())
            .ok_or_else(|| CompileError::Invalid("a procedure has no name".into()))?;
        self.levels = vec![Level::default()];
        self.ctx = if self.scope.observer {
            OBSERVER
        } else {
            ALL_AGENTS
        };
        self.visible.clear();
        self.ls_lets.clear();
        self.in_reporter = p.is_reporter();
        self.frame_blocks = 0;
        let params = p.params();
        self.inputs = params.len();
        for t in &params {
            self.define_name(t)?;
        }
        let body_node = p.body();
        self.sharing = body_node
            .as_ref()
            .and_then(|b| shared_lets::sharing(b, &self.references, self.scope.netlogo_let_quirk));
        self.shared_slots.clear();
        let mut body = match &body_node {
            Some(b) => self.statements(b)?,
            None => Arc::from(Vec::new()),
        };
        // A shared slot holds Java's null until a `let` of its name runs.
        if !self.shared_slots.is_empty() {
            let null = Value::Ext(Arc::new(prims::ExtValue::Null));
            let mut with = Vec::with_capacity(self.shared_slots.len() + body.len());
            for (_, slot) in &self.shared_slots {
                with.push(Stmt {
                    kind: StmtKind::Let(Pattern::One(*slot), Node::Const(null.clone())),
                    span: 0..0,
                });
            }
            with.extend(body.iter().cloned());
            body = Arc::from(with);
        }
        self.sharing = None;
        let level = self.levels.pop().expect("the procedure's level");
        let whole = crate::closure::Whole {
            inputs: params.len(),
            frame: usize::from(level.size),
            reporter: p.is_reporter(),
        };
        let closures =
            crate::closure::enabled().then(|| crate::closure::compile_body(&body, whole));
        let (slotted, slotted_size) = match crate::closure::enabled()
            .then(|| crate::closure::compile_slotted(&body, whole))
            .flatten()
        {
            Some((body, size)) => (Some(body), size),
            None => (None, usize::from(level.size)),
        };
        let kept_inputs = crate::closure::kept_inputs(&body, params.len());
        let stops_with_calls = self.scope.observer && crate::code::stops_with_calls(&body);
        let job = if stops_with_calls && crate::closure::enabled() {
            crate::closure::job_body(&body)
        } else {
            body.clone()
        };
        Ok(Procedure {
            name,
            reporter: p.is_reporter(),
            params: params.len(),
            frame_size: usize::from(level.size),
            body,
            closures,
            slotted,
            slotted_size,
            kept_inputs,
            steady: Default::default(),
            stops_with_calls,
            job,
        })
    }

    /// Gives the name defined at `start` a slot in the innermost frame.
    fn define(&mut self, start: usize) -> Result<Slot> {
        let level = self.levels.len() - 1;
        let shared = match &self.sharing {
            Some(s) if level == 0 => s.lets.get(&start).cloned(),
            _ => None,
        };
        if let Some(name) = &shared
            && let Some(&(_, slot)) = self.shared_slots.iter().find(|(n, _)| n == name)
        {
            self.levels[0].slots.insert(start, slot.index);
            return Ok(slot);
        }
        let l = &mut self.levels[level];
        let index = l.size;
        l.size = l
            .size
            .checked_add(1)
            .ok_or_else(|| CompileError::Invalid("too many local variables".into()))?;
        l.slots.insert(start, index);
        let slot = Slot {
            level: level as u16,
            index,
        };
        if let Some(name) = shared {
            self.shared_slots.push((name, slot));
        }
        Ok(slot)
    }

    /// The shared slot an anonymous reporter's input named at `t` reads instead of its value
    /// ([`shared_lets`]).
    fn shared_read(&self, t: &SyntaxToken) -> Option<Slot> {
        let name = self.sharing.as_ref()?.reads.get(&token_start(t))?;
        self.shared_slots
            .iter()
            .find(|(n, _)| n == name)
            .map(|&(_, slot)| slot)
    }

    /// Gives a name from the source a slot. Those of the procedure's own frame are visible to
    /// `run` and `runresult` from there on, whatever block they are in, and those of an
    /// anonymous procedure aren't: NetLogo's answers, recorded (`tests/primitives.rs`,
    /// `run-text-locals`).
    fn define_name(&mut self, t: &SyntaxToken) -> Result<Slot> {
        let slot = self.define(token_start(t))?;
        if self.levels.len() == 1 {
            let name: Arc<str> = Arc::from(t.text().to_ascii_uppercase());
            self.visible.retain(|(n, _)| *n != name);
            self.visible.push((name, slot));
        }
        Ok(slot)
    }

    /// A primitive's arguments: `run` and `runresult` given something other than an anonymous
    /// procedure written there may be given text, so they also get the names it can read.
    fn prim_args(
        &mut self,
        prim: Prim,
        args: &[SyntaxNode],
        block: Option<u8>,
    ) -> Result<Box<[Node]>> {
        let nodes = self.exprs_with(args, block)?;
        if let Prim::Ls(op) = prim
            && op.reads_lets()
        {
            let mut nodes = nodes.into_vec();
            nodes.push(Node::Scope(self.ls_scope()));
            return Ok(nodes.into());
        }
        if !matches!(prim, Prim::Run | Prim::RunResult)
            || matches!(nodes.first(), Some(Node::Lambda(_)))
            || self.visible.is_empty()
        {
            return Ok(nodes);
        }
        let mut nodes = nodes.into_vec();
        nodes.push(Node::Scope(Arc::from(self.visible.as_slice())));
        Ok(nodes.into())
    }

    fn local(&self, definition: usize, name: &str) -> Result<Slot> {
        for (level, l) in self.levels.iter().enumerate().rev() {
            if let Some(&index) = l.slots.get(&definition) {
                return Ok(Slot {
                    level: level as u16,
                    index,
                });
            }
        }
        invalid(format!(
            "the local variable {name} is used outside its scope"
        ))
    }

    fn target(&self, t: &SyntaxToken) -> Result<Target> {
        self.references
            .get(&token_start(t))
            .cloned()
            .ok_or_else(|| {
                CompileError::Invalid(format!("Nothing named {} has been defined", t.text()))
            })
    }

    /// The statements among a node's children: a body, or the inside of a block.
    fn statements(&mut self, parent: &SyntaxNode) -> Result<Block> {
        let mut out = Vec::new();
        // NetLogo refuses an agent each statement of the commands it runs is not for, when it
        // gets to the statement: where the primitives and variables so far leave fewer agents,
        // the statement is preceded by the check, if the agents asked may be refused.
        let kinds = self.block_kinds.take();
        for child in parent.children() {
            match child.kind() {
                STATEMENT | PARENS => {
                    let before = self.ctx;
                    let stmt = self.statement(&child)?;
                    if let Some(kinds) = kinds
                        && self.ctx != before
                        && kinds & !self.ctx != 0
                    {
                        out.push(Stmt {
                            kind: StmtKind::Prim(Prim::CheckAgent(self.ctx), Vec::new().into()),
                            span: stmt.span.clone(),
                        });
                    }
                    out.push(stmt);
                }
                ANON_PARAMS => {}
                ERROR => return invalid(format!("cannot compile `{}`", child.text())),
                k => return invalid(format!("unexpected {k:?} among statements")),
            }
        }
        Ok(Arc::from(out))
    }

    fn statement(&mut self, node: &SyntaxNode) -> Result<Stmt> {
        let span = node_span(node);
        if node.kind() == PARENS {
            let inner = node
                .children()
                .next()
                .ok_or_else(|| CompileError::Invalid("empty parentheses".into()))?;
            return self.statement(&inner);
        }
        let parts = parts(node);
        let Some(SyntaxElement::Token(head)) = parts.first() else {
            return invalid("a statement starts with its command");
        };
        let args: Vec<SyntaxNode> = parts[1..]
            .iter()
            .filter_map(|e| e.as_node().cloned())
            .collect();
        let kind = match self.target(head)? {
            Target::Primitive(name) if name == "let" => {
                let [names, value] = args.as_slice() else {
                    return invalid("LET takes a name and a value");
                };
                // The name comes into scope before the value, as the parser has it.
                let pattern = self.pattern(names)?;
                StmtKind::Let(pattern, self.expr(value)?)
            }
            Target::Primitive(name) if name == "set" => {
                let [place, value] = args.as_slice() else {
                    return invalid("SET takes a variable and a value");
                };
                StmtKind::Set(self.place(place)?, self.expr(value)?)
            }
            Target::Primitive(name) => {
                self.narrow(&name, head)?;
                let block = self.block_context(&name, &args);
                self.arg_types = self.input_types(&name);
                self.ext_prim = name.contains(':');
                let kind = match prims::primitive(&name) {
                    Some(Prim::Ls(prims::LsOp::Let)) => self.ls_let(&args)?,
                    Some(Prim::Stop) if self.levels.len() > 1 => {
                        self.stop_seen = true;
                        StmtKind::Prim(Prim::StopLambda, Vec::new().into())
                    }
                    Some(p) => {
                        if p == Prim::Ask && block == Some(ANY_AGENT) {
                            self.ask_kinds = args.first().map(|t| self.reported_kinds(t, true));
                        }
                        // `report` belongs to the procedure itself, not to commands another
                        // frame runs (NetLogo's compile errors).
                        if p == Prim::Report && self.strict() && self.levels.len() <= 1 {
                            if !self.in_reporter {
                                return self.fail(
                                    span.clone(),
                                    "REPORT can only be used inside TO-REPORT.",
                                );
                            }
                            if self.frame_blocks > 0 {
                                return self.fail(
                                    span.clone(),
                                    "REPORT must be immediately inside a TO-REPORT.",
                                );
                            }
                        }
                        let frame = matches!(
                            p,
                            Prim::Carefully
                                | Prim::WithLocalRandomness
                                | Prim::WithoutInterruption
                                | Prim::AskConcurrent
                        );
                        self.frame_blocks += u32::from(frame);
                        let first_local = self.levels.last().map_or(0, |l| l.size);
                        let mut nodes = self.prim_args(p, &args, block)?;
                        // The `let` variables written in the commands of `ask-concurrent` are
                        // each agent's own: where they are (the frame, then the slots from
                        // the first of them to the end), after the inputs.
                        if p == Prim::AskConcurrent
                            && let Some(l) = self.levels.last()
                            && l.size > first_local
                        {
                            let mut more = nodes.into_vec();
                            let level = (self.levels.len() - 1) as f64;
                            more.push(Node::Const(Value::Number(level)));
                            more.push(Node::Const(Value::Number(f64::from(first_local))));
                            more.push(Node::Const(Value::Number(f64::from(l.size))));
                            nodes = more.into();
                        }
                        self.frame_blocks -= u32::from(frame);
                        self.ask_kinds = None;
                        let mut nodes = self.guard_target(p, &args, block, nodes);
                        // In an anonymous procedure a `stop` written inside these commands ends
                        // more than they do: marked by one input more (see `block_stop`).
                        if matches!(
                            p,
                            Prim::Carefully | Prim::WithLocalRandomness | Prim::WithoutInterruption
                        ) && self.levels.len() > 1
                        {
                            let mut more = nodes.into_vec();
                            more.push(Node::Const(Value::Boolean(true)));
                            nodes = more.into();
                        }
                        StmtKind::Prim(p, nodes)
                    }
                    None => self.unsupported_stmt(&name, head),
                };
                // After its inputs', as NetLogo's parser finds them, so is the first one's error.
                self.type_check(&name, head, &args)?;
                kind
            }
            Target::BreedPrimitive { pattern, breed } => {
                self.narrow(&pattern, head)?;
                // Whose blocks they are depends on the kind of breed: not checked.
                match self.breed_primitive(&pattern, &breed)? {
                    Some(p) => StmtKind::Prim(p, self.exprs_with(&args, Some(ALL_AGENTS))?),
                    None => self.unsupported_stmt(&pattern.replace("<breeds>", &breed), head),
                }
            }
            Target::Procedure(name) => {
                let i = self.procedure_number(&name)?;
                StmtKind::Call(i, self.exprs(&args)?)
            }
            other => return invalid(format!("{} is not a command ({other:?})", head.text())),
        };
        Ok(Stmt { kind, span })
    }

    fn unsupported_stmt(&mut self, name: &str, at: &SyntaxToken) -> StmtKind {
        StmtKind::Unsupported(self.note_unsupported(name, at))
    }

    fn note_unsupported(&mut self, name: &str, at: &SyntaxToken) -> Arc<str> {
        let r = at.text_range();
        self.unsupported.push(Unsupported {
            name: name.to_owned(),
            span: usize::from(r.start())..usize::from(r.end()),
        });
        Arc::from(name)
    }

    fn procedure_number(&self, name: &str) -> Result<usize> {
        self.index
            .get(name)
            .copied()
            .ok_or_else(|| CompileError::Invalid(format!("no procedure named {name}")))
    }

    fn breed_id(&self, breed: &str) -> Result<BreedId> {
        self.scope
            .layout
            .breed_id(breed)
            .ok_or_else(|| CompileError::Invalid(format!("no breed named {breed}")))
    }

    fn breed_primitive(&self, pattern: &str, breed: &str) -> Result<Option<Prim>> {
        let id = self.breed_id(breed)?;
        let is_link = self.scope.layout.breed(id).is_link;
        Ok(prims::breed_primitive(pattern, id, is_link))
    }

    fn exprs(&mut self, nodes: &[SyntaxNode]) -> Result<Box<[Node]>> {
        self.exprs_with(nodes, None)
    }

    /// The inputs of a primitive, whose blocks (if it says who runs them) are checked for
    /// contexts as that agent's code.
    fn exprs_with(&mut self, nodes: &[SyntaxNode], block: Option<u8>) -> Result<Box<[Node]>> {
        let types = std::mem::take(&mut self.arg_types);
        let ext = std::mem::take(&mut self.ext_prim);
        let mut classes = vec![None; nodes.len()];
        let lowered = nodes
            .iter()
            .enumerate()
            .map(|(i, n)| match block {
                Some(who) if matches!(n.kind(), COMMAND_BLOCK | REPORTER_BLOCK) => {
                    let saved = std::mem::replace(&mut self.ctx, who);
                    if n.kind() == COMMAND_BLOCK {
                        self.block_kinds = self.ask_kinds.take();
                        self.frame_blocks += 1;
                    }
                    let lowered = self.expr(n);
                    if n.kind() == COMMAND_BLOCK {
                        self.frame_blocks -= 1;
                    }
                    classes[i] = Some(self.ctx);
                    self.ctx = saved;
                    lowered
                }
                // A variable named where the primitive wants a variable (`diffuse pv 0.5`) is no use
                // of it by the agent that runs the code.
                // An extension's primitives take the names of variables the same way.
                _ if types.get(i).is_some_and(|t| t.starts_with("variable"))
                    || (ext && n.kind() == REPORTER_APP && parts(n).len() == 1) =>
                {
                    // Not a use of the variable by the agent running the code.
                    let saved = (self.ctx, self.ctx_error.clone());
                    let lowered = self.expr(n);
                    (self.ctx, self.ctx_error) = saved;
                    lowered
                }
                _ => self.expr(n),
            })
            .collect::<Result<Box<[Node]>>>();
        self.arg_blocks = classes;
        lowered
    }

    /// A compile error with its place for a model's own code (as NetLogo says where), without
    /// for typed code.
    fn fail<T>(&self, span: Range<usize>, message: &str) -> Result<T> {
        if self.scope.model {
            at(span, message)
        } else {
            invalid(message)
        }
    }

    fn expr(&mut self, node: &SyntaxNode) -> Result<Node> {
        match node.kind() {
            LITERAL => self.literal(node),
            PARENS => {
                let inner = node
                    .children()
                    .next()
                    .ok_or_else(|| CompileError::Invalid("empty parentheses".into()))?;
                self.expr(&inner)
            }
            REPORTER_APP => self.application(node),
            COMMAND_BLOCK => Ok(Node::Commands(self.statements(node)?)),
            REPORTER_BLOCK => {
                let inner = node
                    .children()
                    .next()
                    .ok_or_else(|| CompileError::Invalid("an empty reporter block".into()))?;
                Ok(Node::Reporter(Box::new(self.expr(&inner)?)))
            }
            ANON_COMMAND | ANON_REPORTER => {
                // Anonymous procedures can be run by anyone: NetLogo checks them at run time.
                let saved = std::mem::replace(&mut self.ctx, ALL_AGENTS);
                let lowered = self.lambda(node);
                self.ctx = saved;
                lowered
            }
            // A code block given to an extension (LevelSpace's), which compiles it elsewhere:
            // its words one space apart, each followed by one. A symbol: the name as written.
            CODE_BLOCK | SYMBOL => {
                let tokens: Vec<SyntaxToken> = node
                    .descendants_with_tokens()
                    .filter_map(|e| e.into_token())
                    .filter(|t| !t.kind().is_trivia())
                    .collect();
                let inner = match (tokens.first(), tokens.last()) {
                    (Some(a), Some(b))
                        if node.kind() == CODE_BLOCK
                            && a.kind() == L_BRACKET
                            && b.kind() == R_BRACKET
                            && tokens.len() >= 2 =>
                    {
                        &tokens[1..tokens.len() - 1]
                    }
                    (Some(a), _) if node.kind() == CODE_BLOCK && a.kind() == L_BRACKET => {
                        &tokens[1..]
                    }
                    _ => &tokens[..],
                };
                let text: String = if node.kind() == CODE_BLOCK {
                    inner.iter().map(|t| format!("{} ", t.text())).collect()
                } else {
                    inner.iter().map(|t| t.text().to_string()).collect()
                };
                Ok(Node::Const(Value::string(&text)))
            }
            CONCISE => {
                let saved = std::mem::replace(&mut self.ctx, ALL_AGENTS);
                let lowered = self.concise(node);
                self.ctx = saved;
                lowered
            }
            LITERAL_LIST => {
                let tokens: Vec<SyntaxToken> = node
                    .children_with_tokens()
                    .filter_map(|e| e.into_token())
                    .filter(|t| !t.kind().is_trivia())
                    .collect();
                // Without the outer brackets.
                let inner = &tokens[1..tokens.len().saturating_sub(1)];
                let mut pos = 0;
                let items = self.list_items(inner, &mut pos)?;
                Ok(Node::Const(Value::list(items)))
            }
            k => invalid(format!("cannot compile {k:?} `{}`", node.text())),
        }
    }

    fn literal(&mut self, node: &SyntaxNode) -> Result<Node> {
        let parts = parts(node);
        let Some(SyntaxElement::Token(t)) = parts.first() else {
            return invalid("an empty literal");
        };
        Ok(Node::Const(self.token_value(t)?))
    }

    /// The value of a number, string or constant token.
    fn token_value(&self, t: &SyntaxToken) -> Result<Value> {
        match t.kind() {
            NUMBER => t
                .text()
                .parse::<f64>()
                .map(Value::Number)
                .map_err(|_| CompileError::Invalid(format!("{} is not a number", t.text()))),
            STRING => unescape(t.text()).map(|s| Value::string(&s)),
            IDENT => constant(&t.text().to_ascii_lowercase())
                .ok_or_else(|| CompileError::Invalid(format!("{} is not a constant", t.text()))),
            k => invalid(format!("{k:?} is not supported as a value")),
        }
    }

    /// The items of a literal list from `tokens[*pos]` up to the closing bracket or the end.
    fn list_items(&self, tokens: &[SyntaxToken], pos: &mut usize) -> Result<Vec<Value>> {
        let mut items = Vec::new();
        while *pos < tokens.len() {
            let t = &tokens[*pos];
            *pos += 1;
            match t.kind() {
                L_BRACKET => {
                    let inner = self.list_items(tokens, pos)?;
                    items.push(Value::list(inner));
                }
                R_BRACKET => return Ok(items),
                // A value in parentheses is the value (the parser checked that it is one).
                COMMA | L_PAREN | R_PAREN => {}
                _ => items.push(self.token_value(t)?),
            }
        }
        Ok(items)
    }

    /// A reporter with its arguments, or a variable.
    fn application(&mut self, node: &SyntaxNode) -> Result<Node> {
        let parts = parts(node);
        // Infix reporters have their left argument first.
        let (head, args): (SyntaxToken, Vec<SyntaxNode>) = match parts.first() {
            Some(SyntaxElement::Token(t)) => (
                t.clone(),
                parts[1..]
                    .iter()
                    .filter_map(|e| e.as_node().cloned())
                    .collect(),
            ),
            Some(SyntaxElement::Node(left)) => {
                let Some(SyntaxElement::Token(t)) = parts.get(1) else {
                    return invalid("an infix reporter without its name");
                };
                let mut args = vec![left.clone()];
                args.extend(parts[2..].iter().filter_map(|e| e.as_node().cloned()));
                (t.clone(), args)
            }
            None => return invalid("an empty expression"),
        };
        let target = self.target(&head)?;
        self.app_span = node_span(node);
        self.apply(target, &head, &args)
    }

    /// NetLogo runs a pure primitive whose inputs are all constants while it compiles, and an
    /// error it raises is the compile error ([`crate::fold`]).
    fn fold_check(&mut self, node: &Node, span: Range<usize>) {
        // As the context check (`narrow`).
        if !self.strict() || self.fold_error.is_some() {
            return;
        }
        let layout = self.scope.layout;
        let scratch = self
            .fold
            .get_or_insert_with(|| crate::fold::Scratch::new(layout));
        if let Err(message) = scratch.check(node) {
            self.fold_error = Some((span, message));
        }
    }

    fn apply(&mut self, target: Target, head: &SyntaxToken, args: &[SyntaxNode]) -> Result<Node> {
        let app = self.app_span.clone();
        let no_args = |node: Node| {
            if args.is_empty() {
                Ok(node)
            } else {
                invalid(format!("{} takes no inputs", head.text()))
            }
        };
        match target {
            Target::Local { name, definition } => match self.shared_read(head) {
                Some(slot) => no_args(Node::Local(slot)),
                None => no_args(Node::Local(self.local(definition.start, &name)?)),
            },
            Target::Global(name) => match self.scope.layout.global_index(&name) {
                Some(i) => no_args(Node::Global(i)),
                None => invalid(format!("no global named {name}")),
            },
            Target::AgentVariable { owner, name } => no_args(Node::Var(self.agent_var(
                &owner,
                &name,
                token_span(head),
            )?)),
            Target::Constant => no_args(Node::Const(self.token_value(head)?)),
            Target::Procedure(name) => {
                let i = self.procedure_number(&name)?;
                Ok(Node::Call(i, self.exprs(args)?))
            }
            Target::Primitive(name) => match prims::primitive(&name) {
                // `-` with one input is negation: `(- x)`.
                Some(Prim::Minus) if args.len() == 1 => {
                    Ok(Node::Prim(Prim::Negate, self.exprs(args)?))
                }
                Some(p) => {
                    self.narrow(&name, head)?;
                    let block = self.block_context(&name, args);
                    self.arg_types = self.input_types(&name);
                    self.ext_prim = name.contains(':');
                    let nodes = self.prim_args(p, args, block)?;
                    let node = Node::Prim(p, self.guard_target(p, args, block, nodes));
                    self.type_check(&name, head, args)?;
                    self.fold_check(&node, app);
                    Ok(rewrite(node, self.inputs))
                }
                None => Ok(Node::Unsupported(self.note_unsupported(&name, head))),
            },
            Target::BreedPrimitive { pattern, breed } => {
                self.narrow(&pattern, head)?;
                match self.breed_primitive(&pattern, &breed)? {
                    Some(p) => {
                        let node = Node::Prim(p, self.exprs_with(args, Some(ALL_AGENTS))?);
                        Ok(rewrite(node, self.inputs))
                    }
                    None => {
                        let name = pattern
                            .replace("<breeds>", &breed.to_ascii_lowercase())
                            .replace("<breed>", &breed.to_ascii_lowercase());
                        Ok(Node::Unsupported(self.note_unsupported(&name, head)))
                    }
                }
            }
        }
    }

    fn agent_var(&mut self, owner: &Owner, name: &str, at: Range<usize>) -> Result<AgentVar> {
        let allowed = match owner {
            Owner::Turtle => TURTLE,
            Owner::Patch => TURTLE | PATCH,
            Owner::Link => LINK,
            Owner::TurtleOrLink => TURTLE | LINK,
            Owner::Breed(breed) => match self.breed_id(breed) {
                Ok(id) if self.scope.layout.breed(id).is_link => LINK,
                _ => TURTLE,
            },
        };
        // The variable narrows who the code around it is for, as a primitive does; where no one
        // is left, code typed or observed is refused when it compiles ("You can't use XCOR in an
        // observer context, because XCOR is turtle-only."), as for a primitive ([`Lower::narrow`]).
        if self.ctx & allowed != 0 {
            self.ctx &= allowed;
        } else if self.strict() && self.ctx_error.is_none() {
            let upper = name.to_ascii_uppercase();
            let now = agent_names(self.ctx);
            let article = if now.starts_with('o') { "an" } else { "a" };
            self.ctx_error = Some((
                at,
                format!(
                    "You can't use {upper} in {article} {now} context, because {upper} is {}-only.",
                    agent_names(allowed)
                ),
            ));
        }
        let layout = self.scope.layout;
        let missing = || CompileError::Invalid(format!("no agent variable named {name}"));
        Ok(match owner {
            Owner::Turtle => AgentVar::Turtle(
                layout
                    .turtle_var(BreedId::TURTLES, name)
                    .ok_or_else(missing)?,
            ),
            Owner::Patch => AgentVar::Patch(layout.patch_var(name).ok_or_else(missing)?),
            Owner::Link => {
                AgentVar::Link(layout.link_var(BreedId::LINKS, name).ok_or_else(missing)?)
            }
            Owner::TurtleOrLink => AgentVar::TurtleOrLink(
                layout
                    .turtle_var(BreedId::TURTLES, name)
                    .ok_or_else(missing)?,
                layout.link_var(BreedId::LINKS, name).ok_or_else(missing)?,
            ),
            Owner::Breed(breed) => {
                let id = self.breed_id(breed)?;
                if layout.breed(id).is_link {
                    AgentVar::Link(layout.link_var(id, name).ok_or_else(missing)?)
                } else {
                    AgentVar::Turtle(layout.turtle_var(id, name).ok_or_else(missing)?)
                }
            }
        })
    }

    /// What `let` defines.
    fn pattern(&mut self, node: &SyntaxNode) -> Result<Pattern> {
        match node.kind() {
            NAME => {
                let t = parts(node)
                    .into_iter()
                    .find_map(|e| e.into_token())
                    .ok_or_else(|| CompileError::Invalid("a name without its text".into()))?;
                Ok(Pattern::One(self.define_name(&t)?))
            }
            NAMES => {
                let mut inner = Vec::new();
                for child in node.children() {
                    inner.push(self.pattern(&child)?);
                }
                Ok(Pattern::Many(inner))
            }
            k => invalid(format!("LET expected a name, not {k:?}")),
        }
    }

    /// What `set` changes.
    fn place(&mut self, node: &SyntaxNode) -> Result<Place> {
        match node.kind() {
            REPORTER_APP => {
                let parts = parts(node);
                let Some(SyntaxElement::Token(t)) = parts.first() else {
                    return invalid("SET expected a variable");
                };
                if parts.len() > 1 {
                    return invalid(format!("SET expected a variable, not {}", node.text()));
                }
                Ok(match self.target(t)? {
                    Target::Local { name, definition } => {
                        Place::Local(self.local(definition.start, &name)?)
                    }
                    Target::Global(name) => match self.scope.layout.global_index(&name) {
                        Some(i) => Place::Global(i),
                        None => return invalid(format!("no global named {name}")),
                    },
                    Target::AgentVariable { owner, name } => {
                        Place::Var(self.agent_var(&owner, &name, token_span(t))?)
                    }
                    _ => return invalid(format!("SET expected a variable, not {}", t.text())),
                })
            }
            NAMES => {
                let mut inner = Vec::new();
                for child in node.children() {
                    inner.push(self.place(&child)?);
                }
                Ok(Place::Many(inner))
            }
            PARENS => {
                let inner = node
                    .children()
                    .next()
                    .ok_or_else(|| CompileError::Invalid("empty parentheses".into()))?;
                self.place(&inner)
            }
            k => invalid(format!("SET expected a variable, not {k:?}")),
        }
    }

    /// `[ args -> body ]` or `[ body ]` where an anonymous procedure is expected.
    /// `ls:let name value`: a variable of the procedure's frame that only the `ls` extension's
    /// code blocks read, by the name given (a second `ls:let` of a name takes its place).
    fn ls_let(&mut self, args: &[SyntaxNode]) -> Result<StmtKind> {
        let [symbol, value] = args else {
            return invalid("LS:LET takes a name and a value");
        };
        let value = self.expr(value)?;
        let t = symbol
            .descendants_with_tokens()
            .filter_map(|e| e.into_token())
            .find(|t| !t.kind().is_trivia())
            .ok_or_else(|| CompileError::Invalid("LS:LET needs a name".into()))?;
        // One variable a name for the procedure's run (or the anonymous procedure's), whatever
        // block an `ls:let` is in, as the extension keeps them by name for the run:
        // a later `ls:let` of the name sets it (Wolf Sheep Predation -
        // Micro-Sims gives one in each branch of an `ifelse` and reads it after).
        let level = (self.levels.len() - 1) as u16;
        if let Some((_, slot)) = self
            .ls_lets
            .iter()
            .rev()
            .find(|(n, s)| n.eq_ignore_ascii_case(t.text()) && s.level == level)
        {
            return Ok(StmtKind::Set(Place::Local(*slot), value));
        }
        let slot = self.define(token_start(&t))?;
        self.ls_lets.push((Arc::from(t.text()), slot));
        Ok(StmtKind::Let(Pattern::One(slot), value))
    }

    /// The `ls:let` variables the `ls` extension's code blocks read here: for each name, its
    /// innermost.
    fn ls_scope(&self) -> Arc<[(Arc<str>, Slot)]> {
        let mut scope: Vec<(Arc<str>, Slot)> = Vec::new();
        for (name, slot) in self.ls_lets.iter().rev() {
            if !scope.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) {
                scope.push((name.clone(), *slot));
            }
        }
        scope.reverse();
        Arc::from(scope)
    }

    fn lambda(&mut self, node: &SyntaxNode) -> Result<Node> {
        self.levels.push(Level::default());
        let outer_stop = std::mem::replace(&mut self.stop_seen, false);
        // Who runs it isn't known: each statement says who it is for as it is reached.
        let outer_ctx = std::mem::replace(&mut self.ctx, ALL_AGENTS);
        let mut params = 0;
        if let Some(p) = node.children().find(|c| c.kind() == ANON_PARAMS) {
            for name in p.children().filter(|c| c.kind() == NAME) {
                let t = parts(&name)
                    .into_iter()
                    .find_map(|e| e.into_token())
                    .ok_or_else(|| CompileError::Invalid("a name without its text".into()))?;
                self.define(token_start(&t))?;
                params += 1;
            }
        }
        let body = if node.kind() == ANON_COMMAND {
            self.block_kinds = Some(ALL_AGENTS);
            self.statements(node).map(LambdaBody::Commands)
        } else {
            let inner = parts(node)
                .into_iter()
                .filter(|e| !is_bracket(e))
                .filter_map(|e| e.into_node())
                .find(|c| c.kind() != ANON_PARAMS);
            match inner {
                Some(n) => self.expr(&n).map(|body| {
                    // The reporter is refused whole, before it reports anything.
                    if self.ctx == ALL_AGENTS {
                        LambdaBody::Reporter(body)
                    } else {
                        LambdaBody::Reporter(Node::Prim(
                            Prim::CheckAgent(self.ctx),
                            vec![body].into(),
                        ))
                    }
                }),
                None => invalid("an anonymous reporter needs a reporter"),
            }
        };
        self.ctx = outer_ctx;
        let level = self.levels.pop().expect("the anonymous procedure's level");
        let has_stop = self.stop_seen;
        self.stop_seen = outer_stop || has_stop;
        // Its `ls:let` variables are gone with it.
        let depth = self.levels.len() as u16;
        self.ls_lets.retain(|(_, slot)| slot.level < depth);
        let lambda = Lambda::new(
            params,
            usize::from(level.size),
            body?,
            self.netlogo_text(node),
            depth,
        );
        let lambda = lambda.with_stop(has_stop);
        Ok(Node::Lambda(Arc::new(lambda)))
    }

    /// A primitive or procedure named alone where an anonymous procedure is expected:
    /// `foreach xs print`, `sort-by < xs`. It takes as many inputs as the primitive does.
    fn concise(&mut self, node: &SyntaxNode) -> Result<Node> {
        let parts = parts(node);
        let text = node.text().to_string();
        let first = parts
            .first()
            .ok_or_else(|| CompileError::Invalid("an empty concise reporter".into()))?;
        let token = match first {
            SyntaxElement::Node(literal) => {
                // A constant alone: an anonymous reporter that reports it.
                let value = self.literal(literal)?;
                return Ok(Node::Lambda(Arc::new(Lambda::new(
                    0,
                    0,
                    LambdaBody::Reporter(value),
                    text,
                    self.levels.len() as u16,
                ))));
            }
            SyntaxElement::Token(t) => t.clone(),
        };
        let target = self.target(&token)?;
        let lang = self.scope.language;
        let masks = &lang.masks;
        let lower = token.text().to_ascii_lowercase();
        let (inputs, command) = match &target {
            Target::Primitive(name) => {
                if let Some(s) = lang.commands.get(name.as_str()) {
                    (s.total_default(masks), true)
                } else if let Some(s) = lang.reporters.get(name.as_str()) {
                    (s.total_default(masks), false)
                } else {
                    return invalid(format!("{lower} is not a primitive"));
                }
            }
            Target::BreedPrimitive { pattern, .. } => {
                let p = lang
                    .breed_primitives
                    .iter()
                    .find(|p| p.pattern == *pattern)
                    .ok_or_else(|| CompileError::Invalid(format!("{lower} is not a primitive")))?;
                (p.syntax.total_default(masks), p.command)
            }
            Target::Procedure(name) => {
                let (_, reporter, params) = self
                    .scope
                    .structure
                    .procedures
                    .iter()
                    .find(|(n, _, _)| n == name)
                    .ok_or_else(|| CompileError::Invalid(format!("no procedure named {name}")))?;
                (params.len(), !reporter)
            }
            _ => (0, false),
        };
        self.levels.push(Level::default());
        let mut args = Vec::with_capacity(inputs);
        for i in 0..inputs {
            // The arguments' slots have no names in the source; number them past its end.
            let slot = self.define(usize::MAX - i)?;
            args.push(Node::Local(slot));
        }
        let span = node_span(node);
        let body = if command {
            let kind = match target {
                Target::Primitive(name) => match prims::primitive(&name) {
                    Some(p) => StmtKind::Prim(p, args.into()),
                    None => self.unsupported_stmt(&name, &token),
                },
                Target::BreedPrimitive { pattern, breed } => {
                    match self.breed_primitive(&pattern, &breed)? {
                        Some(p) => StmtKind::Prim(p, args.into()),
                        None => self.unsupported_stmt(&lower, &token),
                    }
                }
                Target::Procedure(name) => {
                    StmtKind::Call(self.procedure_number(&name)?, args.into())
                }
                _ => return invalid(format!("{lower} is not a command")),
            };
            LambdaBody::Commands(Arc::from(vec![Stmt { kind, span }]))
        } else {
            let node = match target {
                Target::Primitive(name) => match prims::primitive(&name) {
                    Some(p) => Node::Prim(p, args.into()),
                    None => Node::Unsupported(self.note_unsupported(&name, &token)),
                },
                Target::BreedPrimitive { pattern, breed } => {
                    match self.breed_primitive(&pattern, &breed)? {
                        Some(p) => Node::Prim(p, args.into()),
                        None => Node::Unsupported(self.note_unsupported(&lower, &token)),
                    }
                }
                Target::Procedure(name) => Node::Call(self.procedure_number(&name)?, args.into()),
                // A variable or constant alone.
                other => self.apply(other, &token, &[])?,
            };
            LambdaBody::Reporter(node)
        };
        let level = self.levels.pop().expect("the concise procedure's level");
        Ok(Node::Lambda(Arc::new(Lambda::new(
            inputs,
            usize::from(level.size),
            body,
            text,
            self.levels.len() as u16,
        ))))
    }
}

/// The value of a constant NetLogo names: `true`, `false`, `nobody`, `e`, `pi` and the base
/// colors (NetLogo's dictionary, Constants).
pub fn constant(name: &str) -> Option<Value> {
    Some(match name {
        "true" => Value::Boolean(true),
        "false" => Value::Boolean(false),
        "nobody" => Value::Nobody,
        "e" => Value::Number(std::f64::consts::E),
        "pi" => Value::Number(std::f64::consts::PI),
        "black" => Value::Number(0.0),
        "gray" | "grey" => Value::Number(5.0),
        "white" => Value::Number(9.9),
        "red" => Value::Number(15.0),
        "orange" => Value::Number(25.0),
        "brown" => Value::Number(35.0),
        "yellow" => Value::Number(45.0),
        "green" => Value::Number(55.0),
        "lime" => Value::Number(65.0),
        "turquoise" => Value::Number(75.0),
        "cyan" => Value::Number(85.0),
        "sky" => Value::Number(95.0),
        "blue" => Value::Number(105.0),
        "violet" => Value::Number(115.0),
        "magenta" => Value::Number(125.0),
        "pink" => Value::Number(135.0),
        _ => return None,
    })
}

/// A string literal's text without its quotes, with NetLogo's escapes (`\"`, `\\`, `\n`,
/// `\r`, `\t`) replaced.
fn unescape(literal: &str) -> Result<String> {
    let inner = literal
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or_else(|| CompileError::Invalid(format!("{literal} is not a closed string")))?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            other => {
                return invalid(format!(
                    "invalid escape sequence \\{} in {literal}",
                    other.map(String::from).unwrap_or_default()
                ));
            }
        }
    }
    Ok(out)
}

/// Where the innermost `[` that `offset` is inside is (`offset` itself when it is in no brackets),
/// not counting what is in strings and comments.
fn innermost_open_bracket(source: &str, offset: usize) -> usize {
    let bytes = source.as_bytes();
    let (mut open, mut i, mut in_string) = (Vec::<usize>::new(), 0usize, false);
    while i < bytes.len().min(offset + 1) {
        let c = bytes[i];
        if in_string {
            if c == b'\\' {
                i += 1;
            } else if c == b'"' {
                in_string = false;
            }
        } else {
            match c {
                b'"' => in_string = true,
                b';' => {
                    while i < bytes.len() && bytes[i] != b'\n' {
                        i += 1;
                    }
                }
                b'[' => open.push(i),
                b']' => {
                    open.pop();
                }
                _ => {}
            }
        }
        i += 1;
    }
    open.last().copied().unwrap_or(offset)
}
