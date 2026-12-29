//! The interpreter: runs a compiled program ([`crate::code`]) on a [`World`].
//!
//! Statements run in order and say how they ended ([`Flow`]): normally, with `stop`, or with
//! `report` and its value. Each runs in an [`Env`]: the agent running it (`self`), the agent
//! that asked it to (`myself`), and the frames of the local variables in scope. Errors and the
//! death of the running agent end code early ([`Error`]).
//!
//! `stop` ends the procedure it is in, or for an agent in `ask` (or `create-turtles`,
//! `sprout`, `hatch`), that agent's commands. `die` ends everything the dying agent was running,
//! up to the `ask` that started it. `stop` and `report` inside an anonymous command end the
//! procedure around it. Not verified: whether NetLogo 7 ends only the anonymous command instead.

use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use crate::platform::Instant;

use crate::code::{
    AgentVar, Lambda, LambdaBody, Node, Pattern, Place, Procedure, Program, Slot, Stmt, StmtKind,
};
use crate::compile::CompileError;
use crate::dump::describe;
use crate::model::{ModelError, Snippets};
use crate::parallel::Runner;
use crate::prims::{Files, Prim, Schedule};
use crate::random::RandomError;
use crate::value::{Agent, AgentSet, Closure, PatchId, Value, Who};
use crate::world::{LinkVar, TurtleVar, World, WorldError};

/// Why code stopped before its end, other than `stop` and `report`.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// A runtime error, with a message in NetLogo's words where it has one; kept behind a
    /// pointer, so a result that may be an error stays two words and is returned in registers.
    Runtime(Box<String>),
    /// The agent running the code died (`die`), which ends what it was running.
    Died,
    /// The host halted the code ([`crate::Model::set_halt`]), as NetLogo's Halt does.
    /// `carefully` doesn't catch it.
    Halted,
    /// `stop` in an anonymous procedure run by the agent that runs the procedure around it:
    /// NetLogo ends that whole procedure, through any `ask`, `foreach` or loop in between.
    StopProcedure,
    /// `stop` in the commands `run` was given as text. NetLogo unwinds it past procedure calls,
    /// `if`, `repeat`, `while`, `loop` and the text itself, to the nearest of: the commands of
    /// an `ask` (one agent's, and those of `hatch`, `sprout` and `create-turtles`), an anonymous
    /// command being run, the commands of `carefully` (not its handler), of
    /// `with-local-randomness` and of `without-interruption`, a reporter procedure (which then
    /// fails to report), or the whole command, which it ends without an error.
    StopRun,
}

impl Error {
    pub fn runtime(message: impl Into<String>) -> Error {
        Error::Runtime(Box::new(message.into()))
    }

    /// A Java exception NetLogo does not turn into an error of its own, which ends the command
    /// and which `carefully` does not catch (probed 2026-12-03: `time:show` with a pattern that
    /// needs a zone, a reserved character in a pattern): its message is `class: text`, as
    /// NetLogo shows it (`java.time.DateTimeException: Unable to extract ZoneId …`). `class` is
    /// the full class name and must start with `java.`, which is what `carefully` looks at.
    pub fn java(class: &str, message: &str) -> Error {
        debug_assert!(class.starts_with("java."));
        Error::runtime(format!("{class}: {message}"))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Runtime(m) => f.write_str(m),
            Error::Died => f.write_str("the agent died"),
            Error::Halted => f.write_str("The model was halted."),
            Error::StopProcedure => f.write_str("STOP ended the procedure."),
            Error::StopRun => f.write_str("STOP ended the commands of RUN."),
        }
    }
}

impl std::error::Error for Error {}

impl From<WorldError> for Error {
    fn from(e: WorldError) -> Error {
        Error::runtime(e.to_string())
    }
}

impl From<RandomError> for Error {
    fn from(e: RandomError) -> Error {
        Error::runtime(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// How a list of statements ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Flow {
    Next,
    Stop,
    Report(Value),
}

pub type Exec = Result<Flow>;

/// The local variables of one call of a procedure or anonymous procedure. Anonymous procedures
/// keep the frames of the code around them, so frames are shared.
pub type Frame = Arc<Mutex<Vec<Value>>>;

pub(crate) fn new_frame(size: usize) -> Frame {
    Arc::new(Mutex::new(vec![Value::ZERO; size]))
}

pub(crate) fn lock(frame: &Frame) -> MutexGuard<'_, Vec<Value>> {
    frame.lock().unwrap_or_else(|e| e.into_inner())
}

/// What `map`, `filter`, `reduce`, `sort-by` and `n-values` call for each item or
/// pair: an anonymous procedure made into a value.
#[derive(Clone, Copy)]
pub(crate) enum Callee<'a> {
    Closure(&'a Closure),
    /// One written in place in a procedure whose locals are in slots, which runs in those
    /// slots (`closure/inline.rs`).
    Inline(&'a crate::closure::Inline),
}

/// The error of a call of an anonymous procedure with fewer inputs than it takes; extra
/// inputs are ignored.
pub(crate) fn too_few_inputs(params: usize, got: usize) -> Error {
    Error::runtime(format!(
        "anonymous procedure expected {} input{}, but only got {}",
        params,
        if params == 1 { "" } else { "s" },
        got
    ))
}

/// What code runs with.
#[derive(Clone, Copy)]
pub struct Env<'f> {
    /// The agent running the code: `self`.
    pub agent: Agent,
    /// The agent that asked it to: `myself`.
    pub myself: Option<Agent>,
    /// The procedure's frame, then one for each anonymous procedure the code is in.
    pub frames: &'f [Frame],
}

impl<'f> Env<'f> {
    pub(crate) fn with_agent(self, agent: Agent) -> Env<'f> {
        Env {
            agent,
            myself: Some(self.agent),
            frames: self.frames,
        }
    }
}

/// What code changes and uses outside the world: the text it prints, which plot is current,
/// the files it reads, the compiler for the strings `run` and `runresult` get, the events
/// and interrupts of `logos-time.nls`, parallel mode's threads and the GPU.
/// The names of a model's shapes, and the list that `shapes` or `link-shapes` reports, made
/// once: a model that asks every turtle for `one-of shapes` reads it thousands of times a step.
#[derive(Debug)]
pub(crate) struct ShapeNames {
    names: Vec<String>,
    list: Value,
}

impl ShapeNames {
    pub(crate) fn new(names: Vec<String>) -> Self {
        let list = Value::list(names.iter().map(|s| Value::string(s)).collect());
        ShapeNames { names, list }
    }

    pub(crate) fn list(&self) -> Value {
        self.list.clone()
    }

    /// Whether a shape has the name, in any case.
    pub(crate) fn has(&self, name: &str) -> bool {
        self.names.iter().any(|s| s.eq_ignore_ascii_case(name))
    }
}

/// "default" alone, which NetLogo has when the model defines no shapes.
impl Default for ShapeNames {
    fn default() -> Self {
        ShapeNames::new(vec!["default".into()])
    }
}

#[derive(Debug, Default)]
pub struct Io {
    pub output: String,
    /// Where printed text also goes as it is printed ([`crate::Model::set_output_sink`]).
    pub(crate) sink: Option<OutputSink>,
    /// What the host does when the code runs `display` ([`crate::Model::set_display_hook`]).
    pub(crate) display: Option<DisplayHook>,
    /// Set by the host to halt the code that is running ([`crate::Model::set_halt`]).
    pub(crate) halt: Option<Arc<AtomicBool>>,
    /// Set by the host when a frame of the view is due while code runs, and what it draws
    /// then ([`crate::Model::set_frame_hook`]).
    pub(crate) frame_due: Arc<AtomicBool>,
    pub(crate) frame: Option<DisplayHook>,
    /// The mouse primitives' input ([`crate::Model::set_mouse`]) and the journal of what they read.
    pub(crate) mouse: crate::mouse::MouseFeed,
    /// How the view looks at the world: `watch`, `follow` and `ride` set it.
    pub perspective: Perspective,
    /// When `reset-timer` last ran, or the model was made (`timer`).
    pub(crate) timer_start: Option<Instant>,
    /// The test clock, when `LOGOS_FIXED_CLOCK` asked for one ([`FixedClock`]); `None` otherwise,
    /// and then every clock is the real one.
    pub(crate) fixed_clock: Option<FixedClock>,
    /// The place of the `every` a compiled statement is about to run, as the written one's
    /// ([`Io::every_due`] keeps time by it); taken by the `every` that runs.
    pub(crate) every_site: Option<usize>,
    /// The context the code runs in, for `every`: 0 for the observer's own commands (its
    /// times are the job's), a new one for each agent each time an `ask` (or
    /// the like) runs its commands, as NetLogo's `every` starts again in each `ask`.
    pub(crate) context: u64,
    pub(crate) next_context: u64,
    /// When each `every` last ran its commands: the observer's in the job that runs now
    /// ([`crate::Model::run`] starts a job; a forever button's run keeps one across its
    /// iterations with [`crate::Model::run_in_job`]), and those of the most recent agent
    /// context.
    pub(crate) every_observer: std::collections::HashMap<usize, Instant>,
    pub(crate) every_agent: (u64, std::collections::HashMap<usize, Instant>),
    /// The BehaviorSpace run the code is in: its number and its experiment's name.
    pub(crate) behaviorspace: Option<(u64, String)>,
    /// The model's turtle shapes' names, which `shapes` reports.
    pub(crate) shapes: ShapeNames,
    /// The model's link shapes, which `link-shapes` reports ([`crate::Model::set_link_shapes`]).
    pub(crate) link_shapes: ShapeNames,
    /// Whether the host gave the model's turtle shapes and link shapes (`set_shapes`,
    /// `set_link_shapes`); only then is a shape that isn't among them an error.
    pub(crate) shapes_given: (bool, bool),
    /// The `nw` extension's context, its turtle set and link set: `turtles` and `links` when
    /// none was set.
    pub(crate) nw_context: Option<(crate::value::AgentSet, crate::value::AgentSet)>,
    /// How many vertices the `nw` extension's library has numbered for this model's lattices
    /// and small worlds (`logos_nw::generate::lattice_2d`).
    pub(crate) nw_vertices: u64,
    /// The `multiplex` extension's weight variable, context and last import
    /// (`prims/multiplex.rs`).
    pub(crate) multiplex: crate::prims::MultiplexState,
    /// Writes the view to a file for `export-view`, when the host draws one
    /// ([`crate::Model::set_view_exporter`]).
    pub(crate) view_exporter: Option<ViewExporterBox>,
    /// The host that asks the user the `user-*` primitives' questions; without one, as in the
    /// command line, `user-message` prints and the others fail.
    pub(crate) user_dialog: Option<UserDialogBox>,
    /// The current plot, by its place in [`Program::plots`] and [`Io::plots`].
    pub current_plot: Option<usize>,
    /// Each plot's ranges, pens and points.
    pub plots: Vec<crate::plots::PlotState>,
    /// The folder file names are found in: the model's ([`crate::Model::set_directory`]).
    pub directory: Option<PathBuf>,
    /// The folder the host gave first: the model's own, which `set-current-directory` can't
    /// change, and where the protected-data gate for `llm:` calls looks for datasets.
    #[cfg(feature = "llm-and-publishing")]
    pub(crate) model_dir: Option<PathBuf>,
    /// The model's file name, which the export primitives write in their files
    /// ([`crate::Model::set_file_name`]).
    pub file_name: Option<String>,
    /// The text of the model's output area, when it has one ([`crate::Model::set_output_area`]):
    /// what `output-print` and its kin wrote since `clear-output`, `clear-all` or
    /// `import-world`.
    pub(crate) area: Option<String>,
    /// The names of the interface's variables `export-plot` lists as the model's settings
    /// ([`crate::Model::set_model_settings`]).
    pub(crate) model_settings: Vec<String>,
    /// The host's picture of the drawing, for `export-world`
    /// ([`crate::Model::set_drawing_exporter`]).
    pub(crate) drawing_exporter: Option<DrawingExporterBox>,
    /// The files `file-open` has opened, and which of them is current.
    pub(crate) files: Files,
    pub snippets: Option<Snippets>,
    /// The events and state interrupts ([`crate::prims::time`]).
    pub(crate) schedule: Schedule,
    /// The `time` extension's schedule ([`crate::prims::EventSchedule`]).
    pub(crate) events: crate::prims::EventSchedule,
    /// Parallel mode ([`crate::parallel`]), when it is on.
    pub(crate) parallel: Option<Runner>,
    /// The `gis` extension's state ([`crate::prims::gis`]), once a `gis:` primitive has run.
    pub(crate) gis: Option<logos_geo::GisSpace>,
    /// The color `gis:draw` and its kin draw in, as given (black when none was).
    pub(crate) gis_color: Option<Value>,
    /// The `landscape` extension's settings, water and world ([`crate::prims::landscape`]),
    /// once a `landscape:` primitive has run.
    pub(crate) landscape: Option<Box<crate::prims::landscape::State>>,
    /// The `ls` extension's child models ([`crate::prims::LevelSpace`]), once an `ls:`
    /// primitive has run.
    pub(crate) ls: Option<Box<crate::prims::LevelSpace>>,
    /// How the host opens a model file for `ls:create-models`
    /// ([`crate::Model::set_model_opener`]).
    pub(crate) model_opener: Option<crate::prims::Opener>,
    /// How many `with-local-randomness` blocks the code is in, which LevelSpace's children
    /// follow.
    pub(crate) local_randomness: u32,
    /// Whether the code draws from a copy of the model's generator that is put back after it: a
    /// reading of the model ([`crate::Model::observe`]: an experiment's metric, a monitor, a look
    /// at the world at `display`), or a LevelSpace child's code run so. The children such code
    /// reads draw from copies of theirs too, as in NetLogo, whose readings run on a generator
    /// other than the model's own (`crates/logos-experiment/tests/levelspace_readings.rs`).
    pub(crate) generator_copied: bool,
    /// Whether the code runs on the plots' generator, the world's second: it does in a plot's
    /// code, but not in a `with-local-randomness` there.
    pub(crate) plotting: bool,
    /// Whether `tick` leaves the plots as they are ([`crate::Model::set_plot_updates`]).
    pub(crate) tick_skips_plots: bool,
    /// The model's generator as it was when the outermost `with-local-randomness` began: NetLogo
    /// starts every block, nested ones too, from a copy of it.
    pub(crate) local_main: Option<crate::rng::Generator>,
    /// The Python the `py` extension's `py:setup` started, while it runs.
    pub(crate) py: Option<Box<crate::prims::external::Process>>,
    /// The Pythons the host names for the `py` extension, and the notes about them
    /// already printed.
    pub(crate) python: crate::prims::PythonSetting,
    pub(crate) python_notes: Vec<String>,
    /// The `llm` extension's configurations, conversations and usage, once an `llm:`
    /// primitive has run.
    #[cfg(feature = "llm-and-publishing")]
    pub(crate) llm: Option<Box<crate::prims::llm::Llm>>,
    /// The R the `sr` extension's `sr:setup` started, while it runs.
    pub(crate) sr: Option<Box<crate::prims::external::Process>>,
    /// The `profiler` extension's tracer, there from the start when the model uses the
    /// extension, as NetLogo installs it ([`crate::prims::profiler`]).
    pub(crate) profiler: Option<Box<crate::prims::profiler::Tracer>>,
    /// The resources bundled in the model file, each one's name and data, which the
    /// `resource` extension reports ([`crate::Model::set_resources`]).
    pub(crate) resources: Vec<(String, String)>,
    /// The synthesizer's channels as the `sound` extension uses them, with the host's player
    /// ([`crate::Model::set_sound_player`]); `None` without one, when nothing sounds.
    pub(crate) sound: Option<Box<crate::prims::sound::Channels>>,
    /// The `arduino` extension's port and what the board sent, once an `arduino:` primitive
    /// has run.
    pub(crate) arduino: Option<Box<crate::prims::arduino::Arduino>>,
    /// The `gogo` extension's board, once a `gogo:` primitive has run.
    pub(crate) gogo: Option<Box<crate::prims::gogo::Gogo>>,
    /// The `vid` extension's source and recorder, once a `vid:` primitive has run.
    pub(crate) vid: Option<Box<crate::prims::vid::Vid>>,
    /// The host that opens the `vid` extension's movies and cameras
    /// ([`crate::Model::set_video_host`]); `None` without one, when there are none.
    pub(crate) video_host: Option<crate::prims::vid::VideoHostBox>,
    /// The `view2.5d` extension's windows, once a `view2.5d:` primitive has run.
    pub(crate) views: Option<Box<crate::prims::view25d::Views>>,
    /// HubNet: the activity's client interface, as the host gave it
    /// ([`crate::Model::set_hubnet_interface`]), and the server once `hubnet-reset` started
    /// it.
    pub(crate) hubnet: Option<Box<crate::prims::hubnet::HubNet>>,
    /// The GPU `diffuse` runs on ([`crate::gpu`]), when one is set.
    #[cfg(feature = "gpu")]
    pub(crate) gpu: Option<crate::gpu::GpuMode>,
    /// What the machine that last ran the observer's commands kept to use again
    /// ([`Machine::keep_spares`]), for the next one.
    pub(crate) spare: Spare,
    /// The procedures whose value is kept while the reporter that only reads runs, with the
    /// value ([`Machine::call_steady`]). Used again from one to the next.
    pub(crate) kept: Vec<(usize, Value)>,
}

/// The empty frames, lists and slots a machine keeps to use again, from one run of the
/// observer's commands to the next ([`Machine::with_spares`]): a forever button's iterations
/// then allocate them once, not once each. They hold no values; only their room is kept.
#[derive(Debug, Default)]
pub(crate) struct Spare {
    frames: Vec<Frame>,
    lists: Vec<Vec<Frame>>,
    agents: Vec<Agent>,
    slots: Vec<Value>,
}

/// How the view looks at the world (the NetLogo Dictionary, `watch`, `follow`, `ride`): from
/// above, or at a subject that has a spotlight on it (`watch`) or that the 2D view keeps at
/// its center (`follow` and `ride`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Perspective {
    #[default]
    Observe,
    Watch(Agent),
    Follow(Agent),
    Ride(Agent),
}

impl Perspective {
    /// The agent watched, followed or ridden.
    pub fn subject(self) -> Option<Agent> {
        match self {
            Perspective::Observe => None,
            Perspective::Watch(a) | Perspective::Follow(a) | Perspective::Ride(a) => Some(a),
        }
    }
}

/// Writes the view, as the host draws it, to a PNG file: the world, how the view looks at
/// it, and the file.
pub type ViewExporter =
    Box<dyn FnMut(&World, Perspective, &std::path::Path) -> std::result::Result<(), String> + Send>;

/// The view exporter [`Io`] keeps.
pub struct ViewExporterBox(pub ViewExporter);

/// The drawing layer as the host keeps it, for a world file (`export-world`): its width,
/// height and RGBA pixels (not premultiplied), or `None` when nothing is drawn.
pub type DrawingExporter = Box<dyn FnMut(&World) -> Option<(u32, u32, Vec<u8>)> + Send>;

/// The drawing exporter [`Io`] keeps.
pub struct DrawingExporterBox(pub DrawingExporter);

impl fmt::Debug for DrawingExporterBox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DrawingExporter")
    }
}

impl fmt::Debug for ViewExporterBox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ViewExporter")
    }
}

/// A question the model's code asks the user: `user-message`, `user-input`,
/// `user-yes-or-no?`, `user-one-of` (with its choices as text), `user-file`, `user-new-file`
/// and `user-directory`. The text is the value the code gave, as `print` shows it.
#[derive(Debug, Clone, PartialEq)]
pub enum UserRequest {
    Message(String),
    Input(String),
    YesOrNo(String),
    OneOf(String, Vec<String>),
    /// Whether a model may send text to a language model server (host and port), asked once
    /// per server (`llm-and-publishing`'s `llm:` primitives): the server, then the explanation. Answered
    /// with [`UserAnswer::YesOrNo`].
    LlmServer(String, String),
    File,
    NewFile,
    Directory,
}

/// The user's answer to a [`UserRequest`]: OK to a message, the text typed, yes or no, the
/// place of the choice in the list, a path or `None` when the file dialog was cancelled, or
/// `Halt`, which halts the code as NetLogo's Halt button does.
#[derive(Debug, Clone, PartialEq)]
pub enum UserAnswer {
    Ok,
    Text(String),
    YesOrNo(bool),
    Choice(usize),
    Path(Option<String>),
    Halt,
}

/// Asks the user a question and waits for the answer: a host with a window (the app).
pub type UserDialog = Box<dyn FnMut(UserRequest) -> UserAnswer + Send>;

/// The user dialog [`Io`] keeps.
pub struct UserDialogBox(pub UserDialog);

impl fmt::Debug for UserDialogBox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("UserDialog")
    }
}

/// Plays what the `sound` extension gives it: a host with an audio output (the app). For a
/// sound file it answers how long the file plays, or `None` when it can't play it.
pub type SoundPlayer = Box<dyn FnMut(crate::prims::SoundEvent) -> Option<Duration> + Send>;

/// The sound player [`Io`] keeps.
pub struct SoundPlayerBox(pub SoundPlayer);

impl fmt::Debug for SoundPlayerBox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SoundPlayer")
    }
}

/// A function that gets each piece of printed text as it is printed, and whether it is for the
/// interface's output area (`output-print` and its kin) rather than the command center.
pub type Sink = Box<dyn FnMut(&str, bool) + Send>;

/// The model part way through its code, at a `display`: what a host's display hook gets
/// ([`crate::Model::set_display_hook`]).
pub trait AtDisplay {
    /// The world as it is now.
    fn world(&mut self) -> &mut World;
    /// How the view looks at the world now.
    fn perspective(&self) -> Perspective;
    /// A reporter's value as the observer, with the random numbers left as they were, so
    /// asking never changes what the code does next.
    fn report(&mut self, reporter: &str) -> std::result::Result<Value, ModelError>;
}

/// A function the host gives to draw the world when the code runs `display`, as NetLogo's
/// window redraws its view there.
pub type Display = Box<dyn FnMut(&mut dyn AtDisplay) + Send>;

/// The display hook [`Io`] keeps.
pub struct DisplayHook(pub Display);

impl fmt::Debug for DisplayHook {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DisplayHook")
    }
}

impl AtDisplay for Machine<'_> {
    fn world(&mut self) -> &mut World {
        self.world
    }

    fn perspective(&self) -> Perspective {
        self.io.perspective
    }

    fn report(&mut self, reporter: &str) -> std::result::Result<Value, ModelError> {
        let saved = self.world.rng().clone();
        let copied = std::mem::replace(&mut self.io.generator_copied, true);
        let env = Env {
            agent: Agent::Observer,
            myself: None,
            frames: &[],
        };
        // Like the random numbers, the mouse reads of a look at the world at a `display` aren't
        // the run's own: a replay makes them at other times, or not at all.
        let counted = self.io.mouse.set_counting(false);
        let value = self.report_text(reporter, &[], None, env);
        self.io.mouse.set_counting(counted);
        self.io.generator_copied = copied;
        *self.world.rng() = saved;
        value.map_err(ModelError::Runtime)
    }
}

/// The output sink [`Io`] keeps.
pub struct OutputSink(pub Sink);

impl fmt::Debug for OutputSink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OutputSink")
    }
}

/// A clock for tests that must give the same answers every run: `every`, `wait` and `timer`
/// read it instead of the wall clock. It only moves when code moves it: by [`FixedClock::STEP`]
/// each time `every` looks at the time or a `wait` is polled, and by the whole time of a
/// `wait`, which doesn't sleep. So what the clock says depends on the code that ran, the same
/// in the tree, the closures and machine code. Off unless `LOGOS_FIXED_CLOCK` is set (to
/// anything but empty or 0), and then the engine says so once on its standard error.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FixedClock {
    base: Instant,
    seconds: f64,
}

impl FixedClock {
    /// What one look at the time moves the clock by, in seconds.
    pub(crate) const STEP: f64 = 0.05;

    /// The clock `LOGOS_FIXED_CLOCK` asks for, if it asks.
    pub(crate) fn from_env() -> Option<FixedClock> {
        Self::from_value(std::env::var("LOGOS_FIXED_CLOCK").ok().as_deref())
    }

    pub(crate) fn from_value(value: Option<&str>) -> Option<FixedClock> {
        let on = value.is_some_and(|v| !v.is_empty() && v != "0");
        if on {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| {
                eprintln!("logos-engine: fixed test clock in use (LOGOS_FIXED_CLOCK)")
            });
        }
        on.then(|| FixedClock {
            base: Instant::now(),
            seconds: 0.0,
        })
    }

    pub(crate) fn now(&self) -> Instant {
        self.base + Duration::from_secs_f64(self.seconds)
    }

    fn advance(&mut self, seconds: f64) {
        self.seconds += seconds;
    }
}

impl Io {
    /// The time now: the test clock's when there is one, else the wall clock's.
    pub(crate) fn now(&self) -> Instant {
        self.fixed_clock
            .as_ref()
            .map_or_else(Instant::now, FixedClock::now)
    }

    /// [`Io::now`] after a look at the time that moves the test clock on (the real clock
    /// moves by itself).
    pub(crate) fn now_polled(&mut self) -> Instant {
        if let Some(clock) = &mut self.fixed_clock {
            clock.advance(FixedClock::STEP);
        }
        self.now()
    }

    /// Writes printed text: to [`Io::output`], and to the sink when there is one.
    pub(crate) fn print(&mut self, text: &str, output_area: bool) {
        self.output.push_str(text);
        if output_area && let Some(area) = &mut self.area {
            area.push_str(text);
        }
        if let Some(sink) = &mut self.sink {
            (sink.0)(text, output_area);
        }
    }

    /// `every seconds`: whether the commands at `site` run now, as they do the first time in
    /// a context and then once more than `seconds` have passed since they last ran; if they
    /// do, the time is noted.
    pub(crate) fn every_due(&mut self, site: usize, seconds: f64) -> bool {
        let now = self.now_polled();
        let context = self.context;
        let times = if context == 0 {
            &mut self.every_observer
        } else {
            if self.every_agent.0 != context {
                self.every_agent = (context, std::collections::HashMap::new());
            }
            &mut self.every_agent.1
        };
        let due = times
            .get(&site)
            .is_none_or(|last| now.duration_since(*last).as_secs_f64() > seconds);
        if due {
            times.insert(site, now);
        }
        due
    }

    /// A context no code has run in yet.
    pub(crate) fn new_context(&mut self) -> u64 {
        self.next_context += 1;
        self.next_context
    }

    /// Whether the host has asked the running code to halt.
    pub(crate) fn halted(&self) -> bool {
        self.halt
            .as_ref()
            .is_some_and(|h| h.load(Ordering::Relaxed))
    }

    /// `wait`: sleeps for `seconds`, in short pieces so a halt ends it. A sleep ends a little
    /// late, so the last [`WATCHED`] of the wait watch the clock instead.
    pub(crate) fn wait(&mut self, seconds: f64) -> Result<()> {
        let seconds = if seconds.is_nan() {
            0.0
        } else {
            seconds.clamp(0.0, 1e9)
        };
        if let Some(clock) = &mut self.fixed_clock {
            // The test clock doesn't sleep: it moves by the time waited.
            if self
                .halt
                .as_ref()
                .is_some_and(|h| h.load(Ordering::Relaxed))
            {
                return Err(Error::Halted);
            }
            clock.advance(seconds);
            return Ok(());
        }
        let end = Instant::now() + Duration::from_secs_f64(seconds);
        loop {
            if self.halted() {
                return Err(Error::Halted);
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            match left.checked_sub(WATCHED) {
                Some(d) if !d.is_zero() => {
                    crate::platform::nap(d.min(Duration::from_millis(20)));
                }
                _ => std::hint::spin_loop(),
            }
        }
    }
}

/// How much of the end of a `wait` watches the clock ([`Io::wait`]).
const WATCHED: Duration = Duration::from_micros(200);

/// Where a machine reads the host's frame flag: the flag itself, kept alive here, when the
/// host draws frames while code runs ([`crate::Model::set_frame_hook`]), and otherwise one
/// that is never set. Read through a pointer of its own, a load at every member of an `ask`
/// costs as little as the halt check beside it.
struct FrameFlag {
    at: *const AtomicBool,
    _keep: Option<Arc<AtomicBool>>,
}

static NO_FRAMES: AtomicBool = AtomicBool::new(false);

// SAFETY: the pointer is to a flag that is shared between threads by design, kept alive by
// `_keep`, or to the static one.
unsafe impl Send for FrameFlag {}
unsafe impl Sync for FrameFlag {}

impl FrameFlag {
    /// The flag of `io`, when it has a frame hook. A machine made while the hook is drawing
    /// (the hook is out of `io` then) or one of parallel mode's workers never draws frames.
    fn of(io: &Io) -> FrameFlag {
        let keep = io.frame.is_some().then(|| io.frame_due.clone());
        FrameFlag {
            at: keep.as_ref().map_or(&raw const NO_FRAMES, Arc::as_ptr),
            _keep: keep,
        }
    }

    #[inline(always)]
    fn due(&self) -> bool {
        // SAFETY: see the type's `Send` and `Sync`.
        unsafe { (*self.at).load(Ordering::Relaxed) }
    }
}

/// Runs code: the program, the world it changes, and what it changes outside the world.
pub struct Machine<'a> {
    pub(crate) program: &'a Program,
    pub(crate) world: &'a mut World,
    pub(crate) io: &'a mut Io,
    /// The messages of the errors `carefully` is handling, innermost last, for
    /// `error-message`.
    pub(crate) caught: Vec<String>,
    /// More than 0 inside code that can't take turns (an `ask`, `without-interruption`, a
    /// reporter): `ask-concurrent` there runs as `ask` does (`prims/concurrent.rs`).
    pub(crate) exclusive: u32,
    /// Frames of calls that have returned with no anonymous procedure keeping them, empty, and
    /// lists of frames, kept to be used again: a call then allocates nothing.
    spare_frames: Vec<Frame>,
    spare_lists: Vec<Vec<Frame>>,
    /// A list of agents kept to be used again by code that lists a set's members each time it
    /// runs (`min-one-of`, `max-one-of`); empty while one such list is in use.
    pub(crate) spare_agents: Vec<crate::value::Agent>,
    /// The text of the last `word` given to `runresult`, whose room the next one is written in.
    pub(crate) spare_text: String,
    /// `member?` of a patch in a long list of patches: the last few lists asked about (held, so
    /// their addresses are not reused), the number of patches then, and, from the second question
    /// about the same list, which patches it holds, one bit each ([`Machine::patch_in_list`]).
    pub(crate) patch_index: Vec<crate::prims::lists::PatchIndex>,
    /// The locals and inputs of the calls running with their locals in slots
    /// ([`crate::closure`]), innermost last, and where the innermost's begin.
    pub(crate) slots: Vec<Value>,
    pub(crate) base: usize,
    /// Whether a reporter that only reads is running, and what it calls is kept in
    /// [`Io::kept`] ([`Machine::call_steady`]).
    steady: bool,
    /// The walk of `with` running, by a number no other walk has had: the parts of its
    /// condition that are the same for every member keep their value for it
    /// ([`crate::closure`]). 0 outside a walk.
    pub(crate) walk: u64,
    /// Numbers no walk has had, set aside for this machine's next walks.
    pub(crate) walks: std::ops::Range<u64>,
    /// The agent running the procedure whose code is running (the code typed or observed:
    /// the observer), and the agent running the innermost anonymous procedure that has a
    /// `stop` in it: what `stop` in an anonymous procedure compares ([`Machine::stop_in_lambda`]).
    pub(crate) proc_owner: Agent,
    pub(crate) lambda_runner: Option<Agent>,
    /// The refusal of a `stop` in an anonymous procedure run by an agent it isn't for, kept for
    /// the end of the command ([`Machine::stop_in_lambda`]); how many `carefully` blocks are
    /// open, where there is none.
    pub(crate) deferred: Option<String>,
    pub(crate) careful: u32,
    /// Whether the last procedure that a job's own commands called, or the last text they ran,
    /// ended with `stop`: the job has stopped then when its commands end. And how far the code
    /// running is from those commands ([`Machine::apart`]): 0 is in them.
    job_stopped: bool,
    apart: u32,
    /// Whether an anonymous command the observer ran has ended with a `stop` in text: the job
    /// has stopped then whatever is called later. And how many blocks are open in which one has
    /// no part in that ([`Machine::aside`]).
    text_stopped: bool,
    aside: u32,
    /// The host's frame flag, read at every turn of a loop or an `ask`
    /// ([`Machine::frame_turn`]).
    frame: FrameFlag,
    /// The host's halt flag where machine code reads it (`closure/jit.rs`).
    #[cfg(feature = "jit")]
    pub(crate) halt: crate::closure::HaltFlag,
    /// The number of the code store whose procedures machine code may call directly from
    /// this machine (`closure/jit.rs`): the program's, or 0 when its calls go through the
    /// engine (no machine code, the profiler, or the machine that hands out parallel mode's
    /// asks, whose procedures keep their locals in frames).
    #[cfg(feature = "jit")]
    pub(crate) direct: u64,
}

/// How many spare frames and lists a machine keeps.
const SPARE: usize = 64;

/// `values.resize(len, Value::ZERO)`: the same values, with the zeros made where they go rather
/// than cloned from one (a call's frame is filled this way on every call).
#[inline(always)]
pub(crate) fn fill_zero(values: &mut Vec<Value>, len: usize) {
    if values.len() >= len {
        values.truncate(len);
    } else {
        values.extend((values.len()..len).map(|_| Value::ZERO));
    }
}

/// The caller's local in the slots that input `k` of a call is lent, when the call lends it:
/// the input is only that local (`lent`) and the callee keeps it (`kept`, a procedure's
/// `kept_inputs`).
#[inline(always)]
fn lent_input(lent: &[Option<u16>], kept: u64, k: usize) -> Option<usize> {
    match lent.get(k) {
        Some(Some(i)) if k < 64 && kept & (1u64 << k) != 0 => Some(usize::from(*i)),
        _ => None,
    }
}

/// A frame's values, when nothing else holds the frame.
fn values_of(frame: &mut Frame) -> Option<&mut Vec<Value>> {
    Arc::get_mut(frame).map(|m| m.get_mut().unwrap_or_else(|e| e.into_inner()))
}

impl<'a> Machine<'a> {
    #[inline(always)]
    pub fn new(program: &'a Program, world: &'a mut World, io: &'a mut Io) -> Machine<'a> {
        Machine {
            program,
            world,
            caught: Vec::new(),
            exclusive: 0,
            spare_frames: Vec::new(),
            spare_lists: Vec::new(),
            patch_index: Vec::new(),
            spare_agents: Vec::new(),
            spare_text: String::new(),
            slots: Vec::new(),
            base: 0,
            steady: false,
            walk: 0,
            walks: 0..0,
            proc_owner: Agent::Observer,
            lambda_runner: None,
            deferred: None,
            careful: 0,
            job_stopped: false,
            apart: 1,
            text_stopped: false,
            aside: 0,
            frame: FrameFlag::of(io),
            #[cfg(feature = "jit")]
            halt: crate::closure::HaltFlag::of(io.halt.as_ref()),
            #[cfg(feature = "jit")]
            direct: if cfg!(feature = "profile") || io.parallel.is_some() || io.profiler.is_some() {
                0
            } else {
                program.jit
            },
            io,
        }
    }

    /// [`Machine::new`] with the spare frames, lists and slots the last such machine kept
    /// ([`Machine::keep_spares`]): all empty, so the code runs as in a new machine.
    #[inline(always)]
    pub(crate) fn with_spares(
        program: &'a Program,
        world: &'a mut World,
        io: &'a mut Io,
    ) -> Machine<'a> {
        let mut m = Machine::new(program, world, io);
        m.swap_spares();
        m
    }

    /// Swaps the machine's spare frames, lists and slots with those kept: nothing is dropped,
    /// as one side or the other holds none.
    #[inline(always)]
    fn swap_spares(&mut self) {
        let kept = &mut self.io.spare;
        std::mem::swap(&mut self.spare_frames, &mut kept.frames);
        std::mem::swap(&mut self.spare_lists, &mut kept.lists);
        std::mem::swap(&mut self.spare_agents, &mut kept.agents);
        std::mem::swap(&mut self.slots, &mut kept.slots);
    }

    /// Ends the machine, keeping its spare frames, lists and slots for the next
    /// ([`Machine::with_spares`]). Every value they held is dropped here.
    #[inline(always)]
    pub(crate) fn keep_spares(&mut self) {
        self.slots.clear();
        self.spare_agents.clear();
        self.base = 0;
        self.swap_spares();
    }

    /// An empty frame nothing else holds: a spare one, or a new one.
    fn take_frame(&mut self) -> Frame {
        self.spare_frames.pop().unwrap_or_else(|| new_frame(0))
    }

    /// Keeps a frame whose call has returned for another call, when no anonymous procedure
    /// made in the call still holds it. Its values are dropped now.
    pub(crate) fn give_back(&mut self, mut frame: Frame) {
        if self.spare_frames.len() < SPARE
            && let Some(values) = values_of(&mut frame)
        {
            values.clear();
            self.spare_frames.push(frame);
        }
    }

    /// Gives back the last frame of a list ([`Machine::closure_frames`]) and keeps the list.
    fn give_back_list(&mut self, mut frames: Vec<Frame>) {
        if let Some(last) = frames.pop() {
            self.give_back(last);
        }
        frames.clear();
        if self.spare_lists.len() < SPARE {
            self.spare_lists.push(frames);
        }
    }

    /// Runs a command procedure without inputs as the observer, the way a button runs its
    /// commands. True if it stopped, which is what stops a forever button (NetLogo's
    /// dictionary, `stop`). Its own `stop` ends it at once. After a procedure it calls has ended
    /// with `stop`, its other commands still run, and it has stopped unless a procedure called
    /// later ended without one (NetLogo 7.0.4, `tests/stop_in_a_job.rs`).
    pub fn run(&mut self, procedure: &Procedure) -> Result<bool> {
        // A button that only calls a procedure with its locals in slots: called as compiled
        // code calls it, which has no use for a frame.
        if let [stmt] = &procedure.body[..]
            && let StmtKind::Call(i, args) = &stmt.kind
            && args.is_empty()
            && let Some(body) = &self.program.procedures[*i].slotted
            && self.io.parallel.is_none()
        {
            let env = Env {
                agent: Agent::Observer,
                myself: None,
                frames: &[],
            };
            let ran = self.call_slotted(*i, body, &[], &[], env);
            return self.ended(ran);
        }
        // A button's own commands, as compiled when they are. Where they call a procedure, the
        // tree runs them, which follows how each call ends.
        if !procedure.stops_with_calls {
            let env = Env {
                agent: Agent::Observer,
                myself: None,
                frames: &[],
            };
            let ran = self.run_text_procedure(procedure, &[], None, env);
            return self.ended(ran);
        }
        // A spare frame when there is one, filled as a new one is.
        let mut frame = self.take_frame();
        fill_zero(
            values_of(&mut frame).expect("a frame nothing else holds"),
            procedure.frame_size,
        );
        let frames = [frame];
        let ran = self.run_job(procedure, &frames);
        let [frame] = frames;
        self.give_back(frame);
        self.ended(ran)
    }

    /// Runs a block in which no `stop` stops the job, as `carefully`'s.
    pub(crate) fn aside<T>(&mut self, run: impl FnOnce(&mut Self) -> T) -> T {
        self.aside += 1;
        let ran = self.apart(run);
        self.aside -= 1;
        ran
    }

    /// A `stop` in text has ended an anonymous command that `runner` ran.
    #[cold]
    pub(crate) fn text_stopped(&mut self, runner: Agent) {
        self.text_stopped |= self.aside == 0 && runner == Agent::Observer;
    }

    /// Runs code that isn't a job's own commands, such as a procedure they call.
    #[inline]
    pub(crate) fn apart<T>(&mut self, run: impl FnOnce(&mut Self) -> T) -> T {
        self.apart += 1;
        let ran = run(self);
        self.apart -= 1;
        ran
    }

    /// Whether the code running is a job's own commands, which [`Machine::run_job`] runs: not
    /// what an agent runs, or a procedure they call.
    #[inline]
    fn in_job(&self, env: &Env) -> bool {
        self.apart == 0 && env.agent == Agent::Observer
    }

    /// A procedure or text that ran for `env` has ended, with `stop` or without. In a job's
    /// commands that decides whether the job has stopped, and a refusal that waits
    /// ([`Machine::stop_in_lambda`]) comes now.
    #[inline]
    fn returned(&mut self, env: &Env, stopped: bool) -> Result<()> {
        if self.in_job(env) {
            self.job_stopped = stopped;
            if let Some(message) = self.deferred.take() {
                return Err(Error::runtime(message));
            }
        }
        Ok(())
    }

    /// What [`Machine::run`] gives for commands that ended as `ran` says.
    fn ended(&mut self, ran: Exec) -> Result<bool> {
        let by_text = std::mem::take(&mut self.text_stopped);
        let stopped = std::mem::take(&mut self.job_stopped) || by_text;
        let ran = match ran {
            Ok(Flow::Next) => Ok(stopped),
            Ok(Flow::Stop) | Err(Error::StopProcedure | Error::StopRun) => Ok(true),
            Ok(Flow::Report(_)) => Err(report_outside()),
            Err(Error::Died) => Err(Error::runtime("only turtles and links can die")),
            Err(e) => Err(e),
        };
        // A `stop` in an anonymous procedure run by the wrong agent ended its procedure; the
        // refusal comes when the whole command has ended.
        match (ran, self.deferred.take()) {
            (Ok(_), Some(message)) => Err(Error::runtime(message)),
            (ran, _) => ran,
        }
    }

    /// [`Machine::run`] with the commands' frame made: the tree runs them, and follows how the
    /// procedures they call end.
    fn run_job(&mut self, procedure: &Procedure, frames: &[Frame; 1]) -> Exec {
        let env = Env {
            agent: Agent::Observer,
            myself: None,
            frames,
        };
        let outer = std::mem::replace(&mut self.apart, 0);
        let ran = self.exec_block(&procedure.job, env);
        self.apart = outer;
        ran
    }

    /// Runs every plot's setup or update code, plot by plot, each plot's own code before its
    /// pens', on the world's second generator so plots don't change the model's random
    /// numbers. A plot is the current plot while its code runs. A `stop` ends the piece of
    /// code it is in, and in a plot's own code its pens' too.
    pub(crate) fn run_plots(&mut self, setup: bool) -> Result<()> {
        let program = self.program;
        if program.plots.is_empty() {
            return Ok(());
        }
        // A plot's code that sets up or updates the plots is on the second generator already.
        let plotting = std::mem::replace(&mut self.io.plotting, true);
        if !plotting {
            self.world.swap_generators();
        }
        self.apart += 1;
        self.aside += 1;
        let current = self.io.current_plot;
        let mut result = Ok(());
        'plots: for (i, plot) in program.plots.iter().enumerate() {
            self.io.current_plot = Some(i);
            // A `stop` in the plot's own code also skips that plot's pens (Electrostatics'
            // `if not mouse-down? [ stop ]`: NetLogo 7.0.4 draws no point at `reset-ticks`).
            let mut plot_stopped = false;
            for (pen, code) in if setup { &plot.setup } else { &plot.update } {
                if pen.is_some() && plot_stopped {
                    continue;
                }
                // A pen's code runs with that pen current; then the plot's pen is as it was.
                let before = self.io.plots.get(i).and_then(|p| p.current_pen);
                if let (Some(pen), Some(p)) = (pen, self.io.plots.get_mut(i)) {
                    p.current_pen = Some(*pen);
                }
                let frames = [new_frame(code.frame_size)];
                let env = Env {
                    agent: Agent::Observer,
                    myself: None,
                    frames: &frames,
                };
                let ran = self.run_procedure(code, &frames[0], env);
                if pen.is_none() && matches!(ran, Ok(Flow::Stop)) {
                    plot_stopped = true;
                }
                if pen.is_some()
                    && let Some(p) = self.io.plots.get_mut(i)
                {
                    p.current_pen = before;
                }
                // An error in a plot's code ends that code only: NetLogo goes on with the
                // other plots and pens and with the code that updated them (NetLogo 7.0.4,
                // `tests/plots.rs` in the native bridge; the PNoM syringe models' pens fail
                // until enough ticks have passed). A halt still halts. Not verified: what
                // NetLogo's window shows for such an error.
                if let Err(Error::Halted) = ran {
                    result = Err(Error::Halted);
                    break 'plots;
                }
            }
        }
        self.apart -= 1;
        self.aside -= 1;
        self.io.current_plot = current;
        if !plotting {
            self.world.swap_generators();
        }
        self.io.plotting = plotting;
        result
    }

    /// Runs a procedure compiled from text with its inputs as the observer: commands (whose
    /// value is nobody) or a reporter's value, for LevelSpace's code in a child model.
    pub(crate) fn call(
        &mut self,
        procedure: &Procedure,
        inputs: Vec<Value>,
        reporter: bool,
    ) -> Result<Value> {
        let mut values = inputs;
        let target = procedure.frame_size.max(values.len());
        fill_zero(&mut values, target);
        let frames = [Arc::new(Mutex::new(values))];
        let env = Env {
            agent: Agent::Observer,
            myself: None,
            frames: &frames,
        };
        if reporter {
            match self.exclusively(|m| m.run_procedure(procedure, &frames[0], env))? {
                Flow::Report(v) => Ok(v),
                _ => Err(no_report()),
            }
        } else {
            match self.run_procedure(procedure, &frames[0], env)? {
                Flow::Report(_) => Err(report_outside()),
                _ => Ok(Value::Nobody),
            }
        }
    }

    /// Runs a reporter procedure without inputs as the observer.
    pub fn report(&mut self, procedure: &Procedure) -> Result<Value> {
        let frames = [new_frame(procedure.frame_size)];
        let env = Env {
            agent: Agent::Observer,
            myself: None,
            frames: &frames,
        };
        match self.exclusively(|m| m.run_procedure(procedure, &frames[0], env))? {
            Flow::Report(v) => Ok(v),
            _ => Err(no_report()),
        }
    }

    /// A procedure's body, run in its frame as compiled to closures when it is
    /// ([`crate::closure`]): with its locals in slots outside parallel mode, as its closures,
    /// or on the tree.
    fn run_procedure(&mut self, procedure: &Procedure, frame: &Frame, env: Env) -> Exec {
        let owner = std::mem::replace(&mut self.proc_owner, env.agent);
        let runner = self.lambda_runner.take();
        let ran = match (&procedure.slotted, &procedure.closures) {
            (Some(body), _) if self.io.parallel.is_none() => {
                self.run_slotted(body, procedure.slotted_size, frame, env)
            }
            (_, Some(body)) => self.run_body(body, &env),
            _ => self.exec_block(&procedure.body, env),
        };
        self.proc_owner = owner;
        self.lambda_runner = runner;
        match ran {
            Err(Error::StopProcedure) => Ok(Flow::Stop),
            other => other,
        }
    }

    /// Runs code that can't take turns, as a reporter or an `ask` can't.
    pub(crate) fn exclusively<T>(&mut self, run: impl FnOnce(&mut Self) -> T) -> T {
        self.exclusive += 1;
        let result = run(self);
        self.exclusive -= 1;
        result
    }

    // --- Statements -----------------------------------------------------------------------

    pub(crate) fn exec_block(&mut self, block: &[Stmt], env: Env) -> Exec {
        for stmt in block {
            if self.io.halted() {
                return Err(Error::Halted);
            }
            match self.exec(stmt, env)? {
                Flow::Next => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Next)
    }

    pub(crate) fn exec(&mut self, stmt: &Stmt, env: Env) -> Exec {
        match &stmt.kind {
            StmtKind::Let(pattern, value) => {
                let v = self
                    .eval(value, env)
                    .map_err(|e| name_the_statement(e, "let", value))?;
                self.bind(pattern, v, env)?;
            }
            // `set G lput x G` (or `fput`): the item, then the global's list in place.
            StmtKind::Set(Place::Global(g), value @ Node::Prim(prim, args))
                if crate::prims::lists::puts_on_global(*g, value) =>
            {
                let put = match self.eval(&args[0], env) {
                    Ok(v) => self.put_on_global(*prim, *g, v),
                    Err(e) => Err(e),
                };
                put.map_err(|e| name_the_statement(e, "set", value))?;
            }
            StmtKind::Set(place, value) => {
                let v = self
                    .eval(value, env)
                    .map_err(|e| name_the_statement(e, "set", value))?;
                self.assign(place, v, env)?;
            }
            StmtKind::Call(i, args) => {
                let stopped = self.apart(|m| m.call_command(*i, args, env))?;
                self.returned(&env, stopped)?;
            }
            StmtKind::Prim(prim, args) => {
                #[cfg(feature = "profile")]
                let _timed = profiled(crate::profile::Site::Prim(*prim), stmt);
                return self.exec_prim(*prim, args, env);
            }
            StmtKind::Unsupported(name) => return Err(unsupported(name)),
            // In a job's own commands, one that has no say in whether the job stops.
            StmtKind::Compiled(c) if self.apart == 0 => {
                return self.apart(|m| (c.cmd)(m, &env));
            }
            StmtKind::Compiled(c) => return (c.cmd)(self, &env),
        }
        Ok(Flow::Next)
    }

    fn bind(&mut self, pattern: &Pattern, value: Value, env: Env) -> Result<()> {
        match pattern {
            Pattern::One(slot) => {
                self.set_local(*slot, value, env);
                Ok(())
            }
            Pattern::Many(inner) => {
                let items = destructure(&value, inner.len(), "LET")?;
                for (p, v) in inner.iter().zip(items.iter()) {
                    self.bind(p, v.clone(), env)?;
                }
                Ok(())
            }
        }
    }

    fn assign(&mut self, place: &Place, value: Value, env: Env) -> Result<()> {
        match place {
            Place::Local(slot) => self.set_local(*slot, value, env),
            Place::Global(i) => self.world.set_global(*i, value),
            Place::Var(var) => self.set_var(*var, env.agent, value)?,
            Place::Many(inner) => {
                let items = destructure(&value, inner.len(), "SET")?;
                for (p, v) in inner.iter().zip(items.iter()) {
                    self.assign(p, v.clone(), env)?;
                }
            }
        }
        Ok(())
    }

    // --- Expressions ----------------------------------------------------------------------

    pub(crate) fn eval(&mut self, node: &Node, env: Env) -> Result<Value> {
        match node {
            Node::Const(v) => Ok(v.clone()),
            Node::Local(slot) => Ok(self.local(*slot, env)),
            Node::Global(i) => Ok(self.world.global(*i).clone()),
            Node::Var(var) => self.get_var(*var, env.agent),
            Node::Call(i, args) => {
                let value = self.apart(|m| m.call_reporter(*i, args, env))?;
                self.returned(&env, false)?;
                Ok(value)
            }
            Node::Prim(prim, args) => {
                #[cfg(feature = "profile")]
                let _timed = profiled(crate::profile::Site::Prim(*prim), node);
                self.eval_prim(*prim, args, env)
            }
            Node::Lambda(lambda) => Ok(self.closure(lambda, env)),
            Node::Commands(_) | Node::Reporter(_) => {
                Err(Error::runtime("a block can't be used as a value here"))
            }
            Node::Unsupported(name) => Err(unsupported(name)),
            Node::Scope(_) => Err(Error::runtime("local variables can't be used as a value")),
            Node::Compiled(c) => (c.val)(self, &env),
        }
    }

    pub(crate) fn local(&self, slot: Slot, env: Env) -> Value {
        lock(&env.frames[usize::from(slot.level)])[usize::from(slot.index)].clone()
    }

    pub(crate) fn set_local(&self, slot: Slot, value: Value, env: Env) {
        lock(&env.frames[usize::from(slot.level)])[usize::from(slot.index)] = value;
    }

    /// An agent variable of an agent; a turtle reads a patch variable from the patch it is on.
    pub(crate) fn get_var(&self, var: AgentVar, agent: Agent) -> Result<Value> {
        Ok(match (var, agent) {
            (AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _), Agent::Turtle(w)) => {
                self.world.get_turtle(w, v)?
            }
            (AgentVar::Link(v) | AgentVar::TurtleOrLink(_, v), Agent::Link(k)) => {
                self.world.get_link(k, v)?
            }
            (AgentVar::Patch(v), Agent::Patch(p)) => self.world.get_patch(p, v),
            (AgentVar::Patch(v), Agent::Turtle(w)) => {
                self.world.get_patch(self.turtle_patch(w)?, v)
            }
            (var, agent) => return Err(wrong_agent_for_var(var, agent)),
        })
    }

    /// An agent's own variable when it holds something other than a number, read in place;
    /// `None` where [`Machine::get_var`] has more to do.
    #[inline(always)]
    pub(crate) fn var_ref(&self, var: AgentVar, agent: Agent) -> Option<&Value> {
        match (var, agent) {
            (AgentVar::Patch(v), Agent::Patch(p)) => self.world.patch_value_ref(p, v),
            (AgentVar::Patch(v), Agent::Turtle(w)) => {
                self.world.patch_value_ref(self.world.turtle_patch(w)?, v)
            }
            (AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _), Agent::Turtle(w)) => {
                self.world.turtle_value_ref(w, v)
            }
            (AgentVar::Link(v) | AgentVar::TurtleOrLink(_, v), Agent::Link(k)) => {
                self.world.link_value_ref(k, v)
            }
            _ => None,
        }
    }

    /// An agent variable's value when it is a number, read without making a value; `None`
    /// when it isn't one, or when [`Machine::get_var`] would fail, which then says why.
    #[inline(always)]
    pub(crate) fn number_var(&self, var: AgentVar, agent: Agent) -> Option<f64> {
        match (var, agent) {
            (AgentVar::Patch(v), Agent::Patch(p)) => self.world.patch_number(p, v),
            (AgentVar::Patch(v), Agent::Turtle(w)) => {
                self.world.patch_number(self.world.turtle_patch(w)?, v)
            }
            (AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _), Agent::Turtle(w)) => {
                self.world.turtle_number(w, v)
            }
            (AgentVar::Link(v) | AgentVar::TurtleOrLink(_, v), Agent::Link(k)) => {
                self.world.link_number(k, v)
            }
            _ => None,
        }
    }

    /// Sets an agent's own variable to a number without making a value: `false`, changing
    /// nothing, where [`Machine::set_var`] has more to do (most built-in variables, a breed's own
    /// variable of another breed, an agent that has died, or one that doesn't have the variable).
    #[inline(always)]
    pub(crate) fn set_number_var(&mut self, var: AgentVar, agent: Agent, x: f64) -> bool {
        match (var, agent) {
            (AgentVar::Patch(v), Agent::Patch(p)) => self.world.set_patch_number(p, v, x),
            (AgentVar::Patch(v), Agent::Turtle(w)) => match self.world.turtle_patch(w) {
                Some(p) => self.world.set_patch_number(p, v, x),
                None => false,
            },
            (AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _), Agent::Turtle(w)) => {
                self.world.set_turtle_number(w, v, x)
            }
            (AgentVar::Link(v) | AgentVar::TurtleOrLink(_, v), Agent::Link(k)) => {
                self.world.set_link_number(k, v, x)
            }
            _ => false,
        }
    }

    /// `set` to a constant that isn't a number: a link's label or color already holding that
    /// very value is left alone, with no copy made and none dropped.
    #[inline]
    pub(crate) fn set_var_const(
        &mut self,
        var: AgentVar,
        agent: Agent,
        value: &Value,
    ) -> Result<()> {
        if let (AgentVar::Link(v) | AgentVar::TurtleOrLink(_, v), Agent::Link(k)) = (var, agent)
            && self.world.link_holds(k, v, value)
        {
            return Ok(());
        }
        self.set_var(var, agent, value.clone())
    }

    pub(crate) fn set_var(&mut self, var: AgentVar, agent: Agent, value: Value) -> Result<()> {
        // A shape the model doesn't have is an error, in NetLogo's words.
        if let Value::String(name) = &value {
            let known = match (var, agent) {
                (
                    AgentVar::Turtle(TurtleVar::Shape)
                    | AgentVar::TurtleOrLink(TurtleVar::Shape, _),
                    Agent::Turtle(_),
                ) => Some((&self.io.shapes, self.io.shapes_given.0)),
                (
                    AgentVar::Link(LinkVar::Shape) | AgentVar::TurtleOrLink(_, LinkVar::Shape),
                    Agent::Link(_),
                ) => Some((&self.io.link_shapes, self.io.shapes_given.1)),
                _ => None,
            };
            if let Some((shapes, true)) = known
                && !shapes.has(name)
            {
                return Err(Error::runtime(format!(
                    "\"{name}\" is not a currently defined shape."
                )));
            }
        }
        match (var, agent) {
            (AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _), Agent::Turtle(w)) => {
                self.world.set_turtle(w, v, value)?
            }
            (AgentVar::Link(v) | AgentVar::TurtleOrLink(_, v), Agent::Link(k)) => {
                self.world.set_link(k, v, value)?
            }
            (AgentVar::Patch(v), Agent::Patch(p)) => self.world.set_patch(p, v, value)?,
            (AgentVar::Patch(v), Agent::Turtle(w)) => {
                let p = self.turtle_patch(w)?;
                self.world.set_patch(p, v, value)?
            }
            (var, agent) => return Err(wrong_agent_for_var(var, agent)),
        }
        Ok(())
    }

    pub(crate) fn turtle_patch(&self, who: Who) -> Result<PatchId> {
        self.world
            .turtle_patch(who)
            .ok_or_else(|| dead(&self.world.dead_turtle_word(who)))
    }

    // --- Procedures -----------------------------------------------------------------------

    /// A frame for a call, with the arguments evaluated by the caller.
    pub(crate) fn enter(
        &mut self,
        procedure: &Procedure,
        args: &[Node],
        env: Env,
    ) -> Result<Frame> {
        let mut frame = self.take_frame();
        let values = values_of(&mut frame).expect("a frame nothing else holds");
        values.reserve(procedure.frame_size);
        for a in args {
            values.push(self.eval(a, env)?);
        }
        fill_zero(values, procedure.frame_size);
        Ok(frame)
    }

    /// Calls a command procedure; true if it ended with `stop`.
    pub(crate) fn call_command(&mut self, index: usize, args: &[Node], env: Env) -> Result<bool> {
        let program = self.program;
        let frame = self.enter(&program.procedures[index], args, env)?;
        self.command_in(index, frame, env)
    }

    /// Runs a command procedure in its frame, as compiled to closures when it is
    /// ([`crate::closure`]); true if it ended with `stop`.
    pub(crate) fn command_in(&mut self, index: usize, frame: Frame, env: Env) -> Result<bool> {
        let program = self.program;
        let procedure = &program.procedures[index];
        let frames = [frame];
        let inner = Env {
            agent: env.agent,
            myself: env.myself,
            frames: &frames,
        };
        #[cfg(feature = "profile")]
        let _timed = profiled(crate::profile::Site::Procedure(index), &());
        if let Some(tracer) = &mut self.io.profiler {
            tracer.open(index, &procedure.name);
        }
        let ran = self.run_procedure(procedure, &frames[0], inner);
        if let Some(tracer) = &mut self.io.profiler {
            tracer.close(index);
        }
        let [frame] = frames;
        self.give_back(frame);
        match ran? {
            Flow::Next => Ok(false),
            Flow::Stop => Ok(true),
            Flow::Report(_) => Err(report_outside()),
        }
    }

    pub(crate) fn call_reporter(&mut self, index: usize, args: &[Node], env: Env) -> Result<Value> {
        let program = self.program;
        let frame = self.enter(&program.procedures[index], args, env)?;
        self.reporter_in(index, frame, env)
    }

    /// Runs a reporter procedure in its frame ([`Machine::command_in`]).
    pub(crate) fn reporter_in(&mut self, index: usize, frame: Frame, env: Env) -> Result<Value> {
        let program = self.program;
        let procedure = &program.procedures[index];
        let frames = [frame];
        let inner = Env {
            agent: env.agent,
            myself: env.myself,
            frames: &frames,
        };
        #[cfg(feature = "profile")]
        let _timed = profiled(crate::profile::Site::Procedure(index), &());
        if let Some(tracer) = &mut self.io.profiler {
            tracer.open(index, &procedure.name);
        }
        let ran = self.exclusively(|m| m.run_procedure(procedure, &frames[0], inner));
        let ran = ran.map_err(|e| failed_to_report(e, &procedure.name));
        if let Some(tracer) = &mut self.io.profiler {
            tracer.close(index);
        }
        let [frame] = frames;
        self.give_back(frame);
        match ran {
            Ok(Flow::Report(v)) => Ok(v),
            Ok(_) => Err(no_report()),
            Err(Error::Died) => Err(died_reporting(&procedure.name)),
            Err(e) => Err(e),
        }
    }

    /// Runs a body with its locals in slots: the call's inputs, from its frame, then its
    /// other locals, after those of the calls it was made in.
    pub(crate) fn run_slotted(
        &mut self,
        body: &crate::closure::Body,
        size: usize,
        frame: &Frame,
        env: Env,
    ) -> Exec {
        let base = self.slots.len();
        self.slots.extend(lock(frame).iter().cloned());
        fill_zero(&mut self.slots, base + size);
        let outer = std::mem::replace(&mut self.base, base);
        let ran = self.run_body(body, &env);
        self.base = outer;
        self.slots.truncate(base);
        ran
    }

    /// A call of a procedure whose locals are in slots, its inputs worked out straight into
    /// them, as [`Machine::command_in`] and [`Machine::reporter_in`] run a call.
    ///
    /// `lent` says which inputs are only a local of the caller in the slots
    /// (`closure::lent_locals`). Such an input the procedure keeps
    /// ([`crate::code::Procedure::kept_inputs`]) is lent rather than copied: once every input
    /// is worked out, the local is moved into the callee's slot, and moved back when the call
    /// ends, however it ends. Nothing reads or sets the caller's slot meanwhile, as code only
    /// reaches the slots of its own call, and the callee never sets that input, so the local
    /// gets back the value it lent; a copy would only have cost a count up and a count down.
    pub(crate) fn call_slotted(
        &mut self,
        index: usize,
        body: &crate::closure::Body,
        args: &[crate::closure::Val],
        lent: &[Option<u16>],
        env: Env,
    ) -> Exec {
        let base = self.slots.len();
        let kept = self.program.procedures[index].kept_inputs;
        for (k, a) in args.iter().enumerate() {
            // A lent input has no effect and can't fail: it is moved in after the others.
            if lent_input(lent, kept, k).is_some() {
                self.slots.push(Value::ZERO);
                continue;
            }
            match a(self, &env) {
                Ok(v) => self.slots.push(v),
                Err(e) => {
                    self.slots.truncate(base);
                    return Err(e);
                }
            }
        }
        for k in 0..args.len() {
            if let Some(i) = lent_input(lent, kept, k) {
                self.slots.swap(self.base + i, base + k);
            }
        }
        self.call_in_slots_lent(index, body, base, env, lent, kept)
    }

    /// [`Machine::call_slotted`] once the call's inputs are in the slots, from `base` on.
    #[cfg_attr(not(feature = "jit"), allow(dead_code))] // only machine code calls it
    pub(crate) fn call_in_slots(
        &mut self,
        index: usize,
        body: &crate::closure::Body,
        base: usize,
        env: Env,
    ) -> Exec {
        self.call_in_slots_lent(index, body, base, env, &[], 0)
    }

    /// [`Machine::call_in_slots`], giving the inputs lent from the caller's slots back to them
    /// before the call's slots go ([`Machine::call_slotted`]).
    #[inline(always)]
    fn call_in_slots_lent(
        &mut self,
        index: usize,
        body: &crate::closure::Body,
        base: usize,
        env: Env,
        lent: &[Option<u16>],
        kept: u64,
    ) -> Exec {
        if self.program.procedures[index].steady.any() {
            return self.call_steady(index, body, base, env, lent, kept);
        }
        self.run_in_slots(index, body, base, env, lent, kept)
    }

    /// A call of a reporter that only reads (`closure/steady.rs`), its inputs in the slots.
    /// While the outermost one runs, the value of each call that is kept is worked out once.
    #[inline(never)]
    fn call_steady(
        &mut self,
        index: usize,
        body: &crate::closure::Body,
        base: usize,
        env: Env,
        lent: &[Option<u16>],
        kept: u64,
    ) -> Exec {
        let how = self.program.procedures[index].steady;
        if !self.steady {
            if !how.keeps {
                return self.run_in_slots(index, body, base, env, lent, kept);
            }
            self.io.kept.clear();
            self.steady = true;
            let ran = self.run_in_slots(index, body, base, env, lent, kept);
            self.steady = false;
            self.io.kept.clear();
            return ran;
        }
        if !how.kept {
            return self.run_in_slots(index, body, base, env, lent, kept);
        }
        if let Some((_, v)) = self.io.kept.iter().find(|(i, _)| *i == index) {
            return Ok(Flow::Report(v.clone()));
        }
        let ran = self.run_in_slots(index, body, base, env, lent, kept);
        if let Ok(Flow::Report(v)) = &ran {
            self.io.kept.push((index, v.clone()));
        }
        ran
    }

    /// [`Machine::call_in_slots_lent`] for any call, the body run.
    #[inline(always)]
    fn run_in_slots(
        &mut self,
        index: usize,
        body: &crate::closure::Body,
        base: usize,
        env: Env,
        lent: &[Option<u16>],
        kept: u64,
    ) -> Exec {
        let program = self.program;
        let procedure = &program.procedures[index];
        fill_zero(&mut self.slots, base + procedure.slotted_size);
        let inner = Env {
            agent: env.agent,
            myself: env.myself,
            frames: &[],
        };
        #[cfg(feature = "profile")]
        let _timed = profiled(crate::profile::Site::Procedure(index), &());
        if let Some(tracer) = &mut self.io.profiler {
            tracer.open(index, &procedure.name);
        }
        let outer = std::mem::replace(&mut self.base, base);
        let owner = std::mem::replace(&mut self.proc_owner, env.agent);
        let runner = self.lambda_runner.take();
        let ran = if procedure.reporter {
            self.exclusively(|m| m.run_body(body, &inner))
        } else {
            self.run_body(body, &inner)
        };
        self.proc_owner = owner;
        self.lambda_runner = runner;
        let ran = match ran {
            Err(Error::StopProcedure) => Ok(Flow::Stop),
            Err(e) if procedure.reporter => Err(failed_to_report(e, &procedure.name)),
            other => other,
        };
        self.base = outer;
        for k in 0..lent.len() {
            if let Some(i) = lent_input(lent, kept, k) {
                self.slots.swap(self.base + i, base + k);
            }
        }
        self.slots.truncate(base);
        if let Some(tracer) = &mut self.io.profiler {
            tracer.close(index);
        }
        ran
    }

    /// [`Machine::enter`] with the call's inputs already worked out.
    #[cfg(feature = "jit")]
    pub(crate) fn enter_ready(
        &mut self,
        index: usize,
        inputs: impl Iterator<Item = Value>,
    ) -> Frame {
        let size = self.program.procedures[index].frame_size;
        let mut frame = self.take_frame();
        let values = values_of(&mut frame).expect("a frame nothing else holds");
        values.reserve(size);
        values.extend(inputs);
        fill_zero(values, size);
        frame
    }

    /// [`Machine::enter`] with arguments compiled to closures ([`crate::closure`]).
    pub(crate) fn enter_with(
        &mut self,
        index: usize,
        args: &[crate::closure::Val],
        env: Env,
    ) -> Result<Frame> {
        let size = self.program.procedures[index].frame_size;
        let mut frame = self.take_frame();
        let values = values_of(&mut frame).expect("a frame nothing else holds");
        values.reserve(size);
        for a in args {
            values.push(a(self, &env)?);
        }
        fill_zero(values, size);
        Ok(frame)
    }

    // --- Anonymous procedures -------------------------------------------------------------

    pub(crate) fn closure(&self, lambda: &Arc<Lambda>, env: Env) -> Value {
        debug_assert!(
            lambda.inline.is_none(),
            "an anonymous procedure rewritten to run in slots is never made into a value"
        );
        Value::Anonymous(Arc::new(Closure {
            lambda: lambda.clone(),
            frames: env.frames.to_vec(),
        }))
    }

    /// The frames an anonymous procedure's code runs with: those it was made in and a new one
    /// with its inputs. Extra inputs are ignored; too few is an error.
    fn closure_frames(&mut self, closure: &Closure, args: &[Value]) -> Result<Vec<Frame>> {
        let lambda = &closure.lambda;
        if args.len() < lambda.params {
            return Err(too_few_inputs(lambda.params, args.len()));
        }
        let mut frame = self.take_frame();
        let values = values_of(&mut frame).expect("a frame nothing else holds");
        values.extend(args[..lambda.params].iter().cloned());
        fill_zero(values, lambda.frame_size);
        let mut frames = self.spare_lists.pop().unwrap_or_default();
        frames.extend(closure.frames.iter().cloned());
        frames.push(frame);
        Ok(frames)
    }

    /// Runs an anonymous procedure's body compiled with its own inputs and locals in slots:
    /// the inputs put in slots of their own, the frames of the code it was made in as its
    /// frames, as [`Machine::closure_frames`] gives them.
    fn in_lambda_slots<T>(
        &mut self,
        closure: &Closure,
        args: &[Value],
        env: Env,
        run: impl FnOnce(&mut Self, Env) -> Result<T>,
    ) -> Result<T> {
        self.in_slots_of(&closure.lambda, args, env, &closure.frames, run)
    }

    /// [`Machine::in_lambda_slots`] for an anonymous procedure's code, reading the locals of
    /// the code it was made in from `frames`.
    pub(crate) fn in_slots_of<T>(
        &mut self,
        lambda: &crate::code::Lambda,
        args: &[Value],
        env: Env,
        frames: &[Frame],
        run: impl FnOnce(&mut Self, Env) -> Result<T>,
    ) -> Result<T> {
        if args.len() < lambda.params {
            return Err(too_few_inputs(lambda.params, args.len()));
        }
        let base = self.slots.len();
        self.slots.extend(args[..lambda.params].iter().cloned());
        fill_zero(&mut self.slots, base + lambda.frame_size);
        let outer = std::mem::replace(&mut self.base, base);
        let inner = Env {
            agent: env.agent,
            myself: env.myself,
            frames,
        };
        let ran = run(self, inner);
        self.base = outer;
        self.slots.truncate(base);
        ran
    }

    /// Runs an anonymous command.
    pub(crate) fn run_closure(&mut self, closure: &Closure, args: &[Value], env: Env) -> Exec {
        let ran = if closure.lambda.has_stop && self.lambda_runner.is_none() {
            self.lambda_runner = Some(env.agent);
            let ran = self.run_closure_in(closure, args, env);
            self.lambda_runner = None;
            ran
        } else {
            self.run_closure_in(closure, args, env)
        };
        match ran {
            Err(Error::StopRun) => {
                self.text_stopped(env.agent);
                Ok(Flow::Next)
            }
            other => other,
        }
    }

    fn run_closure_in(&mut self, closure: &Closure, args: &[Value], env: Env) -> Exec {
        let LambdaBody::Commands(block) = &closure.lambda.body else {
            return Err(Error::runtime(format!(
                "expected an anonymous command, not {}",
                closure.lambda.text
            )));
        };
        // The tree follows how the procedures called in a job's commands end.
        let in_job = self.in_job(&env);
        if let (Some(crate::closure::LambdaCode::Commands(body)), None) =
            (&closure.lambda.slotted, &self.io.parallel)
            && !in_job
        {
            return self.in_lambda_slots(closure, args, env, |m, inner| m.run_body(body, &inner));
        }
        let frames = self.closure_frames(closure, args)?;
        let inner = Env {
            agent: env.agent,
            myself: env.myself,
            frames: &frames,
        };
        let ran = match &closure.lambda.compiled {
            Some(crate::closure::LambdaCode::Commands(body)) if !in_job => {
                self.run_body(body, &inner)
            }
            _ => self.exec_block(block, inner),
        };
        self.give_back_list(frames);
        ran
    }

    /// Runs an anonymous reporter.
    pub(crate) fn report_closure(
        &mut self,
        closure: &Closure,
        args: &[Value],
        env: Env,
    ) -> Result<Value> {
        if closure.lambda.has_stop && self.lambda_runner.is_none() {
            self.lambda_runner = Some(env.agent);
            let ran = self.report_closure_in(closure, args, env);
            self.lambda_runner = None;
            return ran;
        }
        self.report_closure_in(closure, args, env)
    }

    fn report_closure_in(&mut self, closure: &Closure, args: &[Value], env: Env) -> Result<Value> {
        let LambdaBody::Reporter(node) = &closure.lambda.body else {
            return Err(Error::runtime(format!(
                "expected an anonymous reporter, not {}",
                closure.lambda.text
            )));
        };
        let in_job = self.in_job(&env);
        if let (Some(crate::closure::LambdaCode::Reporter(f)), None) =
            (&closure.lambda.slotted, &self.io.parallel)
            && !in_job
        {
            return self.exclusively(|m| {
                m.in_lambda_slots(closure, args, env, |m, inner| f.report(m, &inner))
            });
        }
        let frames = self.closure_frames(closure, args)?;
        let inner = Env {
            agent: env.agent,
            myself: env.myself,
            frames: &frames,
        };
        let value = self.exclusively(|m| match &closure.lambda.compiled {
            Some(crate::closure::LambdaCode::Reporter(f)) if !in_job => f.report(m, &inner),
            _ => m.eval(node, inner),
        });
        self.give_back_list(frames);
        value
    }

    /// Runs what `map`, `filter`, `reduce`, `sort-by` and `n-values` call ([`Callee`]).
    pub(crate) fn report_callee(
        &mut self,
        callee: Callee<'_>,
        args: &[Value],
        env: Env,
    ) -> Result<Value> {
        match callee {
            Callee::Closure(closure) => self.report_closure(closure, args, env),
            Callee::Inline(f) => f.report(self, args, env),
        }
    }

    /// What `sort-by` calls for the items at `i` and `j` of `items`, as [`Machine::report_callee`]
    /// calls it with those two, but with the items lent for the call and given back after it
    /// rather than copied: an anonymous reporter run in the slots has them put in its input
    /// slots ([`crate::closure::Inline::report_lent`]), any other gets them as its inputs.
    pub(crate) fn report_pair(
        &mut self,
        callee: Callee<'_>,
        items: &mut [Value],
        i: usize,
        j: usize,
        env: Env,
    ) -> Result<Value> {
        if i == j {
            let item = items[i].clone();
            return self.report_callee(callee, &[item.clone(), item], env);
        }
        match callee {
            Callee::Inline(f) => f.report_lent(self, items, i, j, env),
            Callee::Closure(closure) => {
                let pair = [
                    std::mem::replace(&mut items[i], Value::Nobody),
                    std::mem::replace(&mut items[j], Value::Nobody),
                ];
                let r = self.report_closure(closure, &pair, env);
                let [a, b] = pair;
                items[i] = a;
                items[j] = b;
                r
            }
        }
    }

    // --- Code given as text ---------------------------------------------------------------

    /// Compiles the text given to `run` (commands) or `runresult` (a reporter) with the
    /// model's declarations, once for each text and set of local variables in `scope`, which
    /// it reads as its inputs. A compile error has NetLogo's message, without where it is.
    pub(crate) fn compile_text(
        &mut self,
        text: &str,
        reporter: bool,
        scope: &[(Arc<str>, Slot)],
    ) -> Result<Arc<Procedure>> {
        let names = scope.iter().map(|(name, _)| &**name);
        self.io
            .snippets
            .as_mut()
            .ok_or_else(no_text)?
            .get_named(text, reporter, false, names, self.world.layout())
            .map_err(text_error)
    }

    /// The value of a local variable given to `run` or `runresult` text: in the slots when
    /// it is of level `own`, the level whose locals the code holding the text keeps there
    /// (`None` for code that keeps them all in frames), else in its frame.
    #[inline]
    fn text_input(&self, slot: Slot, own: Option<u16>, env: Env) -> Value {
        match own {
            Some(level) if slot.level == level => {
                self.slots[self.base + usize::from(slot.index)].clone()
            }
            _ => self.local(slot, env),
        }
    }

    /// The frame text given to `run` or `runresult` runs in: the values of the local variables
    /// in `scope` as its inputs. NetLogo's text sets a copy of them (recorded).
    fn text_frame(
        &mut self,
        procedure: &Procedure,
        scope: &[(Arc<str>, Slot)],
        own: Option<u16>,
        env: Env,
    ) -> Frame {
        let mut frame = self.take_frame();
        let values = values_of(&mut frame).expect("a frame nothing else holds");
        fill_zero(values, procedure.frame_size);
        for (i, (_, slot)) in scope.iter().enumerate() {
            values[i] = self.text_input(*slot, own, env);
        }
        frame
    }

    /// Runs the procedure compiled from `run` or `runresult` text with copies of the local
    /// variables in `scope` as its inputs, as a call of a procedure runs
    /// ([`Machine::run_procedure`], [`Machine::call_in_slots`]): with its locals in fresh slots
    /// when it compiled so and parallel mode is off, else in a frame of its own, as compiled
    /// closures when they are on, else as the tree. Each way the text sets only its copies
    /// (NetLogo's text sets a copy of them, recorded) and gives the same results.
    fn run_text_procedure(
        &mut self,
        procedure: &Procedure,
        scope: &[(Arc<str>, Slot)],
        own: Option<u16>,
        env: Env,
    ) -> Exec {
        if let (Some(body), None) = (&procedure.slotted, &self.io.parallel) {
            let base = self.slots.len();
            for (_, slot) in scope {
                let value = self.text_input(*slot, own, env);
                self.slots.push(value);
            }
            self.slots
                .resize(base + procedure.slotted_size, Value::ZERO);
            let inner = Env {
                agent: env.agent,
                myself: env.myself,
                frames: &[],
            };
            let outer = std::mem::replace(&mut self.base, base);
            let ran = self.run_body(body, &inner);
            self.base = outer;
            self.slots.truncate(base);
            return ran;
        }
        let frames = [self.text_frame(procedure, scope, own, env)];
        let inner = Env {
            agent: env.agent,
            myself: env.myself,
            frames: &frames,
        };
        let ran = match &procedure.closures {
            Some(body) => self.run_body(body, &inner),
            None => self.exec_block(&procedure.body, inner),
        };
        let [frame] = frames;
        self.give_back(frame);
        ran
    }

    /// `run` with a string: the commands run as the agent running `run`. A `stop` in them is
    /// [`Error::StopRun`]. `own` is as in [`Machine::text_input`].
    pub(crate) fn run_text(
        &mut self,
        text: &str,
        scope: &[(Arc<str>, Slot)],
        own: Option<u16>,
        env: Env,
    ) -> Exec {
        let names = scope.iter().map(|(name, _)| &**name);
        let snippets = self.io.snippets.as_mut().ok_or_else(no_text)?;
        let commands = snippets
            .take(text, false, names, self.world.layout())
            .map_err(text_error)?;
        let ran = self.apart(|m| m.run_text_procedure(&commands.procedure, scope, own, env));
        if let Some(snippets) = &mut self.io.snippets {
            snippets.give_back(commands);
        }
        match ran {
            Ok(Flow::Report(_)) => Err(report_outside()),
            Ok(Flow::Stop) | Err(Error::StopProcedure) => Err(Error::StopRun),
            Ok(Flow::Next) => {
                self.returned(&env, false)?;
                Ok(Flow::Next)
            }
            Err(e) => Err(e),
        }
    }

    /// `display`: the host draws the world as it is now, when it asked to
    /// ([`crate::Model::set_display_hook`]). The hook is out of [`Io`] while it runs, so a
    /// `display` in a reporter it asks for doesn't call it again.
    pub(crate) fn at_display(&mut self) {
        if let Some(mut hook) = self.io.display.take() {
            (hook.0)(self);
            self.io.display.get_or_insert(hook);
        }
    }

    /// A turn of a loop or of an `ask`: when the host asked for a frame of the view
    /// ([`crate::Model::set_frame_hook`]), it draws one now. Costs one relaxed load when it
    /// didn't. Called only between statements, where the world is as the code left it.
    #[inline(always)]
    pub(crate) fn frame_turn(&mut self) {
        if self.frame.due() {
            self.frame_now();
        }
    }

    #[cold]
    #[inline(never)]
    fn frame_now(&mut self) {
        self.io.frame_due.store(false, Ordering::Relaxed);
        if let Some(mut hook) = self.io.frame.take() {
            (hook.0)(self);
            self.io.frame.get_or_insert(hook);
        }
    }

    /// `runresult` with a string: the reporter's value for the agent running `runresult`.
    /// `own` is as in [`Machine::text_input`].
    pub(crate) fn report_text(
        &mut self,
        text: &str,
        scope: &[(Arc<str>, Slot)],
        own: Option<u16>,
        env: Env,
    ) -> Result<Value> {
        let names = scope.iter().map(|(name, _)| &**name);
        let snippets = self.io.snippets.as_mut().ok_or_else(no_text)?;
        let reporter = snippets
            .take(text, true, names, self.world.layout())
            .map_err(text_error)?;
        let ran = self.apart(|m| {
            m.exclusively(|m| m.run_text_procedure(&reporter.procedure, scope, own, env))
        });
        if let Some(snippets) = &mut self.io.snippets {
            snippets.give_back(reporter);
        }
        if ran.is_ok() {
            self.returned(&env, false)?;
        }
        match ran? {
            // Java's null: text reading a `let` slot no `let` has filled (`compile/shared_lets.rs`).
            Flow::Report(v) if v.is_null() => Err(Error::runtime("failed to report a result")),
            Flow::Report(v) => Ok(v),
            _ => Err(no_report()),
        }
    }

    // --- Agents ---------------------------------------------------------------------------

    /// Runs commands as one agent, for `ask` and the commands of new turtles. `stop` and the
    /// agent's death end only its own commands.
    pub(crate) fn run_as(&mut self, agent: Agent, block: &[Stmt], env: Env) -> Result<()> {
        if !self.world.agent_alive(agent) {
            return Ok(());
        }
        let context = self.io.new_context();
        let outer = std::mem::replace(&mut self.io.context, context);
        let ran = self.exclusively(|m| m.exec_block(block, env.with_agent(agent)));
        self.io.context = outer;
        match ran {
            Ok(Flow::Next | Flow::Stop) | Err(Error::Died | Error::StopRun) => Ok(()),
            Ok(Flow::Report(_)) => Err(report_outside()),
            Err(e) => Err(e),
        }
    }

    /// Evaluates a reporter as one agent, for `of`, `with` and the like.
    pub(crate) fn eval_as(&mut self, agent: Agent, node: &Node, env: Env) -> Result<Value> {
        self.eval(node, env.with_agent(agent))
    }

    /// `ask`: one agent runs the commands, or each member of an agentset does, in the
    /// shuffled order NetLogo uses ([`crate::random::ShuffledOrder`]).
    pub(crate) fn ask(
        &mut self,
        prim: Prim,
        target: Value,
        block: &[Stmt],
        env: Env,
    ) -> Result<()> {
        match target {
            Value::AgentSet(set) => {
                only_observer_asks_all(&set, env.agent)?;
                self.ask_set(&set, block, env)?
            }
            other => {
                let agent = self.single_agent(prim, &other)?;
                self.run_as(agent, block, env)?;
            }
        }
        self.stop_if_dead(env)
    }

    /// After commands it asked other agents to run, a turtle or link that they killed stops
    /// its own commands, as `die` does (a job that kills the agent that started it finishes
    /// that agent's code; Divide The Cake's turtles ask the turtles on their patch, themselves
    /// among them, to die, then go on).
    pub(crate) fn stop_if_dead(&self, env: Env) -> Result<()> {
        match env.agent {
            Agent::Turtle(_) | Agent::Link(_) if !self.world.agent_alive(env.agent) => {
                Err(Error::Died)
            }
            _ => Ok(()),
        }
    }

    /// `ask` with an agentset. In parallel mode independent agents run as
    /// [`crate::parallel`] says.
    pub(crate) fn ask_set(&mut self, set: &AgentSet, block: &[Stmt], env: Env) -> Result<()> {
        if let Some(result) = self.ask_in_parallel(set, block, env) {
            return result;
        }
        self.ask_in_turn(set, block, env)
    }

    /// `ask` with an agentset, one agent after another, as NetLogo runs it.
    pub(crate) fn ask_in_turn(&mut self, set: &AgentSet, block: &[Stmt], env: Env) -> Result<()> {
        let walk = self.world.walk(set);
        crate::world::walk_each!(self.world, walk, |agent| {
            self.frame_turn();
            self.run_as(agent, block, env)?;
        });
        self.stop_if_dead(env)
    }

    /// Runs the commands for these agents, in the shuffled order.
    pub(crate) fn ask_members(
        &mut self,
        members: Vec<Agent>,
        block: &[Stmt],
        env: Env,
    ) -> Result<()> {
        let mut order = self.world.shuffle_start(members);
        while let Some(agent) = self.world.shuffle_next(&mut order) {
            self.frame_turn();
            self.run_as(agent, block, env)?;
        }
        self.stop_if_dead(env)
    }

    /// An agent value as an agent, for code that one agent runs: a dead turtle or link, or
    /// `nobody`, is an error.
    pub(crate) fn single_agent(&self, prim: Prim, value: &Value) -> Result<Agent> {
        match value.agent() {
            Some(a) if self.world.agent_alive(a) => Ok(a),
            Some(Agent::Turtle(w)) => Err(dead(&self.world.dead_turtle_word(w))),
            Some(Agent::Link(k)) => Err(dead(&self.world.link_word(k))),
            // `distance` and `towards` ask for "an agent" (NetLogo 7.0.4, recorded).
            _ if matches!(
                prim,
                Prim::Distance | Prim::Towards | Prim::MoveTo | Prim::Face
            ) =>
            {
                Err(self.type_error(prim, "an agent", value))
            }
            _ => Err(self.type_error(prim, "an agent or agentset", value)),
        }
    }

    // --- Arguments ------------------------------------------------------------------------

    pub(crate) fn arg(&mut self, args: &[Node], i: usize, env: Env) -> Result<Value> {
        match args.get(i) {
            Some(node) => self.eval(node, env),
            None => Err(Error::runtime("missing input")),
        }
    }

    pub(crate) fn number_arg(
        &mut self,
        prim: Prim,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<f64> {
        let v = self.arg(args, i, env)?;
        self.number_of(prim, &v)
    }

    pub(crate) fn number_of(&self, prim: Prim, v: &Value) -> Result<f64> {
        match v {
            Value::Number(n) => Ok(*n),
            other => Err(self.type_error(prim, "a number", other)),
        }
    }

    pub(crate) fn bool_arg(
        &mut self,
        prim: Prim,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<bool> {
        let v = self.arg(args, i, env)?;
        self.bool_of(prim, &v)
    }

    pub(crate) fn bool_of(&self, prim: Prim, v: &Value) -> Result<bool> {
        match v {
            Value::Boolean(b) => Ok(*b),
            other => Err(self.type_error(prim, "a TRUE/FALSE", other)),
        }
    }

    /// [`Machine::bool_of`] for the value a condition gave for `agent`: of the conditions of
    /// `with` and `all?` NetLogo says "WITH expected a true/false value from (turtle 0), but got
    /// 0 instead."
    pub(crate) fn bool_cond(&self, prim: Prim, v: &Value, agent: Agent) -> Result<bool> {
        match v {
            Value::Boolean(b) => Ok(*b),
            other if matches!(prim, Prim::With | Prim::All) => Err(Error::runtime(format!(
                "{} expected a true/false value from {}, but got {} instead.",
                prim.name(),
                crate::dump::dump(self.world, &crate::prims::lists::agent_value(agent), false),
                crate::dump::dump(self.world, other, false)
            ))),
            other => Err(self.type_error(prim, "a TRUE/FALSE", other)),
        }
    }

    pub(crate) fn list_arg(
        &mut self,
        prim: Prim,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<crate::value::List> {
        let v = self.arg(args, i, env)?;
        match v {
            Value::List(items) => Ok(items),
            other => Err(self.type_error(prim, "a list", &other)),
        }
    }

    pub(crate) fn string_arg(
        &mut self,
        prim: Prim,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<Arc<str>> {
        let v = self.arg(args, i, env)?;
        match v {
            Value::String(s) => Ok(s),
            other => Err(self.type_error(prim, "a string", &other)),
        }
    }

    pub(crate) fn agentset_arg(
        &mut self,
        prim: Prim,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<AgentSet> {
        let v = self.arg(args, i, env)?;
        match v {
            Value::AgentSet(s) => Ok(s),
            other => Err(self.type_error(prim, "an agentset", &other)),
        }
    }

    pub(crate) fn closure_arg(
        &mut self,
        prim: Prim,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<Arc<Closure>> {
        let v = self.arg(args, i, env)?;
        match v {
            Value::Anonymous(c) => Ok(c),
            other => {
                // NetLogo names the kind the primitive takes.
                let kind = match prim {
                    Prim::Foreach => "an anonymous command",
                    _ => "an anonymous reporter",
                };
                Err(self.type_error(prim, kind, &other))
            }
        }
    }

    /// A type error in NetLogo's words: `FD expected input to be a number but got the string
    /// "a" instead.` An extension's primitive takes its inputs through NetLogo's extension
    /// interface, which says it in its own words: `Extension exception: Expected this input to
    /// be a string but got the number 5 instead.` (recorded in
    /// `crates/logos-native-bridge/tests/sound.rs`).
    pub(crate) fn type_error(&self, prim: Prim, expected: &str, got: &Value) -> Error {
        let name = self.prim_name(prim);
        if got.is_null() {
            return null_input(&name, expected);
        }
        let got = describe(self.world, got);
        if name.contains(':') {
            return Error::runtime(format!(
                "Extension exception: Expected this input to be {expected} but got {got} instead."
            ));
        }
        Error::runtime(format!(
            "{name} expected input to be {expected} but got {got} instead."
        ))
    }

    /// A primitive's name as an error says it: a link primitive of a breed by its breed's name.
    fn prim_name(&self, prim: Prim) -> String {
        let (breed, way, plural) = match prim {
            Prim::CreateLink(b, w) => (b, w, false),
            Prim::CreateLinks(b, w) => (b, w, true),
            other => return other.name(),
        };
        let b = self.world.layout().breed(breed);
        let word = if breed == crate::value::BreedId::LINKS {
            if plural { "links" } else { "link" }
        } else if plural {
            &b.name
        } else {
            &b.singular
        };
        let way = match way {
            crate::prims::Way::Any => "with",
            crate::prims::Way::Out => "to",
            crate::prims::Way::In => "from",
        };
        format!("CREATE-{word}-{way}").to_ascii_uppercase()
    }

    /// The turtle running the code, for turtle primitives.
    pub(crate) fn turtle(&self, prim: Prim, env: Env) -> Result<Who> {
        match env.agent {
            Agent::Turtle(w) => Ok(w),
            other => Err(context_error(prim, other, "turtle")),
        }
    }

    /// The patch running the code, or the patch the turtle running it is on.
    pub(crate) fn here(&self, prim: Prim, env: Env) -> Result<PatchId> {
        match env.agent {
            Agent::Patch(p) => Ok(p),
            Agent::Turtle(w) => self.turtle_patch(w),
            other => Err(context_error(prim, other, "turtle or patch")),
        }
    }
}

/// Times a call for the `profile` feature: a primitive by where it is in the code.
#[cfg(feature = "profile")]
fn profiled<T>(site: crate::profile::Site, at: &T) -> crate::profile::Guard {
    crate::profile::enter(site, at as *const T as usize)
}

/// The error of Java's null given to a primitive that takes a value of a kind (an anonymous
/// reporter's input that reads a `let` never run, `compile/shared_lets.rs`). NetLogo 7.0.4's
/// compiled code takes a number or TRUE/FALSE out of its box before the primitive sees it, and
/// fails on the null, in its first local variable after the context (measured 2026-12-26 for
/// `+ - * / ^ mod sqrt sin round int floor random item not and`, and with the null deep in a
/// longer expression); `fput` and `count` call the list's and the agentset's method on it; the
/// others say what they expected, without what they got.
fn null_input(name: &str, expected: &str) -> Error {
    let called = match (name, expected) {
        ("FPUT", _) => Some(("org.nlogo.core.LogoList.fput(Object)", 3)),
        ("COUNT", _) => Some(("org.nlogo.agent.AgentSet.count()", 2)),
        ("PRECISION", _) | ("IFELSE-VALUE", _) => None,
        (_, "a number") => Some(("java.lang.Double.doubleValue()", 2)),
        (_, "a TRUE/FALSE") => Some(("java.lang.Boolean.booleanValue()", 2)),
        _ => None,
    };
    match called {
        Some((method, local)) => Error::java(
            "java.lang.NullPointerException",
            &format!("Cannot invoke \"{method}\" because \"<local{local}>\" is null"),
        ),
        None => Error::runtime(format!("{name} expected input to be {expected}.")),
    }
}

/// Only the observer can ask all the turtles or all the patches (NetLogo's message, recorded).
pub(crate) fn only_observer_asks_all(set: &AgentSet, asker: Agent) -> Result<()> {
    let all = match set {
        AgentSet::Turtles => "turtles",
        AgentSet::Patches => "patches",
        _ => return Ok(()),
    };
    if asker == Agent::Observer {
        return Ok(());
    }
    Err(Error::runtime(format!(
        "Only the observer can ASK the set of all {all}."
    )))
}

/// The command block argument of a primitive.
pub(crate) fn commands(args: &[Node], i: usize) -> Result<&[Stmt]> {
    match args.get(i) {
        Some(Node::Commands(block)) => Ok(block),
        _ => Err(Error::runtime("expected a command block")),
    }
}

/// The reporter block argument of a primitive.
pub(crate) fn reporter(args: &[Node], i: usize) -> Result<&Node> {
    match args.get(i) {
        Some(Node::Reporter(node)) => Ok(node),
        _ => Err(Error::runtime("expected a reporter block")),
    }
}

fn destructure(value: &Value, n: usize, prim: &str) -> Result<crate::value::List> {
    match value {
        Value::List(items) if items.len() >= n => Ok(items.clone()),
        Value::List(items) => Err(Error::runtime(format!(
            "The list given to {prim} has only {} items, but {n} names were given",
            items.len()
        ))),
        _ => Err(Error::runtime(format!(
            "{prim} expected a list to take apart"
        ))),
    }
}

pub(crate) fn unsupported(name: &str) -> Error {
    Error::runtime(format!(
        "{} is not supported by the native engine yet",
        name.to_ascii_uppercase()
    ))
}

/// What NetLogo's `OF` says it expected when it is given a value that is no agent, for a
/// reporter that is one variable alone: `end1` asks for a link, `xcor` for a turtle, `pxcor`
/// for a turtle or a patch, `color` for a turtle or a link. Any other reporter, `(list xcor
/// ycor)` and `xcor + 1` too, gets "an agent or agentset" (`None`) (NetLogo 7.0.4, measured
/// for 37 reporters, at the top level, inside `ask` and inside `with`).
pub(crate) fn of_expected(what: &Node) -> Option<&'static str> {
    match what {
        Node::Var(AgentVar::Turtle(_)) => Some("a turtle agentset or turtle"),
        Node::Var(AgentVar::Patch(_)) => {
            Some("a turtle agentset or patch agentset or turtle or patch")
        }
        Node::Var(AgentVar::Link(_)) => Some("a link agentset or link"),
        Node::Var(AgentVar::TurtleOrLink(..)) => {
            Some("a turtle agentset or link agentset or turtle or link")
        }
        Node::Compiled(c) => of_expected(&c.node),
        _ => None,
    }
}

impl Machine<'_> {
    /// `stop` written in an anonymous procedure (at any depth of blocks in it). Run by the agent
    /// that runs the procedure around the anonymous one, it ends that whole procedure; run by
    /// another agent, it errors when the procedure's agent is the observer ("this code can't be
    /// run by a turtle, only by the observer") and otherwise ends the anonymous procedure only
    /// (NetLogo 7.0.4, probed in `tests/stop_in_lambda.rs`), as it does in a job's own commands
    /// (`tests/stop_in_a_job.rs`).
    pub(crate) fn stop_in_lambda(&mut self) -> Exec {
        let runner = self.lambda_runner.unwrap_or(self.proc_owner);
        if runner == self.proc_owner {
            return Err(Error::StopProcedure);
        }
        if self.proc_owner == Agent::Observer && self.careful == 0 && self.apart > 0 {
            let me = match runner {
                Agent::Observer => "the observer",
                Agent::Turtle(_) => "a turtle",
                Agent::Patch(_) => "a patch",
                Agent::Link(_) => "a link",
            };
            if self.deferred.is_none() {
                self.deferred = Some(format!(
                    "this code can't be run by {me}, only by the observer"
                ));
            }
            return Err(Error::StopProcedure);
        }
        Ok(Flow::Stop)
    }
}

/// The refusal of code for an agent it isn't for ("this code can't be run by a patch, only by a
/// turtle"): `who` is who the code is for, `bit` the one that would run it.
pub(crate) fn refuse_kind(who: u8, bit: u8) -> Result<()> {
    if who & bit != 0 || who == 15 {
        return Ok(());
    }
    let me = match bit {
        8 => "the observer",
        4 => "a turtle",
        2 => "a patch",
        _ => "a link",
    };
    let only = match who {
        8 => ", only by the observer",
        4 => ", only by a turtle",
        2 => ", only by a patch",
        1 => ", only by a link",
        _ => "",
    };
    Err(Error::runtime(format!(
        "this code can't be run by {me}{only}"
    )))
}

/// [`refuse_kind`] for the agent running the code.
pub(crate) fn refuse_agent_running(agent: Agent, who: u8) -> Result<()> {
    refuse_kind(
        who,
        match agent {
            Agent::Observer => 8,
            Agent::Turtle(_) => 4,
            Agent::Patch(_) => 2,
            Agent::Link(_) => 1,
        },
    )
}

/// `of` refuses an agent, or an agentset of one kind, that the block they are given can't
/// run for, before anything in it runs (even for an empty agentset): `value` is the target.
pub(crate) fn refuse_agent(value: &Value, who: u8) -> Result<()> {
    let bit = match value {
        Value::Turtle(_) => 4,
        Value::Patch(_) => 2,
        Value::Link(_) => 1,
        Value::AgentSet(set) => match set.kind() {
            crate::value::AgentKind::Turtles => 4,
            crate::value::AgentKind::Patches => 2,
            crate::value::AgentKind::Links => 1,
            crate::value::AgentKind::Observer => return Ok(()),
        },
        _ => return Ok(()),
    };
    refuse_kind(who, bit)
}

pub(crate) fn dead(kind: &str) -> Error {
    Error::runtime(format!("That {kind} is dead."))
}

pub(crate) fn report_outside() -> Error {
    Error::runtime("REPORT can only be used inside TO-REPORT.")
}

/// A reporter procedure whose agent died in it (`die`) reports nothing: NetLogo says so by name.
pub(crate) fn failed_to_report(e: Error, name: &str) -> Error {
    match e {
        Error::Died | Error::StopRun => Error::runtime(format!(
            "the {} procedure failed to report a result",
            name.to_ascii_uppercase()
        )),
        other => other,
    }
}

/// The error of text to run where nothing compiles it.
fn no_text() -> Error {
    Error::runtime("this code can't compile text at run time")
}

/// What `run` and `runresult` report for text that doesn't compile.
fn text_error(e: ModelError) -> Error {
    match e {
        ModelError::Runtime(e) => e,
        ModelError::Compile(CompileError::Syntax(errors)) if !errors.is_empty() => {
            Error::runtime(errors[0].message.clone())
        }
        other => Error::runtime(other.to_string()),
    }
}

pub(crate) fn no_report() -> Error {
    Error::runtime("Reached end of reporter procedure without REPORT being called.")
}

/// The error of a reporter procedure whose agent died before it reported: its own `die`, or
/// an `ask` after which the agent that asked is dead (NetLogo 7.0.4, measured headless as a
/// black box: `tests/asker_dies.rs`). A command procedure ends quietly instead.
pub(crate) fn died_reporting(name: &str) -> Error {
    failed_to_report(Error::Died, name)
}

fn agent_kind(agent: Agent) -> &'static str {
    match agent {
        Agent::Observer => "an observer",
        Agent::Turtle(_) => "a turtle",
        Agent::Patch(_) => "a patch",
        Agent::Link(_) => "a link",
    }
}

pub(crate) fn context_error(prim: Prim, agent: Agent, only: &str) -> Error {
    // NetLogo joins the kinds with a slash: "turtle/patch-only", "turtle/link-only".
    let only = only.replace(" or ", "/");
    Error::runtime(format!(
        "You can't use {} in {} context, because {} is {only}-only.",
        prim.name(),
        agent_kind(agent),
        prim.name()
    ))
}

fn wrong_agent_for_var(var: AgentVar, agent: Agent) -> Error {
    if let (AgentVar::Patch(_), Agent::Observer) = (var, agent) {
        // NetLogo's words, from `crates/logos-native-bridge/tests/gis.rs`'s recording.
        return Error::runtime(
            "the observer can't access a patch variable without specifying which patch",
        );
    }
    if let (AgentVar::Turtle(_), Agent::Patch(_)) = (var, agent) {
        // NetLogo's words, read from a model run through the bridge.
        return Error::runtime(
            "A patch can't access a turtle variable without specifying which turtle.",
        );
    }
    if let Agent::Patch(_) = agent {
        match var {
            AgentVar::Link(_) => {
                return Error::runtime(
                    "A patch can't access a link variable without specifying which link.",
                );
            }
            AgentVar::TurtleOrLink(..) => {
                return Error::runtime(
                    "A patch can't access a turtle or link variable without specifying which agent.",
                );
            }
            _ => {}
        }
    }
    // NetLogo 7.0.4's words for the others (`[ w ] of myself` of a patch, a turtle or a link).
    match (agent, var) {
        (Agent::Turtle(_), AgentVar::Link(_)) => {
            return Error::runtime(
                "A turtle can't access a link variable without specifying which link.",
            );
        }
        (Agent::Link(_), AgentVar::Turtle(_)) => {
            return Error::runtime(
                "a link can't access a turtle variable without specifying which turtle",
            );
        }
        (Agent::Link(_), AgentVar::Patch(_)) => {
            return Error::runtime(
                "a link can't access a patch variable without specifying which patch",
            );
        }
        _ => {}
    }
    let owner = match var {
        AgentVar::Turtle(_) => "turtles",
        AgentVar::Patch(_) => "turtles and patches",
        AgentVar::Link(_) => "links",
        AgentVar::TurtleOrLink(..) => "turtles and links",
    };
    Error::runtime(format!(
        "{} can't use this variable; only {owner} have it",
        agent_kind(agent)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A result that may be an error comes back in two registers for the compiled code's
    /// conditions and numbers, as the runtime error keeps its message behind a pointer.
    #[test]
    fn a_condition_or_a_number_that_may_fail_fits_two_words() {
        assert!(std::mem::size_of::<Result<bool>>() <= 16);
        assert!(std::mem::size_of::<Result<f64>>() <= 16);
    }
}

#[cfg(test)]
mod fixed_clock_tests {
    use super::*;

    fn fixed() -> Io {
        Io {
            fixed_clock: FixedClock::from_value(Some("1")),
            ..Io::default()
        }
    }

    #[test]
    fn the_variable_decides_whether_there_is_a_test_clock() {
        for off in [None, Some(""), Some("0")] {
            assert!(FixedClock::from_value(off).is_none(), "{off:?}");
        }
        assert!(FixedClock::from_value(Some("1")).is_some());
    }

    /// With no test clock the clocks are the real ones: time passes by itself, `wait` sleeps and
    /// `every` runs its commands again once the time has passed.
    #[test]
    fn without_the_variable_the_clock_is_real() {
        let mut io = Io::default();
        assert!(io.fixed_clock.is_none());
        let before = io.now();
        io.wait(0.03).unwrap();
        assert!(io.now().duration_since(before).as_secs_f64() >= 0.03);
        assert!(io.every_due(1, 0.02));
        assert!(!io.every_due(1, 0.02));
        std::thread::sleep(Duration::from_millis(30));
        assert!(io.every_due(1, 0.02));
    }

    /// With it, what runs depends only on the calls: `every 0.1` runs on every third look at the
    /// time (0.05 each), `wait` moves the clock without sleeping, and the same calls give the
    /// same answers each time.
    #[test]
    fn with_the_variable_the_clock_moves_only_by_calls() {
        let run = || {
            let mut io = fixed();
            let start = io.now();
            let ran: Vec<bool> = (0..7).map(|_| io.every_due(1, 0.1)).collect();
            io.wait(2.5).unwrap();
            let waited = io.now().duration_since(start).as_secs_f64();
            (ran, waited)
        };
        let (ran, waited) = run();
        assert_eq!(ran, [true, false, false, true, false, false, true]);
        assert!((waited - (7.0 * 0.05 + 2.5)).abs() < 1e-9, "{waited}");
        assert_eq!(run(), (ran, waited));
    }
}

/// The error of `first`, `last`, `but-first` or `but-last` of a computed empty string, which
/// names the engine's `report` until the statement it is in is known: NetLogo 7.0.4 names
/// `set` or `let` there (`crate::code::names_the_statement`).
pub(crate) fn name_the_statement(
    error: Error,
    statement: &str,
    value: &crate::code::Node,
) -> Error {
    match error {
        Error::Runtime(m)
            if m.starts_with("report got an empty string as input.")
                && crate::code::names_the_statement(value) =>
        {
            Error::runtime(format!(
                "{}{}",
                crate::code::empty_string_name(value, statement),
                &m["report".len()..]
            ))
        }
        other => other,
    }
}
