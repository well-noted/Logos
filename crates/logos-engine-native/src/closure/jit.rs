//! Hot code compiled to machine code with Cranelift (the `jit` feature): procedures' bodies,
//! `ask` blocks, `with` conditions and the reporters of `of`, once they have run a few times
//! as closures.
//!
//! **What it compiles** ([`emit`]): `if`, `ifelse`, `repeat`, `while`, `stop` and `report`;
//! `let` and `set` of locals, globals and agent variables; arithmetic and comparisons on
//! numbers, `and`, `or` and `not`, true-or-false variables, and an own variable against a
//! string; calls of procedures, with their inputs worked out in place. Numbers are read where
//! the engine keeps them: an agent's own variables and a turtle's or a patch's built-in
//! numbers in their columns, locals in the machine's slots, globals in the world. Every other
//! statement, value or condition is called as the closure it already was.
//!
//! **How it is reached.** A body's closures carry its unit ([`Unit`]), and whatever runs the
//! closures runs the unit's code in their place once it is made. Three callers go straight
//! to the code, with no closure and no new environment for each call:
//!
//! - `ask` with an agentset hands the walk to the block's unit ([`Unit::ask`]), which calls
//!   the code for each member in the walk's order;
//! - `of` calls its reporter's code for each member and fills the list ([`Unit::of`]);
//! - a call of a procedure from machine code goes to the procedure's own code, with its
//!   inputs as numbers in registers, when the procedure is compiled with its locals in
//!   slots and the inputs are numbers ([`Unit::direct`]). The call site holds the address of the procedure's unit without
//!   holding the unit, and uses it only on a machine that runs the program the unit belongs
//!   to (`Machine::direct`, the number of that program's [`Store`]), which keeps the unit
//!   alive; any other machine, the profiler, and parallel mode's own machine make the call
//!   through the engine as before.
//!
//! **Results and errors are the closures'.** The machine code words no error. A read that
//! doesn't give a number in place is made again by the engine's own code for that read
//! ([`helpers`]), which gives the number or the error; a result that isn't a finite number,
//! or a division by zero, gets its error from the function the closures call. A comparison
//! whose sides have no effects is handed whole to its closure when a side isn't a number.
//! Nothing that has an effect runs twice.
//!
//! **When.** A body or a condition is compiled for a kind of agent (patch, turtle, link or
//! observer) once it has run [`warm_runs`] times for it, on a thread of its own; the closures
//! go on running until the code is ready ([`store`]). Each compiled model has a store of its
//! own, freed with the model. A panic in what machine code calls is carried back to Rust and
//! raised again there; loops in machine code see a halt each turn.
//!
//! **The setting.** Machine code is made for a model whose host asks for it
//! ([`crate::Model::set_jit`]). For one whose host doesn't say, `LOGOS_JIT` decides when it is
//! set (`0` is off, anything else on); when it isn't, machine code is on under Windows
//! and Linux, x86-64 and arm64, and off elsewhere ([`layout::ON_BY_DEFAULT`]). A model LevelSpace opens takes
//! its parent's. It can be made on x86-64 and arm64, with the engine's memory laid out as the
//! generator expects ([`layout`]). It is made from the closures, so such a model's code is
//! compiled to closures too, unless `LOGOS_NATIVE_CLOSURES=0` turns them off, and machine code
//! with them.
//! `LOGOS_JIT_WARM` sets the number of runs
//! before compiling, `LOGOS_JIT_SYNC` compiles on the thread running the model (for tests),
//! `LOGOS_JIT_CALLS` how many calls of closures a body may make for each part in machine code,
//! and `LOGOS_JIT_STATS` names a file that gets each function's size and compile time.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use super::*;
use crate::code::Block;
use crate::value::Agent;

mod emit;
mod helpers;
mod layout;
mod store;

pub(crate) use layout::{Col, Lay, vec_words};
pub(crate) use store::{Scope, Store, Want};
pub use store::{Stats, stats, wait_idle};

/// How often machine code has handed a step back to the engine in this process, each of
/// which gave the closures' own result: comparisons that went to their closures; reads made
/// again by the engine; numbers stored by the engine; calls into machine code declined
/// because an input wasn't a number; and calls that machine code can make directly that went
/// through the engine (while the procedure's code wasn't made yet, among other reasons).
pub fn fallbacks() -> [u64; 5] {
    helpers::fallbacks()
}

/// The host's halt flag where machine code reads it: the flag the machine was made with,
/// kept by the machine so it stays where it is, or one that is never set.
#[repr(C)]
pub(crate) struct HaltFlag {
    at: *const AtomicBool,
    keep: Option<Arc<AtomicBool>>,
}

// SAFETY: the pointer is to a flag that is shared between threads by design, and that the
// machine or the program keeps alive.
unsafe impl Send for HaltFlag {}
unsafe impl Sync for HaltFlag {}

impl HaltFlag {
    pub(crate) fn of(halt: Option<&Arc<AtomicBool>>) -> HaltFlag {
        static NEVER: AtomicBool = AtomicBool::new(false);
        let keep = halt.cloned();
        HaltFlag {
            at: keep.as_ref().map_or(&raw const NEVER, Arc::as_ptr),
            keep,
        }
    }
}

impl HaltFlag {
    /// Where the flag is.
    fn at(&self) -> *const AtomicBool {
        self.at
    }

    /// Whether the host has asked the running code to halt.
    #[inline(always)]
    fn set(&self) -> bool {
        // SAFETY: the flag is kept alive by `keep`, or is the one that is never set.
        unsafe { (*self.at).load(Ordering::Relaxed) }
    }
}

impl std::fmt::Debug for HaltFlag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HaltFlag({})", self.keep.is_some())
    }
}

/// Whether this process can make machine code: `Err` says why it can't.
pub fn available() -> std::result::Result<(), &'static str> {
    static CAN: OnceLock<std::result::Result<(), &'static str>> = OnceLock::new();
    *CAN.get_or_init(|| {
        if super::asked() == Some(false) {
            Err("the engine's closures are turned off (LOGOS_NATIVE_CLOSURES=0)")
        } else if !layout::SUPPORTED {
            Err("machine code is made on x86-64, and on arm64 under macOS, Linux and Windows, only")
        } else if layout::lay().is_none() {
            Err("the engine's memory is not laid out as the code generator expects")
        } else if store::target().is_none() {
            Err("the code generator doesn't know this processor")
        } else {
            Ok(())
        }
    })
}

/// Whether the code being compiled on this thread belongs to a model that is to have machine
/// code, and so becomes closures whether or not `LOGOS_NATIVE_CLOSURES` asks for them.
pub(super) fn for_this_model() -> bool {
    store::current().is_some()
}

/// Whether machine code is made for a model that doesn't say ([`crate::Model::set_jit`]):
/// as `LOGOS_JIT` says when it is set (`0` is off, anything else on), and otherwise on where
/// it has been checked ([`layout::ON_BY_DEFAULT`]); and only when this process can make it.
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let asked = match std::env::var_os("LOGOS_JIT") {
            Some(v) => v != "0",
            None => layout::ON_BY_DEFAULT,
        };
        asked && available().is_ok()
    })
}

fn flag(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| v != "0")
}

fn stats_wanted() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LOGOS_JIT_STATS").is_some())
}

/// Whether `LOGOS_JIT_PERF` is set: the machine code keeps frame pointers, and each
/// function is named in `/tmp/perf-PID.map`, where `perf` looks for code made at run time.
fn perf_wanted() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag("LOGOS_JIT_PERF"))
}

/// A line for `LOGOS_JIT_STATS`: added to the file it names.
fn note(line: &str) {
    use std::io::Write;
    if let Some(path) = std::env::var_os("LOGOS_JIT_STATS")
        && let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    {
        // The process's number first: the speed tool runs each model in a process of its own.
        let _ = writeln!(file, "{} {line}", std::process::id());
    }
}

/// How many times a body or a condition runs for a kind of agent as closures before it is
/// compiled for that kind: 32, or what `LOGOS_JIT_WARM` says.
fn warm_runs() -> u32 {
    static RUNS: OnceLock<u32> = OnceLock::new();
    *RUNS.get_or_init(|| {
        std::env::var("LOGOS_JIT_WARM")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(32)
    })
}

/// How many calls of closures a body may make for each part worked out in machine code and
/// still be compiled: 2, or what `LOGOS_JIT_CALLS` says (for measuring). With 3, a few library
/// models whose bodies are mostly such calls ran 5 to 10% slower as machine code (Scatter,
/// Tutorial 3, the GasLab pistons); with 2 none of the sample's did.
fn calls_for_each() -> usize {
    static CALLS: OnceLock<usize> = OnceLock::new();
    *CALLS.get_or_init(|| {
        std::env::var("LOGOS_JIT_CALLS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(2)
    })
}

/// The fewest parts worked out in machine code for a body to be compiled: 1, or what
/// `LOGOS_JIT_LEAST` says (for measuring).
fn least_native() -> usize {
    static LEAST: OnceLock<usize> = OnceLock::new();
    *LEAST.get_or_init(|| {
        std::env::var("LOGOS_JIT_LEAST")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1)
            .max(1)
    })
}

/// Whether a body or a condition with this many parts worked out in machine code and this
/// many calls of closures is compiled. One that is mostly calls of closures gains nothing as
/// machine code, and pays a call more for each.
fn worth(native: usize, calls: usize) -> bool {
    native >= least_native() && calls <= calls_for_each() * native + 1
}

/// Whether code is compiled on the thread that runs it, the moment it is warm.
fn sync() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag("LOGOS_JIT_SYNC"))
}

/// The kind of agent a function is compiled for. Its third input is a patch's number, or a
/// turtle's who number (the high half) and slot (the low half); a link or the observer reads
/// nothing in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Patch,
    Turtle,
    Link,
    Observer,
}

const KINDS: [Kind; 4] = [Kind::Patch, Kind::Turtle, Kind::Link, Kind::Observer];

impl Kind {
    #[inline(always)]
    fn of(agent: Agent) -> Kind {
        match agent {
            Agent::Patch(_) => Kind::Patch,
            Agent::Turtle(_) => Kind::Turtle,
            Agent::Link(_) => Kind::Link,
            Agent::Observer => Kind::Observer,
        }
    }
}

/// A compiled function: the machine, the environment, the agent ([`Kind`]), and where to
/// leave what ended it. A body returns how it ended (`helpers::NEXT` and the rest); a
/// condition 0 for false, 1 for true, 2 with an error left.
type Code = unsafe extern "C" fn(*mut u8, *const u8, u64, *mut helpers::Ret) -> u32;

/// What machine code points into: each in a box of its own, so it stays where it is.
#[derive(Default)]
pub(super) struct Parts(Vec<Box<dyn std::any::Any + Send + Sync>>);

impl Parts {
    /// Keeps `part` for the code's life: where it is.
    fn keep<T: Send + Sync + 'static>(&mut self, part: T) -> i64 {
        let part = Box::new(part);
        let at = std::ptr::from_ref::<T>(&part) as i64;
        self.0.push(part);
        at
    }
}

/// What a unit is compiled from.
enum Source {
    /// A procedure's body or an `ask` block, with its closures, and for a whole procedure
    /// what it is.
    Body {
        block: Block,
        closures: Arc<[Cmd]>,
        whole: Option<Whole>,
    },
    /// A `with` condition, with its closure.
    Cond { node: Node, closure: Cond },
    /// The reporter of an `of`: its closure is `of`'s to call.
    Reporter { node: Node },
}

/// In [`Unit::fast`]: no code yet, and none ever (nothing of it compiles for this kind of
/// agent, or it wasn't worth making); any other value is where the code is.
const COLD: usize = 0;
const NEVER: usize = 1;

/// Machine code for one kind of agent, once it is made; `None` when it wasn't worth making
/// or couldn't be.
struct Made {
    code: Code,
    /// Where machine code calls a procedure directly, or 0 ([`Unit::direct`]).
    direct: usize,
    /// Kept for the code, which points into it.
    _parts: Parts,
}

#[derive(Default)]
struct Lazy {
    made: OnceLock<Option<Made>>,
    runs: AtomicU32,
    asked: AtomicBool,
}

/// A body or a condition that may be compiled to machine code: what it is compiled from,
/// how its closures were compiled, and the code for each kind of agent.
pub(crate) struct Unit {
    store: Arc<Store>,
    source: Source,
    /// As the [`Ctx`] its closures were compiled with.
    slots: bool,
    own: u16,
    walk: bool,
    lazy: [Lazy; 4],
    /// For each kind of agent, where its code is, or [`COLD`] or [`NEVER`]: one read on the
    /// way to every call.
    fast: [AtomicUsize; 4],
    /// For each kind of agent, where machine code calls a procedure's code directly, with
    /// its inputs as numbers after the four every function takes, or 0: while it isn't
    /// made, and for anything but a procedure with its locals in slots. The call sites in
    /// other units' code read it by its address,
    /// without holding this unit, and only on a machine that runs this store's program
    /// (`Machine::direct`), which holds it.
    direct: [AtomicUsize; 4],
    /// Whether there is no code for any kind of agent and never will be: then the body runs
    /// its closures without a look at who runs it.
    idle: AtomicBool,
}

impl Unit {
    fn new(cx: &Ctx, store: Arc<Store>, source: Source, native: [bool; 4]) -> Arc<Unit> {
        Arc::new(Unit {
            store,
            source,
            slots: cx.slots,
            own: cx.own,
            walk: cx.walk.get(),
            lazy: Default::default(),
            fast: native.map(|native| AtomicUsize::new(if native { COLD } else { NEVER })),
            direct: Default::default(),
            idle: AtomicBool::new(false),
        })
    }

    /// The [`Ctx`] the unit's closures were compiled with.
    fn ctx(&self) -> Ctx {
        Ctx {
            slots: self.slots,
            own: self.own,
            failed: std::cell::Cell::new(false),
            walk: std::cell::Cell::new(self.walk),
        }
    }

    /// `ask`'s loop over a walk's members with the block's machine code: each member in the
    /// walk's order, with the walk's draws, handed straight to the code for its kind. What
    /// `Machine::run_body_as` does for each member is done here, once for the whole ask
    /// where it can be:
    ///
    /// - a turtle or link that died since the walk fetched it is passed over;
    /// - a halt is looked for before each member's turn;
    /// - each member runs in a context of its own (for `every`), and the whole ask as code
    ///   that can't take turns;
    /// - `stop` ends the member's turn, as the member's death does; `report` is the error
    ///   it is in an `ask`; any other error ends the ask;
    /// - a member the code can't take (none made yet for its kind, or none ever) runs the
    ///   block's closures.
    ///
    /// The members share one environment, whose agent is changed for each, and one place
    /// for what ends a turn.
    pub(super) fn ask(
        self: &Arc<Unit>,
        m: &mut Machine<'_>,
        walk: crate::world::Walk,
        body: &Body,
        env: &Env<'_>,
    ) -> Result<()> {
        let outer = m.io.context;
        m.exclusive += 1;
        let ran = self.members(m, walk, body, env);
        m.exclusive -= 1;
        m.io.context = outer;
        ran
    }

    fn members(
        self: &Arc<Unit>,
        m: &mut Machine<'_>,
        walk: crate::world::Walk,
        body: &Body,
        env: &Env<'_>,
    ) -> Result<()> {
        use crate::world::Walk;
        let mut inner = env.with_agent(env.agent);
        let mut out = helpers::Ret::new();
        match walk {
            Walk::Patches(mut order) => {
                while let Some(p) = m.world.next_patch(&mut order) {
                    let agent = Agent::Patch(p);
                    inner.agent = agent;
                    self.turn(m, agent, u64::from(p.0), &inner, &mut out, body, env)?;
                }
            }
            Walk::Turtles(mut order, packs) => {
                while let Some(w) = m.world.next_turtle(&mut order, packs) {
                    // The walk fetched it before the member before it ran, which may have
                    // killed it.
                    let Some(slot) = m.world.slot_of(w) else {
                        continue;
                    };
                    let agent = Agent::Turtle(w);
                    inner.agent = agent;
                    let input = u64::from(w.0) << 32 | slot as u64;
                    self.turn(m, agent, input, &inner, &mut out, body, env)?;
                }
            }
            Walk::Links(mut order) => {
                while let Some(k) = m.world.next_link(&mut order) {
                    let agent = Agent::Link(k);
                    // Its key and slot, by address, for its variables read in place; 0 for a
                    // link whose breed changed, read through the engine.
                    let at = m.world.link_slot_of(k).map(|slot| helpers::LinkInput {
                        key: k,
                        slot: slot as u32,
                    });
                    if at.is_none() && !m.world.agent_alive(agent) {
                        continue;
                    }
                    inner.agent = agent;
                    let input = at.as_ref().map_or(0, |at| std::ptr::from_ref(at) as u64);
                    self.turn(m, agent, input, &inner, &mut out, body, env)?;
                }
            }
        }
        Ok(())
    }

    /// One member's turn in [`Unit::ask`]: `agent` is alive, `inner.agent` is `agent`, and
    /// `input` is what the code is called with for it ([`agent_input`]).
    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn turn(
        self: &Arc<Unit>,
        m: &mut Machine<'_>,
        agent: Agent,
        input: u64,
        inner: &Env<'_>,
        out: &mut helpers::Ret,
        body: &Body,
        env: &Env<'_>,
    ) -> Result<()> {
        m.frame_turn();
        let Some(code) = self.code(Kind::of(agent), m) else {
            return m.run_closures_as(agent, body, env);
        };
        if m.halt.set() {
            return Err(Error::Halted);
        }
        debug_assert!(
            layout::lay().is_some_and(|lay| m.world.laid_out_as(lay)),
            "the world is not where the generator's offsets say"
        );
        m.io.next_context += 1;
        m.io.context = m.io.next_context;
        // SAFETY: as in `Unit::run`.
        let status = unsafe {
            code(
                std::ptr::from_mut(m).cast(),
                std::ptr::from_ref(inner).cast(),
                input,
                out,
            )
        };
        if status == helpers::NEXT || status == helpers::STOP {
            debug_assert!(out.is_clear());
            return Ok(());
        }
        Unit::turn_ended(m, status, agent, out, body, env)
    }

    /// The end of a turn whose code returned other than `NEXT` or `STOP`.
    #[cold]
    #[inline(never)]
    fn turn_ended(
        m: &mut Machine<'_>,
        status: u32,
        agent: Agent,
        out: &mut helpers::Ret,
        body: &Body,
        env: &Env<'_>,
    ) -> Result<()> {
        if status == helpers::DECLINED {
            helpers::fell(helpers::Fell::Declined);
            return m.run_closures_as(agent, body, env);
        }
        // As `Machine::run_body_as`: a `stop` in `run` text ends this member's turn only,
        // even when it came up through a procedure the block called (`ask turtles [ u ]`
        // with `run "stop"` in `u`).
        match out.finish(status) {
            Ok(Flow::Next | Flow::Stop) | Err(Error::Died | Error::StopRun) => Ok(()),
            Ok(Flow::Report(_)) => Err(crate::eval::report_outside()),
            Err(e) => Err(e),
        }
    }

    /// `of`'s walk with the reporter's machine code: the value of each member, in the
    /// walk's order with the walk's draws, as a list. `what` is the reporter's closure, for
    /// a member the code can't take.
    pub(super) fn of(
        self: &Arc<Unit>,
        m: &mut Machine<'_>,
        walk: crate::world::Walk,
        what: &Val,
        env: &Env<'_>,
    ) -> Result<Value> {
        let mut values = Vec::with_capacity(walk.len());
        let mut inner = env.with_agent(env.agent);
        let mut out = helpers::Ret::new();
        crate::world::walk_each!(m.world, walk, |agent| {
            inner.agent = agent;
            values.push(self.value(m, agent, &inner, &mut out, what)?);
        });
        Ok(Value::list(values))
    }

    /// [`Unit::of`]'s walk for `sum`: the members' numbers added from 0 as each reports
    /// it, in the walk's order, other values passed over.
    pub(super) fn sum(
        self: &Arc<Unit>,
        m: &mut Machine<'_>,
        walk: crate::world::Walk,
        what: &Val,
        env: &Env<'_>,
    ) -> Result<f64> {
        let mut sum = 0.0;
        let mut inner = env.with_agent(env.agent);
        let mut out = helpers::Ret::new();
        crate::world::walk_each!(m.world, walk, |agent| {
            inner.agent = agent;
            if let Value::Number(x) = self.value(m, agent, &inner, &mut out, what)? {
                sum += x;
            }
        });
        Ok(sum)
    }

    /// `of` one agent with the reporter's machine code: `inner` is the agent's own
    /// environment.
    pub(super) fn of_one(
        self: &Arc<Unit>,
        m: &mut Machine<'_>,
        agent: Agent,
        what: &Val,
        inner: &Env<'_>,
    ) -> Result<Value> {
        self.value(m, agent, inner, &mut helpers::Ret::new(), what)
    }

    /// The reporter's value for `agent`, which is `inner.agent`: by its machine code when
    /// there is some for the agent's kind and the agent is where the code reads it, by its
    /// closure otherwise.
    #[inline(always)]
    fn value(
        self: &Arc<Unit>,
        m: &mut Machine<'_>,
        agent: Agent,
        inner: &Env<'_>,
        out: &mut helpers::Ret,
        what: &Val,
    ) -> Result<Value> {
        let Some(code) = self.code(Kind::of(agent), m) else {
            return what(m, inner);
        };
        let mut held = helpers::LinkInput::NONE;
        let Some(input) = agent_input(m, agent, &mut held) else {
            return what(m, inner);
        };
        // SAFETY: as in `Unit::run`.
        let status = unsafe {
            code(
                std::ptr::from_mut(m).cast(),
                std::ptr::from_ref(inner).cast(),
                input,
                out,
            )
        };
        if status == helpers::REPORT_NUMBER {
            return Ok(Value::Number(out.number()));
        }
        // True or false with no branch on which, which varies from agent to agent.
        if status == helpers::REPORT_TRUE || status == helpers::REPORT_FALSE {
            return Ok(Value::Boolean(status == helpers::REPORT_TRUE));
        }
        if status == helpers::DECLINED {
            helpers::fell(helpers::Fell::Declined);
            return what(m, inner);
        }
        match out.finish(status)? {
            Flow::Report(v) => Ok(v),
            _ => unreachable!("a reporter's code reports or fails"),
        }
    }

    /// Where the direct entry of this unit's code for a kind of agent will be, for a call
    /// site with `inputs` inputs in another unit's code: `None` when it will have none (it
    /// isn't a procedure with its locals in slots, or it has no code for the kind).
    pub(super) fn direct_cell(&self, kind: Kind, inputs: usize) -> Option<i64> {
        let Source::Body {
            whole: Some(whole), ..
        } = &self.source
        else {
            return None;
        };
        if !self.slots
            || self.own != 0
            || whole.inputs != inputs
            || self.fast[kind as usize].load(Ordering::Relaxed) == NEVER
        {
            return None;
        }
        Some(std::ptr::from_ref(&self.direct[kind as usize]) as i64)
    }

    /// Runs a body as machine code for the agent's kind, when there is some: `None` when
    /// the closures are to run instead (no code yet or ever, a turtle that has died, or a
    /// call whose inputs aren't the numbers the code was compiled for).
    ///
    /// `agent` is the agent running it, `env.agent`, read from where the caller has it: an
    /// `ask` copies each agent into a new environment just before its turn, and reading it
    /// back from that copy at once waits for the copy to finish, some three nanoseconds a
    /// turn.
    #[inline(always)]
    pub(super) fn run(
        self: &Arc<Unit>,
        m: &mut Machine<'_>,
        env: &Env<'_>,
        agent: &Agent,
    ) -> Option<Exec> {
        let code = self.code(Kind::of(*agent), m)?;
        let mut held = helpers::LinkInput::NONE;
        let agent = agent_input(m, *agent, &mut held)?;
        // In a debug build, every run checks that the world is still where the offsets say.
        debug_assert!(
            layout::lay().is_some_and(|lay| m.world.laid_out_as(lay)),
            "the world is not where the generator's offsets say"
        );
        let mut out = helpers::Ret::new();
        // SAFETY: the code was compiled for these inputs, and what it points into is held
        // by this unit.
        let status = unsafe {
            code(
                std::ptr::from_mut(m).cast(),
                std::ptr::from_ref(env).cast(),
                agent,
                &mut out,
            )
        };
        if status == helpers::NEXT {
            return Some(Ok(Flow::Next));
        }
        if status == helpers::DECLINED {
            helpers::fell(helpers::Fell::Declined);
            return None;
        }
        Some(out.finish(status))
    }

    /// The code for a kind of agent, when it is made. Each call before then counts as a run;
    /// at [`warm_runs`] the code is asked for.
    #[inline(always)]
    fn code(self: &Arc<Unit>, kind: Kind, m: &Machine<'_>) -> Option<Code> {
        // Acquired, so what the code points into, written before its address was, is
        // read after it: on x86-64 that is how every load behaves; arm64 must be told.
        match self.fast[kind as usize].load(Ordering::Acquire) {
            COLD => self.warm(kind, m),
            NEVER => None,
            // SAFETY: the address of code made with this signature, which lives as long as
            // the store, which this unit holds.
            at => Some(unsafe { std::mem::transmute::<usize, Code>(at) }),
        }
    }

    #[inline(never)]
    fn warm(self: &Arc<Unit>, kind: Kind, m: &Machine<'_>) -> Option<Code> {
        let lazy = &self.lazy[kind as usize];
        if lazy.runs.fetch_add(1, Ordering::Relaxed) < warm_runs()
            || lazy.asked.swap(true, Ordering::Relaxed)
        {
            return None;
        }
        // No code is made unless this machine's memory is where the offsets say.
        if !layout::holds(m) {
            let _ = lazy.made.set(None);
            self.fast[kind as usize].store(NEVER, Ordering::Relaxed);
            self.rest();
            return None;
        }
        if sync() {
            self.compile(kind);
        } else {
            store::submit(self.clone(), kind);
        }
        lazy.made
            .get()
            .and_then(|made| made.as_ref().map(|made| made.code))
    }

    /// Makes the code for a kind of agent. A panic while making it leaves the unit to its
    /// closures.
    fn compile(&self, kind: Kind) {
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.build(kind)))
            .unwrap_or_else(|_| {
                note("jit: the code generator panicked; the closures stay");
                // The answers are right all the same, so only this fails a test.
                #[cfg(debug_assertions)]
                std::process::abort();
                #[cfg(not(debug_assertions))]
                None
            });
        let at = made.as_ref().map_or(NEVER, |made| made.code as usize);
        let direct = made.as_ref().map_or(0, |made| made.direct);
        let _ = self.lazy[kind as usize].made.set(made);
        // Only once the code and what it points into are kept.
        self.direct[kind as usize].store(direct, Ordering::Release);
        self.fast[kind as usize].store(at, Ordering::Release);
        self.rest();
    }

    /// Notes when no kind of agent has code or is still waiting for some.
    fn rest(&self) {
        if self
            .fast
            .iter()
            .all(|at| at.load(Ordering::Relaxed) == NEVER)
        {
            self.idle.store(true, Ordering::Relaxed);
        }
    }

    /// Whether the unit has no code and never will ([`Unit::idle`]).
    #[inline(always)]
    pub(super) fn idle(&self) -> bool {
        self.idle.load(Ordering::Relaxed)
    }

    fn build(&self, kind: Kind) -> Option<Made> {
        let cx = self.ctx();
        // Closures made for the code's fallbacks belong to this model's store.
        let _scope = Scope::enter(Some(self.store.clone()));
        let store = &*self.store;
        let (what, built) = match &self.source {
            Source::Body {
                block,
                closures,
                whole,
            } => (
                "body",
                emit::body(&cx, kind, store, block, closures, *whole)?,
            ),
            Source::Cond { node, .. } => ("condition", emit::condition(&cx, kind, store, node)?),
            Source::Reporter { node } => ("reporter", emit::reporter(&cx, kind, store, node)?),
        };
        let name = |what: &str| format!("{what}_{kind:?}").to_lowercase();
        let what = name(what);
        if !worth(built.native, built.calls) {
            if stats_wanted() {
                note(&format!(
                    "jit: {what} left as closures: {} native parts, {} calls",
                    built.native, built.calls
                ));
            }
            self.store.left();
            return None;
        }
        let at = self
            .store
            .define(built.func, &what, built.native, built.calls)?;
        // A procedure with its locals in slots has two ways in. Rust calls it with its
        // inputs in the slots: the function itself, or, when its inputs are the function's
        // own, one that reads them from there. Machine code calls it with its inputs as
        // numbers: the function itself when it runs without a frame and isn't a reporter,
        // or one that makes the frame (and writes the inputs there for a function that reads
        // them there) and counts a reporter as code that can't take turns.
        let (code, direct) = match (&built.inputs, &self.source) {
            (
                Some(inputs),
                Source::Body {
                    whole: Some(whole), ..
                },
            ) => {
                let code = if inputs.is_empty() {
                    at
                } else {
                    let entry = emit::slot_entry(at, inputs)?;
                    self.store.define(entry, &name("from_slots"), 0, 0)?
                };
                let direct = if built.frameless && !whole.reporter {
                    at
                } else {
                    let how = if built.frameless {
                        emit::Entry::Frameless
                    } else {
                        emit::Entry::Framed
                    };
                    emit::direct_entry(at, inputs.len(), *whole, how)
                        .and_then(|entry| self.store.define(entry, &name("direct"), 0, 0))
                        .unwrap_or(0)
                };
                (code, direct)
            }
            (
                None,
                Source::Body {
                    whole: Some(whole), ..
                },
            ) if self.slots && self.own == 0 => {
                let direct = emit::direct_entry(at, whole.inputs, *whole, emit::Entry::InSlots)
                    .and_then(|entry| self.store.define(entry, &name("direct"), 0, 0))
                    .unwrap_or(0);
                (at, direct)
            }
            _ => (at, 0),
        };
        if direct != 0 {
            store::made_direct();
        }
        if matches!(self.source, Source::Reporter { .. }) {
            store::made_reporter();
        }
        Some(Made {
            // SAFETY: the code was compiled with this signature, and lives as long as the
            // store, which this unit holds.
            code: unsafe { std::mem::transmute::<usize, Code>(code) },
            direct,
            _parts: built.parts,
        })
    }
}

/// What a compiled function is called with for this agent, or `None` for a turtle that has
/// no slot (it died), which runs the closures. A link's is `held`'s address with its key and
/// slot written there, which must outlive the call, or 0 when it has none of its own (it
/// died, or its breed changed).
#[inline(always)]
fn agent_input(m: &Machine<'_>, agent: Agent, held: &mut helpers::LinkInput) -> Option<u64> {
    match agent {
        Agent::Patch(p) => Some(u64::from(p.0)),
        Agent::Turtle(w) => m
            .world
            .slot_of(w)
            .map(|slot| u64::from(w.0) << 32 | slot as u64),
        Agent::Link(k) => Some(match m.world.link_slot_of(k) {
            Some(slot) => {
                *held = helpers::LinkInput {
                    key: k,
                    slot: slot as u32,
                };
                std::ptr::from_ref(held) as u64
            }
            None => 0,
        }),
        Agent::Observer => Some(0),
    }
}

/// The kinds of agent for which any of a block's statements compile.
fn native_kinds(cx: &Ctx, block: &[Stmt]) -> [bool; 4] {
    KINDS.map(|kind| block.iter().any(|st| emit::native_stmt(cx, kind, st)))
}

/// An `ask` block with the machine code that runs in its closures' place once the block has
/// run a few times, when any of its statements compile; `None` when none does, or machine
/// code is off.
pub(super) fn ask(cx: &Ctx, block: &Block) -> Option<Body> {
    let store = store::current()?;
    let native = native_kinds(cx, block);
    if native == [false; 4] {
        return None;
    }
    let key = (block.as_ptr() as usize, cx.slots, cx.own);
    let unit = store.clone().block(key, || {
        let source = Source::Body {
            block: block.clone(),
            closures: body_in(cx, block).stmts,
            whole: None,
        };
        Unit::new(cx, store, source, native)
    });
    let Source::Body { closures, .. } = &unit.source else {
        unreachable!("a body's unit")
    };
    Some(Body {
        stmts: closures.clone(),
        unit: Some(unit),
    })
}

/// A procedure's body, compiled to `closures`, with the machine code that runs in their place
/// once the procedure has run a few times; the closures as they are when nothing in it
/// compiles, or machine code is off.
pub(super) fn procedure(cx: &Ctx, block: &Block, closures: Body, whole: Whole) -> Body {
    let Some(store) = store::current() else {
        return closures;
    };
    let native = native_kinds(cx, block);
    if native == [false; 4] {
        return closures;
    }
    let source = Source::Body {
        block: block.clone(),
        closures: closures.stmts.clone(),
        whole: Some(whole),
    };
    Body {
        stmts: closures.stmts,
        unit: Some(Unit::new(cx, store, source, native)),
    }
}

/// The reporter of an `of` as machine code once it has run a few times, when any of it
/// compiles: `of` calls it for each member ([`Unit::of`]), and the reporter's closure for a
/// member it can't take. `None` when nothing of it compiles, or machine code is off.
pub(super) fn reporter(cx: &Ctx, node: &Node) -> Option<Arc<Unit>> {
    let store = store::current()?;
    let native = KINDS.map(|kind| emit::native_value(cx, kind, node));
    if native == [false; 4] {
        return None;
    }
    let source = Source::Reporter { node: node.clone() };
    Some(Unit::new(cx, store, source, native))
}

/// A `with` condition as machine code once it has run a few times, when any of it compiles.
pub(super) fn condition(cx: &Ctx, node: &Node) -> Option<Cond> {
    let store = store::current()?;
    // Only where it will be compiled: a condition's closure is all there is to fall back
    // to, so one that stays closures would pay for the unit at every member.
    // And only with two parts or more: a lone comparison or true-or-false variable costs
    // less as its closure than the call into machine code does (measured: `with` over
    // patches 1.06 with one-part conditions compiled, 1.00 without).
    let native = KINDS.map(|kind| {
        let (native, calls) = emit::cond_parts(cx, kind, node);
        native >= 2 && worth(native, calls)
    });
    if native == [false; 4] {
        return None;
    }
    let source = Source::Cond {
        node: node.clone(),
        closure: cond(cx, node, Prim::With),
    };
    let unit = Unit::new(cx, store, source, native);
    Some(Box::new(move |m, env| {
        let mut held = helpers::LinkInput::NONE;
        let (Some(code), Some(agent)) = (
            unit.code(Kind::of(env.agent), m),
            agent_input(m, env.agent, &mut held),
        ) else {
            let Source::Cond { closure, .. } = &unit.source else {
                unreachable!("a condition's unit")
            };
            return closure(m, env);
        };
        let mut out = helpers::Ret::new();
        // SAFETY: as in `body_of`.
        let status = unsafe {
            code(
                std::ptr::from_mut(m).cast(),
                std::ptr::from_ref(env).cast(),
                agent,
                &mut out,
            )
        };
        out.finish_cond(status)
    }))
}
