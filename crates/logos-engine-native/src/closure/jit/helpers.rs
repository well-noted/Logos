//! What machine code calls in the engine: closures for the parts it doesn't compile, the
//! slow path of each read and store, the errors of arithmetic, procedure calls, and what a
//! procedure called directly needs around it (its frame, and what its ending means to the
//! caller).
//!
//! Each is the engine's own code for that step, so its result and its error are the
//! closures'. A panic in one can't pass through machine code, which has no unwinding
//! information: it is caught here, kept in [`Ret`], and raised again by the Rust code that
//! called the machine code ([`Ret::finish`]).

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::super::*;
use crate::value::Agent;

/// Why machine code handed a step back to the engine: counted, so a run can say how often
/// it did ([`fallbacks`]). Every one is off the fast path, where a count costs nothing that
/// shows.
#[derive(Debug, Clone, Copy)]
pub(super) enum Fell {
    /// A comparison went to its closure: a side wasn't a number where it is kept, or the
    /// arithmetic on it couldn't be finished in place.
    Compared = 0,
    /// A read was made again by the engine: no number where the code looked.
    Read = 1,
    /// A number was stored by the engine: the place didn't hold a number, or its column is
    /// shared or holds other values.
    Stored = 2,
    /// A call into machine code was declined before anything ran: an input kept in a
    /// register wasn't a number.
    Declined = 3,
    /// A call that machine code can make directly went through the engine: the procedure's
    /// code wasn't made yet, an input wasn't a number, or the machine makes its calls
    /// through the engine.
    Called = 4,
}

static FELL: [std::sync::atomic::AtomicU64; 5] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 5];

/// Counts a step handed back to the engine.
#[inline]
pub(super) fn fell(why: Fell) {
    FELL[why as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// [`fell`], for machine code: `why` is a [`Fell`] as a number.
pub(super) extern "C" fn h_fell(why: u64) -> u32 {
    if let Some(count) = FELL.get(why as usize) {
        count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    0
}

/// How often machine code has handed a step back to the engine in this process, by why
/// ([`Fell`], in its order).
pub(super) fn fallbacks() -> [u64; 5] {
    std::array::from_fn(|i| FELL[i].load(std::sync::atomic::Ordering::Relaxed))
}

/// How a compiled body ended, as it returns it.
pub(super) const NEXT: u32 = 0;
/// See [`Ret::ended`].
pub(super) const ENDED: u32 = 1;
pub(super) const STOP: u32 = 2;
/// With the number in [`Ret::num`].
pub(super) const REPORT_NUMBER: u32 = 3;
pub(super) const REPORT_FALSE: u32 = 4;
pub(super) const REPORT_TRUE: u32 = 5;
/// Nothing ran: the call's inputs aren't the numbers the code was compiled for, and the
/// closures run it.
pub(super) const DECLINED: u32 = 6;

/// What a compiled function leaves for the Rust code that called it. Machine code writes
/// only `num`, which is first. It is two words and nothing in it is dropped, so making one and
/// reading it back cost a call of machine code next to nothing. (Holding what ended the function
/// in place, as four words read back whole after two shorter writes, stalled every call on the
/// processor.)
#[repr(C)]
pub(super) struct Ret {
    /// The number a body reports.
    num: f64,
    /// What ended the function when it didn't run to its end or report in place: an error,
    /// `stop` or `report` from a statement it called, or a panic. Null until something does;
    /// a box otherwise, which [`Ret::left`] takes.
    ended: *mut Ended,
}

enum Ended {
    Flow(Exec),
    Panic(Box<dyn Any + Send>),
}

impl Ret {
    #[inline(always)]
    pub(super) fn new() -> Ret {
        Ret {
            num: 0.0,
            ended: std::ptr::null_mut(),
        }
    }

    /// What a body's function returned, as the closures give it.
    #[inline(always)]
    pub(super) fn finish(&mut self, status: u32) -> Exec {
        match status {
            NEXT => Ok(Flow::Next),
            STOP => Ok(Flow::Stop),
            REPORT_NUMBER => Ok(Flow::Report(Value::Number(self.num))),
            REPORT_FALSE => Ok(Flow::Report(Value::Boolean(false))),
            REPORT_TRUE => Ok(Flow::Report(Value::Boolean(true))),
            _ => self.left(),
        }
    }

    /// What a condition's function returned: 0 false, 1 true, otherwise its error.
    #[inline(always)]
    pub(super) fn finish_cond(&mut self, status: u32) -> Result<bool> {
        match status {
            0 => Ok(false),
            1 => Ok(true),
            _ => match self.left() {
                Err(e) => Err(e),
                Ok(_) => unreachable!("a condition's code leaves an error when it fails"),
            },
        }
    }

    /// The number a function left when it returned [`REPORT_NUMBER`].
    #[inline(always)]
    pub(super) fn number(&self) -> f64 {
        self.num
    }

    /// Whether nothing is kept, as after every function that returned other than [`ENDED`].
    pub(super) fn is_clear(&self) -> bool {
        self.ended.is_null()
    }

    /// Takes what ended the function, which returned [`ENDED`].
    fn take(&mut self) -> Ended {
        let ended = std::mem::replace(&mut self.ended, std::ptr::null_mut());
        assert!(!ended.is_null(), "left by what ended the code");
        // SAFETY: a box `set` made, taken once.
        *unsafe { Box::from_raw(ended) }
    }

    /// Keeps what ended the function, in place of anything kept before.
    fn set(&mut self, ended: Ended) {
        let before = std::mem::replace(&mut self.ended, Box::into_raw(Box::new(ended)));
        if !before.is_null() {
            // SAFETY: a box this made, taken once.
            drop(unsafe { Box::from_raw(before) });
        }
    }

    #[cold]
    #[inline(never)]
    fn left(&mut self) -> Exec {
        match self.take() {
            Ended::Flow(flow) => flow,
            Ended::Panic(payload) => std::panic::resume_unwind(payload),
        }
    }
}

/// # Safety
/// `m` and `env` are the machine and environment the compiled function was called with.
unsafe fn given<'m, 'a, 'e, 'f>(m: *mut u8, env: *const u8) -> (&'m mut Machine<'a>, &'e Env<'f>) {
    // SAFETY: as the caller says.
    unsafe { (&mut *m.cast::<Machine<'a>>(), &*env.cast::<Env<'f>>()) }
}

/// Runs `run`, which says how the helper returns; a panic in it is kept in `out` and the
/// helper returns `failed`.
///
/// # Safety
/// `out` is the compiled function's [`Ret`].
#[inline(always)]
unsafe fn guarded(out: *mut Ret, failed: u32, run: impl FnOnce() -> u32) -> u32 {
    match catch_unwind(AssertUnwindSafe(run)) {
        Ok(status) => status,
        Err(payload) => {
            // SAFETY: as the caller says.
            unsafe { (*out).set(Ended::Panic(payload)) };
            failed
        }
    }
}

/// # Safety
/// `out` is the compiled function's [`Ret`].
unsafe fn end(out: *mut Ret, flow: Exec) {
    // SAFETY: as the caller says.
    unsafe { (*out).set(Ended::Flow(flow)) };
}

/// A statement as its closure: 0 to go on, 1 with what ended the body in `out`.
pub(super) unsafe extern "C" fn h_cmd(
    m: *mut u8,
    env: *const u8,
    c: *const Cmd,
    out: *mut Ret,
) -> u32 {
    // SAFETY: called by compiled code with its own inputs and a closure its parts hold.
    unsafe {
        guarded(out, 1, || {
            let (m, env) = given(m, env);
            match (*c)(m, env) {
                Ok(Flow::Next) => 0,
                other => {
                    end(out, other);
                    1
                }
            }
        })
    }
}

/// A condition as its closure: 0 false, 1 true, 2 with its error in `out`.
pub(super) unsafe extern "C" fn h_cond(
    m: *mut u8,
    env: *const u8,
    c: *const Cond,
    out: *mut Ret,
) -> u32 {
    // SAFETY: as `h_cmd`.
    unsafe {
        guarded(out, 2, || {
            let (m, env) = given(m, env);
            match (*c)(m, env) {
                Ok(b) => u32::from(b),
                Err(e) => {
                    end(out, Err(e));
                    2
                }
            }
        })
    }
}

/// A value as its closure, written to `value`: 1, or 0 with its error in `out`.
pub(super) unsafe extern "C" fn h_val(
    m: *mut u8,
    env: *const u8,
    c: *const Val,
    value: *mut Value,
    out: *mut Ret,
) -> u32 {
    // SAFETY: as `h_cmd`; `value` is room for a value that holds none.
    unsafe {
        guarded(out, 0, || {
            let (m, env) = given(m, env);
            match (*c)(m, env) {
                Ok(v) => {
                    value.write(v);
                    1
                }
                Err(e) => {
                    end(out, Err(e));
                    0
                }
            }
        })
    }
}

/// A number as its closure, written to `x`: 1, or 0 with its error in `out`.
pub(super) unsafe extern "C" fn h_num(
    m: *mut u8,
    env: *const u8,
    c: *const Num,
    x: *mut f64,
    out: *mut Ret,
) -> u32 {
    // SAFETY: as `h_cmd`.
    unsafe {
        guarded(out, 0, || {
            let (m, env) = given(m, env);
            match (*c)(m, env) {
                Ok(v) => {
                    *x = v;
                    1
                }
                Err(e) => {
                    end(out, Err(e));
                    0
                }
            }
        })
    }
}

/// Something read where it is: an agent variable, a local in the slots or in a frame, or a
/// global.
#[derive(Clone, Copy)]
pub(super) enum Leaf {
    Var(AgentVar),
    Slot(usize),
    Frame(Slot),
    Global(usize),
}

impl Leaf {
    /// As `Operand::number` reads it.
    #[inline]
    fn number(self, m: &Machine<'_>, env: &Env<'_>) -> Option<f64> {
        match self {
            Leaf::Var(var) => m.number_var(var, env.agent),
            Leaf::Slot(i) => m.slots[m.base + i].as_number(),
            Leaf::Global(i) => m.world.global(i).as_number(),
            Leaf::Frame(_) => None,
        }
    }

    /// As `Operand::get` reads it.
    #[inline]
    fn get(self, m: &Machine<'_>, env: &Env<'_>) -> Result<Value> {
        match self {
            Leaf::Var(var) => m.get_var(var, env.agent),
            Leaf::Slot(i) => Ok(m.slots[m.base + i].clone()),
            Leaf::Frame(slot) => Ok(m.local(slot, *env)),
            Leaf::Global(i) => Ok(m.world.global(i).clone()),
        }
    }
}

/// A leaf read as a number for a primitive, as `NumOperand::get` reads it: 1 with the number
/// in `x`, or 0 with the read's error, or the primitive's type error, in `out`.
pub(super) unsafe extern "C" fn h_leaf_num(
    m: *mut u8,
    env: *const u8,
    site: *const (Leaf, Prim),
    x: *mut f64,
    out: *mut Ret,
) -> u32 {
    // SAFETY: as `h_cmd`.
    unsafe {
        guarded(out, 0, || {
            let (m, env) = given(m, env);
            let (leaf, consumer) = *site;
            let read = match leaf.number(m, env) {
                Some(v) => Ok(v),
                None => leaf.get(m, env).and_then(|v| m.number_of(consumer, &v)),
            };
            match read {
                Ok(v) => {
                    *x = v;
                    1
                }
                Err(e) => {
                    end(out, Err(e));
                    0
                }
            }
        })
    }
}

/// A leaf's number when it is one and reading it needs nothing more: 1 with the number in
/// `x`, or 0.
pub(super) unsafe extern "C" fn h_leaf_try(
    m: *mut u8,
    env: *const u8,
    site: *const (Leaf, Prim),
    x: *mut f64,
    out: *mut Ret,
) -> u32 {
    // SAFETY: as `h_cmd`.
    unsafe {
        guarded(out, 0, || {
            let (m, env) = given(m, env);
            let found = match (*site).0 {
                Leaf::Frame(slot) => m.local(slot, *env).as_number(),
                leaf => leaf.number(m, env),
            };
            match found {
                Some(v) => {
                    *x = v;
                    1
                }
                None => 0,
            }
        })
    }
}

/// A leaf's value, written to `value`: 1, or 0 with the read's error in `out`.
pub(super) unsafe extern "C" fn h_leaf_val(
    m: *mut u8,
    env: *const u8,
    site: *const (Leaf, Prim),
    value: *mut Value,
    out: *mut Ret,
) -> u32 {
    // SAFETY: as `h_val`.
    unsafe {
        guarded(out, 0, || {
            let (m, env) = given(m, env);
            match (*site).0.get(m, env) {
                Ok(v) => {
                    value.write(v);
                    1
                }
                Err(e) => {
                    end(out, Err(e));
                    0
                }
            }
        })
    }
}

/// The type error of a primitive given `value`, which isn't a number, in `out`; the value is
/// dropped.
pub(super) unsafe extern "C" fn h_not_number(
    m: *mut u8,
    env: *const u8,
    consumer: *const Prim,
    value: *mut Value,
    out: *mut Ret,
) -> u32 {
    // SAFETY: as `h_cmd`; `value` holds a value, taken here.
    unsafe {
        guarded(out, 0, || {
            let (m, _) = given(m, env);
            let v = value.read();
            let failed = match m.number_of(*consumer, &v) {
                Err(e) => Err(e),
                Ok(_) => unreachable!("called for a value that isn't a number"),
            };
            end(out, failed);
            0
        })
    }
}

/// A condition's value that isn't true or false, as the closures' conditions read one
/// (`Machine::bool_cond`): 1 or 2 for false or true, or 0 with the error in `out`; the value
/// is dropped.
pub(super) unsafe extern "C" fn h_not_truth(
    m: *mut u8,
    env: *const u8,
    consumer: *const Prim,
    value: *mut Value,
    out: *mut Ret,
) -> u32 {
    // SAFETY: as `h_cmd`; `value` holds a value, taken here.
    unsafe {
        guarded(out, 0, || {
            let (m, env) = given(m, env);
            let v = value.read();
            match m.bool_cond(*consumer, &v, env.agent) {
                Ok(b) => 1 + u32::from(b),
                Err(e) => {
                    end(out, Err(e));
                    0
                }
            }
        })
    }
}

/// The error of a result that isn't a finite number, as `checked` gives it, in `out`.
pub(super) unsafe extern "C" fn h_checked(x: f64, out: *mut Ret) -> u32 {
    // SAFETY: `out` is the compiled function's.
    unsafe {
        guarded(out, 0, || {
            let failed = match checked(x) {
                Err(e) => Err(e),
                Ok(_) => unreachable!("called for a result that isn't finite"),
            };
            end(out, failed);
            0
        })
    }
}

/// What ends a compiled function without a value of its own.
#[derive(Clone, Copy)]
pub(super) enum Fault {
    DivisionByZero,
    Halted,
}

/// A fault's error in `out`.
pub(super) unsafe extern "C" fn h_fault(fault: u64, out: *mut Ret) -> u32 {
    // SAFETY: `out` is the compiled function's.
    unsafe {
        guarded(out, 0, || {
            let e = if fault == Fault::Halted as u64 {
                Error::Halted
            } else {
                Error::runtime("Division by zero.")
            };
            end(out, Err(e));
            0
        })
    }
}

/// The error of the square root of a negative number, as the closures word it, in `out`.
pub(super) unsafe extern "C" fn h_sqrt_negative(x: f64, out: *mut Ret) -> u32 {
    // SAFETY: `out` is the compiled function's.
    unsafe {
        guarded(out, 0, || {
            end(
                out,
                Err(Error::runtime(format!(
                    "The square root of {} is an imaginary number.",
                    crate::prims::math::message_number(x)
                ))),
            );
            0
        })
    }
}

/// `sin` and `cos` of degrees, as the closures work them out.
pub(super) extern "C" fn h_sin(x: f64) -> f64 {
    crate::memo::sin_degrees(x)
}

pub(super) extern "C" fn h_cos(x: f64) -> f64 {
    crate::memo::cos_degrees(x)
}

/// `scale-color`, as the closures work it out (its result isn't checked, as in the tree).
pub(super) extern "C" fn h_scale_color(color: f64, n: f64, range1: f64, range2: f64) -> f64 {
    crate::prims::math::scale_color(color, n, range1, range2)
}

/// What a number primitive with an error of its own gives: the number, or, with the error
/// kept in `out` (when there is one), NaN, which no number primitive gives otherwise.
///
/// # Safety
/// `out` is null or the compiled function's [`Ret`].
unsafe fn number_or_error(done: Result<f64>, out: *mut Ret) -> f64 {
    match done {
        Ok(x) => x,
        Err(e) => {
            if !out.is_null() {
                // SAFETY: as the caller says.
                unsafe { end(out, Err(e)) };
            }
            f64::NAN
        }
    }
}

macro_rules! number_one {
    ($name:ident, $prim:ident) => {
        /// One-input number primitive: the number, or NaN with the error in `out`.
        pub(super) unsafe extern "C" fn $name(x: f64, out: *mut Ret) -> f64 {
            // SAFETY: called by compiled code with its own `out`, or null.
            unsafe { number_or_error(crate::prims::math::number_op1(Prim::$prim, x), out) }
        }
    };
}

number_one!(h_int, Int);
number_one!(h_ln, Ln);
number_one!(h_tan, Tan);
number_one!(h_asin, Asin);
number_one!(h_acos, Acos);

/// `atan y x`: the number, or NaN with the error in `out`.
pub(super) unsafe extern "C" fn h_atan(a: f64, b: f64, out: *mut Ret) -> f64 {
    // SAFETY: called by compiled code with its own `out`, or null.
    unsafe { number_or_error(crate::prims::math::number_op2(Prim::Atan, a, b), out) }
}

/// `a % b` as the closures give it (the check for 0 and for the result are the code's).
pub(super) extern "C" fn h_remainder(a: f64, b: f64) -> f64 {
    a % b
}

/// `random n`: the number, or NaN with the error in `out`.
///
/// # Safety
/// `m` is the machine the compiled function was called with; `out` is its [`Ret`].
pub(super) unsafe extern "C" fn h_random(m: *mut u8, n: f64, out: *mut Ret) -> f64 {
    // SAFETY: as the caller says.
    let m = unsafe { &mut *m.cast::<Machine<'_>>() };
    let done = crate::random::random(m.world.rng(), n).map_err(Error::from);
    // SAFETY: as the caller says.
    unsafe { number_or_error(done, out) }
}

/// `x ^ y` and `exp x`, as the closures work them out (the result is checked where it is used).
pub(super) extern "C" fn h_pow(x: f64, y: f64) -> f64 {
    crate::prims::math::pow(x, y)
}

pub(super) extern "C" fn h_exp(x: f64) -> f64 {
    crate::strict::exp(x)
}

/// `random-float n`, as the closures draw it.
pub(super) unsafe extern "C" fn h_random_float(m: *mut u8, n: f64) -> f64 {
    // SAFETY: `m` is the machine the compiled function was called with.
    let m = unsafe { &mut *m.cast::<Machine<'_>>() };
    let x = crate::random::random_float(m.world.rng(), n);
    #[cfg(feature = "test-hooks")]
    let x = crate::test_hooks::random_float(x);
    x
}

/// What a store that isn't made in place sets.
#[derive(Clone, Copy)]
pub(super) enum Target {
    Var(AgentVar),
    Slot(usize),
    Global(usize),
}

/// Sets a target to `value`, which is taken, as the closures set it: 0, or 1 with the error
/// in `out`.
pub(super) unsafe extern "C" fn h_store(
    m: *mut u8,
    env: *const u8,
    target: *const Target,
    value: *mut Value,
    out: *mut Ret,
) -> u32 {
    // SAFETY: as `h_cmd`; `value` holds a value, taken here.
    unsafe {
        guarded(out, 1, || {
            let (m, env) = given(m, env);
            let v = value.read();
            match *target {
                Target::Var(var) => {
                    let set = match v {
                        Value::Number(x) if m.set_number_var(var, env.agent, x) => Ok(()),
                        v => m.set_var(var, env.agent, v),
                    };
                    if let Err(e) = set {
                        end(out, Err(e));
                        return 1;
                    }
                }
                Target::Slot(i) => {
                    let base = m.base;
                    m.slots[base + i] = v;
                }
                Target::Global(i) => m.world.set_global(i, v),
            }
            0
        })
    }
}

/// `set` of an agent variable to a number, as the closures set it: 0, or 1 with the error in
/// `out`.
pub(super) unsafe extern "C" fn h_set_num(
    m: *mut u8,
    env: *const u8,
    var: *const AgentVar,
    x: f64,
    out: *mut Ret,
) -> u32 {
    // SAFETY: as `h_cmd`.
    unsafe {
        guarded(out, 1, || {
            let (m, env) = given(m, env);
            if !m.set_number_var(*var, env.agent, x)
                && let Err(e) = m.set_var(*var, env.agent, Value::Number(x))
            {
                end(out, Err(e));
                return 1;
            }
            0
        })
    }
}

/// A part of a `with` condition kept for a walk, with the code that works it out and the
/// primitive it is a number for.
pub(super) struct KeptPart {
    pub kept: std::sync::Arc<Kept>,
    pub inner: Val,
    pub consumer: Prim,
}

/// A part kept for the walk, worked out and kept when it isn't yet: 1 with the number in
/// `x`, or 0 when it isn't a number or can't be worked out.
pub(super) unsafe extern "C" fn h_kept_try(
    m: *mut u8,
    env: *const u8,
    part: *const KeptPart,
    x: *mut f64,
    out: *mut Ret,
) -> u32 {
    // SAFETY: as `h_cmd`.
    unsafe {
        guarded(out, 0, || {
            let (m, env) = given(m, env);
            let part = &*part;
            if let Some(v) = part.kept.read(m) {
                *x = v;
                return 1;
            }
            match (part.inner)(m, env) {
                Ok(Value::Number(v)) => {
                    part.kept.keep(m, v);
                    *x = v;
                    1
                }
                _ => 0,
            }
        })
    }
}

/// A part kept for the walk as a number for its primitive, as the closures' `num` reads it:
/// 1 with the number in `x`, or 0 with the error in `out`.
pub(super) unsafe extern "C" fn h_kept_num(
    m: *mut u8,
    env: *const u8,
    part: *const KeptPart,
    x: *mut f64,
    out: *mut Ret,
) -> u32 {
    // SAFETY: as `h_cmd`.
    unsafe {
        guarded(out, 0, || {
            let (m, env) = given(m, env);
            let part = &*part;
            if let Some(v) = part.kept.read(m) {
                *x = v;
                return 1;
            }
            let read = (part.inner)(m, env).and_then(|v| m.number_of(part.consumer, &v));
            match read {
                Ok(v) => {
                    part.kept.keep(m, v);
                    *x = v;
                    1
                }
                Err(e) => {
                    end(out, Err(e));
                    0
                }
            }
        })
    }
}

/// `[ v ] of myself` when it is a number of a living agent: 1 with the number in `x`, or 0.
pub(super) unsafe extern "C" fn h_myself(
    m: *mut u8,
    env: *const u8,
    var: *const AgentVar,
    x: *mut f64,
    out: *mut Ret,
) -> u32 {
    // SAFETY: as `h_cmd`.
    unsafe {
        guarded(out, 0, || {
            let (m, env) = given(m, env);
            let read = match env.myself {
                Some(a) if a != Agent::Observer && m.world.agent_alive(a) => m.number_var(*var, a),
                _ => None,
            };
            match read {
                Some(v) => {
                    *x = v;
                    1
                }
                None => 0,
            }
        })
    }
}

/// A number link code reads through the engine with no closure ([`h_link_read`]).
#[derive(Debug, Clone, Copy)]
pub(super) enum LinkRead {
    /// `[ v ] of end1` (`first`) or `[ v ] of end2`.
    End { first: bool, var: AgentVar },
    /// `link-heading`.
    Heading,
    /// `link-length`.
    Length,
}

/// A [`LinkRead`] for the link running: 1 with the number in `x`, or 0 when the agent isn't
/// a link, the link or the turtle at its end is dead, the variable holds no number, or
/// the primitive fails. On 0 the closure works the read out again, and its error is
/// NetLogo's.
pub(super) unsafe extern "C" fn h_link_read(
    m: *mut u8,
    env: *const u8,
    read: *const LinkRead,
    x: *mut f64,
    out: *mut Ret,
) -> u32 {
    // SAFETY: as `h_cmd`.
    unsafe {
        guarded(out, 0, || {
            let (m, env) = given(m, env);
            let Agent::Link(k) = env.agent else {
                return 0;
            };
            let read = match *read {
                // As the closure: the end of a living link (`var_value`), then the reporter
                // run by that turtle while it lives.
                LinkRead::End { first, var } => m
                    .world
                    .link_end(k, first)
                    .filter(|w| m.world.turtle_alive(*w))
                    .and_then(|w| m.number_var(var, Agent::Turtle(w))),
                LinkRead::Heading => m.link_heading(Prim::LinkHeading, *env).ok(),
                LinkRead::Length => m.link_length(Prim::LinkLength, *env).ok(),
            };
            match read {
                Some(v) => {
                    *x = v;
                    1
                }
                None => 0,
            }
        })
    }
}

/// What the code for links is called with in an `ask`'s turn, by address: the link's key and
/// its slot when the turn began. The code reads the link's variables at the slot while the
/// slot is alive and holds the key; 0 for the address, as anywhere else, reads them all
/// through the engine.
#[repr(C)]
pub(crate) struct LinkInput {
    pub key: crate::value::LinkKey,
    pub slot: u32,
}

impl LinkInput {
    /// Room for a link's input before one is written there.
    pub(crate) const NONE: LinkInput = LinkInput {
        key: crate::value::LinkKey {
            end1: crate::value::Who(0),
            end2: crate::value::Who(0),
            breed: crate::value::BreedId(0),
        },
        slot: u32::MAX,
    };
}

/// What `h_of_agent` returns for a living link, whose input it writes apart.
pub(super) const OF_LINK: i64 = -2;

/// The agent in the local at `place`, for `[ expr ] of t` worked out in place: for a living
/// turtle with a slot its agent input (`who << 32 | slot`), for a living link [`OF_LINK`],
/// and in both cases `env.with_agent(agent)` written at `inner`, as the closure of `of` runs
/// the reporter with; -1 for anything else, which the closure of the whole `of` deals with.
/// For a link, its input is written at `link` ([`LinkInput`]), with no slot (`u32::MAX`)
/// for one whose breed changed.
pub(super) unsafe extern "C" fn h_of_agent(
    m: *mut u8,
    env: *const u8,
    place: *const u8,
    inner: *mut u8,
    link: *mut LinkInput,
) -> i64 {
    // SAFETY: `m` and `env` as `h_cmd`; `place` is a local's value, `inner` room for an
    // `Env` and `link` room for a link's input, as the code passes them.
    unsafe {
        let (m, env) = given(m, env);
        let agent = match &*place.cast::<Value>() {
            Value::Turtle(w) => Agent::Turtle(*w),
            Value::Link(k) => {
                let slot = m.world.link_slot_of(*k);
                if slot.is_none() && !m.world.link_alive(*k) {
                    return -1;
                }
                link.write(LinkInput {
                    key: *k,
                    slot: slot.map_or(u32::MAX, |s| s as u32),
                });
                inner
                    .cast::<Env<'_>>()
                    .write(env.with_agent(Agent::Link(*k)));
                return OF_LINK;
            }
            _ => return -1,
        };
        if !m.world.agent_alive(agent) {
            return -1;
        }
        let input = match agent {
            Agent::Turtle(w) => match m.world.slot_of(w) {
                Some(slot) => (i64::from(w.0) << 32) | slot as i64,
                None => return -1,
            },
            _ => OF_LINK,
        };
        inner.cast::<Env<'_>>().write(env.with_agent(agent));
        input
    }
}

/// A procedure call from machine code: which procedure, how many inputs, and whether it is a
/// reporter.
pub(super) struct CallSite {
    pub index: usize,
    pub inputs: usize,
    pub reporter: bool,
}

/// Calls a procedure with its inputs worked out, which are taken from `args`, as the
/// closures call it. A command: 0, or 1 with what ended it in `out`. A reporter: 1 with its
/// value written to `args`, or 0 with the error in `out`.
pub(super) unsafe extern "C" fn h_call(
    m: *mut u8,
    env: *const u8,
    site: *const CallSite,
    args: *mut Value,
    out: *mut Ret,
) -> u32 {
    // SAFETY: as `h_cmd`; `args` holds the call's inputs, taken here, and has room for one
    // value at least.
    unsafe {
        let site = &*site;
        guarded(out, u32::from(!site.reporter), || {
            let (m, env) = given(m, env);
            // Each input is taken once, straight into the callee's slots or frame.
            let inputs = (0..site.inputs).map(|i| args.add(i).read());
            let program = m.program;
            let procedure = &program.procedures[site.index];
            let ran: Result<Flow> = match &procedure.slotted {
                Some(body) if m.io.parallel.is_none() => {
                    let base = m.slots.len();
                    m.slots.extend(inputs);
                    m.call_in_slots(site.index, body, base, *env)
                }
                _ => {
                    let frame = m.enter_ready(site.index, inputs);
                    if site.reporter {
                        m.reporter_in(site.index, frame, *env).map(Flow::Report)
                    } else {
                        m.command_in(site.index, frame, *env)
                            .map(|stopped| if stopped { Flow::Stop } else { Flow::Next })
                    }
                }
            };
            match (site.reporter, ran) {
                (true, Ok(Flow::Report(v))) => {
                    args.write(v);
                    1
                }
                (true, Ok(_)) => {
                    end(out, Err(crate::eval::no_report()));
                    0
                }
                (true, Err(crate::eval::Error::Died)) => {
                    end(out, Err(crate::eval::died_reporting(&procedure.name)));
                    0
                }
                (true, Err(e)) => {
                    end(out, Err(e));
                    0
                }
                (false, Ok(Flow::Next | Flow::Stop)) => 0,
                (false, Ok(Flow::Report(_))) => {
                    end(out, Err(crate::eval::report_outside()));
                    1
                }
                (false, Err(e)) => {
                    end(out, Err(e));
                    1
                }
            }
        })
    }
}

/// After a command procedure's machine code, called directly, returned other than [`NEXT`]
/// or [`STOP`]: 0 when the call is over and the caller goes on (a `stop` in a statement the
/// procedure's closures ran), or 1 with what ends the caller in `out`, as [`h_call`] leaves
/// it (the procedure's error, or the error of a `report` in a command procedure).
pub(super) unsafe extern "C" fn h_called(out: *mut Ret, status: u32) -> u32 {
    // SAFETY: `out` is the compiled function's, which the procedure's code was given.
    unsafe {
        guarded(out, 1, || {
            let flow = match status {
                ENDED => match (*out).take() {
                    Ended::Flow(flow) => flow,
                    panic => {
                        (*out).set(panic);
                        return 1;
                    }
                },
                REPORT_NUMBER | REPORT_FALSE | REPORT_TRUE => Ok(Flow::Report(Value::ZERO)),
                _ => unreachable!("a procedure called directly returned {status}"),
            };
            match flow {
                Ok(Flow::Next | Flow::Stop) => 0,
                Ok(Flow::Report(_)) => {
                    end(out, Err(crate::eval::report_outside()));
                    1
                }
                Err(e) => {
                    end(out, Err(e));
                    1
                }
            }
        })
    }
}

/// After a reporter procedure's machine code, called directly, returned other than
/// [`REPORT_NUMBER`]: 1 with the value it reported written to `value`, or 0 with what ends
/// the caller in `out`, as [`h_call`] leaves it (the procedure's error, or the error of a
/// reporter that ended without `report`, or whose agent died first: `site` is the call's).
pub(super) unsafe extern "C" fn h_reported(
    out: *mut Ret,
    status: u32,
    value: *mut Value,
    m: *mut u8,
    env: *const u8,
    site: *const CallSite,
) -> u32 {
    // SAFETY: `out` is the compiled function's, which the procedure's code was given;
    // `value` is room for a value that holds none; `m`, `env` and `site` as `h_call`'s.
    unsafe {
        guarded(out, 0, || {
            let flow = match status {
                ENDED => match (*out).take() {
                    Ended::Flow(flow) => flow,
                    panic => {
                        (*out).set(panic);
                        return 0;
                    }
                },
                REPORT_FALSE => Ok(Flow::Report(Value::Boolean(false))),
                REPORT_TRUE => Ok(Flow::Report(Value::Boolean(true))),
                NEXT | STOP => Ok(Flow::Next),
                _ => unreachable!("a reporter called directly returned {status}"),
            };
            match flow {
                Ok(Flow::Report(v)) => {
                    value.write(v);
                    1
                }
                Ok(_) => {
                    end(out, Err(crate::eval::no_report()));
                    0
                }
                Err(crate::eval::Error::Died) => {
                    let (m, _) = given(m, env);
                    let name = &m.program.procedures[(*site).index].name;
                    end(out, Err(crate::eval::died_reporting(name)));
                    0
                }
                Err(e) => {
                    end(out, Err(e));
                    0
                }
            }
        })
    }
}

/// Makes the frame of a procedure that machine code calls directly, as
/// `Machine::call_in_slots` makes it: `size` slots of zeros after those of the calls
/// running, which become the innermost. It returns where the slots of the call before it
/// begin, for [`h_unframe`]. The procedure's inputs are in registers, so none is written.
pub(super) unsafe extern "C" fn h_frame(m: *mut u8, size: u64) -> u64 {
    // SAFETY: `m` is the machine the compiled function was called with.
    let m = unsafe { &mut *m.cast::<Machine<'_>>() };
    let (base, size) = (m.slots.len(), size as usize);
    m.slots.reserve(size);
    // SAFETY: there is room for `size` more values, and each is written before it is
    // counted. (`resize` clones its value for each, which costs more than the call.)
    unsafe {
        let at = m.slots.as_mut_ptr().add(base);
        for i in 0..size {
            at.add(i).write(Value::ZERO);
        }
        m.slots.set_len(base + size);
    }
    std::mem::replace(&mut m.base, base) as u64
}

/// Drops the frame [`h_frame`] made, which returned `outer`.
pub(super) unsafe extern "C" fn h_unframe(m: *mut u8, outer: u64) -> u32 {
    // SAFETY: as `h_frame`.
    let m = unsafe { &mut *m.cast::<Machine<'_>>() };
    let base = m.base;
    m.base = outer as usize;
    m.slots.truncate(base);
    0
}

/// Drops `n` values worked out for a call that an error kept from being made.
pub(super) unsafe extern "C" fn h_drop(values: *mut Value, n: u64, out: *mut Ret) -> u32 {
    // SAFETY: `values` holds `n` values, taken here.
    unsafe {
        guarded(out, 0, || {
            for i in 0..n as usize {
                drop(values.add(i).read());
            }
            0
        })
    }
}

/// `report` of `value`, which is taken, in `out`.
pub(super) unsafe extern "C" fn h_report(value: *mut Value, out: *mut Ret) -> u32 {
    // SAFETY: `value` holds a value, taken here; `out` is the compiled function's.
    unsafe {
        guarded(out, 1, || {
            end(out, Ok(Flow::Report(value.read())));
            1
        })
    }
}

/// `trunc` for machines whose processors have no instruction for it.
pub(super) extern "C" fn h_trunc(x: f64) -> f64 {
    x.trunc()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::code::Program;
    use crate::eval::Io;
    use crate::topology::Topology;
    use crate::world::{Layout, World};

    /// A panic in a closure that machine code calls is kept, the helper returns as it does
    /// for an error, and the Rust code that called the machine code raises the panic again.
    #[test]
    fn a_panic_in_a_closure_is_carried_back_and_raised_again() {
        let layout = Layout::new(&logos_syntax::structure_of([""]), &[]).unwrap();
        let mut world = World::new(
            Topology::new((-1, 1), (-1, 1), true, true).unwrap(),
            layout,
            0,
        );
        let (program, mut io) = (Program::default(), Io::default());
        let mut m = Machine::new(&program, &mut world, &mut io);
        let env = Env {
            agent: Agent::Observer,
            myself: None,
            frames: &[],
        };
        let (m, env) = (
            std::ptr::from_mut(&mut m).cast::<u8>(),
            std::ptr::from_ref(&env).cast::<u8>(),
        );
        let command: Cmd = Box::new(|_, _| panic!("in a closure"));
        let condition: Cond = Box::new(|_, _| panic!("in a condition"));
        let value: Val = Box::new(|_, _| panic!("in a value"));
        let raised = |mut out: Ret, status: u32| {
            let caught = catch_unwind(AssertUnwindSafe(|| out.finish(status)));
            *caught
                .expect_err("the panic is raised again")
                .downcast::<&str>()
                .expect("the panic's own message")
        };
        // The panics' messages are printed by the hook; that is all that reaches the terminal.
        let mut out = Ret::new();
        // SAFETY: the machine and environment are the ones above; each closure is alive.
        let status = unsafe { h_cmd(m, env, &command, &mut out) };
        assert_eq!(status, ENDED);
        assert_eq!(raised(out, status), "in a closure");
        let mut out = Ret::new();
        // SAFETY: as above.
        let status = unsafe { h_cond(m, env, &condition, &mut out) };
        assert_eq!(status, 2);
        let caught = catch_unwind(AssertUnwindSafe(|| out.finish_cond(status)));
        assert!(caught.is_err());
        let mut out = Ret::new();
        let mut room = std::mem::MaybeUninit::<Value>::uninit();
        // SAFETY: as above; the room for a value is never read, as none was written.
        let status = unsafe { h_val(m, env, &value, room.as_mut_ptr(), &mut out) };
        assert_eq!(status, 0);
        assert_eq!(raised(out, ENDED), "in a value");
    }

    /// What a body's function returns, as the closures give it.
    #[test]
    fn a_body_ends_as_its_closures_would() {
        assert_eq!(Ret::new().finish(NEXT), Ok(Flow::Next));
        assert_eq!(Ret::new().finish(STOP), Ok(Flow::Stop));
        let mut out = Ret::new();
        out.num = 2.5;
        assert_eq!(
            out.finish(REPORT_NUMBER),
            Ok(Flow::Report(Value::Number(2.5)))
        );
        assert_eq!(
            Ret::new().finish(REPORT_TRUE),
            Ok(Flow::Report(Value::Boolean(true)))
        );
        assert_eq!(
            Ret::new().finish(REPORT_FALSE),
            Ok(Flow::Report(Value::Boolean(false)))
        );
        let mut out = Ret::new();
        // SAFETY: `out` is a function's.
        unsafe { h_fault(Fault::DivisionByZero as u64, &mut out) };
        assert_eq!(out.finish(ENDED), Err(Error::runtime("Division by zero.")));
        let mut out = Ret::new();
        // SAFETY: as above.
        unsafe { h_fault(Fault::Halted as u64, &mut out) };
        assert_eq!(out.finish(ENDED), Err(Error::Halted));
        let mut out = Ret::new();
        // SAFETY: as above.
        unsafe { h_checked(f64::INFINITY, &mut out) };
        assert_eq!(
            out.finish(ENDED),
            checked(f64::INFINITY).map(|_| Flow::Next)
        );
    }
}
