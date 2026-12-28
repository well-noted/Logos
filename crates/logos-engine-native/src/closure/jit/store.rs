//! Where machine code lives: one store for each compiled model, freed with it, and the
//! thread that compiles.
//!
//! A model's closures hold the units compiled from them, and every unit holds its model's
//! store, so the store is dropped, and its memory freed, when the last of the model's code
//! is: no function in it can be running then, and nothing still points at one. Machine code
//! is made on a thread of its own ([`submit`]), so the model's thread never waits for it;
//! the closures run until it is ready.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak, mpsc};

use cranelift_codegen::ir;
use cranelift_codegen::isa::{CallConv, OwnedTargetIsa, TargetFrontendConfig};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{Module, default_libcall_names};

use super::helpers;
use super::{Kind, Unit, note, perf_wanted, stats_wanted};
use crate::code::Procedure;

/// The machine the code is made for: how its functions are called, and its code generator's
/// settings, the same for every store.
pub(super) struct Target {
    isa: OwnedTargetIsa,
    pub conv: CallConv,
    pub config: TargetFrontendConfig,
}

pub(super) fn target() -> Option<&'static Target> {
    static TARGET: OnceLock<Option<Target>> = OnceLock::new();
    TARGET
        .get_or_init(|| {
            let mut flags = settings::builder();
            flags.set("opt_level", "speed").ok()?;
            // As `JITBuilder::with_flags` sets them: calls reach anywhere in memory, and
            // on x86-64 a symbol's address is loaded, not assumed to be near the code. The
            // module takes position-independent code on x86-64 only.
            flags.set("use_colocated_libcalls", "false").ok()?;
            let pic = if cfg!(target_arch = "x86_64") {
                "true"
            } else {
                "false"
            };
            flags.set("is_pic", pic).ok()?;
            // For `perf`: frame pointers in the machine code, so samples in what it calls
            // are traced back through it.
            if perf_wanted() {
                flags.set("preserve_frame_pointers", "true").ok()?;
            }
            let isa = cranelift_native::builder()
                .ok()?
                .finish(settings::Flags::new(flags))
                .ok()?;
            Some(Target {
                conv: isa.default_call_conv(),
                config: isa.frontend_config(),
                isa,
            })
        })
        .as_ref()
}

struct Code(JITModule);

// SAFETY: the module is only used behind the store's mutex, by one thread at a time.
unsafe impl Send for Code {}

/// A model's machine code.
pub(crate) struct Store {
    /// A number no other store has had, and not 0: a machine whose program is this store's
    /// carries it (`Machine::direct`), which is how machine code knows the procedures it
    /// would call directly are alive and are the ones it was compiled against.
    id: u64,
    /// The units of the program's procedures compiled with their locals in slots, by the
    /// procedure's number, once the program is compiled ([`Store::bind`]). They aren't held:
    /// the program holds them, and a procedure that calls itself would hold its own store.
    procedures: OnceLock<Box<[Weak<Unit>]>>,
    code: Mutex<Option<Code>>,
    /// The units of `ask` blocks by the block they were compiled from and how (its address,
    /// whether locals are in slots, and the level whose locals are), so a block that is
    /// compiled to closures again is compiled to machine code once.
    blocks: Mutex<HashMap<(usize, bool, u16), Weak<Unit>>>,
    /// What has been made in this store: functions, their bytes, the nanoseconds making them
    /// took, the parts in them worked out in machine code and the closures they call; and
    /// how many bodies were left as closures because too little of them compiles.
    functions: AtomicU64,
    bytes: AtomicU64,
    nanos: AtomicU64,
    native: AtomicU64,
    calls: AtomicU64,
    left: AtomicU64,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Store")
    }
}

impl Store {
    /// A store for a model being compiled, when machine code is on for it: as the host
    /// asked ([`Want`]), or as `LOGOS_JIT` says when it didn't.
    pub(crate) fn new() -> Option<Arc<Store>> {
        let wanted = WANTED.with(|w| w.get()).unwrap_or_else(super::enabled);
        if !wanted || super::available().is_err() {
            return None;
        }
        let target = target()?;
        let mut builder = JITBuilder::with_isa(target.isa.clone(), default_libcall_names());
        // What Cranelift calls for a rounding it has no instruction for on this processor.
        builder.symbol("trunc", helpers::h_trunc as *const u8);
        // Stores are numbered from 1, in the order they are made.
        let id = STORES.fetch_add(1, Ordering::Relaxed) + 1;
        Some(Arc::new(Store {
            id,
            procedures: OnceLock::new(),
            code: Mutex::new(Some(Code(JITModule::new(builder)))),
            blocks: Mutex::default(),
            functions: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
            nanos: AtomicU64::new(0),
            native: AtomicU64::new(0),
            calls: AtomicU64::new(0),
            left: AtomicU64::new(0),
        }))
    }

    /// The store's number.
    pub(super) fn id(&self) -> u64 {
        self.id
    }

    /// Notes the procedures of the program compiled for this store, in their order, once
    /// they are as they will run: the store's number, which the program carries from then
    /// on (`Program::jit`). A reporter that keeps what it calls, or is kept, has none here: the
    /// engine makes each call of it (`Machine::call_steady`).
    pub(crate) fn bind(&self, procedures: &[Procedure]) -> u64 {
        let units = procedures
            .iter()
            .map(|p| {
                p.slotted
                    .as_ref()
                    .filter(|_| !p.steady.any())
                    .and_then(|body| body.unit.as_ref())
                    .map_or_else(Weak::new, Arc::downgrade)
            })
            .collect();
        // A store is bound once, by the compile that made it; a program that isn't the one
        // it was bound to carries no store's number.
        match self.procedures.set(units) {
            Ok(()) => self.id,
            Err(_) => 0,
        }
    }

    /// The unit of the program's procedure `index`, compiled with its locals in slots, when
    /// it has one.
    pub(super) fn procedure(&self, index: usize) -> Option<Arc<Unit>> {
        self.procedures.get()?.get(index)?.upgrade()
    }

    /// The unit of the block at `key`, made by `make` when there is none yet. The units aren't
    /// held while `make` runs: it compiles the block's closures, which may hold blocks of
    /// their own.
    pub(super) fn block(
        &self,
        key: (usize, bool, u16),
        make: impl FnOnce() -> Arc<Unit>,
    ) -> Arc<Unit> {
        let found = |blocks: &HashMap<(usize, bool, u16), Weak<Unit>>| {
            blocks.get(&key).and_then(Weak::upgrade)
        };
        if let Some(unit) = found(&self.blocks.lock().unwrap_or_else(|e| e.into_inner())) {
            return unit;
        }
        let unit = make();
        let mut blocks = self.blocks.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(unit) = found(&blocks) {
            return unit;
        }
        // Units whose closures are gone leave their places.
        if blocks.len() >= 64 && blocks.len().is_power_of_two() {
            blocks.retain(|_, unit| unit.strong_count() > 0);
        }
        blocks.insert(key, Arc::downgrade(&unit));
        unit
    }

    /// The function as machine code: where it starts.
    pub(super) fn define(
        &self,
        func: ir::Function,
        what: &str,
        native: usize,
        calls: usize,
    ) -> Option<usize> {
        let mut code = self.code.lock().unwrap_or_else(|e| e.into_inner());
        let module = &mut code.as_mut()?.0;
        let start = std::time::Instant::now();
        let mut ctx = module.make_context();
        ctx.func = func;
        // `LOGOS_JIT_DUMP`: the function before and after Cranelift, into the stats file.
        let dump = std::env::var_os("LOGOS_JIT_DUMP").is_some();
        if dump {
            note(&format!(
                "jit: {what} as given to Cranelift:\n{}",
                ctx.func.display()
            ));
            ctx.set_disasm(true);
        }
        let id = module
            .declare_anonymous_function(&ctx.func.signature)
            .ok()?;
        if let Err(e) = module.define_function(id, &mut ctx) {
            if stats_wanted() {
                note(&format!("jit: {what} not compiled: {e:?}"));
            }
            return None;
        }
        let bytes = ctx
            .compiled_code()
            .map_or(0, |c| c.code_buffer().len() as u64);
        if dump && let Some(text) = ctx.compiled_code().and_then(|c| c.vcode.as_ref()) {
            note(&format!("jit: {what} as machine code:\n{text}"));
        }
        module.finalize_definitions().ok()?;
        let at = module.get_finalized_function(id) as usize;
        let nanos = start.elapsed().as_nanos() as u64;
        let made = COMPILED.fetch_add(1, Ordering::Relaxed);
        NANOS.fetch_add(nanos, Ordering::Relaxed);
        BYTES.fetch_add(bytes, Ordering::Relaxed);
        self.functions.fetch_add(1, Ordering::Relaxed);
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
        self.nanos.fetch_add(nanos, Ordering::Relaxed);
        self.native.fetch_add(native as u64, Ordering::Relaxed);
        self.calls.fetch_add(calls as u64, Ordering::Relaxed);
        if perf_wanted() && cfg!(target_os = "linux") {
            use std::io::Write;
            let path = format!("/tmp/perf-{}.map", std::process::id());
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = writeln!(file, "{at:x} {bytes:x} jit_{what}_{made}");
            }
        }
        if stats_wanted() {
            note(&format!(
                "jit: {what}, {native} native parts, {calls} calls, {bytes} bytes, {} us",
                nanos / 1000
            ));
        }
        Some(at)
    }
}

impl Store {
    /// Counts a body left as closures.
    pub(super) fn left(&self) {
        self.left.fetch_add(1, Ordering::Relaxed);
    }

    /// What has been made in this store so far.
    pub(crate) fn report(&self) -> crate::model::JitReport {
        let get = |n: &AtomicU64| n.load(Ordering::Relaxed);
        crate::model::JitReport {
            functions: get(&self.functions),
            bytes: get(&self.bytes),
            micros: get(&self.nanos) / 1000,
            native_parts: get(&self.native),
            closure_calls: get(&self.calls),
            left_as_closures: get(&self.left),
        }
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        let code = self
            .code
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(Code(module)) = code {
            // SAFETY: every unit holds its store, and every pointer into the store's code is
            // held by a unit or is in that code, so the last holder is gone: nothing runs
            // the code, and nothing can call it again.
            unsafe { module.free_memory() };
            FREED.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Functions compiled, their compile time in nanoseconds and their size in bytes; stores
/// made and freed.
static COMPILED: AtomicU64 = AtomicU64::new(0);
static NANOS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
static STORES: AtomicU64 = AtomicU64::new(0);
static FREED: AtomicU64 = AtomicU64::new(0);
/// Procedures given a way in for machine code that calls them directly, and reporters of `of`
/// compiled, each counted once for each kind of agent.
static DIRECT: AtomicU64 = AtomicU64::new(0);
static REPORTERS: AtomicU64 = AtomicU64::new(0);

/// Counts a procedure's code that machine code can call directly.
pub(super) fn made_direct() {
    DIRECT.fetch_add(1, Ordering::Relaxed);
}

/// Counts a reporter of `of` compiled.
pub(super) fn made_reporter() {
    REPORTERS.fetch_add(1, Ordering::Relaxed);
}

/// What machine code has been made in this process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    /// Functions compiled, the time compiling took in nanoseconds, and their bytes.
    pub functions: u64,
    pub nanos: u64,
    pub bytes: u64,
    /// Code stores made, one for each compiled model, and freed.
    pub stores: u64,
    pub freed: u64,
    /// Among the functions: procedures that machine code can call directly, and reporters
    /// of `of`, each counted once for each kind of agent it was compiled for.
    pub direct: u64,
    pub reporters: u64,
}

pub fn stats() -> Stats {
    Stats {
        functions: COMPILED.load(Ordering::Relaxed),
        nanos: NANOS.load(Ordering::Relaxed),
        bytes: BYTES.load(Ordering::Relaxed),
        stores: STORES.load(Ordering::Relaxed),
        freed: FREED.load(Ordering::Relaxed),
        direct: DIRECT.load(Ordering::Relaxed),
        reporters: REPORTERS.load(Ordering::Relaxed),
    }
}

// --- The store code is being compiled for ---------------------------------------------------

thread_local! {
    /// The stores of the models being compiled on this thread, innermost last (a model's
    /// code can open another model).
    static CURRENT: RefCell<Vec<Option<Arc<Store>>>> = const { RefCell::new(Vec::new()) };
}

thread_local! {
    /// Whether the model being compiled on this thread is to have machine code, when its
    /// host said ([`Want`]).
    static WANTED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// While it lives, a model compiled on this thread has machine code or not as the host
/// asked, whatever `LOGOS_JIT` says.
pub(crate) struct Want(Option<bool>);

impl Want {
    pub(crate) fn enter(wanted: Option<bool>) -> Want {
        Want(WANTED.with(|w| w.replace(wanted)))
    }
}

impl Drop for Want {
    fn drop(&mut self) {
        WANTED.with(|w| w.set(self.0));
    }
}

/// While it lives, closures compiled on this thread belong to a store.
pub(crate) struct Scope(());

impl Scope {
    pub(crate) fn enter(store: Option<Arc<Store>>) -> Scope {
        CURRENT.with(|c| c.borrow_mut().push(store));
        Scope(())
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        CURRENT.with(|c| c.borrow_mut().pop());
    }
}

/// The store of the model being compiled, when there is one.
pub(super) fn current() -> Option<Arc<Store>> {
    CURRENT.with(|c| c.borrow().last().cloned().flatten())
}

// --- The compiling thread -------------------------------------------------------------------

struct Queue {
    jobs: Mutex<mpsc::Sender<(Arc<Unit>, Kind)>>,
    /// How many jobs are waiting or being compiled.
    waiting: Mutex<usize>,
    idle: Condvar,
}

fn queue() -> Option<&'static Queue> {
    static QUEUE: OnceLock<Option<Queue>> = OnceLock::new();
    QUEUE
        .get_or_init(|| {
            let (jobs, taken) = mpsc::channel::<(Arc<Unit>, Kind)>();
            std::thread::Builder::new()
                .name("logos-jit".into())
                .spawn(move || {
                    while let Ok((unit, kind)) = taken.recv() {
                        unit.compile(kind);
                        // The unit is given up before the queue is called idle, so a model
                        // dropped by then has its store freed.
                        drop(unit);
                        if let Some(q) = queue() {
                            let mut waiting = q.waiting.lock().unwrap_or_else(|e| e.into_inner());
                            *waiting -= 1;
                            if *waiting == 0 {
                                q.idle.notify_all();
                            }
                        }
                    }
                })
                .ok()?;
            Some(Queue {
                jobs: Mutex::new(jobs),
                waiting: Mutex::new(0),
                idle: Condvar::new(),
            })
        })
        .as_ref()
}

/// Asks for a unit's machine code for a kind of agent: made on the compiling thread, or
/// here when there is none.
pub(super) fn submit(unit: Arc<Unit>, kind: Kind) {
    let Some(q) = queue() else {
        return unit.compile(kind);
    };
    *q.waiting.lock().unwrap_or_else(|e| e.into_inner()) += 1;
    let sent = q
        .jobs
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .send((unit, kind));
    if let Err(mpsc::SendError((unit, kind))) = sent {
        *q.waiting.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
        unit.compile(kind);
    }
}

/// Waits until everything asked for has been compiled: for tests and timing tools, which
/// want the machine code running, not on its way.
pub fn wait_idle() {
    if let Some(q) = queue() {
        let mut waiting = q.waiting.lock().unwrap_or_else(|e| e.into_inner());
        while *waiting > 0 {
            waiting = q.idle.wait(waiting).unwrap_or_else(|e| e.into_inner());
        }
    }
}
