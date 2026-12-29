//! A model as the native engine runs it: its compiled code and its world, with the values of
//! its interface's widgets. Commands and reporters run as the observer, the way buttons,
//! monitors and the command center run them.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use logos_syntax::ast::Structure;
use logos_syntax::{Language, structure_of};

use crate::code::{PlotCode, Procedure, Program, Unsupported};
use crate::compile::{self, CompileError, Scope};
use crate::eval::{self, Io, Machine};
use crate::parallel::{Parallel, ParallelStats, Runner};
use crate::plots::PlotState;
use crate::prims::time;
use crate::topology::Topology;
use crate::value::Value;
use crate::world::{Layout, World, WorldError};

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ModelError {
    #[error(transparent)]
    Compile(#[from] CompileError),
    #[error(transparent)]
    World(#[from] WorldError),
    #[error("{0}")]
    Runtime(#[from] eval::Error),
    #[error("the interface has no global named {0}")]
    NoSuchGlobal(String),
}

/// The procedure names commands and reporters are compiled under. The procedure is compiled
/// apart from the model's own, so nothing calls it by name.
const COMMANDS: &str = "__LOGOS-COMMANDS";
const REPORTER: &str = "__LOGOS-REPORTER";

/// What a model's interface gives the engine: the globals its widgets define, with their
/// values, and its plots' code.
/// When the observer's `every`s last ran their commands in one job (NetLogo keeps them per
/// job): a forever button's run keeps one across its iterations ([`Model::run_in_job`]).
#[derive(Debug, Clone, Default)]
pub struct EveryTimes(std::collections::HashMap<usize, crate::platform::Instant>);

/// Swaps the machine's times with a job's. Most models have no `every`, and both are empty.
fn swap_times<T>(
    machine: &mut std::collections::HashMap<usize, T>,
    job: &mut std::collections::HashMap<usize, T>,
) {
    if !(machine.is_empty() && job.is_empty()) {
        std::mem::swap(machine, job);
    }
}

#[derive(Debug, Clone, Default)]
pub struct Interface {
    pub globals: Vec<(String, Value)>,
    pub plots: Vec<Plot>,
}

/// A plot's name, its ranges, its setup and update commands, and its pens'.
#[derive(Debug, Clone, Default)]
pub struct Plot {
    pub name: String,
    pub x_range: (f64, f64),
    pub y_range: (f64, f64),
    pub setup: String,
    pub update: String,
    /// Each pen's setup and update commands.
    pub pens: Vec<(String, String)>,
    /// Whether the x and y ranges grow to show every point (auto-plot).
    pub auto_plot: (bool, bool),
    pub legend: bool,
    /// Each pen's name, color, mode and interval, in the order of `pens`; a pen without one
    /// is black, draws lines and has an interval of 1.
    pub pen_specs: Vec<crate::plots::PenSpec>,
}

fn commands_source(text: &str) -> String {
    format!("to {COMMANDS}\n{text}\nend\n")
}

/// A native block (`logos_syntax::native`) found in one of a model's sources: the engine compiles
/// the block's native half when it is intact and the plain half otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeBlock {
    /// Which source it is in: 0 is the code tab, then the `__includes` files in order.
    pub source: usize,
    pub block: logos_syntax::native::Block,
}

pub struct Model {
    world: World,
    program: Arc<Program>,
    pub(crate) io: Io,
    native_blocks: Vec<NativeBlock>,
    library_notes: Vec<logos_syntax::library::Note>,
    /// Whether the host asked for machine code ([`Model::set_jit`]); `None` leaves it to
    /// `LOGOS_JIT` and the default ([`Model::jit_default`]). With it, the code the model was
    /// compiled from, to compile it again when the host changes its mind.
    #[cfg(feature = "jit")]
    jit: Option<bool>,
    /// Whether the code is compiled with NetLogo's reporter input bug
    /// ([`Model::set_netlogo_let_quirk`]).
    netlogo_let_quirk: bool,
    /// The code the model was compiled from, to compile it again when the host changes how.
    compiled_from: (Vec<String>, Interface),
}

/// What machine code a model has (the `jit` feature, [`Model::jit_report`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JitReport {
    /// Functions made, their size in bytes, and the microseconds making them took.
    pub functions: u64,
    pub bytes: u64,
    pub micros: u64,
    /// In those functions: the parts worked out in machine code, and the closures they still
    /// call.
    pub native_parts: u64,
    pub closure_calls: u64,
    /// Bodies that stayed closures because too little of them compiles.
    pub left_as_closures: u64,
}

/// Compiles commands and reporters given as text against a model's declarations: those
/// [`Model::run`] and [`Model::report`] get, and the strings given to `run` and `runresult`,
/// which NetLogo compiles when they run.
pub struct Snippets {
    language: Arc<Language>,
    structure: Structure,
    interface_globals: Vec<String>,
    /// Commands and reporters compiled before, by their text, then whether it is a reporter
    /// and the names of their inputs. Looking one up allocates nothing (`run` with a string
    /// looks up its text each time it runs), hashed by [`TextHasher`].
    compiled: HashMap<String, Vec<Compiled1>, TextHash>,
    /// What `run` and `runresult` ran lately, each at the place its text gives ([`Recent::place`]):
    /// a text asked again and again is found without its hash. One that is running is out of
    /// its place.
    recent: [Option<Box<Recent>>; Recent::PLACES],
    /// The commands the observer ran last, by their text: a forever button runs the same ones
    /// again and again. Out of their place while they run ([`Snippets::take_commands`]).
    last: Option<(String, Arc<Procedure>)>,
    /// How the model's own code was compiled ([`Scope::netlogo_let_quirk`]).
    netlogo_let_quirk: bool,
    /// The model's machine code, which code compiled from text joins (`closure/jit.rs`).
    #[cfg(feature = "jit")]
    jit: Option<Arc<crate::closure::JitStore>>,
}

/// The hash of [`Snippets::compiled`]: rustc's FxHash, which costs a few multiplications
/// for a short text where std's SipHash costs some fifty ns (Urban Suite - Cells looks up two
/// texts for each patch at each tick). The map is never walked, so the hash decides only how
/// long a lookup takes, never what it finds or in what order anything happens.
#[derive(Default, Clone, Copy)]
struct TextHasher(u64);

impl TextHasher {
    #[inline]
    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl std::hash::Hasher for TextHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for w in words {
            self.add(u64::from_le_bytes(*w));
        }
        if !rest.is_empty() {
            let mut last = [0u8; 8];
            last[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_le_bytes(last));
        }
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.add(u64::from(i));
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}

type TextHash = std::hash::BuildHasherDefault<TextHasher>;

/// One text's compiled procedure: a reporter or commands, with these inputs.
struct Compiled1 {
    reporter: bool,
    /// Compiled to be run by the observer ([`compile::Scope::observer`]).
    observer: bool,
    inputs: Vec<String>,
    procedure: Arc<Procedure>,
}

/// Commands or a reporter compiled from text, with what they were compiled for.
pub(crate) struct Recent {
    text: String,
    reporter: bool,
    inputs: Vec<String>,
    pub(crate) procedure: Arc<Procedure>,
}

impl Recent {
    const PLACES: usize = 16;

    /// The place of a text: such as `8 = 3` and `7 = 3` are asked by turns, and have their own.
    fn place(text: &str) -> usize {
        let first = text.bytes().next().map_or(0, usize::from);
        (first + text.len() * 5) % Recent::PLACES
    }
}

impl std::fmt::Debug for Snippets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Snippets({} compiled)", self.compiled.len())
    }
}

impl Snippets {
    /// Where the model's `extensions` names an extension (0 is the first), if it does.
    pub(crate) fn extension_place(&self, name: &str) -> Option<usize> {
        self.structure
            .extensions
            .iter()
            .position(|e| e.eq_ignore_ascii_case(name))
    }

    /// The procedure for this text: commands, or a reporter, with these inputs (the local
    /// variables `run` and `runresult` give text). A primitive the engine lacks is an error
    /// here, as the text is about to run.
    pub fn get(
        &mut self,
        text: &str,
        reporter: bool,
        inputs: &[&str],
        layout: &Layout,
    ) -> Result<Arc<Procedure>, ModelError> {
        self.get_named(text, reporter, false, inputs.iter().copied(), layout)
    }

    /// [`Snippets::get`] for code the observer runs: commands typed or a button's, a reporter
    /// observed. NetLogo checks its primitives against the observer, at compile time.
    pub fn get_observer(
        &mut self,
        text: &str,
        reporter: bool,
        layout: &Layout,
    ) -> Result<Arc<Procedure>, ModelError> {
        if !reporter
            && let Some((last, procedure)) = &self.last
            && last == text
        {
            return Ok(procedure.clone());
        }
        let found = self.get_named(text, reporter, true, std::iter::empty(), layout)?;
        if !reporter {
            self.last = Some((text.to_owned(), found.clone()));
        }
        Ok(found)
    }

    /// The observer's commands for this text with the text, taken out of [`Snippets::last`]
    /// when they are the last ones; whoever runs them puts them back there.
    fn take_commands(
        &mut self,
        text: &str,
        layout: &Layout,
    ) -> Result<(String, Arc<Procedure>), ModelError> {
        match self.last.take() {
            Some(last) if last.0 == text => Ok(last),
            _ => {
                let found = self.get_named(text, false, true, std::iter::empty(), layout)?;
                Ok((text.to_owned(), found))
            }
        }
    }

    /// The commands or the reporter for this text, taken out until [`Snippets::give_back`] when it
    /// is one of those that ran lately.
    pub(crate) fn take<'n>(
        &mut self,
        text: &str,
        reporter: bool,
        names: impl Iterator<Item = &'n str> + Clone,
        layout: &Layout,
    ) -> Result<Box<Recent>, ModelError> {
        if let Some(recent) = self.recent[Recent::place(text)].take()
            && recent.text == text
            && recent.reporter == reporter
            && recent.inputs.iter().map(String::as_str).eq(names.clone())
        {
            return Ok(recent);
        }
        let procedure = self.get_named(text, reporter, false, names.clone(), layout)?;
        Ok(Box::new(Recent {
            text: text.to_owned(),
            reporter,
            inputs: names.map(str::to_owned).collect(),
            procedure,
        }))
    }

    pub(crate) fn give_back(&mut self, recent: Box<Recent>) {
        let place = Recent::place(&recent.text);
        self.recent[place] = Some(recent);
    }

    /// [`Snippets::get`] with the inputs' names as they come: finding a text compiled before
    /// makes no list of them.
    pub(crate) fn get_named<'n>(
        &mut self,
        text: &str,
        reporter: bool,
        observer: bool,
        names: impl Iterator<Item = &'n str> + Clone,
        layout: &Layout,
    ) -> Result<Arc<Procedure>, ModelError> {
        if let Some(found) = self.compiled.get(text).and_then(|all| {
            all.iter().find(|c| {
                c.reporter == reporter
                    && c.observer == observer
                    && c.inputs.iter().map(String::as_str).eq(names.clone())
            })
        }) {
            return Ok(found.procedure.clone());
        }
        let inputs: Vec<&str> = names.collect();
        let inputs = inputs.as_slice();
        let source = match (reporter, inputs.is_empty()) {
            (true, true) => format!("to-report {REPORTER}\nreport (\n{text}\n)\nend\n"),
            (true, false) => format!(
                "to-report {REPORTER} [ {} ]\nreport (\n{text}\n)\nend\n",
                inputs.join(" ")
            ),
            (false, true) => commands_source(text),
            (false, false) => format!("to {COMMANDS} [ {} ]\n{text}\nend\n", inputs.join(" ")),
        };
        #[cfg(feature = "jit")]
        let _store = crate::closure::JitScope::enter(self.jit.clone());
        let (procedure, unsupported) = compile::compile_snippet(
            &source,
            &Scope {
                language: &self.language,
                structure: &self.structure,
                interface_globals: &self.interface_globals,
                layout,
                observer,
                snippet: true,
                model: false,
                netlogo_let_quirk: self.netlogo_let_quirk,
            },
        )?;
        if let Some(u) = unsupported.first() {
            return Err(ModelError::Runtime(eval::unsupported(&u.name)));
        }
        let procedure = Arc::new(procedure);
        self.compiled
            .entry(text.to_owned())
            .or_default()
            .push(Compiled1 {
                reporter,
                observer,
                inputs: inputs.iter().map(|s| (*s).to_owned()).collect(),
                procedure: procedure.clone(),
            });
        Ok(procedure)
    }
}

/// A model's compiled code: its declarations, the interface's globals (upper case), the
/// layout of the world's variables, and the program with its plots' code.
struct Compiled {
    native_blocks: Vec<NativeBlock>,
    library_notes: Vec<logos_syntax::library::Note>,
    structure: Structure,
    interface_globals: Vec<String>,
    layout: Layout,
    program: Program,
    /// The store the program's machine code goes to, when machine code is on.
    #[cfg(feature = "jit")]
    jit: Option<Arc<crate::closure::JitStore>>,
}

impl Model {
    /// A model from its sources (the code tab, then any `__includes` files), its interface,
    /// and its world's size and wrapping. The generator starts from `seed`, as a new NetLogo
    /// session's does from a seed of its own.
    pub fn new(
        language: Arc<Language>,
        sources: &[&str],
        interface: &Interface,
        topology: Topology,
        seed: u32,
    ) -> Result<Model, ModelError> {
        let Compiled {
            native_blocks,
            library_notes,
            structure,
            interface_globals,
            layout,
            program,
            #[cfg(feature = "jit")]
            jit,
        } = Model::compile_code(
            &language,
            sources,
            interface,
            true,
            #[cfg(feature = "jit")]
            None,
        )?;
        let mut world = World::new(topology, layout, seed);
        for (name, value) in &interface.globals {
            let i = world
                .global_index(name)
                .ok_or_else(|| ModelError::NoSuchGlobal(name.clone()))?;
            world.set_global(i, value.clone());
        }
        let plots: Vec<PlotState> = interface.plots.iter().map(PlotState::new).collect();
        let profiler = structure
            .extensions
            .iter()
            .any(|e| e.eq_ignore_ascii_case("profiler"))
            .then(Box::default);
        let fixed_clock = crate::eval::FixedClock::from_env();
        Ok(Model {
            world,
            program: Arc::new(program),
            native_blocks,
            library_notes,
            io: Io {
                snippets: Some(Snippets {
                    language,
                    structure,
                    interface_globals,
                    compiled: HashMap::default(),
                    recent: Default::default(),
                    last: None,
                    netlogo_let_quirk: true,
                    #[cfg(feature = "jit")]
                    jit,
                }),
                // The last plot is current when a model opens, as in NetLogo.
                current_plot: plots.len().checked_sub(1),
                timer_start: Some(
                    fixed_clock
                        .as_ref()
                        .map_or_else(crate::platform::Instant::now, |c| c.now()),
                ),
                fixed_clock,
                nw_context: None,
                plots,
                profiler,
                ..Io::default()
            },
            #[cfg(feature = "jit")]
            jit: None,
            netlogo_let_quirk: true,
            compiled_from: (
                sources.iter().map(|s| s.to_string()).collect(),
                interface.clone(),
            ),
        })
    }

    /// Turns machine code for this model's procedures on or off (the `jit` feature,
    /// `closure/jit.rs`): hot code is compiled to machine code as it runs, with the same
    /// results. The model's code is compiled again, on the same world, so it can be asked
    /// for at any time. `Err` says why machine code can't be made here, and leaves the model
    /// as it was; turning it off never fails. Off, the model runs on the tree, unless
    /// `LOGOS_NATIVE_CLOSURES` asks for the closures. The models LevelSpace has opened for
    /// this one are set the same way, and the ones it opens later.
    pub fn set_jit(&mut self, on: bool) -> Result<(), String> {
        #[cfg(not(feature = "jit"))]
        return if on {
            Err("this build of Logos was made without it".into())
        } else {
            Ok(())
        };
        #[cfg(feature = "jit")]
        return self.set_jit_here(on);
    }

    #[cfg(feature = "jit")]
    fn set_jit_here(&mut self, on: bool) -> Result<(), String> {
        if on && let Err(why) = crate::closure::jit_available() {
            return Err(why.into());
        }
        let has = self.io.snippets.as_ref().is_some_and(|s| s.jit.is_some());
        self.jit = Some(on);
        if let Some(ls) = self.io.ls.as_mut() {
            // A child that can't be compiled again keeps the code it has.
            ls.each_model(|child| drop(child.set_jit_here(on)));
        }
        if has == on {
            return Ok(());
        }
        self.compile_again()
    }

    /// Compiles the model's code again, on the same world.
    fn compile_again(&mut self) -> Result<(), String> {
        let (sources, interface) = self.compiled_from.clone();
        let sources: Vec<&str> = sources.iter().map(String::as_str).collect();
        match self.replace_code(&sources, &interface) {
            Ok(true) => Ok(()),
            Ok(false) => Err("the model's declarations changed".into()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Sets whether the model's code, and text it runs, has NetLogo 7.0.4's bug: an anonymous
    /// reporter's input with the name of a `let` from a block that has ended reads that `let`.
    /// On unless set off. The code is compiled again, on the same world. The models LevelSpace
    /// has opened for this one are set the same way, and the ones it opens later.
    pub fn set_netlogo_let_quirk(&mut self, on: bool) -> Result<(), String> {
        if let Some(ls) = self.io.ls.as_mut() {
            // A child that can't be compiled again keeps the code it has.
            ls.each_model(|child| drop(child.set_netlogo_let_quirk(on)));
        }
        if self.netlogo_let_quirk == on {
            return Ok(());
        }
        self.netlogo_let_quirk = on;
        let done = self.compile_again();
        if done.is_err() {
            self.netlogo_let_quirk = !on;
        }
        done
    }

    /// Whether the model's code has NetLogo's reporter input bug
    /// ([`Model::set_netlogo_let_quirk`]).
    pub fn netlogo_let_quirk(&self) -> bool {
        self.netlogo_let_quirk
    }

    /// Whether a model whose host doesn't say ([`Model::set_jit`]) gets machine code: in a
    /// build with the `jit` feature, as `LOGOS_JIT` says when it is set, and otherwise on
    /// under x86-64 Windows and Linux; and only where it can be made
    /// ([`Model::jit_available`]). A host shows this as its setting's value until one is
    /// chosen.
    pub fn jit_default() -> bool {
        #[cfg(not(feature = "jit"))]
        return false;
        #[cfg(feature = "jit")]
        return crate::closure::jit_enabled();
    }

    /// Whether this build and this process can make machine code; `Err` says why not.
    pub fn jit_available() -> Result<(), String> {
        #[cfg(not(feature = "jit"))]
        return Err("this build of Logos was made without it".into());
        #[cfg(feature = "jit")]
        return crate::closure::jit_available().map_err(str::to_owned);
    }

    /// What machine code the model has so far; `None` when it has none to make (machine code
    /// is off, or this build has none).
    pub fn jit_report(&self) -> Option<JitReport> {
        #[cfg(feature = "jit")]
        return self
            .io
            .snippets
            .as_ref()
            .and_then(|s| s.jit.as_ref())
            .map(|store| store.report());
        #[cfg(not(feature = "jit"))]
        return None;
    }

    /// The native blocks in the model's sources and whether each runs its native half or its
    /// plain one (and why, when it is the plain one).
    pub fn native_blocks(&self) -> &[NativeBlock] {
        &self.native_blocks
    }

    /// The shared libraries (`logos_syntax::library`) the model's sources include that Logos
    /// recognized by hash, with what runs natively and what runs as written. Empty for a model
    /// that includes none.
    pub fn library_notes(&self) -> &[logos_syntax::library::Note] {
        &self.library_notes
    }

    /// The plots with their pens and points (`plot`, `histogram` and the rest).
    pub fn plots(&self) -> &[PlotState] {
        &self.io.plots
    }

    /// Installs new code, as NetLogo's Check button does, when it declares the same globals,
    /// variables and breeds: the world is kept and the new procedures run on it. True when it
    /// was installed; false when the declarations differ, which leaves the model unchanged.
    pub fn replace_code(
        &mut self,
        sources: &[&str],
        interface: &Interface,
    ) -> Result<bool, ModelError> {
        let language = self
            .io
            .snippets
            .as_ref()
            .expect("a model compiles snippets")
            .language
            .clone();
        let compiled = Model::compile_code(
            &language,
            sources,
            interface,
            self.netlogo_let_quirk,
            #[cfg(feature = "jit")]
            self.jit,
        )?;
        if compiled.layout != *self.world.layout() {
            return Ok(false);
        }
        self.compiled_from = (
            sources.iter().map(|s| s.to_string()).collect(),
            interface.clone(),
        );
        self.program = Arc::new(compiled.program);
        self.native_blocks = compiled.native_blocks;
        self.library_notes = compiled.library_notes;
        self.io.snippets = Some(Snippets {
            language,
            structure: compiled.structure,
            interface_globals: compiled.interface_globals,
            compiled: HashMap::default(),
            recent: Default::default(),
            last: None,
            netlogo_let_quirk: self.netlogo_let_quirk,
            #[cfg(feature = "jit")]
            jit: compiled.jit,
        });
        if self
            .io
            .current_plot
            .is_some_and(|i| i >= self.program.plots.len())
        {
            self.io.current_plot = None;
        }
        Ok(true)
    }

    fn compile_code(
        language: &Arc<Language>,
        sources: &[&str],
        interface: &Interface,
        netlogo_let_quirk: bool,
        #[cfg(feature = "jit")] wanted: Option<bool>,
    ) -> Result<Compiled, ModelError> {
        // Each compiled model has a store of its own for its machine code, when the host
        // asked for it, or `LOGOS_JIT` does and the host didn't say.
        #[cfg(feature = "jit")]
        let _wanted = crate::closure::JitWant::enter(wanted);
        #[cfg(feature = "jit")]
        let jit = crate::closure::JitStore::new();
        #[cfg(feature = "jit")]
        let _store = crate::closure::JitScope::enter(jit.clone());
        // The native engine compiles the native half of each intact native block, with every
        // line and offset where the file has it (`logos_syntax::native`).
        let views: Vec<_> = sources
            .iter()
            .map(|s| logos_syntax::native::view(s))
            .collect();
        let native_blocks: Vec<NativeBlock> = views
            .iter()
            .enumerate()
            .flat_map(|(source, v)| {
                v.blocks.iter().map(move |block| NativeBlock {
                    source,
                    block: block.clone(),
                })
            })
            .collect();
        let sources: Vec<&str> = views.iter().map(|v| v.code.as_ref()).collect();
        // A hidden library primitive is the engine's own: a model's text may not use one.
        let registry = logos_syntax::library::Registry::shipped();
        if let Some((_, span, name)) = logos_syntax::library::reserved_uses(&sources, registry)
            .into_iter()
            .next()
        {
            return Err(compile::CompileError::Syntax(vec![logos_syntax::SyntaxError {
                span,
                message: format!(
                    "{name} is a hidden primitive of the engine's own, which a model's text may not use"
                ),
            }])
            .into());
        }
        // A recognized shared library has each procedure with a proven native version swapped
        // for a stub that calls it; any other model is unchanged (`logos_syntax::library`).
        let library = logos_syntax::library::view(&sources, registry);
        let library_notes = library.notes;
        let sources: Vec<&str> = library.code.iter().map(|c| c.as_ref()).collect();
        let sources = &sources[..];
        let structure = structure_of(sources.iter().copied());
        let interface_globals: Vec<String> = interface
            .globals
            .iter()
            .map(|(name, _)| name.to_ascii_uppercase())
            .collect();
        // The structure of each source first, as NetLogo reads it: a second `globals` or a
        // repeated breed name is reported as NetLogo words it, before the world's layout is
        // made (which refuses a name declared twice in its own words).
        for source in sources {
            let errors = logos_syntax::parse(source).errors;
            if !errors.is_empty() {
                return Err(compile::CompileError::Syntax(errors).into());
            }
        }
        // Then the declared names, as NetLogo checks them: a global, an agent variable, a
        // breed or a procedure named after a primitive, a constant, a keyword, a built-in
        // variable or another declared name (`logos_syntax::declaration_error`).
        if let Some((_, error)) = logos_syntax::declaration_error(language, sources) {
            return Err(compile::CompileError::Syntax(vec![error]).into());
        }
        let layout = Layout::new(&structure, &interface_globals)?;
        let scope = Scope {
            language,
            structure: &structure,
            interface_globals: &interface_globals,
            layout: &layout,
            observer: false,
            snippet: false,
            model: false,
            netlogo_let_quirk,
        };
        let model_scope = Scope {
            model: true,
            ..Scope { ..scope }
        };
        let mut program = compile::compile(sources, &model_scope)?;
        // A model that includes `logos-time.nls` as Logos writes it runs the engine's queue in
        // place of the file's procedures.
        if sources.iter().any(|s| time::is_shim(s)) {
            time::install(&mut program);
        }
        // Each piece of plot code is compiled as commands of its own, with its pen.
        type Pieces = Vec<(Option<usize>, Procedure)>;
        let compile_all = |texts: Vec<(Option<usize>, &String)>,
                           unsupported: &mut Vec<Unsupported>|
         -> Result<Pieces, ModelError> {
            let mut out = Vec::new();
            for (pen, text) in texts.into_iter().filter(|(_, t)| !t.trim().is_empty()) {
                let (procedure, mut missing) =
                    compile::compile_snippet(&commands_source(text), &scope)?;
                unsupported.append(&mut missing);
                out.push((pen, procedure));
            }
            Ok(out)
        };
        for plot in &interface.plots {
            let setup = std::iter::once((None, &plot.setup))
                .chain(plot.pens.iter().enumerate().map(|(i, p)| (Some(i), &p.0)))
                .collect();
            let update = std::iter::once((None, &plot.update))
                .chain(plot.pens.iter().enumerate().map(|(i, p)| (Some(i), &p.1)))
                .collect();
            let setup = compile_all(setup, &mut program.unsupported)?;
            let update = compile_all(update, &mut program.unsupported)?;
            program.plots.push(PlotCode {
                name: plot.name.clone(),
                setup,
                update,
            });
        }
        // The profiler counts calls, so a model that uses it keeps every one.
        if !structure
            .extensions
            .iter()
            .any(|e| e.eq_ignore_ascii_case("profiler"))
        {
            crate::closure::write_out_calls(&mut program);
            crate::closure::mark_steady(&mut program);
        }
        // The program's procedures are as they will run: machine code may call them directly.
        #[cfg(feature = "jit")]
        if let Some(store) = &jit {
            program.jit = store.bind(&program.procedures);
        }
        Ok(Compiled {
            native_blocks,
            library_notes,
            structure,
            interface_globals,
            layout,
            program,
            #[cfg(feature = "jit")]
            jit,
        })
    }

    /// Compiles commands, or a reporter, without running them, as running them would: an
    /// error here is the one running them would give first.
    pub fn compile(&mut self, text: &str, reporter: bool) -> Result<(), ModelError> {
        self.snippet(text, reporter).map(|_| ())
    }

    /// Where typed commands (or a reporter) start in the text they are compiled in, which
    /// compile errors' positions count from.
    pub fn snippet_offset(reporter: bool) -> usize {
        if reporter {
            format!("to-report {REPORTER}\nreport (\n").len()
        } else {
            format!("to {COMMANDS}\n").len()
        }
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    pub fn program(&self) -> &Program {
        &self.program
    }

    /// The primitives the model uses that the engine doesn't have. A model with any
    /// should open on NetLogo.
    pub fn unsupported(&self) -> &[Unsupported] {
        &self.program.unsupported
    }

    /// What `print`, `show`, `type` and `write` (and the `output-` forms) have written since
    /// the last `clear-all`.
    pub fn output(&self) -> &str {
        &self.io.output
    }

    /// A function that gets each piece of printed text as it is printed, with whether it is for
    /// the interface's output area (`output-print` and its kin) or the command center, as
    /// NetLogo's window shows it while code runs. `None` removes it.
    pub fn set_output_sink(&mut self, sink: Option<eval::Sink>) {
        self.io.sink = sink.map(eval::OutputSink);
    }

    /// A function called each time the code runs `display`, with the model as it is then, so
    /// a host can draw the world part way through the code as NetLogo's window does. `None`
    /// removes it.
    pub fn set_display_hook(&mut self, hook: Option<eval::Display>) {
        self.io.display = hook.map(eval::DisplayHook);
    }

    /// A view drawn while code runs, as NetLogo's continuous updates draw it: the host sets
    /// `due` (from a timer of its own) when it wants a frame, and at the next turn of a loop
    /// (`repeat`, `while`, `loop`, `foreach`) or of an `ask` the code calls `hook` with the model as it
    /// is then, and clears `due`. The hook reads the world as `display`'s does; it must not
    /// change it, so the run is the same with frames or without. Code in parallel mode's
    /// worker threads, and in machine code's own loops, doesn't stop for frames. `None`
    /// removes the hook; `due` then does nothing but get cleared.
    pub fn set_frame_hook(
        &mut self,
        due: Arc<std::sync::atomic::AtomicBool>,
        hook: Option<eval::Display>,
    ) {
        self.io.frame_due = due;
        self.io.frame = hook.map(eval::DisplayHook);
    }

    /// A flag the host sets to halt the code that is running, as NetLogo's Halt does: the
    /// next statement (or a `wait`) ends the code with [`eval::Error::Halted`], and so does
    /// all code after it until the host clears the flag.
    pub fn set_halt(&mut self, halt: Option<Arc<std::sync::atomic::AtomicBool>>) {
        self.io.halt = halt;
    }

    /// The live mouse of the host's view, which the mouse primitives read
    /// ([`crate::mouse`]). Without one they report false, false, 0 and 0, as NetLogo's
    /// workspace without a view does.
    pub fn set_mouse(&mut self, mouse: Option<Arc<crate::mouse::MouseInput>>) {
        self.io.mouse.set_live(mouse);
    }

    /// Starts a new mouse journal: the reads are counted from 0 again and the changes they see
    /// are kept from here ([`crate::mouse`]). Ends a replay that was under way.
    pub fn restart_mouse_journal(&mut self) {
        self.io.mouse.restart();
    }

    /// The changes the mouse reads saw since the journal started, each with the number of the
    /// read that first saw it.
    pub fn mouse_journal(&self) -> Vec<crate::mouse::MouseEntry> {
        self.io.mouse.journal().to_vec()
    }

    /// How many mouse reads the code made since the journal started.
    pub fn mouse_reads(&self) -> u64 {
        self.io.mouse.reads()
    }

    /// Replays a mouse journal: from here the reads report what `entries` say they saw, read
    /// for read, and not the live mouse, until [`Model::end_mouse_replay`]. A run that does
    /// what the recorded one did from where its journal started sees the same values.
    pub fn replay_mouse(&mut self, entries: Vec<crate::mouse::MouseEntry>) {
        self.io.mouse.replay(entries);
    }

    /// Ends a mouse replay: the reads come from the live mouse again.
    pub fn end_mouse_replay(&mut self) {
        self.io.mouse.end_replay();
    }

    /// Whether the mouse reads are the run's own (the default) or a host's look at the world,
    /// such as a monitor's reporter, which a replay doesn't repeat: those read the mouse without
    /// counting the read or journaling what it saw. Gives the setting it had.
    pub fn set_mouse_counting(&mut self, on: bool) -> bool {
        self.io.mouse.set_counting(on)
    }

    /// Whether a mouse journal is being replayed.
    pub fn replaying_mouse(&self) -> bool {
        self.io.mouse.replaying()
    }

    /// The replayed journal's entries the reads applied since the last call, for a host that
    /// shows where replayed clicks were.
    pub fn take_replayed_mouse(&mut self) -> Vec<crate::mouse::MouseEntry> {
        self.io.mouse.take_applied()
    }

    /// What `export-view` calls to write the view: the host that draws it gives it. Without
    /// one, `export-view` is an error that says the view isn't drawn here.
    pub fn set_view_exporter(&mut self, exporter: Option<eval::ViewExporter>) {
        self.io.view_exporter = exporter.map(eval::ViewExporterBox);
    }

    /// The host that asks the user the `user-*` primitives' questions (the app). Without one,
    /// `user-message` prints its message and the others fail with an error that says they
    /// need the app.
    pub fn set_user_dialog(&mut self, dialog: Option<eval::UserDialog>) {
        self.io.user_dialog = dialog.map(eval::UserDialogBox);
    }

    /// The model's turtle shapes, which `shapes` reports: "default" first, which NetLogo has
    /// when the model defines no shapes, then the others in alphabetical order, whatever the
    /// file's order (NetLogo 7.0.4, measured: `tests/evaluator.rs`). Random Seed Example's
    /// `one-of shapes` picked "bird 2" for NetLogo's "bird" with "default" sorted in among them.
    pub fn set_shapes(&mut self, names: impl IntoIterator<Item = String>) {
        self.io.shapes = eval::ShapeNames::new(default_first(names));
        self.io.shapes_given.0 = true;
    }

    /// The model's link shapes, which `link-shapes` reports, in the order of
    /// [`Model::set_shapes`] (NetLogo 7.0.4, measured: shapes stored as zeta, default, cut,
    /// alpha are `[default alpha cut zeta]`).
    pub fn set_link_shapes(&mut self, names: impl IntoIterator<Item = String>) {
        self.io.link_shapes = eval::ShapeNames::new(default_first(names));
        self.io.shapes_given.1 = true;
    }

    /// The host that plays the `sound` extension's notes and sound files (the app), as
    /// NetLogo's window opens a synthesizer for it. Without one, as in NetLogo run headless,
    /// nothing sounds. A new player starts with every channel playing the piano.
    pub fn set_sound_player(&mut self, player: Option<eval::SoundPlayer>) {
        self.io.sound =
            player.map(|p| Box::new(crate::prims::sound::Channels::new(eval::SoundPlayerBox(p))));
    }

    /// The host that opens the `vid` extension's movies and cameras (the app), as NetLogo's
    /// window opens them. Without one, as in NetLogo run headless, there are no cameras and no
    /// movies; the recorder works either way.
    pub fn set_video_host(&mut self, host: Option<Box<dyn crate::prims::VideoHost>>) {
        self.io.video_host = host.map(crate::prims::vid::VideoHostBox);
    }

    /// The Pythons the `py` extension uses before it looks as NetLogo does: the
    /// project's, then Logos's from Settings. Without them, as in the command line without a
    /// project, `py:python3` finds one as NetLogo does without a saved path.
    pub fn set_python(&mut self, python: crate::prims::PythonSetting) {
        self.io.python = python;
    }

    /// The resources bundled in the model file (NetLogo 7), in file order: each one's name and
    /// its data as the file holds it, which the `resource` extension reports.
    pub fn set_resources(&mut self, resources: Vec<(String, String)>) {
        self.io.resources = resources;
    }

    /// The HubNet activity's client interface, which a client that logs in to the server
    /// `hubnet-reset` starts is sent (the model file's, [`logos_hubnet::Interface::of`]), and
    /// the font size of the model's view, which the clients' views take. Without one, as for
    /// code with no model file, the clients get an interface with nothing in it.
    pub fn set_hubnet_interface(&mut self, interface: logos_hubnet::Interface, font_size: i32) {
        match &mut self.io.hubnet {
            Some(h) => h.set_interface(interface, font_size),
            None => {
                self.io.hubnet = Some(Box::new(crate::prims::hubnet::HubNet::new(
                    interface, font_size,
                )))
            }
        }
    }

    /// Sends HubNet's clients the world's changes, when `hubnet-reset` started a server: the
    /// host calls it when it draws its own view, as NetLogo's window sends the clients the
    /// world each time it draws.
    pub fn hubnet_view_update(&mut self) {
        let Io {
            hubnet,
            drawing_exporter,
            perspective,
            ..
        } = &mut self.io;
        if let Some(h) = hubnet {
            h.update_view(&self.world, *perspective, drawing_exporter.as_mut());
        }
    }

    /// Takes another model's HubNet, its server and clients among it, as when a model's code
    /// is replaced by a model built anew.
    pub fn take_hubnet(&mut self, from: &mut Model) {
        if from.io.hubnet.is_some() {
            self.io.hubnet = from.io.hubnet.take();
        }
    }

    /// The port HubNet's server listens on, once `hubnet-reset` started it.
    pub fn hubnet_port(&self) -> Option<u16> {
        self.io.hubnet.as_ref().and_then(|h| h.port())
    }

    /// The names of the clients logged in to HubNet's server, in the order they logged in.
    pub fn hubnet_clients(&self) -> Vec<String> {
        self.io
            .hubnet
            .as_ref()
            .map(|h| h.clients())
            .unwrap_or_default()
    }

    /// Has each HubNet server `hubnet-reset` starts, and the one running, tell `watch` of its
    /// port and clients ([`logos_hubnet::Watch`]), for a host that shows them. Set after
    /// [`Model::set_hubnet_interface`].
    pub fn set_hubnet_watch(&mut self, watch: logos_hubnet::Watch) {
        if let Some(h) = &mut self.io.hubnet {
            h.set_watch(watch);
        }
    }

    /// Kicks a client off HubNet's server, for a host's Control Center: the client is told
    /// "Kicked from Control Center." (as `hubnet-kick-all-clients` tells it) and the model gets
    /// its exit message. False when no server runs or no client of that name is logged in.
    pub fn hubnet_kick(&self, client: &str) -> bool {
        self.io.hubnet.as_ref().is_some_and(|h| h.kick(client))
    }

    /// The BehaviorSpace run the model is in, which `behaviorspace-run-number` and
    /// `behaviorspace-experiment-name` report: its number and its experiment's name; `None`
    /// outside BehaviorSpace (0 and "").
    pub fn set_behaviorspace(&mut self, run: Option<(u64, String)>) {
        self.io.behaviorspace = run;
    }

    /// Whether `tick` updates the plots, as it does unless this turns it off. Off is how headless
    /// BehaviorSpace runs a model without `--update-plots`: only `tick` leaves the plots alone;
    /// `reset-ticks`, `setup-plots`, `update-plots` and `plot` do all they do otherwise (NetLogo
    /// 7.0.4, measured: `tests/plot_updates.rs` in `logos-experiment`).
    pub fn set_plot_updates(&mut self, on: bool) {
        self.io.tick_skips_plots = !on;
    }

    /// How the view looks at the world (`watch`, `follow`, `ride`).
    pub fn perspective(&self) -> eval::Perspective {
        self.io.perspective
    }

    /// The folder file names in the model's code are found in, as NetLogo finds them in the
    /// model's own folder (`file-open`, `file-exists?`). Without one they are taken as they are.
    pub fn set_directory(&mut self, directory: impl Into<PathBuf>) {
        let directory = directory.into();
        #[cfg(feature = "llm-and-publishing")]
        {
            self.io.model_dir = Some(directory.clone());
        }
        self.io.directory = Some(directory);
    }

    /// The model's file name (without its folder), which `export-world` and the other export
    /// primitives write on their second line, as NetLogo does; without one they write "null".
    pub fn set_file_name(&mut self, name: Option<String>) {
        self.io.file_name = name;
    }

    /// Whether the model has an output area: its text is kept apart for `export-output` and
    /// `export-world` ("OUTPUT"), and `clear-output` clears it.
    pub fn set_output_area(&mut self, has: bool) {
        self.io.area = has.then(String::new);
    }

    /// The names of the interface's variables (sliders, switches, choosers) that `export-plot`
    /// and `export-all-plots` write, with their values, under "MODEL SETTINGS".
    pub fn set_model_settings(&mut self, names: Vec<String>) {
        self.io.model_settings = names;
    }

    /// The host's picture of the drawing, which `export-world` writes in a world file's
    /// "DRAWING" section. Without one, a world file has no drawing.
    pub fn set_drawing_exporter(&mut self, exporter: Option<eval::DrawingExporter>) {
        self.io.drawing_exporter = exporter.map(eval::DrawingExporterBox);
    }

    /// Parallel mode. `Some` runs each `ask` whose agents are independent on up
    /// to that many threads ([`crate::parallel`]): the results are the same for any number of
    /// threads. In the exact mode they are NetLogo's, as asks whose agents draw random numbers
    /// run as NetLogo runs them; in the fast mode those asks run on several threads too, each
    /// agent drawing from a generator of its own, and differ from NetLogo's where the agents
    /// draw. `None`, the default, runs every ask as NetLogo does. Turning it on starts its
    /// threads, which is the only way this can fail.
    pub fn set_parallel(&mut self, parallel: Option<Parallel>) -> Result<(), ModelError> {
        self.io.parallel = match parallel {
            Some(p) => {
                Some(Runner::new(p).map_err(|e| ModelError::Runtime(eval::Error::runtime(e)))?)
            }
            None => None,
        };
        Ok(())
    }

    /// Parallel mode's settings, when it is on.
    pub fn parallel(&self) -> Option<Parallel> {
        self.io.parallel.as_ref().map(Runner::settings)
    }

    /// What parallel mode has done since it was turned on.
    pub fn parallel_stats(&self) -> Option<ParallelStats> {
        self.io.parallel.as_ref().map(|r| r.stats().clone())
    }

    /// The GPU `diffuse` and `diffuse4` run on, or `None`, the default, for the
    /// CPU. The results are the same, bit for bit ([`crate::gpu`]). One GPU can serve several
    /// models.
    #[cfg(feature = "gpu")]
    pub fn set_gpu(&mut self, gpu: Option<Arc<crate::gpu::Gpu>>) {
        self.io.gpu = gpu.map(|gpu| crate::gpu::GpuMode {
            gpu,
            stats: Default::default(),
        });
    }

    /// How many diffusions ran on the GPU, and why the others ran on the CPU, since the GPU
    /// was set.
    #[cfg(feature = "gpu")]
    pub fn gpu_stats(&self) -> Option<crate::gpu::GpuStats> {
        self.io.gpu.as_ref().map(|g| g.stats.clone())
    }

    fn snippet(&mut self, text: &str, reporter: bool) -> Result<Arc<Procedure>, ModelError> {
        self.io
            .snippets
            .as_mut()
            .expect("a model compiles snippets")
            .get_observer(text, reporter, self.world.layout())
    }

    /// Runs commands as the observer, as one NetLogo job: a command, a once button's press,
    /// a BehaviorSpace step. True if they ended with `stop`, which ends a forever button: their
    /// own `stop`, or that of a procedure they call directly.
    ///
    /// NetLogo keeps `every`'s times per job, so the observer's `every` runs its commands the
    /// first time in each job; a forever button's iterations are one job
    /// ([`Model::run_in_job`]).
    pub fn run(&mut self, commands: &str) -> Result<bool, ModelError> {
        self.run_in_job(commands, &mut EveryTimes::default())
    }

    /// Runs commands as the observer as part of the job whose `every` times are `times`: the
    /// iterations of a forever button's run share them (NetLogo's GUI runs a forever button as
    /// one job), while commands run in between with [`Model::run`] have their own and leave
    /// these alone.
    pub fn run_in_job(
        &mut self,
        commands: &str,
        times: &mut EveryTimes,
    ) -> Result<bool, ModelError> {
        // Taken out while they run, and put back for the next iteration: nothing is counted up
        // or down for a button that does next to nothing.
        let last = self
            .io
            .snippets
            .as_mut()
            .expect("a model compiles snippets")
            .take_commands(commands, self.world.layout())?;
        // The job's times are the machine's while it runs, and those of the job this one runs
        // inside, if any, wait in `times`.
        swap_times(&mut self.io.every_observer, &mut times.0);
        // The machine's spare frames and slots go from one iteration to the next.
        let mut m = Machine::with_spares(&self.program, &mut self.world, &mut self.io);
        let ran = m.run(&last.1);
        m.keep_spares();
        swap_times(&mut self.io.every_observer, &mut times.0);
        if let Some(snippets) = &mut self.io.snippets {
            snippets.last = Some(last);
        }
        Ok(ran?)
    }

    /// Sets how the host opens a model file for the `ls` extension's `ls:create-models`;
    /// without one, LevelSpace can't make children. Children get the same.
    pub fn set_model_opener(&mut self, opener: Option<crate::prims::ModelOpener>) {
        self.io.model_opener = opener.map(crate::prims::Opener);
    }

    /// Runs LevelSpace's code in this model as the observer: commands, or a reporter whose
    /// value it gives, with these inputs by name. When `local`, the generator is left as it
    /// was: the parent's code runs with local randomness, in a plot or as a reading of the
    /// model, and NetLogo's child then draws from a copy of its generator, as do the children
    /// it reads in turn.
    pub(crate) fn call_text(
        &mut self,
        body: &str,
        reporter: bool,
        inputs: &[(&str, Value)],
        local: bool,
    ) -> Result<Value, ModelError> {
        let names: Vec<&str> = inputs.iter().map(|(n, _)| *n).collect();
        let procedure = self
            .io
            .snippets
            .as_mut()
            .expect("a model compiles snippets")
            .get(body, reporter, &names, self.world.layout())?;
        let program = self.program.clone();
        let saved = local.then(|| self.world.rng().clone());
        let copied = std::mem::replace(&mut self.io.generator_copied, local);
        let values: Vec<Value> = inputs.iter().map(|(_, v)| v.clone()).collect();
        let mut m = Machine::new(&program, &mut self.world, &mut self.io);
        let result = m.call(&procedure, values, reporter);
        self.io.generator_copied = copied;
        if let Some(saved) = saved {
            self.world.rng().put_back(saved);
        }
        Ok(result?)
    }

    /// A reporter's value as a reading of the model (an experiment's metric, a monitor), which
    /// never changes a run: it draws from a copy of the generator, which is put back after, and
    /// the LevelSpace children it reads, nested ones too, draw from copies of theirs (NetLogo
    /// 7.0.4, measured: `crates/logos-experiment/tests/levelspace_readings.rs`).
    pub fn observe(&mut self, reporter: &str) -> Result<Value, ModelError> {
        let saved = self.world.rng().clone();
        let copied = std::mem::replace(&mut self.io.generator_copied, true);
        let value = self.report(reporter);
        self.io.generator_copied = copied;
        *self.world.rng() = saved;
        value
    }

    /// Whether the model's code loads an extension (`extensions [ ls ]`).
    pub(crate) fn uses_extension(&self, name: &str) -> bool {
        self.io.snippets.as_ref().is_some_and(|s| {
            s.structure
                .extensions
                .iter()
                .any(|e| e.eq_ignore_ascii_case(name))
        })
    }

    /// The world as `export-world` writes it (`workspace.exportWorld`).
    pub fn world_file(&mut self) -> String {
        let program = self.program.clone();
        let mut m = Machine::new(&program, &mut self.world, &mut self.io);
        m.world_file()
    }

    /// Evaluates a reporter as the observer.
    pub fn report(&mut self, reporter: &str) -> Result<Value, ModelError> {
        let procedure = self.snippet(reporter, true)?;
        let program = self.program.clone();
        let mut m = Machine::new(&program, &mut self.world, &mut self.io);
        Ok(m.report(&procedure)?)
    }
}

/// Shape names as `shapes` and `link-shapes` report them: "default" first, then the others in
/// alphabetical order.
fn default_first(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut names: Vec<String> = names.into_iter().filter(|n| n != "default").collect();
    names.sort();
    names.dedup();
    names.insert(0, "default".into());
    names
}
