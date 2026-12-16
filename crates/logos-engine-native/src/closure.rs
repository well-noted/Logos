//! Procedures compiled to closures. When the model compiles, each
//! procedure's body becomes a list of Rust closures that run its statements, so running it no
//! longer dispatches on the tree for each node: arithmetic is worked out on unboxed numbers,
//! comparisons and logic on booleans, and `let`, `set`, `if`, `ifelse`, `repeat`, `while`,
//! `report`, `stop`, procedure calls and `ask` run directly. Every other statement and value
//! is handed to the tree's evaluator with its inputs compiled ([`Node::Compiled`]), so each
//! closure takes the steps the tree takes, in the same order, with the same errors and draws.
//!
//! The tree stays: parallel mode reads asks from it, and the profiler, `run` and anonymous
//! procedures run on it. A procedure whose locals only its compiled code reads keeps them, and
//! its inputs, in the machine's slots, without a lock, when parallel mode is off; others keep
//! them in the frames the tree uses. Closures are off unless
//! `LOGOS_NATIVE_CLOSURES` is set (to anything but `0`), so both paths run in one build; or,
//! when it isn't set at all, for a model whose host asked for machine code (`closure/jit.rs`),
//! which is made from the closures.

use std::fmt;
use std::sync::OnceLock;

use crate::code::{AgentVar, Node, Pattern, Place, Slot, Stmt, StmtKind};
use crate::eval::{Env, Error, Exec, Flow, Machine, Result, fill_zero};
use crate::prims::Prim;
use crate::prims::lists::part_range;
use crate::prims::math::{checked, equal, number_op1, number_op2, ordered};
use crate::value::Value;

pub(crate) type Cmd = Box<dyn Fn(&mut Machine<'_>, &Env<'_>) -> Exec + Send + Sync>;
pub(crate) type Val = Box<dyn Fn(&mut Machine<'_>, &Env<'_>) -> Result<Value> + Send + Sync>;
type Num = Box<dyn Fn(&mut Machine<'_>, &Env<'_>) -> Result<f64> + Send + Sync>;
type Cond = Box<dyn Fn(&mut Machine<'_>, &Env<'_>) -> Result<bool> + Send + Sync>;
/// `of` given its target already worked out.
type OfValue = Box<dyn Fn(&mut Machine<'_>, &Env<'_>, Value) -> Result<Value> + Send + Sync>;

/// A procedure's body as closures, one for each statement.
pub struct Body {
    stmts: std::sync::Arc<[Cmd]>,
    /// With the `jit` feature: the machine code that runs in the statements' place once it
    /// is made (`closure/jit.rs`). It points at the statements, which it shares.
    #[cfg(feature = "jit")]
    unit: Option<std::sync::Arc<jit::Unit>>,
}

impl fmt::Debug for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Body({} statements)", self.stmts.len())
    }
}

/// An input compiled for a primitive the tree runs ([`Node::Compiled`]).
pub struct Compiled {
    pub(crate) val: Val,
    /// What it was compiled from.
    pub(crate) node: Node,
}

impl fmt::Debug for Compiled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Compiled({:?})", self.node)
    }
}

/// A statement compiled for a block a primitive the tree runs is given
/// ([`StmtKind::Compiled`]).
pub struct CompiledStmt {
    pub(crate) cmd: Cmd,
    /// What it was compiled from.
    pub(crate) stmt: Stmt,
}

impl fmt::Debug for CompiledStmt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CompiledStmt({:?})", self.stmt)
    }
}

/// Whether the code being compiled on this thread becomes closures: as
/// `LOGOS_NATIVE_CLOSURES` says when it is set (`0` is off); when it isn't, only for a model
/// that is to have machine code (the `jit` feature), which is made from the closures. Machine
/// code is on by default where it has been checked (`closure/jit.rs`), and so are the
/// closures there; turning machine code off for a model puts it back on the tree.
pub fn enabled() -> bool {
    match asked() {
        Some(on) => on,
        #[cfg(feature = "jit")]
        None => jit::for_this_model(),
        #[cfg(not(feature = "jit"))]
        None => false,
    }
}

/// What `LOGOS_NATIVE_CLOSURES` says: `None` when it isn't set.
fn asked() -> Option<bool> {
    static ASKED: OnceLock<Option<bool>> = OnceLock::new();
    *ASKED.get_or_init(|| std::env::var_os("LOGOS_NATIVE_CLOSURES").map(|v| v != "0"))
}

/// How a body is compiled: with its locals in the frames the tree uses, or in the machine's
/// slots, which only the compiled code reads (`failed` is set when a part left to the tree
/// would need them).
pub(crate) struct Ctx {
    slots: bool,
    /// With `slots`, the frame level whose locals are in the slots: a procedure's own (0), or
    /// an anonymous procedure's, below the frames of the code it was made in, which it reads
    /// as the tree does.
    own: u16,
    failed: std::cell::Cell<bool>,
    /// While compiling a `with` condition with no effects: its parts that are the same for
    /// every member keep their value for the walk ([`walk_constant`]).
    walk: std::cell::Cell<bool>,
}

/// Where a local is read and set when compiling with slots.
enum LocalAt {
    Slot(usize),
    Frame(Slot),
}

impl Ctx {
    /// Where a local at `slot` is, with slots: its own level's in the slots, an outer level's
    /// in its frame; a level past its own fails the compile.
    fn place(&self, slot: Slot) -> LocalAt {
        if slot.level == self.own {
            LocalAt::Slot(usize::from(slot.index))
        } else {
            if slot.level > self.own {
                self.failed.set(true);
            }
            LocalAt::Frame(slot)
        }
    }
}

/// A whole procedure, as its body's machine code needs to know it (`closure/jit.rs`): how
/// many inputs it has, how many slots its frame has (the inputs first), and whether it is a
/// reporter. A build without the `jit` feature makes one for each procedure and reads none.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(not(feature = "jit"), allow(dead_code))]
pub(crate) struct Whole {
    pub inputs: usize,
    pub frame: usize,
    pub reporter: bool,
}

/// A procedure's body with its locals in the tree's frames; `whole` says what the procedure
/// is.
pub(crate) fn compile_body(block: &crate::code::Block, whole: Whole) -> Body {
    let cx = Ctx {
        slots: false,
        own: 0,
        failed: std::cell::Cell::new(false),
        walk: std::cell::Cell::new(false),
    };
    let body = body_in(&cx, block);
    #[cfg(feature = "jit")]
    let body = jit::procedure(&cx, block, body, whole);
    #[cfg(not(feature = "jit"))]
    let _ = whole;
    body
}

/// A procedure's body with its locals and inputs in the machine's slots, when nothing in it
/// that is left to the tree reads them, makes an anonymous procedure or gives `run` text the
/// locals; with the number of slots a call takes.
pub(crate) fn compile_slotted(block: &crate::code::Block, whole: Whole) -> Option<(Body, usize)> {
    // Anonymous procedures called in place run in the procedure's slots, after its frame's.
    let rewritten = inline::rewrite(block, whole.frame);
    let (block, whole) = match &rewritten {
        Some((block, size)) => (
            block,
            Whole {
                frame: *size,
                ..whole
            },
        ),
        None => (block, whole),
    };
    let cx = Ctx {
        slots: true,
        own: 0,
        failed: std::cell::Cell::new(false),
        walk: std::cell::Cell::new(false),
    };
    let body = body_in(&cx, block);
    if cx.failed.get() {
        return None;
    }
    #[cfg(feature = "jit")]
    let body = jit::procedure(&cx, block, body, whole);
    Some((body, whole.frame))
}

/// An anonymous procedure's body compiled, with its locals in the frames it runs in.
pub(crate) enum LambdaCode {
    Reporter(Val),
    Commands(Body),
}

impl fmt::Debug for LambdaCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LambdaCode::Reporter(_) => f.write_str("LambdaCode::Reporter"),
            LambdaCode::Commands(b) => write!(f, "LambdaCode::Commands({b:?})"),
        }
    }
}

/// An anonymous procedure's body, its locals and inputs in the frames it runs in.
pub(crate) fn compile_lambda(body: &crate::code::LambdaBody) -> LambdaCode {
    let cx = Ctx {
        slots: false,
        own: 0,
        failed: std::cell::Cell::new(false),
        walk: std::cell::Cell::new(false),
    };
    match body {
        crate::code::LambdaBody::Reporter(node) => LambdaCode::Reporter(val(&cx, node)),
        crate::code::LambdaBody::Commands(block) => LambdaCode::Commands(body_in(&cx, block)),
    }
}

/// An anonymous procedure's body with its own inputs and locals, at frame `level`, in the
/// machine's slots, when nothing in it left to the tree reads locals or makes an anonymous
/// procedure; the locals of the code it was made in are read in their frames.
pub(crate) fn compile_lambda_slotted(
    body: &crate::code::LambdaBody,
    level: u16,
) -> Option<LambdaCode> {
    let cx = Ctx {
        slots: true,
        own: level,
        failed: std::cell::Cell::new(false),
        walk: std::cell::Cell::new(false),
    };
    let code = match body {
        crate::code::LambdaBody::Reporter(node) => LambdaCode::Reporter(val(&cx, node)),
        crate::code::LambdaBody::Commands(block) => LambdaCode::Commands(body_in(&cx, block)),
    };
    (!cx.failed.get()).then_some(code)
}

mod agents;
mod inline;
mod lists;

/// An anonymous procedure that runs in its procedure's slots, compiled (`closure/inline.rs`):
/// how many inputs it takes, and the first of its slots.
pub(crate) struct Inline {
    params: usize,
    first: usize,
    code: LambdaCode,
}

impl Inline {
    /// Whether `node` is an anonymous procedure rewritten to run in the slots of the
    /// procedure being compiled with them.
    fn is(cx: &Ctx, node: &Node) -> bool {
        cx.slots && cx.own == 0 && matches!(node, Node::Lambda(l) if l.inline.is_some())
    }

    /// The anonymous procedure `node` is, compiled, when [`Inline::is`] says it runs in the
    /// slots.
    fn of(cx: &Ctx, node: &Node) -> Option<Inline> {
        if !Inline::is(cx, node) {
            return None;
        }
        let Node::Lambda(l) = node else {
            return None;
        };
        let first = usize::from(l.inline?);
        let code = match &l.body {
            crate::code::LambdaBody::Reporter(node) => LambdaCode::Reporter(val(cx, node)),
            crate::code::LambdaBody::Commands(block) => LambdaCode::Commands(body_in(cx, block)),
        };
        Some(Inline {
            params: l.params,
            first,
            code,
        })
    }

    /// Writes a call's inputs into the slots, after the error for too few, as
    /// [`Machine::run_closure`] and [`Machine::report_closure`] give it; extra inputs are
    /// ignored.
    #[inline(always)]
    fn enter(&self, m: &mut Machine<'_>, args: &[Value]) -> Result<()> {
        if args.len() < self.params {
            return Err(crate::eval::too_few_inputs(self.params, args.len()));
        }
        let at = m.base + self.first;
        m.slots[at..at + self.params].clone_from_slice(&args[..self.params]);
        Ok(())
    }

    /// Runs it as commands, as [`Machine::run_closure`] runs an anonymous command: a `stop`
    /// or `report` in it is given back to the primitive.
    pub(crate) fn run(&self, m: &mut Machine<'_>, args: &[Value], env: Env) -> Exec {
        let LambdaCode::Commands(body) = &self.code else {
            unreachable!("only anonymous commands are rewritten for commands")
        };
        self.enter(m, args)?;
        match m.run_body(body, &env) {
            Err(Error::StopRun) => Ok(Flow::Next),
            other => other,
        }
    }

    /// Runs it as a reporter, as [`Machine::report_closure`] runs an anonymous reporter:
    /// as code that can't take turns.
    pub(crate) fn report(&self, m: &mut Machine<'_>, args: &[Value], env: Env) -> Result<Value> {
        let LambdaCode::Reporter(f) = &self.code else {
            unreachable!("only anonymous reporters are rewritten for reporters")
        };
        self.enter(m, args)?;
        m.exclusively(|m| f(m, &env))
    }
}

/// The lists given to a primitive, each worked out in turn, as the primitive's `list_arg`
/// takes them.
fn list_inputs(
    m: &mut Machine<'_>,
    env: &Env<'_>,
    prim: Prim,
    lists: &[Val],
) -> Result<Vec<crate::value::List>> {
    let mut items = Vec::with_capacity(lists.len());
    for l in lists {
        match l(m, env)? {
            Value::List(list) => items.push(list),
            other => return Err(m.type_error(prim, "a list", &other)),
        }
    }
    Ok(items)
}

fn body_in(cx: &Ctx, block: &[Stmt]) -> Body {
    Body {
        stmts: block.iter().map(|st| cmd(cx, st)).collect(),
        #[cfg(feature = "jit")]
        unit: None,
    }
}

#[cfg(feature = "jit")]
mod jit;
#[cfg(feature = "jit")]
pub(crate) use jit::{
    Col, HaltFlag, Lay, Scope as JitScope, Store as JitStore, Want as JitWant, vec_words,
};
#[cfg(feature = "jit")]
pub use jit::{
    Stats as JitStats, available as jit_available, enabled as jit_enabled,
    fallbacks as jit_fallbacks, stats as jit_stats, wait_idle as jit_wait_idle,
};

/// An `ask`'s block: its closures, with the `jit` feature the machine code that runs in
/// their place once the block has run a few times (`closure/jit.rs`).
fn ask_block(cx: &Ctx, block: &crate::code::Block) -> Body {
    #[cfg(feature = "jit")]
    if let Some(body) = jit::ask(cx, block) {
        return body;
    }
    body_in(cx, block)
}

/// Whether code reads or sets local variables, makes an anonymous procedure (which keeps
/// them) or hands them to `run` text.
fn node_locals(n: &Node) -> bool {
    match n {
        Node::Local(_) | Node::Lambda(_) | Node::Scope(_) => true,
        Node::Call(_, args) | Node::Prim(_, args) => args.iter().any(node_locals),
        Node::Commands(b) => b.iter().any(stmt_locals),
        Node::Reporter(r) => node_locals(r),
        _ => false,
    }
}

fn stmt_locals(st: &Stmt) -> bool {
    match &st.kind {
        StmtKind::Let(..) => true,
        StmtKind::Set(place, v) => place_locals(place) || node_locals(v),
        StmtKind::Call(_, args) | StmtKind::Prim(_, args) => args.iter().any(node_locals),
        StmtKind::Unsupported(_) | StmtKind::Compiled(_) => false,
    }
}

fn place_locals(p: &Place) -> bool {
    match p {
        Place::Local(_) => true,
        Place::Many(inner) => inner.iter().any(place_locals),
        _ => false,
    }
}

/// Where `run` and `runresult` text in this code read the locals they are given
/// (`Machine::text_input`): with slots, those of the slots' level in the slots
/// (`Some(level)`), those of the levels it is nested in in their frames; without, all in
/// their frames (`None`). A local past the slots' level fails the compile, as reading it
/// would ([`Ctx::place`]).
fn text_scope(cx: &Ctx, scope: &[(std::sync::Arc<str>, Slot)]) -> Option<u16> {
    if !cx.slots {
        return None;
    }
    for (_, slot) in scope {
        let _ = cx.place(*slot);
    }
    Some(cx.own)
}

/// The tree's evaluator runs the statement, a primitive's with its inputs compiled.
fn tree_cmd(cx: &Ctx, stmt: &Stmt) -> Cmd {
    let original = stmt;
    let stmt = match &stmt.kind {
        StmtKind::Prim(prim, args) => Stmt {
            kind: StmtKind::Prim(*prim, tree_args(cx, *prim, args)),
            span: stmt.span.clone(),
        },
        _ => stmt.clone(),
    };
    if cx.slots && stmt_locals(&stmt) {
        cx.failed.set(true);
    }
    // An `every` keeps time by where it was written, which the copy made here must not change:
    // the same `every` has to be the same one whether the tree or compiled code runs it.
    if let StmtKind::Prim(Prim::Every, written) = &original.kind {
        let site = written.as_ptr() as usize;
        return Box::new(move |m, env| {
            m.io.every_site = Some(site);
            m.exec(&stmt, *env)
        });
    }
    Box::new(move |m, env| m.exec(&stmt, *env))
}

/// A primitive's inputs for the tree to evaluate, each expression compiled. Blocks, agent
/// variables, constants, `run`'s scope and anonymous procedures stay as written, and so do
/// the agentsets primitives look at before evaluating them (`neighbors`, `turtles-here`,
/// `turtles-on`, `with`), whose own inputs are compiled.
fn tree_args(cx: &Ctx, prim: Prim, args: &[Node]) -> Box<[Node]> {
    args.iter().map(|a| tree_arg(cx, prim, a)).collect()
}

fn tree_arg(cx: &Ctx, parent: Prim, node: &Node) -> Node {
    match node {
        // The shapes `count`, `any?` and `one-of` look for in their input, to count or pick
        // without making the agentset, stay as written there; anywhere else they compile.
        Node::Prim(
            p @ (Prim::Neighbors
            | Prim::Neighbors4
            | Prim::With
            | Prim::TurtlesHere(_)
            | Prim::TurtlesOn(_)),
            args,
        ) if matches!(parent, Prim::Count | Prim::Any | Prim::OneOf) => {
            Node::Prim(*p, tree_args(cx, *p, args))
        }
        // `neighbors` as the input of `turtles-on` under `count` or `any?`, which counts the
        // turtles on each neighbor without making the agentset (`Machine::count_here`).
        Node::Prim(Prim::Neighbors | Prim::Neighbors4, none)
            if none.is_empty() && matches!(parent, Prim::TurtlesOn(_)) =>
        {
            node.clone()
        }
        Node::Prim(..) | Node::Call(..) | Node::Global(_) => compiled(cx, node),
        Node::Local(_) if cx.slots => compiled(cx, node),
        // The commands a primitive runs, each compiled; `ask-concurrent` takes its agents'
        // turns one command at a time, so its block stays as written.
        Node::Commands(block) if parent != Prim::AskConcurrent => Node::Commands(
            block
                .iter()
                .map(|st| Stmt {
                    kind: StmtKind::Compiled(std::sync::Arc::new(CompiledStmt {
                        cmd: cmd(cx, st),
                        stmt: st.clone(),
                    })),
                    span: st.span.clone(),
                })
                .collect(),
        ),
        _ => node.clone(),
    }
}

fn compiled(cx: &Ctx, node: &Node) -> Node {
    Node::Compiled(std::sync::Arc::new(Compiled {
        val: val(cx, node),
        node: node.clone(),
    }))
}

/// Whether `set L v` is `set L lput x L`, `set L fput x L` or `set L replace-item n L x`: [`cmd`]
/// changes such a list in place when `L` is in the slots, so the JIT leaves the statement to that
/// closure instead of working the value out itself.
#[cfg(feature = "jit")]
fn in_place_list_set(slot: &crate::code::Slot, value: &Node) -> bool {
    let same = |n: &Node| matches!(n, Node::Local(s) if s == slot);
    match value {
        Node::Prim(Prim::Lput | Prim::Fput, args) => args.len() == 2 && same(&args[1]),
        Node::Prim(Prim::ReplaceItem, args) => args.len() == 3 && same(&args[1]),
        _ => false,
    }
}

fn cmd(cx: &Ctx, stmt: &Stmt) -> Cmd {
    let command = command(cx, stmt);
    match &stmt.kind {
        // The error of an empty string names the statement (`eval::name_the_statement`).
        StmtKind::Let(_, value) | StmtKind::Set(_, value)
            if crate::code::names_the_statement(value) =>
        {
            let name = if matches!(stmt.kind, StmtKind::Let(..)) {
                "let"
            } else {
                "set"
            };
            let value = value.clone();
            Box::new(move |m, env| {
                command(m, env).map_err(|e| crate::eval::name_the_statement(e, name, &value))
            })
        }
        _ => command,
    }
}

fn command(cx: &Ctx, stmt: &Stmt) -> Cmd {
    match &stmt.kind {
        // `set L lput v L` and `set L fput v L` for a local in the slots: the item first, then the
        // list, as `prims/lists.rs` works them out. The item can't change the local (code it calls
        // has slots of its own; text with locals and anonymous procedures keep a body out of the
        // slots), so the list is taken from the slot after it, and a short array held by nothing
        // else gets the item in place ([`crate::value::List::push_last`]) instead of being copied.
        // A value that isn't a list is put back before the same type error.
        StmtKind::Set(Place::Local(slot), Node::Prim(prim @ (Prim::Lput | Prim::Fput), args))
            if cx.slots
                && slot.level == cx.own
                && args.len() == 2
                && matches!(&args[1], Node::Local(s) if s == slot) =>
        {
            let (prim, i, item) = (*prim, usize::from(slot.index), val(cx, &args[0]));
            Box::new(move |m, env| {
                let v = item(m, env)?;
                let at = m.base + i;
                match std::mem::replace(&mut m.slots[at], Value::ZERO) {
                    Value::List(items) => {
                        m.slots[at] = Value::List(if prim == Prim::Fput {
                            items.push_first(v)
                        } else {
                            items.push_last(v)
                        });
                        Ok(Flow::Next)
                    }
                    other => {
                        let e = m.type_error(prim, "a list", &other);
                        m.slots[at] = other;
                        Err(e)
                    }
                }
            })
        }
        // `set L replace-item n L v` for a local in the slots: the index, the list, then the value,
        // as `prims/lists.rs` works them out. The value may read the local (`item n L + 1`) but
        // can't change it (see above), so an index inside the list replaces the item in place in
        // a short array held by nothing else ([`crate::value::List::set_item`]) once the value is
        // worked out. Anything else (a string, an index outside the list, not a list) goes to
        // `prims/lists.rs` with the values worked out, as the closure for `replace-item` does: an
        // input neither a list nor a string fails there after the value, as in NetLogo.
        StmtKind::Set(Place::Local(slot), Node::Prim(Prim::ReplaceItem, args))
            if cx.slots
                && slot.level == cx.own
                && args.len() == 3
                && matches!(&args[1], Node::Local(s) if s == slot) =>
        {
            let i = usize::from(slot.index);
            let index = num_operand(cx, &args[0], Prim::ReplaceItem);
            let value = val(cx, &args[2]);
            Box::new(move |m, env| {
                let n = index.get(m, env, Prim::ReplaceItem)?;
                let k = n.trunc();
                let inside = matches!(&m.slots[m.base + i],
                    Value::List(items) if k >= 0.0 && k < items.len() as f64);
                if inside {
                    let v = value(m, env)?;
                    let at = m.base + i;
                    if let Value::List(items) = std::mem::replace(&mut m.slots[at], Value::ZERO) {
                        m.slots[at] = Value::List(items.set_item(k as usize, v));
                        return Ok(Flow::Next);
                    }
                    unreachable!("the value can't change a local in the slots");
                }
                let s = m.slots[m.base + i].clone();
                let v = value(m, env)?;
                let made = tree_with(m, Prim::ReplaceItem, vec![Value::Number(n), s, v], env)?;
                let at = m.base + i;
                m.slots[at] = made;
                Ok(Flow::Next)
            })
        }
        StmtKind::Let(Pattern::One(slot), value) | StmtKind::Set(Place::Local(slot), value) => {
            let (slot, value) = (*slot, val(cx, value));
            if cx.slots
                && let LocalAt::Slot(i) = cx.place(slot)
            {
                return Box::new(move |m, env| {
                    let v = value(m, env)?;
                    let base = m.base;
                    m.slots[base + i] = v;
                    Ok(Flow::Next)
                });
            }
            Box::new(move |m, env| {
                let v = value(m, env)?;
                m.set_local(slot, v, *env);
                Ok(Flow::Next)
            })
        }
        StmtKind::Set(Place::Global(i), value) => {
            let (i, value) = (*i, val(cx, value));
            Box::new(move |m, env| {
                let v = value(m, env)?;
                m.world.set_global(i, v);
                Ok(Flow::Next)
            })
        }
        StmtKind::Set(Place::Var(var), value) => {
            let var = *var;
            // A number worked out unboxed, or read as one, goes straight into the variable's
            // column where it can; anything else is set as a value, with the same errors.
            if let Some(consumer) = number_consumer(value) {
                let n = num(cx, value, consumer);
                return Box::new(move |m, env| {
                    let x = n(m, env)?;
                    if !m.set_number_var(var, env.agent, x) {
                        m.set_var(var, env.agent, Value::Number(x))?;
                    }
                    Ok(Flow::Next)
                });
            }
            if let Node::Const(c @ (Value::String(_) | Value::List(_))) = value {
                let c = c.clone();
                return Box::new(move |m, env| {
                    m.set_var_const(var, env.agent, &c)?;
                    Ok(Flow::Next)
                });
            }
            if matches!(
                value,
                Node::Const(_) | Node::Local(_) | Node::Global(_) | Node::Var(_)
            ) {
                let o = operand(cx, value);
                return Box::new(move |m, env| {
                    if let Some(x) = o.number(m, env) {
                        if !m.set_number_var(var, env.agent, x) {
                            m.set_var(var, env.agent, Value::Number(x))?;
                        }
                    } else {
                        let v = o.get(m, env)?;
                        m.set_var(var, env.agent, v)?;
                    }
                    Ok(Flow::Next)
                });
            }
            let value = val(cx, value);
            Box::new(move |m, env| {
                let v = value(m, env)?;
                m.set_var(var, env.agent, v)?;
                Ok(Flow::Next)
            })
        }
        StmtKind::Call(i, args) => {
            let (i, args) = (*i, vals(cx, args));
            Box::new(move |m, env| {
                m.call_command_with(i, &args, env)?;
                Ok(Flow::Next)
            })
        }
        StmtKind::Prim(prim, args) => {
            prim_cmd(cx, *prim, args).unwrap_or_else(|| tree_cmd(cx, stmt))
        }
        _ => tree_cmd(cx, stmt),
    }
}

/// The commands compiled here, or `None` for the tree's evaluator.
fn prim_cmd(cx: &Ctx, prim: Prim, args: &[Node]) -> Option<Cmd> {
    let block = |n: &Node| match n {
        Node::Commands(b) => Some(body_in(cx, b)),
        _ => None,
    };
    Some(match (prim, args) {
        // `foreach` with an anonymous command that runs in the slots (`closure/inline.rs`): the
        // lists worked out in turn, then the commands run for each place, as
        // `prims/control.rs` runs them.
        (Prim::Foreach, [lists @ .., f]) if !lists.is_empty() && Inline::is(cx, f) => {
            let (f, lists) = (Inline::of(cx, f)?, vals(cx, lists));
            Box::new(move |m, env| {
                let items = list_inputs(m, env, Prim::Foreach, &lists)?;
                m.foreach_items(&items, crate::eval::Callee::Inline(&f), *env)
            })
        }
        // `run` given the locals its text can read ([`Node::Scope`]): as `Prim::RunResult`
        // in `val`.
        (Prim::Run, [first, rest @ .., Node::Scope(scope)]) => {
            let own = text_scope(cx, scope);
            let scope = scope.clone();
            let (first, rest) = (val(cx, first), vals(cx, rest));
            Box::new(move |m, env| {
                let v = first(m, env)?;
                let more = |m: &mut Machine<'_>, i: usize| rest[i](m, env);
                m.run_value(Prim::Run, v, rest.len(), more, &scope, own, *env)
            })
        }
        (Prim::If, [c, b]) => {
            let (c, b) = (cond(cx, c, prim), block(b)?);
            Box::new(move |m, env| {
                if c(m, env)? {
                    return m.run_body(&b, env);
                }
                Ok(Flow::Next)
            })
        }
        (Prim::IfElse, _) if !args.is_empty() => {
            // `ifelse c1 [a] [b]`, or `(ifelse c1 [a] c2 [b] ... [else])`.
            let mut branches = Vec::new();
            let mut i = 0;
            while i + 1 < args.len() {
                branches.push((cond(cx, &args[i], prim), block(&args[i + 1])?));
                i += 2;
            }
            let otherwise = match args.get(i) {
                Some(b) => Some(block(b)?),
                None => None,
            };
            Box::new(move |m, env| {
                for (c, b) in &branches {
                    if c(m, env)? {
                        return m.run_body(b, env);
                    }
                }
                match &otherwise {
                    Some(b) => m.run_body(b, env),
                    None => Ok(Flow::Next),
                }
            })
        }
        (Prim::Repeat, [n, b]) => {
            let (n, b) = (num(cx, n, prim), block(b)?);
            Box::new(move |m, env| {
                // The count's integer part, as NetLogo takes it.
                let mut left = n(m, env)?.trunc();
                while left > 0.0 {
                    // A halt is seen in each turn, so a body with nothing in it still halts.
                    if m.io.halted() {
                        return Err(Error::Halted);
                    }
                    match m.run_body(&b, env)? {
                        Flow::Next => {}
                        other => return Ok(other),
                    }
                    left -= 1.0;
                }
                Ok(Flow::Next)
            })
        }
        (Prim::While, [Node::Reporter(c), b]) => {
            let (c, b) = (cond(cx, c, prim), block(b)?);
            Box::new(move |m, env| {
                while c(m, env)? {
                    if m.io.halted() {
                        return Err(Error::Halted);
                    }
                    match m.run_body(&b, env)? {
                        Flow::Next => {}
                        other => return Ok(other),
                    }
                }
                Ok(Flow::Next)
            })
        }
        (Prim::Stop, []) => Box::new(|_, _| Ok(Flow::Stop)),
        (Prim::StopLambda, []) => Box::new(|m, _| m.stop_in_lambda()),
        (Prim::CheckAgent(who), []) => Box::new(move |_, env| {
            crate::eval::refuse_agent_running(env.agent, who)?;
            Ok(Flow::Next)
        }),
        (Prim::Forward | Prim::Back, [d]) => {
            let d = num_operand(cx, d, prim);
            Box::new(move |m, env| {
                let w = m.turtle(prim, *env)?;
                let d = d.get(m, env, prim)?;
                m.forward(w, if prim == Prim::Back { -d } else { d })?;
                Ok(Flow::Next)
            })
        }
        (Prim::SetXY, [x, y]) => {
            let (x, y) = (num_operand(cx, x, prim), num_operand(cx, y, prim));
            Box::new(move |m, env| {
                let w = m.turtle(prim, *env)?;
                let x = x.get(m, env, prim)?;
                let y = y.get(m, env, prim)?;
                m.set_xy(w, x, y)?;
                Ok(Flow::Next)
            })
        }
        (Prim::Right | Prim::Left, [d]) => {
            let d = num_operand(cx, d, prim);
            Box::new(move |m, env| {
                let w = m.turtle(prim, *env)?;
                let d = d.get(m, env, prim)?;
                m.turn_heading(w, d, prim == Prim::Right)?;
                Ok(Flow::Next)
            })
        }
        (Prim::Report, [v]) => {
            let v = val(cx, v);
            Box::new(move |m, env| Ok(Flow::Report(v(m, env)?)))
        }
        (Prim::Ask, [target, Node::Commands(tree)]) => {
            let (target, b, tree) = (val(cx, target), ask_block(cx, tree), tree.clone());
            Box::new(move |m, env| {
                let t = target(m, env)?;
                m.ask_body(prim, t, &tree, &b, env)?;
                Ok(Flow::Next)
            })
        }
        _ => return None,
    })
}

/// The primitive a number expression's inputs are checked for, as [`val`] compiles it to
/// unboxed numbers: `None` for anything else.
fn number_consumer(node: &Node) -> Option<Prim> {
    match node {
        Node::Prim(Prim::Plus | Prim::Minus | Prim::Times | Prim::Divide, args)
            if args.len() == 2 =>
        {
            Some(Prim::Plus)
        }
        Node::Prim(p, args) if args.len() == 1 && unary_number(*p) => Some(*p),
        Node::Prim(p, args) if args.len() == 1 && math_one(*p) => Some(*p),
        Node::Prim(p, args) if args.len() == 2 && math_two(*p) => Some(*p),
        Node::Prim(p, args) if world_number(*p, args.len()) => Some(*p),
        _ => None,
    }
}

fn vals(cx: &Ctx, nodes: &[Node]) -> Box<[Val]> {
    nodes.iter().map(|n| val(cx, n)).collect()
}

/// The tree's evaluator works the value out, a primitive's with its inputs compiled.
fn tree_val(cx: &Ctx, node: &Node) -> Val {
    let node = match node {
        Node::Prim(prim, args) => Node::Prim(*prim, tree_args(cx, *prim, args)),
        _ => node.clone(),
    };
    if cx.slots && node_locals(&node) {
        cx.failed.set(true);
    }
    Box::new(move |m, env| m.eval(&node, *env))
}

fn val(cx: &Ctx, node: &Node) -> Val {
    if let Some((kept, inner)) = walk_constant(cx, node) {
        return kept_value(kept, inner);
    }
    match node {
        Node::Const(v) => {
            let v = v.clone();
            Box::new(move |_, _| Ok(v.clone()))
        }
        Node::Local(slot) => {
            let slot = *slot;
            if cx.slots
                && let LocalAt::Slot(i) = cx.place(slot)
            {
                return Box::new(move |m, _| Ok(m.slots[m.base + i].clone()));
            }
            Box::new(move |m, env| Ok(m.local(slot, *env)))
        }
        Node::Global(i) => {
            let i = *i;
            Box::new(move |m, _| Ok(m.world.global(i).clone()))
        }
        Node::Var(var) => {
            let var = *var;
            Box::new(move |m, env| var_value(m, var, env.agent))
        }
        Node::Call(i, args) => {
            let (i, args) = (*i, vals(cx, args));
            Box::new(move |m, env| m.call_reporter_with(i, &args, env))
        }
        // `runresult` given the locals its text can read ([`Node::Scope`]): its first input
        // worked out, then what the tree does with it (`Machine::run_result_value`), the
        // locals read where this code keeps them, so a body with them can have its locals in
        // the slots ([`text_scope`]).
        Node::Prim(Prim::RunResult, args) if matches!(&args[..], [_, .., Node::Scope(_)]) => {
            let [first, rest @ .., Node::Scope(scope)] = &args[..] else {
                unreachable!("matched above")
            };
            let own = text_scope(cx, scope);
            let scope = scope.clone();
            let (first, rest) = (val(cx, first), vals(cx, rest));
            Box::new(move |m, env| {
                let v = first(m, env)?;
                let more = |m: &mut Machine<'_>, i: usize| rest[i](m, env);
                m.run_result_value(Prim::RunResult, v, rest.len(), more, &scope, own, *env)
            })
        }
        Node::Prim(Prim::Plus | Prim::Minus | Prim::Times | Prim::Divide, args)
            if args.len() == 2 =>
        {
            let n = num(cx, node, Prim::Plus);
            Box::new(move |m, env| Ok(Value::Number(n(m, env)?)))
        }
        Node::Prim(p, args) if args.len() == 1 && unary_number(*p) => {
            let n = num(cx, node, *p);
            Box::new(move |m, env| Ok(Value::Number(n(m, env)?)))
        }
        Node::Prim(p, args)
            if (args.len() == 1 && math_one(*p))
                || (args.len() == 2 && math_two(*p))
                || world_number(*p, args.len()) =>
        {
            let n = num(cx, node, *p);
            Box::new(move |m, env| Ok(Value::Number(n(m, env)?)))
        }
        Node::Prim(p, args) if light_number(*p, args.len()) => {
            let n = light_number_code(*p);
            Box::new(move |m, env| Ok(Value::Number(n(m, env)?)))
        }
        Node::Prim(
            Prim::Eq | Prim::Ne | Prim::Lt | Prim::Gt | Prim::Le | Prim::Ge | Prim::And | Prim::Or,
            args,
        ) if args.len() == 2 => {
            let c = cond(cx, node, Prim::Eq);
            Box::new(move |m, env| Ok(Value::Boolean(c(m, env)?)))
        }
        Node::Prim(Prim::Not, args) if args.len() == 1 => {
            let c = cond(cx, node, Prim::Not);
            Box::new(move |m, env| Ok(Value::Boolean(c(m, env)?)))
        }
        Node::Prim(Prim::CanMove, args) if args.len() == 1 => {
            let c = cond(cx, node, Prim::CanMove);
            Box::new(move |m, env| Ok(Value::Boolean(c(m, env)?)))
        }
        Node::Prim(Prim::IfElseValue, args) => ifelse_value(cx, node, args),
        Node::Prim(
            prim @ (Prim::With | Prim::OtherWith | Prim::AnyWith | Prim::AnyOtherWith),
            args,
        ) if matches!(&args[..], [_, Node::Reporter(_)]) => agents::with_reporter(cx, prim, args),
        Node::Prim(Prim::Map, args) if args.len() >= 2 && Inline::is(cx, &args[0]) => {
            lists::map_inline(cx, args)
        }
        Node::Prim(prim @ (Prim::Filter | Prim::Reduce), args)
            if args.len() == 2 && Inline::is(cx, &args[0]) =>
        {
            lists::filter_or_reduce_inline(cx, prim, args)
        }
        Node::Prim(Prim::SortBy, args) if args.len() == 2 && Inline::is(cx, &args[0]) => {
            lists::sort_by_inline(cx, args)
        }
        Node::Prim(Prim::NValues, args) if args.len() == 2 && Inline::is(cx, &args[1]) => {
            lists::n_values_inline(cx, args)
        }
        Node::Prim(Prim::Sum, args) if args.len() == 1 && slotted_map(&args[0]).is_some() => {
            lists::sum_of_map(cx, args)
        }
        Node::Prim(Prim::Sum, args) if args.len() == 1 && agents::of_computed(&args[0]) => {
            let Node::Prim(Prim::Of, of) = &args[0] else {
                unreachable!("matched above")
            };
            agents::sum_of_reporter(cx, of)
        }
        Node::Prim(Prim::Reduce, args) if args.len() == 2 && sentence_of_inputs(&args[0]) => {
            lists::reduce_sentence(cx, args)
        }
        Node::Prim(Prim::Map, _) if slotted_map(node).is_some() => lists::map_in_place(cx, node),
        Node::Prim(
            prim @ (Prim::Mean
            | Prim::Sum
            | Prim::Max
            | Prim::Min
            | Prim::Median
            | Prim::Variance
            | Prim::StandardDeviation
            | Prim::Length),
            args,
        ) if args.len() == 1 && range_input(&args[0]) => lists::statistic_of_part(cx, prim, args),
        Node::Prim(
            prim @ (Prim::First
            | Prim::Last
            | Prim::ButFirst
            | Prim::ButLast
            | Prim::Length
            | Prim::Sum),
            args,
        ) if args.len() == 1 => lists::list_reporter(cx, prim, args),
        Node::Prim(Prim::OneOf, args) if matches!(&args[..], [Node::Const(Value::List(l))] if !l.is_empty()) => {
            lists::one_of_list(args)
        }
        n if table_number(n) => {
            let c = table_number_code(cx, n, Prim::Item);
            Box::new(move |m, env| Ok(Value::Number(c(m, env)?)))
        }
        Node::Prim(Prim::Item, args) if args.len() == 2 => lists::item_of(cx, args),
        Node::Prim(Prim::Sublist, args) if args.len() == 3 => lists::sublist_of(cx, args),
        Node::Prim(Prim::PatchAt, args) if args.len() == 2 => agents::patch_at(cx, args),
        // `myself`, as `prims/agents.rs` gives it.
        Node::Prim(Prim::Myself, none) if none.is_empty() => Box::new(|_, env| match env.myself {
            Some(a) if a != crate::value::Agent::Observer => {
                Ok(crate::prims::lists::agent_value(a))
            }
            _ => Err(Error::runtime("There is no agent for MYSELF to refer to.")),
        }),
        // `distance` and `distancexy`, as `prims/turtles.rs` measures them: from where the
        // agent is, then to the agent or point given.
        Node::Prim(Prim::Distance, args) if args.len() == 1 => {
            let d = distance_code(cx, args);
            Box::new(move |m, env| Ok(Value::Number(d.get(m, env)?)))
        }
        Node::Prim(Prim::DistanceXY, args) if args.len() == 2 => agents::distance_xy(cx, args),
        Node::Prim(Prim::OneOf, args) if matches!(&args[..], [a] if around(a).is_some()) => {
            agents::one_of_neighbors(args)
        }
        Node::Prim(prim @ (Prim::NeighborSum(var) | Prim::NeighborSum4(var)), _) => {
            agents::neighbor_sum(cx, node, prim, var)
        }
        Node::Prim(prim @ (Prim::MaxOneOf | Prim::MinOneOf), args)
            if matches!(&args[..], [_, Node::Reporter(_)]) =>
        {
            agents::max_or_min_one_of(cx, prim, args)
        }
        Node::Prim(prim @ (Prim::WithMax | Prim::WithMin), args)
            if matches!(&args[..], [_, Node::Reporter(_)]) =>
        {
            agents::with_max_or_min(cx, prim, args)
        }
        Node::Prim(prim @ (Prim::Max | Prim::Min), args)
            if matches!(&args[..], [Node::Prim(Prim::List, items)]
                if (1..=8).contains(&items.len())) =>
        {
            lists::max_or_min_of_list(cx, prim, args)
        }
        Node::Prim(prim @ (Prim::Count | Prim::Any), args)
            if matches!(&args[..], [Node::Prim(Prim::Neighbors | Prim::Neighbors4, none)]
                if none.is_empty()) =>
        {
            agents::count_or_any_neighbors(prim, args)
        }
        Node::Prim(Prim::Count, args)
            if matches!(&args[..], [Node::Prim(Prim::With, inner)]
                if matches!(&inner[..], [_, Node::Reporter(_)])) =>
        {
            agents::count_with(cx, args)
        }
        Node::Prim(Prim::OneOfWith, args) if matches!(&args[..], [_, Node::Reporter(_)]) => {
            agents::one_of_with(cx, args)
        }
        Node::Prim(Prim::All, args) if matches!(&args[..], [_, Node::Reporter(_)]) => {
            agents::all_with(cx, args)
        }
        Node::Prim(Prim::Of, args) if matches!(&args[..], [Node::Reporter(_), _]) => {
            agents::of_reporter(cx, args)
        }
        Node::Prim(Prim::List, items) => lists::list_of(cx, items),
        _ => reporter_code(cx, node).unwrap_or_else(|| tree_val(cx, node)),
    }
}

/// The reporters worked out here with what `prims/` does for them and the tree's order of
/// steps, in place of a round trip through `Machine::eval` with every input boxed: `self`,
/// `patch-here`, `patch`, `patch-ahead`, `fput`, `lput`, `replace-item`, `word`, `links`, and
/// the link reporters that take nothing. `None` for any other form.
fn reporter_code(cx: &Ctx, node: &Node) -> Option<Val> {
    let Node::Prim(prim, args) = node else {
        return None;
    };
    let prim = *prim;
    let code: Val = match (prim, args.len()) {
        (Prim::SelfAgent, 0) => Box::new(|_, env| crate::prims::agents::self_value(env.agent)),
        (Prim::PatchHere, 0) => {
            Box::new(move |m, env| Ok(Value::Patch(m.here(Prim::PatchHere, *env)?)))
        }
        (Prim::Links, 0) => Box::new(|_, _| Ok(Value::AgentSet(crate::value::AgentSet::Links))),
        (Prim::LinkNeighbors(breed, way), 0) => {
            Box::new(move |m, env| m.link_neighbors_of(prim, breed, way, *env))
        }
        (Prim::MyLinks(breed, way), 0) => {
            Box::new(move |m, env| m.my_links_of(prim, breed, way, *env))
        }
        (Prim::Patch, 2) => {
            let (x, y) = (
                num_operand(cx, &args[0], prim),
                num_operand(cx, &args[1], prim),
            );
            Box::new(move |m, env| {
                let x = x.get(m, env, prim)?;
                let y = y.get(m, env, prim)?;
                Ok(match m.world.topology().patch_at_point(x, y) {
                    Some(p) => Value::Patch(p),
                    None => Value::Nobody,
                })
            })
        }
        (Prim::PatchAhead, 1) => {
            let d = num_operand(cx, &args[0], prim);
            Box::new(move |m, env| {
                let w = m.turtle(prim, *env)?;
                let h = m.heading(w)?;
                let distance = d.get(m, env, prim)?;
                Ok(match m.ahead(w, h, distance)? {
                    Some(p) => Value::Patch(p),
                    None => Value::Nobody,
                })
            })
        }
        (Prim::Fput | Prim::Lput, 2) => {
            let (item, list) = (val(cx, &args[0]), val(cx, &args[1]));
            Box::new(move |m, env| {
                let item = item(m, env)?;
                match list(m, env)? {
                    Value::List(items) => Ok(Value::List(match prim {
                        Prim::Fput => items.with_first(item),
                        _ => items.with_last(item),
                    })),
                    other => Err(m.type_error(prim, "a list", &other)),
                }
            })
        }
        (Prim::ReplaceItem, 3) => {
            let n = num_operand(cx, &args[0], prim);
            let (seq, v) = (val(cx, &args[1]), val(cx, &args[2]));
            Box::new(move |m, env| {
                let n = n.get(m, env, prim)?;
                let seq = seq(m, env)?;
                let v = v(m, env)?;
                let seq = m.replace_seq(prim, seq)?;
                m.replace_item_of(prim, n, seq, v)
            })
        }
        // `word` stays in the tree: a closure for it measured about 10% slower on
        // Urban Suite - Cells (word is called twice per patch per tick there).
        _ => return None,
    };
    Some(code)
}

/// An agent variable's value, read from its number column when it holds a number there.
#[inline(always)]
fn var_value(
    m: &Machine<'_>,
    var: crate::code::AgentVar,
    agent: crate::value::Agent,
) -> Result<Value> {
    // `end1` and `end2` of a living link: the turtle at that end, with one look for the link
    // (a number read finds the link only to find the variable isn't one).
    if let (
        AgentVar::Link(v @ (crate::world::LinkVar::End1 | crate::world::LinkVar::End2)),
        crate::value::Agent::Link(k),
    ) = (var, agent)
        && let Some(w) = m.world.link_end(k, v == crate::world::LinkVar::End1)
    {
        return Ok(Value::Turtle(w));
    }
    match m.number_var(var, agent) {
        Some(x) => Ok(Value::Number(x)),
        None => m.get_var(var, agent),
    }
}

/// The one-input number primitives compiled to numbers.
fn unary_number(p: Prim) -> bool {
    matches!(
        p,
        Prim::Negate | Prim::Abs | Prim::Sin | Prim::Cos | Prim::Sqrt | Prim::RandomFloat
    )
}

/// The other one-input number primitives, worked out unboxed through `number_op1`.
fn math_one(p: Prim) -> bool {
    matches!(
        p,
        Prim::Exp
            | Prim::Ln
            | Prim::Tan
            | Prim::Asin
            | Prim::Acos
            | Prim::Floor
            | Prim::Ceiling
            | Prim::Round
            | Prim::Int
    )
}

/// The number primitives that need the machine or the world, worked out unboxed with the
/// same code the tree runs: `scale-color`, `random` and its kin, `towardsxy`, `link-heading`.
fn world_number(p: Prim, inputs: usize) -> bool {
    matches!(
        (p, inputs),
        (Prim::ScaleColor, 4)
            | (Prim::Random, 1)
            | (
                Prim::RandomXcor | Prim::RandomYcor | Prim::RandomPxcor | Prim::RandomPycor,
                0
            )
            | (Prim::TowardsXY, 2)
            | (Prim::LinkHeading, 0)
    )
}

/// The numbers of a constant list of numbers that has some: what `one-of` and `item` take from
/// in place. An empty list, or one with anything else in it, keeps the tree's path and errors.
fn constant_numbers(node: &Node) -> Option<Box<[f64]>> {
    let Node::Const(Value::List(items)) = node else {
        return None;
    };
    let numbers: Option<Box<[f64]>> = items
        .iter()
        .map(|v| match v {
            Value::Number(x) => Some(*x),
            _ => None,
        })
        .collect();
    numbers.filter(|n| !n.is_empty())
}

/// `one-of` or `item` of a constant list of numbers: its number, made without a value.
fn table_number(node: &Node) -> bool {
    match node {
        Node::Prim(Prim::OneOf, args) => args.len() == 1 && constant_numbers(&args[0]).is_some(),
        Node::Prim(Prim::Item, args) => args.len() == 2 && constant_numbers(&args[1]).is_some(),
        _ => false,
    }
}

/// [`table_number`] as code. `one-of` is one draw among the items, as `prims/agents.rs` draws
/// it. `item` takes the index as a number first, then the list (a constant, with no effect); an
/// index that `0 <= trunc(n) < length` holds for, which is `-1 < n < length`, takes that item,
/// and any other goes to the tree for its error.
fn table_number_code(cx: &Ctx, node: &Node, consumer: Prim) -> Num {
    let Node::Prim(prim, args) = node else {
        unreachable!("matched by table_number")
    };
    if *prim == Prim::OneOf {
        let table = constant_numbers(&args[0]).expect("matched by table_number");
        return Box::new(
            move |m, _| match crate::random::one_of(m.world.rng(), table.len()) {
                Some(i) => Ok(table[i]),
                None => unreachable!("the list has items"),
            },
        );
    }
    let table = constant_numbers(&args[1]).expect("matched by table_number");
    let index = num_operand(cx, &args[0], Prim::Item);
    let list = args[1].clone();
    Box::new(move |m, env| {
        let n = index.get(m, env, Prim::Item)?;
        if n > -1.0 && n < table.len() as f64 {
            return Ok(table[n as usize]);
        }
        let Node::Const(list) = &list else {
            unreachable!("a constant")
        };
        let v = tree_with(m, Prim::Item, vec![Value::Number(n), list.clone()], env)?;
        m.number_of(consumer, &v)
    })
}

/// The reporters that read the world's bounds or the heading of the turtle running the code,
/// as numbers made without a value or a trip through the tree: `world-width` and its kin,
/// `dx` and `dy`. (Not in [`world_number`], which machine code also reads.)
fn light_number(p: Prim, inputs: usize) -> bool {
    inputs == 0
        && matches!(
            p,
            Prim::WorldWidth
                | Prim::WorldHeight
                | Prim::MinPxcor
                | Prim::MaxPxcor
                | Prim::MinPycor
                | Prim::MaxPycor
                | Prim::Dx
                | Prim::Dy
        )
}

/// A [`light_number`] primitive as code, the tree's own steps.
fn light_number_code(prim: Prim) -> Num {
    match prim {
        Prim::Dx | Prim::Dy => Box::new(move |m, env| m.dx_dy(prim, *env)),
        _ => Box::new(move |m, _| Ok(crate::prims::control::world_bound(prim, m.world.topology()))),
    }
}

/// The other two-input number primitives, worked out unboxed through `number_op2`.
fn math_two(p: Prim) -> bool {
    matches!(
        p,
        Prim::Power | Prim::Atan | Prim::Mod | Prim::Remainder | Prim::Precision
    )
}

/// The tree's answer for a primitive whose inputs are already worked out, with its errors.
/// `map` with an anonymous reporter written in place that reads only its own inputs (the
/// reporter, and the list inputs), which [`map_slotted`] runs without making the procedure.
fn slotted_map(node: &Node) -> Option<(&std::sync::Arc<crate::code::Lambda>, &[Node])> {
    match node {
        Node::Prim(Prim::Map, args) if args.len() >= 2 => match &args[0] {
            Node::Lambda(l)
                if matches!(l.slotted, Some(LambdaCode::Reporter(_))) && reads_only_own(l) =>
            {
                Some((l, &args[1..]))
            }
            _ => None,
        },
        _ => None,
    }
}

/// A list input of a slotted `map`: worked out whole, or `but-first`, `but-last` or `sublist`
/// of a list, read as a part of it in place instead of a list made of the part. Anything but
/// a list of the right length goes to the primitive as it would, with its inputs worked out.
enum ListArg {
    Whole(Val),
    /// The input, and whether it is written as a constant.
    ButFirst(Val, bool),
    ButLast(Val, bool),
    Sublist(Val, Val, Val),
}

fn list_args(cx: &Ctx, nodes: &[Node]) -> Box<[ListArg]> {
    nodes
        .iter()
        .map(|n| match n {
            Node::Prim(Prim::ButFirst, a) if a.len() == 1 => {
                ListArg::ButFirst(val(cx, &a[0]), crate::fold::is_constant(&a[0]))
            }
            Node::Prim(Prim::ButLast, a) if a.len() == 1 => {
                ListArg::ButLast(val(cx, &a[0]), crate::fold::is_constant(&a[0]))
            }
            Node::Prim(Prim::Sublist, a) if a.len() == 3 => {
                ListArg::Sublist(val(cx, &a[0]), val(cx, &a[1]), val(cx, &a[2]))
            }
            _ => ListArg::Whole(val(cx, n)),
        })
        .collect()
}

/// The inputs of a `sublist` worked out in order and each checked as it is, as NetLogo does
/// (recorded, `tests/list_ranges.rs` of the bridge: a start that is not a number stops it before
/// the end is worked out): the list, then the start, then the end, the last two cut to whole
/// numbers.
fn sublist_inputs(
    m: &mut Machine<'_>,
    list: &Val,
    from: &Val,
    to: &Val,
    env: &Env<'_>,
) -> Result<(crate::value::List, f64, f64)> {
    let items = match list(m, env)? {
        Value::List(items) => items,
        other => return Err(m.type_error(Prim::Sublist, "a list", &other)),
    };
    let a = from(m, env)?;
    let start = m.number_of(Prim::Sublist, &a)?.trunc();
    let b = to(m, env)?;
    let end = m.number_of(Prim::Sublist, &b)?.trunc();
    Ok((items, start, end))
}

/// A list and the part of it a [`ListArg`] stands for.
struct Part {
    list: crate::value::List,
    start: usize,
    len: usize,
}

impl Part {
    fn whole(list: crate::value::List) -> Part {
        let len = list.len();
        Part {
            list,
            start: 0,
            len,
        }
    }

    #[inline(always)]
    fn item(&self, i: usize) -> &Value {
        &self.list[self.start + i]
    }
}

impl ListArg {
    /// The part, or the value worked out when it isn't a list.
    fn get(&self, m: &mut Machine<'_>, env: &Env<'_>) -> Result<std::result::Result<Part, Value>> {
        let made = match self {
            ListArg::Whole(f) => f(m, env)?,
            ListArg::ButFirst(f, constant) | ListArg::ButLast(f, constant) => {
                let first = matches!(self, ListArg::ButFirst(..));
                match f(m, env)? {
                    Value::List(list) if !list.is_empty() => {
                        let len = list.len() - 1;
                        let start = usize::from(first);
                        return Ok(Ok(Part { list, start, len }));
                    }
                    v => {
                        let prim = if first { Prim::ButFirst } else { Prim::ButLast };
                        tree_with_input(m, prim, v, *constant, env)?
                    }
                }
            }
            ListArg::Sublist(list, from, to) => {
                let (list, start, end) = sublist_inputs(m, list, from, to, env)?;
                let (start, end) = if start >= 0.0 && start <= end && end <= list.len() as f64 {
                    (start as usize, end as usize)
                } else {
                    part_range(list.len(), None, start, end)?
                };
                return Ok(Ok(Part {
                    list,
                    start,
                    len: end - start,
                }));
            }
        };
        Ok(match made {
            Value::List(list) => Ok(Part::whole(list)),
            other => Err(other),
        })
    }
}

/// How a slotted `map` ended: each item given in turn, or a whole value from the path
/// `in_slots_of` takes when there are fewer lists than the reporter's inputs.
enum Mapped {
    Each,
    Whole(Value),
}

/// Runs a slotted `map`, giving each item it makes to `each` in order.
fn map_slotted(
    m: &mut Machine<'_>,
    env: &Env<'_>,
    lambda: &crate::code::Lambda,
    lists: &[ListArg],
    mut each: impl FnMut(Value),
) -> Result<Mapped> {
    let Some(LambdaCode::Reporter(f)) = &lambda.slotted else {
        unreachable!("matched when compiled")
    };
    let mut given: Vec<Part> = Vec::with_capacity(lists.len());
    for list in lists {
        match list.get(m, env)? {
            Ok(part) => given.push(part),
            Err(other) => return Err(m.type_error(Prim::Map, "a list", &other)),
        }
    }
    let len = given[0].len;
    if given.iter().any(|l| l.len != len) {
        return Err(Error::runtime(
            "All the list arguments to MAP must be the same length.",
        ));
    }
    let params = lambda.params;
    if len > 0 && given.len() < params {
        // Too few lists for its inputs: the error `in_slots_of` gives.
        let first: Vec<Value> = given.iter().map(|l| l.item(0).clone()).collect();
        let v = m.in_slots_of(lambda, &first, *env, env.frames, |m, inner| f(m, &inner))?;
        return Ok(Mapped::Whole(v));
    }
    // Each item's inputs are put straight into the slots, as `in_slots_of` puts them.
    for i in 0..len {
        let base = m.slots.len();
        m.slots
            .extend(given[..params].iter().map(|l| l.item(i).clone()));
        fill_zero(&mut m.slots, base + lambda.frame_size);
        let outer = std::mem::replace(&mut m.base, base);
        let v = m.exclusively(|m| f(m, env));
        m.base = outer;
        m.slots.truncate(base);
        each(v?);
    }
    Ok(Mapped::Each)
}

/// `sum` of a worked-out input, as `prims/math.rs` adds it: the numbers of a list in its
/// order, other items passed over; anything but a list is left to the primitive.
fn sum_of(m: &mut Machine<'_>, v: Value, env: &Env<'_>) -> Result<Value> {
    if let Value::List(items) = &v {
        return m.statistic_range(Prim::Sum, items, 0, items.len());
    }
    tree_with(m, Prim::Sum, vec![v], env)
}

/// What a reduction over a range reads: a list kept where it can be read in place, or a part
/// of a list (`sublist`, `but-first`, `but-last`).
enum RangeIn {
    Read(Operand),
    Part(ListArg),
}

/// Whether `node` is an input [`RangeIn`] reads.
fn range_input(node: &Node) -> bool {
    match node {
        Node::Prim(Prim::Sublist, a) => a.len() == 3,
        Node::Prim(Prim::ButFirst | Prim::ButLast, a) => a.len() == 1,
        Node::Const(Value::List(_)) | Node::Local(_) | Node::Global(_) | Node::Var(_) => true,
        _ => false,
    }
}

/// The reduction of the items of `list` from `start` to before `end`: the length, or the
/// numbers among them as the tree adds them.
#[inline]
fn reduce_range(
    m: &Machine<'_>,
    prim: Prim,
    list: &crate::value::List,
    start: usize,
    end: usize,
) -> Result<Value> {
    if prim == Prim::Length {
        return Ok(Value::Number((end - start) as f64));
    }
    m.statistic_range(prim, list, start, end)
}

/// `item n s` of a string of ASCII characters, as `prims/lists.rs` takes it: the index
/// truncated, and the character at it, which is the byte at it. `None` for any other string or
/// an index out of range, which the primitive answers (with its error).
#[inline]
fn ascii_item(s: &str, n: f64) -> Option<Value> {
    let n = n.trunc();
    if n >= 0.0 && n < s.len() as f64 && s.is_ascii() {
        let i = n as usize;
        Some(Value::string(&s[i..=i]))
    } else {
        None
    }
}

/// `r` when the condition of a `with` begins with `distance myself <= r` or `distance myself <
/// r`, `r` a number written in the code (from 0 to a million): on its own, or as the first
/// input of `and`s, which look no further once it is false. Reading a distance has no effect,
/// so an agent for which it is false can be passed over without running the condition. The
/// caller takes it only for a condition with no effects at all ([`without_effects`]), so
/// nothing moves while the agents are walked.
fn near_myself(condition: &Node) -> Option<f64> {
    let mut first = condition;
    while let Node::Prim(Prim::And, args) = first {
        match &args[..] {
            [a, _] => first = a,
            _ => return None,
        }
    }
    let Node::Prim(Prim::Le | Prim::Lt, args) = first else {
        return None;
    };
    match &args[..] {
        [
            Node::Prim(Prim::Distance, to),
            Node::Const(Value::Number(r)),
        ] if matches!(&to[..], [Node::Prim(Prim::Myself, none)] if none.is_empty())
            && (0.0..1e6).contains(r) =>
        {
            Some(*r)
        }
        _ => None,
    }
}

/// The turtles that may be within `r` of `outer`, a living turtle or a patch, sorted by who
/// number: those on the patches up to `ceil(r) + 1` patches from its patch either way. A
/// turtle further out is more than `ceil(r)` from it along an axis (each lies within half a
/// patch of its patch's center), so its distance comes to over `r` however it rounds. `None`,
/// and every member tested, for a set that isn't a set of turtles, an `outer` with no place,
/// or a reach that would wrap onto itself or cover much of the world.
fn turtles_near(
    m: &Machine<'_>,
    outer: crate::value::Agent,
    set: &crate::value::AgentSet,
    r: f64,
) -> Option<Vec<crate::value::Who>> {
    use crate::value::{Agent, AgentSet};
    if !matches!(
        set,
        AgentSet::Turtles | AgentSet::TurtleBreed(_) | AgentSet::TurtleList(_)
    ) {
        return None;
    }
    let t = m.world.topology();
    let here = match outer {
        Agent::Turtle(w) => {
            let (x, y) = m.world.turtle_xy(w)?;
            t.patch_inside(x, y)?
        }
        Agent::Patch(p) => p,
        _ => return None,
    };
    let reach = r.ceil() as i64 + 1;
    let side = 2 * reach + 1;
    if side * side * 2 > t.patch_count() as i64
        || (t.wrap_x && side >= i64::from(t.width()))
        || (t.wrap_y && side >= i64::from(t.height()))
    {
        return None;
    }
    let reach = reach as i32;
    let mut near = Vec::new();
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            if let Some(p) = t.patch_at_offset(here, dx, dy) {
                near.extend_from_slice(m.world.turtles_on(p));
            }
        }
    }
    near.sort_unstable();
    Some(near)
}

/// Whether `node` is an anonymous reporter that is `sentence` of its first and second inputs,
/// in that order: `sentence` (or `se`) given alone, or written out.
fn sentence_of_inputs(node: &Node) -> bool {
    let Node::Lambda(l) = node else {
        return false;
    };
    let input =
        |n: &Node, i: u16| matches!(n, Node::Local(s) if s.level == l.level && s.index == i);
    l.inline.is_none()
        && l.params == 2
        && matches!(&l.body, crate::code::LambdaBody::Reporter(Node::Prim(Prim::Sentence, a))
            if a.len() == 2 && input(&a[0], 0) && input(&a[1], 1))
}

fn tree_with(m: &mut Machine<'_>, prim: Prim, inputs: Vec<Value>, env: &Env) -> Result<Value> {
    let node = Node::Prim(prim, inputs.into_iter().map(Node::Const).collect());
    m.eval(&node, *env)
}

/// `prim` of one worked-out input, left to the tree. `constant` is whether the code writes the
/// input as a constant: the tree words the error of an empty string differently for one it
/// works out (`prims/lists.rs`), so a worked-out input is handed over as code, not as a
/// constant.
pub(crate) fn tree_with_input(
    m: &mut Machine<'_>,
    prim: Prim,
    input: Value,
    constant: bool,
    env: &Env,
) -> Result<Value> {
    if constant {
        return tree_with(m, prim, vec![input], env);
    }
    let held = input.clone();
    let node = Node::Compiled(std::sync::Arc::new(Compiled {
        val: Box::new(move |_, _| Ok(held.clone())),
        node: Node::Const(input),
    }));
    m.eval(&Node::Prim(prim, vec![node].into()), *env)
}

/// Whether an anonymous reporter reads only its own inputs: no local of the code it is
/// made in, which code compiled with slots doesn't keep in frames.
fn reads_only_own(lambda: &crate::code::Lambda) -> bool {
    fn outer(n: &Node, own: u16) -> bool {
        match n {
            Node::Local(slot) => slot.level != own,
            Node::Lambda(_) | Node::Scope(_) | Node::Commands(_) => true,
            Node::Call(_, args) | Node::Prim(_, args) => args.iter().any(|a| outer(a, own)),
            Node::Reporter(r) => outer(r, own),
            Node::Compiled(c) => outer(&c.node, own),
            Node::Const(_) | Node::Global(_) | Node::Var(_) | Node::Unsupported(_) => false,
        }
    }
    match &lambda.body {
        crate::code::LambdaBody::Reporter(node) => !outer(node, lambda.level),
        crate::code::LambdaBody::Commands(_) => false,
    }
}

/// Where walks of `with` take their numbers from: each walk has one no other has had, in
/// any machine.
static WALKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Runs a walk of `with`, the parts of its condition that are the same for every member
/// keeping their value until it ends ([`walk_constant`]).
#[inline]
fn walking<T>(m: &mut Machine<'_>, run: impl FnOnce(&mut Machine<'_>) -> T) -> T {
    let outer = m.walk;
    m.walk = WALKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let ran = run(m);
    m.walk = outer;
    ran
}

/// A walk of `with` compiled with [`walk_cond`], run with [`walking`].
fn walked(f: Val) -> Val {
    Box::new(move |m, env| walking(m, |m| f(m, env)))
}

/// The condition of `with` compiled, its parts that are the same for every member keeping
/// their value for the walk when it has no effects.
fn walk_cond(cx: &Ctx, node: &Node) -> Cond {
    let outer = cx.walk.replace(without_effects(node));
    #[cfg(feature = "jit")]
    if let Some(c) = jit::condition(cx, node) {
        cx.walk.set(outer);
        return c;
    }
    let c = cond(cx, node, Prim::With);
    cx.walk.set(outer);
    c
}

/// A part of a `with` condition with no effects that is the same for every member and reads another
/// agent's variable, as `[ pxcor ] of myself` or `[ pxcor ] of myself - 1`, compiled: worked out
/// the first time the walk needs it, where the tree would first work it out, and kept for the rest
/// of the walk when it is a number; another value is worked out each time, as the tree does.
fn walk_constant(cx: &Ctx, node: &Node) -> Option<(std::sync::Arc<Kept>, Val)> {
    if !cx.walk.get() || matches!(node, Node::Const(_) | Node::Global(_) | Node::Local(_)) {
        return None;
    }
    // Arithmetic on constants and globals costs less to work out again than to keep.
    if !same_for_every_member(node) || !reads_of(node) {
        return None;
    }
    cx.walk.set(false);
    let inner = val(cx, node);
    cx.walk.set(true);
    Some((std::sync::Arc::new(Kept::default()), inner))
}

/// The number a part of a `with` condition gave in a walk, and which walk. The machines of
/// parallel mode share compiled code, so a reader takes the number only when the walk it reads
/// before and after the number is its own: walks are never numbered alike, so no other machine
/// writes that walk, and one that wrote in between leaves another there. Writers take turns
/// ([`Kept::keep`]).
///
/// With the `jit` feature its fields are in the order written, for machine code to read.
#[derive(Default)]
#[cfg_attr(feature = "jit", repr(C))]
struct Kept {
    walk: std::sync::atomic::AtomicU64,
    bits: std::sync::atomic::AtomicU64,
}

impl Kept {
    /// The number kept in the walk running, if there is one.
    #[inline(always)]
    fn read(&self, m: &Machine<'_>) -> Option<f64> {
        self.read_bits(m).map(f64::from_bits)
    }

    /// The bits kept in the walk running, if there are any.
    #[inline(always)]
    fn read_bits(&self, m: &Machine<'_>) -> Option<u64> {
        use std::sync::atomic::{Ordering, fence};
        if m.walk == 0 || self.walk.load(Ordering::Acquire) != m.walk {
            return None;
        }
        let bits = self.bits.load(Ordering::Relaxed);
        fence(Ordering::Acquire);
        (self.walk.load(Ordering::Relaxed) == m.walk).then_some(bits)
    }

    /// In `walk` while a machine is writing: no walk has this number.
    const WRITING: u64 = u64::MAX;

    #[inline(always)]
    fn keep(&self, m: &Machine<'_>, x: f64) {
        self.keep_bits(m, x.to_bits());
    }

    #[inline(always)]
    fn keep_bits(&self, m: &Machine<'_>, bits: u64) {
        use std::sync::atomic::Ordering;
        if m.walk != 0 {
            // One writer at a time. Two machines that wrote at once could leave one's walk
            // with the other's number: the first writes its number, the second writes its
            // own over it, then the first writes its walk. So a writer marks the place first,
            // and one that finds it marked leaves the part unkept, to be worked out again.
            if self.walk.swap(Kept::WRITING, Ordering::Acquire) == Kept::WRITING {
                return;
            }
            self.bits.store(bits, Ordering::Relaxed);
            self.walk.store(m.walk, Ordering::Release);
        }
    }
}

/// A kept part's value: the number kept, or the part worked out.
fn kept_value(kept: std::sync::Arc<Kept>, inner: Val) -> Val {
    // A turtle is kept as its number, in a place of its own: the part holds the same kind of
    // value for every member, so only one of the two places is ever written in a walk.
    let turtle = Kept::default();
    Box::new(move |m, env| {
        if let Some(x) = kept.read(m) {
            return Ok(Value::Number(x));
        }
        if let Some(who) = turtle.read_bits(m) {
            return Ok(Value::Turtle(crate::value::Who(who as u32)));
        }
        let v = inner(m, env)?;
        match &v {
            Value::Number(x) => kept.keep(m, *x),
            Value::Turtle(w) => turtle.keep_bits(m, u64::from(w.0)),
            _ => {}
        }
        Ok(v)
    })
}

/// Whether a condition has no effects: it reads variables and works out arithmetic,
/// comparisons and logic, and calls no procedure, so nothing changes during the walk.
fn without_effects(node: &Node) -> bool {
    match node {
        Node::Const(_) | Node::Global(_) | Node::Local(_) | Node::Var(_) => true,
        Node::Reporter(r) => without_effects(r),
        Node::Prim(p, args) => pure_prim(*p) && args.iter().all(without_effects),
        _ => false,
    }
}

fn pure_prim(p: Prim) -> bool {
    matches!(
        p,
        Prim::Plus
            | Prim::Minus
            | Prim::Times
            | Prim::Divide
            | Prim::Negate
            | Prim::Abs
            | Prim::Eq
            | Prim::Ne
            | Prim::Lt
            | Prim::Gt
            | Prim::Le
            | Prim::Ge
            | Prim::And
            | Prim::Or
            | Prim::Not
            | Prim::Myself
            | Prim::SelfAgent
            | Prim::Of
            | Prim::Distance
            | Prim::DistanceXY
            | Prim::MaxPxcor
            | Prim::MinPxcor
            | Prim::MaxPycor
            | Prim::MinPycor
            | Prim::WorldWidth
            | Prim::WorldHeight
    )
}

/// Whether a part of a condition reads a variable of another agent, with `of`.
fn reads_of(node: &Node) -> bool {
    match node {
        Node::Prim(Prim::Of, _) => true,
        Node::Prim(_, args) => args.iter().any(reads_of),
        _ => false,
    }
}

/// Whether a part of a condition with no effects is the same for every member: it reads no
/// variable of the member, only constants, globals, locals, the variables of `myself`, and
/// arithmetic on them.
fn same_for_every_member(node: &Node) -> bool {
    match node {
        Node::Const(_) | Node::Global(_) | Node::Local(_) => true,
        Node::Prim(Prim::Myself, none) => none.is_empty(),
        // A variable of an agent the walk doesn't change, read by that agent.
        Node::Prim(Prim::Of, args) => {
            matches!(&args[..], [Node::Reporter(r), target]
                if matches!(**r, Node::Var(_)) && same_for_every_member(target))
        }
        Node::Prim(
            Prim::Plus
            | Prim::Minus
            | Prim::Times
            | Prim::Divide
            | Prim::Negate
            | Prim::Abs
            | Prim::MaxPxcor
            | Prim::MinPxcor
            | Prim::MaxPycor
            | Prim::MinPycor
            | Prim::WorldWidth
            | Prim::WorldHeight,
            args,
        ) => args.iter().all(same_for_every_member),
        _ => false,
    }
}

/// `neighbors` or `neighbors4` as written, which the forms that walk them find in place.
fn around(node: &Node) -> Option<Prim> {
    match node {
        Node::Prim(p @ (Prim::Neighbors | Prim::Neighbors4), none) if none.is_empty() => Some(*p),
        _ => None,
    }
}

/// The neighbors of the patch running the code, or of the turtle's patch, written into
/// `ids` in their order: how many there are.
#[inline]
fn neighbors_here(
    m: &Machine<'_>,
    around: Prim,
    env: &Env,
    ids: &mut [crate::value::PatchId; 8],
) -> Result<usize> {
    let p = m.here(around, *env)?;
    Ok(m.neighbors_into(p, around == Prim::Neighbors, ids))
}

/// The agentset `with` is given, or `with`'s type error.
fn agentset(m: &Machine<'_>, v: Value) -> Result<crate::value::AgentSet> {
    match v {
        Value::AgentSet(s) => Ok(s),
        other => Err(m.type_error(Prim::With, "an agentset", &other)),
    }
}

/// `ifelse-value`, as `prims/control.rs` evaluates it.
fn ifelse_value(cx: &Ctx, node: &Node, args: &[Node]) -> Val {
    let prim = Prim::IfElseValue;
    let mut branches = Vec::new();
    let mut i = 0;
    while i + 1 < args.len() {
        let Node::Reporter(r) = &args[i + 1] else {
            return tree_val(cx, node);
        };
        branches.push((cond(cx, &args[i], prim), val(cx, r)));
        i += 2;
    }
    let otherwise = match args.get(i) {
        Some(Node::Reporter(r)) => Some(val(cx, r)),
        Some(_) => return tree_val(cx, node),
        None => None,
    };
    Box::new(move |m, env| {
        for (c, v) in &branches {
            if c(m, env)? {
                return v(m, env);
            }
        }
        match &otherwise {
            Some(v) => v(m, env),
            None => Err(Error::runtime(
                "IFELSE-VALUE found no true conditions and no else branch.",
            )),
        }
    })
}

/// An input read where it is used, without a call: a constant, a local, a global or an agent
/// variable, as the tree reads them; anything else is compiled.
enum Operand {
    Const(Value),
    Frame(crate::code::Slot),
    Slot(usize),
    Global(usize),
    Var(crate::code::AgentVar),
    /// A part of a `with` condition kept for the walk ([`walk_constant`]), read in place once
    /// it is kept.
    Kept(std::sync::Arc<Kept>, Val),
    Code(Val),
}

/// `distance` of one input, as `prims/turtles.rs` measures it: from where the agent is, then to
/// the agent given. `val` makes a value of the number; `num` and the number inputs don't.
enum DistanceCode {
    /// `distance myself` in a `with` condition with no effects: `myself` doesn't move during the
    /// walk, so where it is is found the first time and kept for the walk.
    MyselfInWalk(Val, Kept, Kept),
    /// `distance myself` anywhere else: the agent `myself` is a turtle or a patch that is where
    /// it is, so its place is read without making a value of it and taking it apart again; any
    /// other `myself` goes the way a distance goes.
    Myself(Val),
    Other(Val),
}

fn distance_code(cx: &Ctx, args: &[Node]) -> DistanceCode {
    let target = val(cx, &args[0]);
    let myself = matches!(args, [Node::Prim(Prim::Myself, none)] if none.is_empty());
    match (myself, myself && cx.walk.get()) {
        (true, true) => DistanceCode::MyselfInWalk(target, Kept::default(), Kept::default()),
        (true, false) => DistanceCode::Myself(target),
        _ => DistanceCode::Other(target),
    }
}

impl DistanceCode {
    #[inline(always)]
    fn get(&self, m: &mut Machine<'_>, env: &Env<'_>) -> Result<f64> {
        let from = m.position(Prim::Distance, env.agent)?;
        let to = match self {
            DistanceCode::MyselfInWalk(target, kept_x, kept_y) => {
                match (kept_x.read(m), kept_y.read(m)) {
                    (Some(x), Some(y)) => (x, y),
                    _ => {
                        let v = target(m, env)?;
                        let a = m.single_agent(Prim::Distance, &v)?;
                        let (x, y) = m.position(Prim::Distance, a)?;
                        kept_x.keep(m, x);
                        kept_y.keep(m, y);
                        (x, y)
                    }
                }
            }
            DistanceCode::Myself(target) => {
                let kept = match env.myself {
                    Some(crate::value::Agent::Turtle(w)) => m.world.turtle_xy(w),
                    Some(crate::value::Agent::Patch(p)) => {
                        let (x, y) = m.world.topology().patch_coords(p);
                        Some((f64::from(x), f64::from(y)))
                    }
                    _ => None,
                };
                match kept {
                    Some(to) => to,
                    None => {
                        let v = target(m, env)?;
                        let a = m.single_agent(Prim::Distance, &v)?;
                        m.position(Prim::Distance, a)?
                    }
                }
            }
            DistanceCode::Other(target) => {
                let v = target(m, env)?;
                let a = m.single_agent(Prim::Distance, &v)?;
                m.position(Prim::Distance, a)?
            }
        };
        Ok(m.world.topology().distance(from, to))
    }
}

/// The primitive whose number `node` always is, when it is one of those `num` compiles to a
/// number of its own: arithmetic, the number primitives and `distance`.
fn number_node(node: &Node) -> Option<Prim> {
    match node {
        Node::Prim(p @ (Prim::Plus | Prim::Minus | Prim::Times | Prim::Divide), args)
            if args.len() == 2 =>
        {
            Some(*p)
        }
        Node::Prim(p, args) if args.len() == 1 && (unary_number(*p) || math_one(*p)) => Some(*p),
        Node::Prim(p, args) if args.len() == 2 && math_two(*p) => Some(*p),
        Node::Prim(Prim::Distance, args) if args.len() == 1 => Some(Prim::Distance),
        _ => None,
    }
}

fn operand(cx: &Ctx, node: &Node) -> Operand {
    match node {
        Node::Const(v) => Operand::Const(v.clone()),
        Node::Local(slot) if cx.slots => match cx.place(*slot) {
            LocalAt::Slot(i) => Operand::Slot(i),
            LocalAt::Frame(slot) => Operand::Frame(slot),
        },
        Node::Local(slot) => Operand::Frame(*slot),
        Node::Global(i) => Operand::Global(*i),
        Node::Var(v) => Operand::Var(*v),
        _ => match walk_constant(cx, node) {
            Some((kept, inner)) => Operand::Kept(kept.clone(), kept_value(kept, inner)),
            None => Operand::Code(val(cx, node)),
        },
    }
}

impl Operand {
    /// The input as a number, read without making a value, when it is one and reading it has
    /// no effect: `None` for compiled code, which is evaluated once, through [`Operand::get`].
    #[inline(always)]
    fn number(&self, m: &Machine<'_>, env: &Env<'_>) -> Option<f64> {
        match self {
            Operand::Const(Value::Number(x)) => Some(*x),
            Operand::Var(v) => m.number_var(*v, env.agent),
            Operand::Slot(i) => m.slots[m.base + i].as_number(),
            Operand::Global(i) => m.world.global(*i).as_number(),
            Operand::Kept(kept, _) => kept.read(m),
            _ => None,
        }
    }

    /// The input in place, when reading it has no effect and needs no copy: a constant, a
    /// global, a slot, or an agent's own variable that holds a value.
    #[inline(always)]
    fn peek<'a>(&'a self, m: &'a Machine<'_>, env: &Env<'_>) -> Option<&'a Value> {
        match self {
            Operand::Const(v) => Some(v),
            Operand::Global(i) => Some(m.world.global(*i)),
            Operand::Slot(i) => Some(&m.slots[m.base + i]),
            Operand::Var(v) => m.var_ref(*v, env.agent),
            _ => None,
        }
    }

    #[inline(always)]
    fn get(&self, m: &mut Machine<'_>, env: &Env<'_>) -> Result<Value> {
        match self {
            Operand::Const(v) => Ok(v.clone()),
            Operand::Frame(slot) => Ok(m.local(*slot, *env)),
            Operand::Slot(i) => Ok(m.slots[m.base + i].clone()),
            Operand::Global(i) => Ok(m.world.global(*i).clone()),
            Operand::Var(v) => m.get_var(*v, env.agent),
            Operand::Kept(_, f) | Operand::Code(f) => f(m, env),
        }
    }
}

/// A number input read where it is used: a numeric constant, an [`Operand`], or arithmetic
/// compiled to numbers.
enum NumOperand {
    Const(f64),
    Value(Operand),
    Code(Num),
}

fn num_operand(cx: &Ctx, node: &Node, consumer: Prim) -> NumOperand {
    match node {
        Node::Const(Value::Number(x)) => NumOperand::Const(*x),
        Node::Prim(Prim::Plus | Prim::Minus | Prim::Times | Prim::Divide, args)
            if args.len() == 2 =>
        {
            NumOperand::Code(num(cx, node, consumer))
        }
        Node::Prim(p, args) if args.len() == 1 && unary_number(*p) => {
            NumOperand::Code(num(cx, node, consumer))
        }
        Node::Prim(p, args)
            if (args.len() == 1 && math_one(*p))
                || (args.len() == 2 && math_two(*p))
                || world_number(*p, args.len()) =>
        {
            NumOperand::Code(num(cx, node, consumer))
        }
        Node::Prim(p, args) if light_number(*p, args.len()) => {
            NumOperand::Code(num(cx, node, consumer))
        }
        n if table_number(n) => NumOperand::Code(num(cx, node, consumer)),
        Node::Prim(Prim::Distance, args) if args.len() == 1 => {
            NumOperand::Code(num(cx, node, consumer))
        }
        Node::Prim(Prim::Item, args) if args.len() == 2 && number_items(&args[1]).is_some() => {
            NumOperand::Code(num(cx, node, consumer))
        }
        Node::Prim(Prim::OneOf, args) if args.len() == 1 && number_items(&args[0]).is_some() => {
            NumOperand::Code(num(cx, node, consumer))
        }
        _ => NumOperand::Value(operand(cx, node)),
    }
}

/// The numbers of a list written in the code, when it has at least one item and all are numbers.
fn number_items(node: &Node) -> Option<std::sync::Arc<[f64]>> {
    let Node::Const(Value::List(list)) = node else {
        return None;
    };
    let items: Option<Vec<f64>> = (0..list.len())
        .map(|i| match &list[i] {
            Value::Number(x) => Some(*x),
            _ => None,
        })
        .collect();
    items.filter(|v| !v.is_empty()).map(Into::into)
}

impl NumOperand {
    /// The number, or `consumer`'s type error, as `Machine::number_arg` gives it.
    #[inline(always)]
    fn get(&self, m: &mut Machine<'_>, env: &Env<'_>, consumer: Prim) -> Result<f64> {
        match self {
            NumOperand::Const(x) => Ok(*x),
            NumOperand::Value(o) => {
                if let Some(x) = o.number(m, env) {
                    return Ok(x);
                }
                let v = o.get(m, env)?;
                m.number_of(consumer, &v)
            }
            NumOperand::Code(f) => f(m, env),
        }
    }
}

/// A number for `consumer`: a value that isn't a number is `consumer`'s type error, as
/// `Machine::number_arg` gives it.
fn num(cx: &Ctx, node: &Node, consumer: Prim) -> Num {
    if let Some((kept, inner)) = walk_constant(cx, node) {
        return Box::new(move |m, env| {
            if let Some(x) = kept.read(m) {
                return Ok(x);
            }
            let v = inner(m, env)?;
            let x = m.number_of(consumer, &v)?;
            kept.keep(m, x);
            Ok(x)
        });
    }
    match node {
        Node::Const(Value::Number(x)) => {
            let x = *x;
            Box::new(move |_, _| Ok(x))
        }
        Node::Prim(prim @ (Prim::Plus | Prim::Minus | Prim::Times | Prim::Divide), args)
            if args.len() == 2 =>
        {
            let prim = *prim;
            let (a, b) = (
                num_operand(cx, &args[0], prim),
                num_operand(cx, &args[1], prim),
            );
            match prim {
                Prim::Plus => Box::new(move |m, env| {
                    let x = a.get(m, env, prim)?;
                    checked(x + b.get(m, env, prim)?)
                }),
                Prim::Minus => Box::new(move |m, env| {
                    let x = a.get(m, env, prim)?;
                    checked(x - b.get(m, env, prim)?)
                }),
                Prim::Times => Box::new(move |m, env| {
                    let x = a.get(m, env, prim)?;
                    checked(x * b.get(m, env, prim)?)
                }),
                _ => Box::new(move |m, env| {
                    let x = a.get(m, env, prim)?;
                    let y = b.get(m, env, prim)?;
                    if y == 0.0 {
                        return Err(Error::runtime("Division by zero."));
                    }
                    checked(x / y)
                }),
            }
        }
        Node::Prim(p, args) if args.len() == 1 && unary_number(*p) => {
            let (prim, a) = (*p, num_operand(cx, &args[0], *p));
            match prim {
                Prim::Negate => Box::new(move |m, env| checked(-a.get(m, env, prim)?)),
                Prim::Abs => Box::new(move |m, env| {
                    let x = a.get(m, env, prim)?;
                    checked(if x < 0.0 { -x } else { x })
                }),
                Prim::Sin => Box::new(move |m, env| {
                    let x = a.get(m, env, prim)?;
                    checked(crate::memo::sin_degrees(x))
                }),
                Prim::Cos => Box::new(move |m, env| {
                    let x = a.get(m, env, prim)?;
                    checked(crate::memo::cos_degrees(x))
                }),
                Prim::Sqrt => Box::new(move |m, env| {
                    let x = a.get(m, env, prim)?;
                    if x < 0.0 {
                        return Err(Error::runtime(format!(
                            "The square root of {} is an imaginary number.",
                            crate::prims::math::message_number(x)
                        )));
                    }
                    checked(x.sqrt())
                }),
                _ => Box::new(move |m, env| {
                    let n = a.get(m, env, prim)?;
                    let x = crate::random::random_float(m.world.rng(), n);
                    #[cfg(feature = "test-hooks")]
                    let x = crate::test_hooks::random_float(x);
                    Ok(x)
                }),
            }
        }
        // The other number primitives: the same functions the tree calls (`number_op1`,
        // `number_op2`), with the inputs read as numbers and no value made for the answer.
        Node::Prim(p, args) if args.len() == 1 && math_one(*p) => {
            let (prim, a) = (*p, num_operand(cx, &args[0], *p));
            Box::new(move |m, env| {
                let x = a.get(m, env, prim)?;
                number_op1(prim, x)
            })
        }
        Node::Prim(p, args) if args.len() == 2 && math_two(*p) => {
            let prim = *p;
            let (a, b) = (
                num_operand(cx, &args[0], prim),
                num_operand(cx, &args[1], prim),
            );
            Box::new(move |m, env| {
                let x = a.get(m, env, prim)?;
                let y = b.get(m, env, prim)?;
                number_op2(prim, x, y)
            })
        }
        Node::Prim(p, args) if world_number(*p, args.len()) => world_number_code(cx, *p, args),
        Node::Prim(p, args) if light_number(*p, args.len()) => light_number_code(*p),
        n if table_number(n) => table_number_code(cx, n, consumer),
        Node::Prim(Prim::Distance, args) if args.len() == 1 => {
            let d = distance_code(cx, args);
            Box::new(move |m, env| d.get(m, env))
        }
        // `one-of` a list of numbers written in the code: the one draw `one-of` makes, the
        // number taken without making a value.
        Node::Prim(Prim::OneOf, args) if args.len() == 1 && number_items(&args[0]).is_some() => {
            let items = number_items(&args[0]).expect("checked above");
            Box::new(
                move |m, _| match crate::random::one_of(m.world.rng(), items.len()) {
                    Some(i) => Ok(items[i]),
                    None => unreachable!("the list has items"),
                },
            )
        }
        // `item` of a list of numbers written in the code: the index worked out first, as `item`
        // does, and the number taken without making a value. An index that isn't a number or is out
        // of range goes to the tree for the same error.
        Node::Prim(Prim::Item, args) if args.len() == 2 && number_items(&args[1]).is_some() => {
            let items = number_items(&args[1]).expect("checked above");
            let Node::Const(list) = &args[1] else {
                unreachable!("checked above")
            };
            let list = list.clone();
            // Arithmetic always gives a number, so its index is read as one.
            let index = match number_node(&args[0]) {
                Some(p) => Ok(num(cx, &args[0], p)),
                None => Err(val(cx, &args[0])),
            };
            Box::new(move |m, env| {
                let i = match &index {
                    Ok(f) => f(m, env)?,
                    Err(f) => match f(m, env)? {
                        Value::Number(i) => i,
                        other => {
                            let v = tree_with(m, Prim::Item, vec![other, list.clone()], env)?;
                            return m.number_of(consumer, &v);
                        }
                    },
                };
                // Whole numbers from 0 to the length less one, after the index is cut to one:
                // -0.5 is item 0.
                if i > -1.0 && i < items.len() as f64 {
                    return Ok(items[i as usize]);
                }
                let v = tree_with(m, Prim::Item, vec![Value::Number(i), list.clone()], env)?;
                m.number_of(consumer, &v)
            })
        }
        _ => {
            let v = val(cx, node);
            Box::new(move |m, env| {
                let x = v(m, env)?;
                m.number_of(consumer, &x)
            })
        }
    }
}

/// A [`world_number`] primitive as code: the tree's own steps, in the tree's order, with the
/// inputs read as numbers.
fn world_number_code(cx: &Ctx, prim: Prim, args: &[Node]) -> Num {
    use crate::rng::Draws;
    match prim {
        Prim::ScaleColor => {
            let ops = [
                num_operand(cx, &args[0], prim),
                num_operand(cx, &args[1], prim),
                num_operand(cx, &args[2], prim),
                num_operand(cx, &args[3], prim),
            ];
            Box::new(move |m, env| {
                let color = ops[0].get(m, env, prim)?;
                let n = ops[1].get(m, env, prim)?;
                let r1 = ops[2].get(m, env, prim)?;
                let r2 = ops[3].get(m, env, prim)?;
                Ok(crate::prims::math::scale_color(color, n, r1, r2))
            })
        }
        Prim::Random => {
            let a = num_operand(cx, &args[0], prim);
            Box::new(move |m, env| {
                let n = a.get(m, env, prim)?;
                Ok(crate::random::random(m.world.rng(), n)?)
            })
        }
        Prim::RandomXcor | Prim::RandomYcor => Box::new(move |m, _| {
            let t = *m.world.topology();
            let (min, size) = if prim == Prim::RandomXcor {
                (t.min_pxcor, t.width())
            } else {
                (t.min_pycor, t.height())
            };
            let d = m.world.rng().next_double();
            Ok(f64::from(min) - 0.5 + d * f64::from(size))
        }),
        Prim::RandomPxcor | Prim::RandomPycor => Box::new(move |m, _| {
            let t = *m.world.topology();
            let (min, size) = if prim == Prim::RandomPxcor {
                (t.min_pxcor, t.width())
            } else {
                (t.min_pycor, t.height())
            };
            Ok(f64::from(min + m.world.rng().next_int(size)))
        }),
        Prim::TowardsXY => {
            let (x, y) = (
                num_operand(cx, &args[0], prim),
                num_operand(cx, &args[1], prim),
            );
            Box::new(move |m, env| {
                let from = m.position(prim, env.agent)?;
                let x = x.get(m, env, prim)?;
                let y = y.get(m, env, prim)?;
                match m.towards_point(from, (x, y))? {
                    Some(h) => Ok(h),
                    None => Err(Error::runtime(
                        "No heading is defined from a point (or patch) to itself.",
                    )),
                }
            })
        }
        _ => Box::new(move |m, env| m.link_heading(prim, *env)),
    }
}

/// True or false for `consumer`: a value that is neither is `consumer`'s type error, as
/// `Machine::bool_arg` gives it.
fn cond(cx: &Ctx, node: &Node, consumer: Prim) -> Cond {
    match node {
        Node::Const(Value::Boolean(b)) => {
            let b = *b;
            Box::new(move |_, _| Ok(b))
        }
        Node::Prim(
            prim @ (Prim::Eq | Prim::Ne | Prim::Lt | Prim::Gt | Prim::Le | Prim::Ge),
            args,
        ) if args.len() == 2 => {
            let general = compare(cx, *prim, args);
            if let (Prim::Eq | Prim::Ne, Some((var, k))) = (prim, var_against_string(args)) {
                return against_string(var, k, *prim == Prim::Ne, general);
            }
            match var_against_number(args) {
                Some((var, k, var_first)) => against_number(var, k, *prim, var_first, general),
                None => general,
            }
        }
        Node::Prim(Prim::And, args) if args.len() == 2 => {
            let (a, b) = (cond(cx, &args[0], Prim::And), cond(cx, &args[1], Prim::And));
            Box::new(move |m, env| Ok(a(m, env)? && b(m, env)?))
        }
        Node::Prim(Prim::Or, args) if args.len() == 2 => {
            let (a, b) = (cond(cx, &args[0], Prim::Or), cond(cx, &args[1], Prim::Or));
            Box::new(move |m, env| Ok(a(m, env)? || b(m, env)?))
        }
        Node::Prim(Prim::Not, args) if args.len() == 1 => {
            let a = cond(cx, &args[0], Prim::Not);
            Box::new(move |m, env| Ok(!a(m, env)?))
        }
        // `shade-of?`, as `prims/math.rs` compares the two colors' shades.
        Node::Prim(Prim::ShadeOf, args) if args.len() == 2 => {
            let prim = Prim::ShadeOf;
            let (a, b) = (
                num_operand(cx, &args[0], prim),
                num_operand(cx, &args[1], prim),
            );
            use crate::prims::math::shade;
            Box::new(move |m, env| {
                let x = a.get(m, env, prim)?;
                let y = b.get(m, env, prim)?;
                Ok(shade(x) == shade(y))
            })
        }
        // `can-move?`, as `prims/turtles.rs` has it: the turtle, its heading, then the distance.
        Node::Prim(Prim::CanMove, args) if args.len() == 1 => {
            let prim = Prim::CanMove;
            let d = num_operand(cx, &args[0], prim);
            Box::new(move |m, env| {
                let w = m.turtle(prim, *env)?;
                let h = m.heading(w)?;
                let distance = d.get(m, env, prim)?;
                Ok(m.ahead(w, h, distance)?.is_some())
            })
        }
        // An agent's own variable holding true or false, as `infected?` in `with [ infected? ]`,
        // read where it is; anything else read as a value, with its errors.
        Node::Var(var) => {
            let (var, v) = (*var, val(cx, node));
            Box::new(move |m, env| {
                if let Some(Value::Boolean(b)) = m.var_ref(var, env.agent) {
                    return Ok(*b);
                }
                let x = v(m, env)?;
                m.bool_cond(consumer, &x, env.agent)
            })
        }
        _ => {
            let v = val(cx, node);
            Box::new(move |m, env| {
                let x = v(m, env)?;
                m.bool_cond(consumer, &x, env.agent)
            })
        }
    }
}

/// A comparison of two inputs, as `prims/math.rs` compares them: two numbers read as
/// numbers, anything else, read again, as values.
fn compare(cx: &Ctx, prim: Prim, args: &[Node]) -> Cond {
    let general = compare_general(cx, prim, args);
    heading_against_towards(cx, prim, args, general)
}

/// `heading < towardsxy x y` (or `>`, `<=`, `>=`), the heading an input read in place (a variable,
/// a slot, a global or a number): the comparison decided without `towardsxy`'s own arithmetic
/// (`heading_side`) wherever the heading is clearly on one side of it, and worked out by `general`,
/// with the same error, where it isn't. The heading is read first, as `general` reads it, and has
/// no effect; `towardsxy`'s position and inputs are read once, in the same order, whichever way the
/// comparison is decided; and when the heading isn't read as a number, `general` does everything,
/// from the start. Not in a `with` walk, where parts are kept.
fn heading_against_towards(cx: &Ctx, prim: Prim, args: &[Node], general: Cond) -> Cond {
    let [first, Node::Prim(Prim::TowardsXY, point)] = args else {
        return general;
    };
    if !matches!(prim, Prim::Lt | Prim::Gt | Prim::Le | Prim::Ge)
        || point.len() != 2
        || cx.walk.get()
    {
        return general;
    }
    let a = operand(cx, first);
    if matches!(a, Operand::Code(_) | Operand::Kept(..)) {
        return general;
    }
    let (x, y) = (
        num_operand(cx, &point[0], Prim::TowardsXY),
        num_operand(cx, &point[1], Prim::TowardsXY),
    );
    Box::new(move |m, env| {
        let Some(p) = a.number(m, env) else {
            return general(m, env);
        };
        let from = m.position(Prim::TowardsXY, env.agent)?;
        let x = x.get(m, env, Prim::TowardsXY)?;
        let y = y.get(m, env, Prim::TowardsXY)?;
        let (dx, dy) = m.world.topology().towards_offsets(from, (x, y));
        match crate::prims::turtles::heading_side(p, dx, dy) {
            crate::prims::turtles::Side::Below => return Ok(matches!(prim, Prim::Lt | Prim::Le)),
            crate::prims::turtles::Side::Above => return Ok(matches!(prim, Prim::Gt | Prim::Ge)),
            crate::prims::turtles::Side::Unsure => {}
        }
        let Some(q) = crate::prims::turtles::towards_heading(dx, dy) else {
            return Err(Error::runtime(
                "No heading is defined from a point (or patch) to itself.",
            ));
        };
        // As Java's doubles compare: with NaN every comparison is false.
        Ok(match prim {
            Prim::Lt => p < q,
            Prim::Gt => p > q,
            Prim::Le => p <= q,
            _ => p >= q,
        })
    })
}

fn compare_general(cx: &Ctx, prim: Prim, args: &[Node]) -> Cond {
    if args.iter().any(|n| number_consumer(n).is_some()) {
        return compare_worked_out(cx, prim, args);
    }
    match prim {
        // A value against `list a b ...` of up to four inputs: the list is not made, its inputs are
        // worked out left to right after the first side, into an array and compared item by item.
        // Anything but a list of that length is not equal to it.
        Prim::Eq | Prim::Ne if matches!(&args[1], Node::Prim(Prim::List, items) if items.len() <= 4) =>
        {
            let Node::Prim(Prim::List, items) = &args[1] else {
                unreachable!()
            };
            let (ne, a, items) = (prim == Prim::Ne, operand(cx, &args[0]), vals(cx, items));
            Box::new(move |m, env| {
                let x = a.get(m, env)?;
                let mut buf = [Value::Nobody, Value::Nobody, Value::Nobody, Value::Nobody];
                for (slot, item) in buf.iter_mut().zip(items.iter()) {
                    *slot = item(m, env)?;
                }
                let same = match &x {
                    Value::List(l) if l.len() == items.len() => {
                        l.iter().zip(buf.iter()).all(|(p, q)| equal(m.world, p, q))
                    }
                    _ => false,
                };
                Ok(same != ne)
            })
        }
        Prim::Eq | Prim::Ne => {
            let (ne, a, b) = (
                prim == Prim::Ne,
                operand(cx, &args[0]),
                operand(cx, &args[1]),
            );
            let agent_b = matches!(&args[1],
                Node::Prim(Prim::Myself | Prim::SelfAgent, none) if none.is_empty());
            // `[ v ] of myself` on the right: the variable of the agent that asked, which is
            // compared in place with the other side when both hold a value, with no copy.
            let of_myself_var = match &args[1] {
                Node::Prim(Prim::Of, o) => match &o[..] {
                    [Node::Reporter(r), Node::Prim(Prim::Myself, none)] if none.is_empty() => {
                        match **r {
                            Node::Var(v) => Some(v),
                            _ => None,
                        }
                    }
                    _ => None,
                },
                _ => None,
            };
            Box::new(move |m, env| {
                // Two numbers read as numbers; anything else, read again, as values.
                if let Some(x) = a.number(m, env) {
                    if let Some(y) = b.number(m, env) {
                        return Ok((x == y) != ne);
                    }
                    // A number read in place against code, which is worked out once.
                    if let Operand::Code(f) | Operand::Kept(_, f) = &b {
                        let y = f(m, env)?;
                        if let Value::Number(q) = y {
                            return Ok((x == q) != ne);
                        }
                        let x = a.get(m, env)?;
                        return Ok(equal(m.world, &x, &y) != ne);
                    }
                }
                // A value read in place against `[ v ] of myself` read in place, while the agent
                // that asked is alive: neither reading has an effect or makes a copy. Where
                // either is not held as a value, the general way below gives the result.
                if let Some(v) = of_myself_var
                    && let Some(x) = a.peek(m, env)
                    && let Some(me) = env.myself
                    && me != crate::value::Agent::Observer
                    && m.world.agent_alive(me)
                    && let Some(y) = m.var_ref(v, me)
                {
                    return Ok(equal(m.world, x, y) != ne);
                }
                // Values compared in place, such as a string variable and a string.
                if let Some(x) = a.peek(m, env)
                    && let Some(y) = b.peek(m, env)
                {
                    return Ok(equal(m.world, x, y) != ne);
                }
                // A side read in place against `myself` or `self` (`preferred-store =
                // myself`): the agent worked out, then compared with the side where it is.
                // Neither reading has an effect, so their order changes nothing.
                if agent_b
                    && let Operand::Code(f) | Operand::Kept(_, f) = &b
                    && a.peek(m, env).is_some()
                {
                    let y = f(m, env)?;
                    if let Some(x) = a.peek(m, env) {
                        return Ok(equal(m.world, x, &y) != ne);
                    }
                    let x = a.get(m, env)?;
                    return Ok(equal(m.world, &x, &y) != ne);
                }
                let x = a.get(m, env)?;
                if let Some(y) = b.peek(m, env) {
                    return Ok(equal(m.world, &x, y) != ne);
                }
                // Code worked out against a number read in place.
                if let (Value::Number(p), Some(q)) = (&x, b.number(m, env)) {
                    return Ok((*p == q) != ne);
                }
                let y = b.get(m, env)?;
                Ok(equal(m.world, &x, &y) != ne)
            })
        }
        _ => {
            let (a, b) = (operand(cx, &args[0]), operand(cx, &args[1]));
            Box::new(move |m, env| {
                // As Java's doubles compare: with NaN every comparison is false.
                let order = |p: f64, q: f64| match prim {
                    Prim::Lt => p < q,
                    Prim::Gt => p > q,
                    Prim::Le => p <= q,
                    _ => p >= q,
                };
                if let Some(p) = a.number(m, env) {
                    if let Some(q) = b.number(m, env) {
                        return Ok(order(p, q));
                    }
                    // A number read in place against code, which is worked out once.
                    if let Operand::Code(f) | Operand::Kept(_, f) = &b {
                        let y = f(m, env)?;
                        if let Value::Number(q) = y {
                            return Ok(order(p, q));
                        }
                        let x = a.get(m, env)?;
                        return ordered(m.world, prim, &x, &y);
                    }
                }
                let x = a.get(m, env)?;
                // Code worked out against a number read in place.
                if let (Value::Number(p), Some(q)) = (&x, b.number(m, env)) {
                    return Ok(order(*p, q));
                }
                let y = b.get(m, env)?;
                if let (Value::Number(p), Value::Number(q)) = (&x, &y) {
                    return Ok(order(*p, *q));
                }
                ordered(m.world, prim, &x, &y)
            })
        }
    }
}

/// One side of a comparison: arithmetic worked out as a number, or an input read as one where
/// it can be.
enum Side {
    Num(Num),
    Op(Operand),
}

/// A side's value, read once: a number, or anything else as a value.
enum Got {
    N(f64),
    V(Value),
}

impl Side {
    #[inline(always)]
    fn got(&self, m: &mut Machine<'_>, env: &Env<'_>) -> Result<Got> {
        Ok(match self {
            Side::Num(f) => Got::N(f(m, env)?),
            Side::Op(o) => match o.number(m, env) {
                Some(x) => Got::N(x),
                None => match o.get(m, env)? {
                    Value::Number(x) => Got::N(x),
                    v => Got::V(v),
                },
            },
        })
    }
}

impl Got {
    fn value(self) -> Value {
        match self {
            Got::N(x) => Value::Number(x),
            Got::V(v) => v,
        }
    }
}

/// [`compare`] with arithmetic on a side, as `pxcor > right - side`: each side read once, in
/// order, two numbers compared as numbers and anything else as values, as `prims/math.rs`
/// compares them.
fn compare_worked_out(cx: &Ctx, prim: Prim, args: &[Node]) -> Cond {
    let side = |n: &Node| match number_consumer(n) {
        Some(consumer) => Side::Num(num(cx, n, consumer)),
        None => Side::Op(operand(cx, n)),
    };
    let (a, b) = (side(&args[0]), side(&args[1]));
    Box::new(move |m, env| {
        let x = a.got(m, env)?;
        let y = b.got(m, env)?;
        if let (Got::N(p), Got::N(q)) = (&x, &y) {
            // As Java's doubles compare: with NaN every comparison is false.
            return Ok(match prim {
                Prim::Eq => p == q,
                Prim::Ne => p != q,
                Prim::Lt => p < q,
                Prim::Gt => p > q,
                Prim::Le => p <= q,
                _ => p >= q,
            });
        }
        let (x, y) = (x.value(), y.value());
        match prim {
            Prim::Eq => Ok(equal(m.world, &x, &y)),
            Prim::Ne => Ok(!equal(m.world, &x, &y)),
            _ => ordered(m.world, prim, &x, &y),
        }
    })
}

/// An agent variable and a string written in place, in either order: `zone = "North"`.
fn var_against_string(args: &[Node]) -> Option<(crate::code::AgentVar, std::sync::Arc<str>)> {
    match args {
        [Node::Var(v), Node::Const(Value::String(k))]
        | [Node::Const(Value::String(k)), Node::Var(v)] => Some((*v, k.clone())),
        _ => None,
    }
}

/// A variable compared with a string, read where it is: a string is equal to a string with
/// the same text and to nothing else, as `prims/math.rs` compares them. A variable that can't
/// be read in place goes to `general`, with the comparison's own result or error.
fn against_string(
    var: crate::code::AgentVar,
    k: std::sync::Arc<str>,
    ne: bool,
    general: Cond,
) -> Cond {
    Box::new(move |m, env| match m.var_ref(var, env.agent) {
        Some(Value::String(s)) => Ok((**s == *k) != ne),
        Some(_) => Ok(ne),
        None => general(m, env),
    })
}

/// An agent variable and a number written in place, in either order, and whether the variable
/// comes first: `with`'s commonest condition, as `pcolor = red` or `energy > 0`.
fn var_against_number(args: &[Node]) -> Option<(crate::code::AgentVar, f64, bool)> {
    match args {
        [Node::Var(v), Node::Const(Value::Number(k))] => Some((*v, *k, true)),
        [Node::Const(Value::Number(k)), Node::Var(v)] => Some((*v, *k, false)),
        _ => None,
    }
}

/// A variable compared with a number, the comparison chosen when compiling: a variable that
/// holds something else, or that the agent doesn't have, goes to `general`, which reads it
/// again and gives the comparison's own result or error. Java's doubles compare the same way
/// round either way, NaN included, so the variable's value is always `x` here.
fn against_number(
    var: crate::code::AgentVar,
    k: f64,
    prim: Prim,
    var_first: bool,
    general: Cond,
) -> Cond {
    macro_rules! by {
        ($test:expr) => {
            Box::new(
                move |m: &mut Machine<'_>, env: &Env<'_>| match m.number_var(var, env.agent) {
                    Some(x) => Ok($test(x, k)),
                    None => general(m, env),
                },
            )
        };
    }
    match (prim, var_first) {
        (Prim::Eq, _) => by!(|x: f64, k: f64| x == k),
        (Prim::Ne, _) => by!(|x: f64, k: f64| x != k),
        (Prim::Lt, true) | (Prim::Gt, false) => by!(|x: f64, k: f64| x < k),
        (Prim::Gt, true) | (Prim::Lt, false) => by!(|x: f64, k: f64| x > k),
        (Prim::Le, true) | (Prim::Ge, false) => by!(|x: f64, k: f64| x <= k),
        _ => by!(|x: f64, k: f64| x >= k),
    }
}

impl Machine<'_> {
    /// Runs a compiled body as `Machine::exec_block` runs statements.
    pub(crate) fn run_body(&mut self, body: &Body, env: &Env) -> Exec {
        self.run_body_by(body, env, &env.agent)
    }

    /// [`Machine::run_body`] for `agent`, which is `env.agent`, read where the caller has it
    /// (`closure/jit.rs`, `Unit::run`).
    #[inline(always)]
    fn run_body_by(&mut self, body: &Body, env: &Env, agent: &crate::value::Agent) -> Exec {
        // As machine code, once the body has some for this kind of agent.
        #[cfg(feature = "jit")]
        if let Some(unit) = &body.unit
            && !unit.idle()
            && let Some(ran) = unit.run(self, env, agent)
        {
            return ran;
        }
        #[cfg(not(feature = "jit"))]
        let _ = agent;
        self.run_closures(body, env)
    }

    /// A compiled body's closures, each in turn.
    #[inline(always)]
    fn run_closures(&mut self, body: &Body, env: &Env) -> Exec {
        for stmt in body.stmts.iter() {
            if self.io.halted() {
                return Err(Error::Halted);
            }
            match stmt(self, env)? {
                Flow::Next => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Next)
    }

    /// `ask` with a compiled block, as `Machine::ask` runs the tree's: parallel mode reads
    /// the tree's block.
    fn ask_body(
        &mut self,
        prim: Prim,
        target: Value,
        tree: &[Stmt],
        body: &Body,
        env: &Env,
    ) -> Result<()> {
        match target {
            Value::AgentSet(set) => {
                crate::eval::only_observer_asks_all(&set, env.agent)?;
                if let Some(result) = self.ask_in_parallel(&set, tree, *env) {
                    result?;
                } else {
                    let walk = self.world.walk(&set);
                    // With machine code for the block, the members are handed straight to
                    // it (`closure/jit.rs`, `Unit::ask`).
                    #[cfg(feature = "jit")]
                    let walk = match &body.unit {
                        Some(unit) if !unit.idle() => {
                            unit.ask(self, walk, body, env)?;
                            None
                        }
                        _ => Some(walk),
                    };
                    #[cfg(not(feature = "jit"))]
                    let walk = Some(walk);
                    if let Some(walk) = walk {
                        // The walk fetches each member before the one before it runs, which
                        // may kill it, so each is looked for again when its turn comes.
                        crate::world::walk_each!(self.world, walk, |agent| {
                            self.run_body_as(agent, body, env)?;
                        });
                    }
                    self.stop_if_dead(*env)?;
                }
            }
            other => {
                let agent = self.single_agent(prim, &other)?;
                self.run_body_as(agent, body, env)?;
            }
        }
        self.stop_if_dead(*env)
    }

    /// `Machine::run_as` with a compiled block.
    fn run_body_as(&mut self, agent: crate::value::Agent, body: &Body, env: &Env) -> Result<()> {
        if !self.world.agent_alive(agent) {
            return Ok(());
        }
        let context = self.io.new_context();
        let outer = std::mem::replace(&mut self.io.context, context);
        let ran = self.exclusively(|m| m.run_body_by(body, &env.with_agent(agent), &agent));
        self.io.context = outer;
        match ran {
            Ok(Flow::Next | Flow::Stop) | Err(Error::Died | Error::StopRun) => Ok(()),
            Ok(Flow::Report(_)) => Err(crate::eval::report_outside()),
            Err(e) => Err(e),
        }
    }

    /// [`Machine::run_body_as`] by the block's closures alone, for a member whose turn the
    /// block's machine code can't take (`closure/jit.rs`, `Unit::ask`, which has already
    /// looked for the code, so the turn isn't counted twice towards making it).
    #[cfg(feature = "jit")]
    fn run_closures_as(
        &mut self,
        agent: crate::value::Agent,
        body: &Body,
        env: &Env,
    ) -> Result<()> {
        if !self.world.agent_alive(agent) {
            return Ok(());
        }
        let context = self.io.new_context();
        let outer = std::mem::replace(&mut self.io.context, context);
        let ran = self.exclusively(|m| m.run_closures(body, &env.with_agent(agent)));
        self.io.context = outer;
        match ran {
            Ok(Flow::Next | Flow::Stop) | Err(Error::Died | Error::StopRun) => Ok(()),
            Ok(Flow::Report(_)) => Err(crate::eval::report_outside()),
            Err(e) => Err(e),
        }
    }

    /// A command procedure's call with compiled arguments, as `Machine::call_command`.
    fn call_command_with(&mut self, index: usize, args: &[Val], env: &Env) -> Result<bool> {
        let program = self.program;
        if let Some(body) = &program.procedures[index].slotted
            && self.io.parallel.is_none()
        {
            return match self.call_slotted(index, body, args, *env)? {
                Flow::Next => Ok(false),
                Flow::Stop => Ok(true),
                Flow::Report(_) => Err(crate::eval::report_outside()),
            };
        }
        let frame = self.enter_with(index, args, *env)?;
        self.command_in(index, frame, *env)
    }

    /// A reporter procedure's call with compiled arguments, as `Machine::call_reporter`.
    fn call_reporter_with(&mut self, index: usize, args: &[Val], env: &Env) -> Result<Value> {
        let program = self.program;
        if let Some(body) = &program.procedures[index].slotted
            && self.io.parallel.is_none()
        {
            return match self.call_slotted(index, body, args, *env) {
                Ok(Flow::Report(v)) => Ok(v),
                Ok(_) => Err(crate::eval::no_report()),
                Err(Error::Died | Error::StopRun) => {
                    Err(crate::eval::died_reporting(&program.procedures[index].name))
                }
                Err(e) => Err(e),
            };
        }
        let frame = self.enter_with(index, args, *env)?;
        self.reporter_in(index, frame, *env)
    }
}

/// `with`'s condition when it is an agent variable compared with a number, which
/// [`crate::columns`] tests from the variable's column: a number written in place, or a part
/// that is the same for every member and has no effects (constants, globals, locals,
/// arithmetic on them, the world's bounds), worked out once for the walk.
fn column_test(cx: &Ctx, node: &Node) -> Option<ColumnPlan> {
    use crate::columns::Op;
    let Node::Prim(prim, args) = node else {
        return None;
    };
    let [a, b] = &args[..] else {
        return None;
    };
    let (var, other, var_first) = match (a, b) {
        (Node::Var(v), other) if walk_number(other) => (*v, other, true),
        (other, Node::Var(v)) if walk_number(other) => (*v, other, false),
        _ => return None,
    };
    let op = match (prim, var_first) {
        (Prim::Eq, _) => Op::Eq,
        (Prim::Ne, _) => Op::Ne,
        (Prim::Lt, true) | (Prim::Gt, false) => Op::Lt,
        (Prim::Gt, true) | (Prim::Lt, false) => Op::Gt,
        (Prim::Le, true) | (Prim::Ge, false) => Op::Le,
        (Prim::Ge, true) | (Prim::Le, false) => Op::Ge,
        _ => return None,
    };
    let (k, code) = match other {
        Node::Const(Value::Number(k)) => (*k, None),
        _ => (0.0, Some(num(cx, other, *prim))),
    };
    Some(ColumnPlan {
        test: crate::columns::ColumnTest { var, k, op },
        k: code,
    })
}

/// A column test with the number it compares with: written in place, or worked out for each
/// walk.
struct ColumnPlan {
    test: crate::columns::ColumnTest,
    k: Option<Num>,
}

impl ColumnPlan {
    /// The test for this walk; `None` when its number can't be worked out as a number, so the
    /// walk goes the general way, which gives the condition's own result or error.
    #[inline]
    fn at(&self, m: &mut Machine<'_>, env: &Env<'_>) -> Option<crate::columns::ColumnTest> {
        match &self.k {
            None => Some(self.test),
            Some(f) => f(m, env)
                .ok()
                .map(|k| crate::columns::ColumnTest { k, ..self.test }),
        }
    }
}

/// Whether a part of a `with` condition is a number the same for every member, with no
/// effects: constants, globals, locals, arithmetic on them and the world's bounds.
fn walk_number(node: &Node) -> bool {
    match node {
        Node::Const(v) => matches!(v, Value::Number(_)),
        Node::Global(_) | Node::Local(_) => true,
        Node::Prim(
            Prim::Plus
            | Prim::Minus
            | Prim::Times
            | Prim::Divide
            | Prim::Negate
            | Prim::Abs
            | Prim::MaxPxcor
            | Prim::MinPxcor
            | Prim::MaxPycor
            | Prim::MinPycor
            | Prim::WorldWidth
            | Prim::WorldHeight,
            args,
        ) => args.iter().all(walk_number),
        _ => false,
    }
}
