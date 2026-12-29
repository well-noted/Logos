//! The executable form of a program: procedures whose bodies are statements and expressions
//! with every name resolved to what it means. [`crate::compile`] makes it from the
//! `logos-syntax` full parse, and [`crate::eval`] runs it. It is the parse tree with the
//! names looked up once, so running it is interpreting the tree.

use std::ops::Range;
use std::sync::Arc;

use crate::prims::Prim;
use crate::value::Value;
use crate::world::{LinkVar, PatchVar, TurtleVar};

/// A local variable: the frame it lives in (0 is the procedure's frame, then one for each
/// anonymous procedure the code is nested in) and its place in that frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub level: u16,
    pub index: u16,
}

/// An agent variable, resolved for each kind of agent that can have it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentVar {
    Turtle(TurtleVar),
    /// A patch variable; a turtle reads and sets the patch it is on.
    Patch(PatchVar),
    Link(LinkVar),
    /// A name both turtles and links have, such as `color`.
    TurtleOrLink(TurtleVar, LinkVar),
}

/// A statement list: a procedure body or a command block.
pub type Block = Arc<[Stmt]>;

/// An expression, or an argument that is a block.
#[derive(Debug, Clone)]
pub enum Node {
    Const(Value),
    Local(Slot),
    Global(usize),
    Var(AgentVar),
    /// A reporter procedure, by its place in [`Program::procedures`], with its arguments.
    Call(usize, Box<[Node]>),
    Prim(Prim, Box<[Node]>),
    /// `[ commands ]` given to a command such as `ask` or `if`.
    Commands(Block),
    /// `[ reporter ]` given to a reporter such as `with` or `of`, run by each agent.
    Reporter(Box<Node>),
    /// An anonymous procedure, made into a value where it is evaluated.
    Lambda(Arc<Lambda>),
    /// A primitive the engine doesn't have yet; running it is an error.
    Unsupported(Arc<str>),
    /// The procedure's inputs and `let` variables defined before a `run` or `runresult` that
    /// may be given text, by name in upper case: the text can read them, as in NetLogo. The
    /// compiler adds it as the primitive's last argument; it is not a value.
    Scope(Arc<[(Arc<str>, Slot)]>),
    /// An input compiled to a closure ([`crate::closure`]) for a primitive the tree runs, with
    /// the tree it was compiled from. Only the closures' copies of the code have them.
    Compiled(Arc<crate::closure::Compiled>),
}

#[derive(Debug, Clone)]
pub struct Stmt {
    pub kind: StmtKind,
    /// Where the statement is in its source.
    pub span: Range<usize>,
}

#[derive(Debug, Clone)]
pub enum StmtKind {
    Let(Pattern, Node),
    Set(Place, Node),
    /// A command procedure with its arguments.
    Call(usize, Box<[Node]>),
    Prim(Prim, Box<[Node]>),
    Unsupported(Arc<str>),
    /// A statement compiled to a closure ([`crate::closure`]) in a block a primitive the tree
    /// runs is given, with the statement it was compiled from. Only the closures' copies of the
    /// code have them.
    Compiled(Arc<crate::closure::CompiledStmt>),
}

impl Stmt {
    /// The statement as the tree has it: for a compiled one, the statement it was compiled
    /// from.
    pub(crate) fn tree(&self) -> &Stmt {
        match &self.kind {
            StmtKind::Compiled(c) => &c.stmt,
            _ => self,
        }
    }
}

/// What `let` defines: one name, or a list of names that takes a list apart.
#[derive(Debug, Clone)]
pub enum Pattern {
    One(Slot),
    Many(Vec<Pattern>),
}

/// What `set` changes.
#[derive(Debug, Clone)]
pub enum Place {
    Local(Slot),
    Global(usize),
    Var(AgentVar),
    Many(Vec<Place>),
}

#[derive(Debug)]
pub struct Procedure {
    /// Upper case, as NetLogo stores it.
    pub name: String,
    pub reporter: bool,
    /// The parameters are the frame's first slots.
    pub params: usize,
    pub frame_size: usize,
    pub body: Block,
    /// The body compiled to closures, when they are on ([`crate::closure`]).
    pub closures: Option<crate::closure::Body>,
    /// The body compiled with its locals in the machine's slots, when it can be.
    pub slotted: Option<crate::closure::Body>,
    /// How many slots a call of [`Procedure::slotted`] takes: its frame's, then those of the
    /// anonymous procedures written in place that run in its slots ([`crate::closure`]).
    pub slotted_size: usize,
    /// The inputs, among the first 64, that the body never sets (bit `k` for input `k`): a
    /// call of [`Procedure::slotted`] may lend such an input the caller's local, which it
    /// gets back unchanged ([`crate::closure`], `Machine::call_slotted`).
    pub kept_inputs: u64,
    /// What a call does about values kept while a reporter that only reads runs
    /// (`closure/steady.rs`).
    pub steady: crate::closure::Steady,
    /// Whether a procedure that ends with `stop` may end the job whose commands these are
    /// ([`stops_with_calls`]).
    pub stops_with_calls: bool,
    /// The body as the tree runs it for a job: with closures, what has no say in whether the job
    /// stops is compiled ([`crate::closure::job_body`]).
    pub job: Block,
}

/// Whether these commands call a command procedure themselves, not from the commands of an `ask`
/// or the like, or run an anonymous command that isn't written there and may do so; or have a
/// `stop` in an anonymous command.
pub(crate) fn stops_with_calls(block: &[Stmt]) -> bool {
    block.iter().any(|stmt| match &stmt.kind {
        StmtKind::Call(..) => true,
        StmtKind::Let(_, value) | StmtKind::Set(_, value) => lambda_calls(value),
        StmtKind::Prim(prim, args) => {
            let own = matches!(
                prim,
                Prim::If
                    | Prim::IfElse
                    | Prim::Repeat
                    | Prim::While
                    | Prim::Loop
                    | Prim::Every
                    | Prim::Carefully
                    | Prim::Nw(_)
            );
            let runs = match prim {
                Prim::Run => true,
                Prim::Foreach => !matches!(args.last(), Some(Node::Lambda(_))),
                _ => false,
            };
            runs || args.iter().any(|arg| match arg {
                Node::Commands(block) if own => stops_with_calls(block),
                Node::Commands(block) => block.iter().any(stops_in_lambda),
                arg => lambda_calls(arg),
            })
        }
        StmtKind::Unsupported(_) => false,
        StmtKind::Compiled(c) => stops_with_calls(std::slice::from_ref(&c.stmt)),
    })
}

/// Whether a `stop` is written in an anonymous command of this statement.
fn stops_in_lambda(stmt: &Stmt) -> bool {
    fn node(n: &Node) -> bool {
        match n {
            Node::Lambda(lambda) => lambda.has_stop,
            Node::Commands(block) => block.iter().any(stops_in_lambda),
            Node::Reporter(value) => node(value),
            Node::Call(_, args) | Node::Prim(_, args) => args.iter().any(node),
            _ => false,
        }
    }
    match &stmt.kind {
        StmtKind::Let(_, value) | StmtKind::Set(_, value) => node(value),
        StmtKind::Call(_, args) | StmtKind::Prim(_, args) => args.iter().any(node),
        StmtKind::Unsupported(_) => false,
        StmtKind::Compiled(c) => stops_in_lambda(&c.stmt),
    }
}

/// Whether an anonymous command written in this expression does so.
fn lambda_calls(node: &Node) -> bool {
    match node {
        Node::Lambda(lambda) => {
            lambda.has_stop
                || match &lambda.body {
                    LambdaBody::Commands(block) => stops_with_calls(block),
                    LambdaBody::Reporter(value) => lambda_calls(value),
                }
        }
        Node::Call(_, args) | Node::Prim(_, args) => args.iter().any(lambda_calls),
        _ => false,
    }
}

#[derive(Debug)]
pub struct Lambda {
    pub params: usize,
    pub frame_size: usize,
    pub body: LambdaBody,
    /// The anonymous procedure as NetLogo shows it ([`crate::compile`]'s `netlogo_text`):
    /// rebuilt from its parse, not as written.
    pub text: String,
    /// The body compiled to closures, when they are on ([`crate::closure`]).
    pub(crate) compiled: Option<crate::closure::LambdaCode>,
    /// The body compiled with its own inputs and locals in the machine's slots, when it can be.
    pub(crate) slotted: Option<crate::closure::LambdaCode>,
    /// The frame level of its own inputs and locals.
    pub(crate) level: u16,
    /// For one rewritten to run in its procedure's slots (`closure/inline.rs`): the first of
    /// the slots of its inputs and locals, which are then locals of the procedure.
    pub(crate) inline: Option<u16>,
    /// Whether a `stop` is written in it, in its own commands or in a block inside them: it
    /// records who runs it (`Machine::lambda_runner`) and is never rewritten into its
    /// procedure's slots.
    pub(crate) has_stop: bool,
}

#[derive(Debug)]
pub enum LambdaBody {
    Commands(Block),
    Reporter(Node),
}

impl Lambda {
    /// An anonymous procedure whose own inputs and locals are at frame `level`, below the
    /// frames of the code it is made in.
    pub(crate) fn new(
        params: usize,
        frame_size: usize,
        body: LambdaBody,
        text: String,
        level: u16,
    ) -> Lambda {
        let on = crate::closure::enabled();
        let compiled = on.then(|| crate::closure::compile_lambda(&body));
        let slotted = on
            .then(|| crate::closure::compile_lambda_slotted(&body, level))
            .flatten();
        Lambda {
            params,
            frame_size,
            body,
            text,
            compiled,
            slotted,
            level,
            inline: None,
            has_stop: false,
        }
    }

    /// `self` with a `stop` in it ([`Lambda::has_stop`]).
    pub(crate) fn with_stop(mut self, has_stop: bool) -> Lambda {
        self.has_stop = has_stop;
        self
    }

    /// `lambda` with `body`, its locals rewritten to be its procedure's from slot `first` on
    /// (`closure/inline.rs`). It is never made into a value, so it has no code of its own.
    pub(crate) fn rewritten(lambda: &Lambda, body: LambdaBody, first: u16) -> Lambda {
        Lambda {
            params: lambda.params,
            frame_size: lambda.frame_size,
            body,
            text: lambda.text.clone(),
            compiled: None,
            slotted: None,
            level: 0,
            inline: Some(first),
            has_stop: lambda.has_stop,
        }
    }

    /// `lambda` with `body`, a copy of its own with calls written out (`closure/calls.rs`), its
    /// locals where they were. It is only compiled rewritten to its procedure's slots, so it
    /// has no code of its own.
    pub(crate) fn with_body(lambda: &Lambda, body: LambdaBody) -> Lambda {
        Lambda {
            params: lambda.params,
            frame_size: lambda.frame_size,
            body,
            text: lambda.text.clone(),
            compiled: None,
            slotted: None,
            level: lambda.level,
            inline: lambda.inline,
            has_stop: lambda.has_stop,
        }
    }

    pub fn is_reporter(&self) -> bool {
        matches!(self.body, LambdaBody::Reporter(_))
    }
}

/// A primitive the engine can't run yet, and where the program uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsupported {
    pub name: String,
    pub span: Range<usize>,
}

/// A plot's code: its setup commands, then its pens', and the same for its update commands,
/// each with the pen it belongs to (none for the plot's own). The plot's state is in
/// [`crate::plots`].
#[derive(Debug, Default)]
pub struct PlotCode {
    pub name: String,
    pub setup: Vec<(Option<usize>, Procedure)>,
    pub update: Vec<(Option<usize>, Procedure)>,
}

/// A compiled program: its procedures, its plots' code, and the primitives it uses that the
/// engine doesn't have.
#[derive(Debug, Default)]
pub struct Program {
    pub procedures: Vec<Procedure>,
    pub plots: Vec<PlotCode>,
    pub unsupported: Vec<Unsupported>,
    /// Whether it was compiled with [`crate::compile::Scope::netlogo_let_quirk`], which the
    /// models LevelSpace opens follow.
    pub(crate) netlogo_let_quirk: bool,
    /// With the `jit` feature: the number of the code store the procedures' machine code is
    /// in (`closure/jit.rs`), or 0 when they have none.
    #[cfg(feature = "jit")]
    pub(crate) jit: u64,
}

impl Program {
    /// A procedure by name, in any case.
    pub fn procedure(&self, name: &str) -> Option<usize> {
        self.procedures
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(name))
    }
}

/// Whether an error of `first`, `last`, `but-first` or `but-last` of an empty string that a
/// statement's value works out is named for the statement in NetLogo 7.0.4 (`set`, `let`) and
/// not for the primitive: the value has such a primitive on a string that isn't a constant and
/// calls nothing whose own error it could be (recorded, `tests/typed_refusals.rs`).
pub(crate) fn names_the_statement(value: &Node) -> bool {
    fn walk(node: &Node, risky: &mut bool, blocked: &mut bool) {
        match node {
            Node::Prim(prim, args) => {
                use Prim::*;
                match prim {
                    First | Last | ButFirst | ButLast | Bf | Bl | Butfirst | Butlast
                        if !args.first().is_some_and(crate::fold::is_constant) =>
                    {
                        *risky = true;
                    }
                    Run | Foreach => *blocked = true,
                    _ => {}
                }
                for a in args.iter() {
                    walk(a, risky, blocked);
                }
            }
            Node::Call(..) | Node::Unsupported(_) => *blocked = true,
            Node::Compiled(c) => walk(&c.node, risky, blocked),
            Node::Reporter(inner) => walk(inner, risky, blocked),
            _ => {}
        }
    }
    let (mut risky, mut blocked) = (false, false);
    walk(value, &mut risky, &mut blocked);
    risky && !blocked
}

thread_local! {
    /// The primitive (`first`, `but-last`, ...) whose error about a computed empty string was
    /// made last, for [`empty_string_name`].
    static EMPTY_PRIM: std::cell::Cell<Option<Prim>> = const { std::cell::Cell::new(None) };
}

/// Notes that `prim` made the error about a computed empty string.
pub(crate) fn note_empty_prim(prim: Prim) {
    EMPTY_PRIM.with(|p| p.set(Some(prim)));
}

/// The primitives of NetLogo 7.0.4 that name the argument they report on in the error of a
/// computed empty string, not the statement (recorded, `tests/fuzz_sol10.rs`): `member? "" (but-first
/// x)` says `but-first`, `(word (but-first x))` says `set`. Those that leave the statement's name
/// are not listed.
const NAMES_ITS_ARGUMENT: &[&str] = &[
    "empty?",
    "is-agent?",
    "is-anonymous-reporter?",
    "is-boolean?",
    "is-list?",
    "is-number?",
    "is-patch?",
    "is-string?",
    "is-turtle?",
    "last",
    "lput",
    "max",
    "median",
    "member?",
    "modes",
    "n-of",
    "position",
    "read-from-string",
    "remove",
    "remove-duplicates",
    "remove-item",
    "replace-item",
    "reverse",
    "runresult",
    "sentence",
    "sublist",
    "substring",
    "up-to-n-of",
];

/// The word that starts NetLogo's error about the computed empty string `value` (a statement's
/// value) works out: the statement's (`set`, `let`) unless the primitive that made it has a
/// parent from [`NAMES_ITS_ARGUMENT`], when it is the name of that parent's argument the
/// error came through (`but-first`, or `word` for `member? "" (word (but-first x))`).
pub(crate) fn empty_string_name(value: &Node, statement: &str) -> String {
    static NAMING: std::sync::OnceLock<Vec<Prim>> = std::sync::OnceLock::new();
    let naming = NAMING.get_or_init(|| {
        NAMES_ITS_ARGUMENT
            .iter()
            .filter_map(|n| crate::prims::primitive(n))
            .collect()
    });
    let Some(failed) = EMPTY_PRIM.with(std::cell::Cell::take) else {
        return statement.to_owned();
    };
    // The way down to the first primitive of that kind on a string that isn't a constant that
    // is evaluated (the deepest and leftmost): the primitives on it, None where a reporter block
    // is entered. The last is the one that made the error.
    fn find(node: &Node, failed: Prim, path: &mut Vec<Option<Prim>>) -> bool {
        match node {
            Node::Prim(p, args) => {
                path.push(Some(*p));
                if args.iter().any(|a| find(a, failed, path)) {
                    return true;
                }
                if *p == failed && !args.first().is_some_and(crate::fold::is_constant) {
                    return true;
                }
                path.pop();
                false
            }
            Node::Reporter(inner) => {
                path.push(None);
                if find(inner, failed, path) {
                    return true;
                }
                path.pop();
                false
            }
            Node::Compiled(c) => find(&c.node, failed, path),
            _ => false,
        }
    }
    let mut path = Vec::new();
    if !find(value, failed, &mut path) {
        return statement.to_owned();
    }
    // From the one that failed up: the first parent that names its argument names the child
    // under it; the root of a reporter block is named when none does before it.
    for i in (0..path.len().saturating_sub(1)).rev() {
        match path[i] {
            Some(parent) if naming.contains(&parent) => {
                return path[i + 1]
                    .map_or_else(|| statement.to_owned(), |c| c.name().to_ascii_lowercase());
            }
            None => {
                return path[i + 1]
                    .map_or_else(|| statement.to_owned(), |c| c.name().to_ascii_lowercase());
            }
            _ => {}
        }
    }
    statement.to_owned()
}
