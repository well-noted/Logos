//! The primitives the engine runs: those of turtles and patches, of links, and for lists and
//! strings `run` and `runresult` with text, reading files and
//! `at-points`, and the mouse primitives, as NetLogo reports them without a
//! view, and the event queue that runs in place of `logos-time.nls` ([`time`]). Each is one variant of [`Prim`]; [`primitive`] and
//! [`breed_primitive`] turn a name from the parse into one, and a name with no variant is
//! reported as unsupported ([`crate::code::Program::unsupported`]).
//!
//! The commands and reporters are run by [`Machine::exec_prim`] and [`Machine::eval_prim`],
//! with the work in the modules below. What each primitive does comes from NetLogo's
//! dictionary; the random draws and the orders it uses are checked against recordings made in
//! NetLogo 7.0.4 (`tests/conformance.rs`).

pub(crate) mod agents;
pub(crate) mod arduino;
mod bitmap;
mod colors;
mod concurrent;
pub(crate) mod control;
mod csv_format;
pub(crate) mod data;
mod exchange;
pub(crate) mod external;
mod fetch;
mod files;
pub(crate) use files::number_word_error;
pub mod gis;
pub(crate) mod gogo;
pub(crate) mod hubnet;
mod images;
mod import_a;
mod jpeg;
mod json;
pub(crate) mod landscape;
mod linalg;
mod links;
pub(crate) mod lists;
#[cfg(feature = "llm-and-publishing")]
pub(crate) mod llm;
#[cfg(feature = "llm-and-publishing")]
mod llm_egress;
mod logotime;
mod ls;
pub(crate) mod math;
mod matrix;
mod multiplex;
mod nw;
pub(crate) mod palette;
mod plot;
pub(crate) mod profiler;
mod py;
mod resource;
mod rnd;
mod samples;
mod sortby;
pub(crate) mod sound;
mod sr;
pub mod time;
mod time_ext;
pub(crate) mod turtles;
pub(crate) mod vid;
pub(crate) mod view25d;
mod world_file;

pub use arduino::ArduinoOp;
pub use bitmap::BitmapOp;
pub(crate) use data::table_find;
pub use data::{DataOp, ExtValue};
pub use fetch::FetchOp;
pub use files::Files;
pub use gis::{GisObject, GisOp};
pub use gogo::GogoOp;
pub use hubnet::HubNetOp;
pub use import_a::ImportAOp;
pub use landscape::LandscapeOp;
pub use links::Way;
#[cfg(feature = "llm-and-publishing")]
pub use llm::LlmOp;
pub use ls::{ChildError, LevelSpace, LsOp, ModelOpener, Opener};
pub use matrix::MatrixOp;
pub use multiplex::{MultiplexOp, MultiplexState};
pub use nw::NwOp;
pub use palette::PaletteOp;
pub use profiler::ProfilerOp;
pub use py::{PyOp, PythonSetting};
pub use resource::ResourceOp;
pub use rnd::RndOp;
pub use samples::SampleOp;
pub use sound::{SoundEvent, SoundOp};
pub use sr::SrOp;
pub use time::{Schedule, TimeOp};
pub use time_ext::{EventSchedule, TimeExtOp};
pub use vid::{MovieError, Opened, Picture, VidOp, VideoHost, VideoSource};
pub use view25d::View25dOp;

use crate::code::Node;
use crate::eval::{Env, Error, Exec, Machine, Result};
use crate::value::{BreedId, Value};
use crate::world::PatchVar;

/// A primitive the engine supports. Breed primitives carry their breed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prim {
    // Control.
    If,
    IfElse,
    IfElseValue,
    Repeat,
    While,
    Loop,
    Stop,
    /// `stop` written inside an anonymous procedure ([`Machine::stop_in_lambda`]).
    StopLambda,
    /// Before a statement of the commands given to an `ask` whose agents the compiler can't tell,
    /// or of an anonymous procedure: refuses the agent running them if it is not one the
    /// statement is for (bits of who; [`crate::eval::refuse_kind`]). With an input, a reporter:
    /// the check of the agent running it, then the input.
    CheckAgent(u8),
    Report,
    Ask,
    /// `ask-concurrent`: the agents take turns (`concurrent.rs`).
    AskConcurrent,
    Carefully,
    ErrorMessage,
    Foreach,
    Run,
    RunResult,
    /// `error`, which raises a runtime error.
    ErrorCommand,
    WithLocalRandomness,
    WithoutInterruption,
    // The world, ticks and output.
    ClearAll,
    ClearGlobals,
    ClearTurtles,
    ClearPatches,
    ClearLinks,
    ClearTicks,
    ResetTicks,
    Tick,
    TickAdvance,
    Ticks,
    SetupPlots,
    UpdatePlots,
    SetCurrentPlot,
    PlotXMin,
    PlotXMax,
    PlotYMin,
    PlotYMax,
    PlotName,
    RandomSeed,
    SetDefaultShape,
    /// Commands for the view, plots and the interface, which don't change the world: the
    /// arguments are run (they may draw random numbers) and nothing else happens.
    Ignore,
    /// `display`, which does nothing here either, but ends a turn in `ask-concurrent`.
    Display,
    Print,
    Show,
    Type,
    Write,
    /// `netlogo-version`: the engine works as NetLogo 7.0.4 does.
    NetLogoVersion,
    /// `output-print` and its kin: as `print`, for the interface's output area.
    OutputPrint,
    OutputShow,
    OutputType,
    OutputWrite,
    /// `wait`: pauses for a number of seconds.
    Wait,
    /// The view's perspective: `watch`, `watch-me`, `follow`, `follow-me`, `ride`, `ride-me`,
    /// `reset-perspective`, and `subject`.
    Watch,
    WatchMe,
    Follow,
    FollowMe,
    Ride,
    RideMe,
    ResetPerspective,
    /// `resize-world`, `set-patch-size` and `patch-size`.
    ResizeWorld,
    SetPatchSize,
    SetTopology,
    SetPlotBackgroundColor,
    PatchSize,
    /// The questions to the user ([`crate::eval::UserRequest`]).
    UserMessage,
    UserInput,
    UserYesOrNo,
    UserOneOf,
    UserFile,
    UserNewFile,
    UserDirectory,
    /// `date-and-time`, `new-seed`, `home-directory` and `shapes`.
    DateAndTime,
    NewSeed,
    HomeDirectory,
    Shapes,
    LinkShapes,
    Subject,
    /// The drawing layer: `stamp`, `stamp-erase`, `clear-drawing`.
    Stamp,
    StampErase,
    ClearDrawing,
    /// `export-view`: the view to a PNG file, drawn by the host.
    ExportView,
    /// `export-interface`, which needs NetLogo's window.
    ExportInterface,
    /// `__check-syntax`: the compiler's message for some commands, or "".
    CheckSyntax,
    /// Plots ([`crate::plots`]).
    PlotPoint,
    PlotXY,
    ClearPlot,
    ClearAllPlots,
    SetCurrentPlotPen,
    PlotPenReset,
    PlotPenUp,
    PlotPenDown,
    SetPlotPenColor,
    SetPlotPenMode,
    SetPlotPenInterval,
    SetPlotXRange,
    SetPlotYRange,
    SetHistogramNumBars,
    Histogram,
    AutoPlotOn,
    AutoPlotOff,
    AutoPlotXOn,
    AutoPlotXOff,
    AutoPlotYOn,
    AutoPlotYOff,
    CreateTemporaryPlotPen,
    PlotPenExists,
    AutoPlot,
    AutoPlotX,
    AutoPlotY,
    /// Colors ([`colors`]).
    BaseColors,
    Rgb,
    Hsb,
    ExtractRgb,
    ExtractHsb,
    ApproximateRgb,
    ApproximateHsb,
    /// `modes`: the most common items of a list.
    Modes,
    /// `min-n-of`, `max-n-of`, `in-cone`, `who-are-not`.
    MinNOf,
    MaxNOf,
    InCone,
    WhoAreNot,
    /// `uphill`, `uphill4`, `downhill`, `downhill4`.
    Uphill,
    Uphill4,
    Downhill,
    Downhill4,
    /// `every`, `timer`, `reset-timer`.
    Every,
    Timer,
    ResetTimer,
    /// The BehaviorSpace run the code is in: its number and its experiment's name.
    BehaviorspaceRunNumber,
    BehaviorspaceExperimentName,
    WorldWidth,
    WorldHeight,
    MinPxcor,
    MaxPxcor,
    MinPycor,
    MaxPycor,
    NetLogoWeb,
    /// `mouse-down?`, `mouse-inside?`, `mouse-xcor` and `mouse-ycor`: the host's view's mouse
    /// (`crate::mouse`), or false, false, 0 and 0 without a view, as NetLogo reports them
    /// headless.
    MouseDown,
    MouseInside,
    MouseXcor,
    MouseYcor,
    // Agents and agentsets.
    Turtles,
    Patches,
    Links,
    /// The agentset of a breed: `<breeds>`.
    BreedSet(BreedId),
    Turtle,
    /// `<breed> number`: the turtle with that who number, if it is of the breed.
    BreedTurtle(BreedId),
    Patch,
    SelfAgent,
    Myself,
    /// Its input, an agent or agentset, checked to be one the code it is given to run (an `ask` or
    /// `of` block) can run for: bits of who ([`crate::eval::refuse_agent`]). The compiler wraps the
    /// target of an `ask` or `of` whose kind it can't tell with it.
    ForAgents(u8),
    Other,
    With,
    Of,
    Count,
    Any,
    All,
    OneOf,
    /// `one-of (agentset with [...])` as NetLogo's compiler rewrites it
    /// ([`crate::compile`]): the first agent in a shuffled order that passes.
    OneOfWith,
    /// `any? (agentset with [...])` as NetLogo's compiler rewrites it: the agentset in order
    /// until an agent passes.
    AnyWith,
    /// `other (agentset with [...])` and `(other agentset) with [...]` as NetLogo's compiler
    /// rewrites them: the condition isn't run for the agent itself.
    OtherWith,
    /// `any?` of [`Prim::OtherWith`]: the agentset in order until another agent passes.
    AnyOtherWith,
    /// `patches with [pxcor = value]` as NetLogo's compiler rewrites it: the column, from
    /// bottom to top.
    PatchColumn,
    /// `patches with [pycor = value]`: the row, from left to right.
    PatchRow,
    /// `sum [variable] of neighbors` for a patch variable, as NetLogo's compiler rewrites it:
    /// the neighbors' values added in the neighbors' order, with no shuffle.
    NeighborSum(PatchVar),
    /// The same for `neighbors4`.
    NeighborSum4(PatchVar),
    /// The end of a reporter procedure that has reported nothing, which is an error: what a
    /// call written out as an expression (`closure/calls.rs`) comes to when no case reports.
    NothingReported,
    NOf,
    UpToNOf,
    MaxOneOf,
    MinOneOf,
    WithMax,
    WithMin,
    /// `turtles-here` (for `turtles`) and `<breeds>-here`.
    TurtlesHere(BreedId),
    /// `turtles-on` (for `turtles`) and `<breeds>-on`: each patch's turtles once.
    TurtlesOn(BreedId),
    /// `<breeds>-on` a set of turtles written so that NetLogo visits a patch once for each of
    /// the set's turtles on it ([`crate::compile`]): the breed's turtles there come that many
    /// times.
    TurtlesOnEach(BreedId),
    TurtlesAt(BreedId),
    PatchHere,
    PatchAt,
    PatchAhead,
    PatchRightAndAhead,
    PatchLeftAndAhead,
    PatchAtHeadingAndDistance,
    Neighbors,
    Neighbors4,
    InRadius,
    NoTurtles,
    NoPatches,
    NoLinks,
    TurtleSet,
    PatchSet,
    AtPoints,
    IsBreed(BreedId),
    // Turtles.
    CreateTurtles(BreedId),
    CreateOrderedTurtles(BreedId),
    Sprout(BreedId),
    /// `hatch`: new turtles of the parent's breed.
    Hatch,
    HatchBreed(BreedId),
    Die,
    Forward,
    Back,
    Jump,
    Right,
    Left,
    SetXY,
    MoveTo,
    Face,
    FaceXY,
    Home,
    HideTurtle,
    ShowTurtle,
    PenDown,
    PenUp,
    PenErase,
    Distance,
    DistanceXY,
    Towards,
    TowardsXY,
    CanMove,
    Dx,
    Dy,
    // Patches.
    Diffuse,
    Diffuse4,
    // Links. A breed of [`BreedId::LINKS`] means links of every breed, as `link-neighbors`
    // and the other primitives without a breed in their name look at all of them.
    /// `create-link-with` (any way: undirected), `create-link-to` (out) and
    /// `create-link-from` (in), and their breeds' forms.
    CreateLink(BreedId, Way),
    /// `create-links-with`, `create-links-to` and `create-links-from`, with a turtleset.
    CreateLinks(BreedId, Way),
    /// `link-neighbors`, `in-link-neighbors`, `out-link-neighbors`.
    LinkNeighbors(BreedId, Way),
    /// `link-neighbor?`, `in-link-neighbor?`, `out-link-neighbor?`.
    IsLinkNeighbor(BreedId, Way),
    /// `my-links`, `my-in-links`, `my-out-links`.
    MyLinks(BreedId, Way),
    /// `link-with`, `in-link-from`, `out-link-to`.
    LinkWith(BreedId, Way),
    /// `link end1 end2` and `<breed> end1 end2` for a link breed.
    BreedLink(BreedId),
    BothEnds,
    OtherEnd,
    LinkSet,
    LinkLength,
    LinkHeading,
    IsDirectedLink,
    IsUndirectedLink,
    HideLink,
    ShowLink,
    LayoutCircle,
    LayoutSpring,
    LayoutRadial,
    LayoutTutte,
    /// `tie` and `untie`: a link's `tie-mode` to "fixed" or "none".
    Tie,
    Untie,
    // Files.
    FileOpen,
    FileClose,
    FileCloseAll,
    FileRead,
    FileReadLine,
    FileReadCharacters,
    FileAtEnd,
    FileExists,
    /// `file-write`, `file-print`, `file-type` and `file-show` to the current file.
    FileWrite,
    FilePrint,
    FileType,
    FileShow,
    FileFlush,
    FileDelete,
    SetCurrentDirectory,
    /// `import-world`, `export-world`, `export-plot`, `export-all-plots` and
    /// `export-output` (`world_file.rs`).
    ImportWorld,
    ExportWorld,
    /// `import-pcolors`, `import-pcolors-rgb` and `import-drawing` (`images.rs`).
    ImportPcolors,
    ImportPcolorsRgb,
    ImportDrawing,
    ExportPlot,
    ExportAllPlots,
    ExportOutput,
    /// `clear-output`: the output area's text.
    ClearOutput,
    ReadFromString,
    // Numbers and logic.
    Plus,
    Minus,
    Negate,
    Times,
    Divide,
    Power,
    Lt,
    Gt,
    Le,
    Ge,
    Eq,
    Ne,
    And,
    Or,
    Xor,
    Not,
    Abs,
    Floor,
    Ceiling,
    Round,
    Int,
    Precision,
    Mod,
    Remainder,
    Sqrt,
    Exp,
    Ln,
    Log,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Max,
    Min,
    Mean,
    Median,
    Sum,
    Variance,
    StandardDeviation,
    Random,
    RandomFloat,
    RandomNormal,
    RandomExponential,
    RandomPoisson,
    RandomGamma,
    RandomXcor,
    RandomYcor,
    RandomPxcor,
    RandomPycor,
    SubtractHeadings,
    ScaleColor,
    WrapColor,
    ShadeOf,
    IsNumber,
    IsString,
    IsList,
    IsBoolean,
    IsAgent,
    IsAgentSet,
    IsTurtle,
    IsPatch,
    IsLink,
    IsTurtleSet,
    IsPatchSet,
    IsLinkSet,
    IsAnonymousCommand,
    IsAnonymousReporter,
    // Lists and strings.
    List,
    Sentence,
    Fput,
    Lput,
    First,
    Last,
    ButFirst,
    ButLast,
    /// `bf`, `butfirst`, `bl` and `butlast`: as the two above, but their errors name the primitive
    /// as it was written.
    Bf,
    Bl,
    Butfirst,
    Butlast,
    Item,
    Sublist,
    Substring,
    Length,
    Empty,
    Member,
    Position,
    Remove,
    RemoveItem,
    RemoveDuplicates,
    ReplaceItem,
    InsertItem,
    Reverse,
    Sort,
    SortBy,
    SortOn,
    NValues,
    Map,
    Filter,
    Reduce,
    Range,
    Shuffle,
    Word,
    // Continuous time.
    /// A public procedure of `logos-time.nls`, which the engine runs in place of the file's
    /// code (`time::install`). Code can't name it: it is the body of that procedure.
    Time(TimeOp),
    /// A primitive of the `gis` extension ([`gis`]).
    Gis(GisOp),
    /// A `landscape:` primitive ([`LandscapeOp`]).
    Landscape(LandscapeOp),
    /// A `table:`, `array:` or `csv:` primitive ([`DataOp`]).
    Data(DataOp),
    /// An `nw:` primitive ([`NwOp`]).
    Nw(NwOp),
    /// An `rnd:` primitive ([`RndOp`]).
    Rnd(RndOp),
    /// A `palette:` primitive ([`PaletteOp`]).
    Palette(PaletteOp),
    /// A primitive of the `time` extension's schedule ([`TimeExtOp`]).
    TimeExt(TimeExtOp),
    /// A primitive of the matrix extension ([`MatrixOp`]).
    Matrix(MatrixOp),
    /// An `ls:` (LevelSpace) primitive ([`LsOp`]).
    Ls(LsOp),
    /// A `py:` (Python) primitive ([`PyOp`]).
    Py(PyOp),
    /// An `llm:` (NetLogo's LLM extension) primitive ([`LlmOp`]).
    #[cfg(feature = "llm-and-publishing")]
    Llm(LlmOp),
    /// An `sr:` (Simple R) primitive ([`SrOp`]).
    Sr(SrOp),
    /// A `profiler:` primitive ([`ProfilerOp`]).
    Profiler(ProfilerOp),
    /// A primitive of the `sample` or `sample-scala` extension ([`SampleOp`]).
    Sample(SampleOp),
    /// A `resource:` primitive ([`ResourceOp`]).
    Resource(ResourceOp),
    /// An `import-a:` primitive ([`ImportAOp`]).
    ImportA(ImportAOp),
    /// A `fetch:` primitive ([`FetchOp`]).
    Fetch(FetchOp),
    /// A `bitmap:` primitive ([`BitmapOp`]).
    Bitmap(BitmapOp),
    /// A `sound:` primitive ([`SoundOp`]).
    Sound(SoundOp),
    /// A HubNet primitive ([`HubNetOp`]).
    HubNet(HubNetOp),
    /// A `multiplex:` primitive ([`MultiplexOp`]).
    Multiplex(MultiplexOp),
    /// An `arduino:` primitive ([`ArduinoOp`]).
    Arduino(ArduinoOp),
    /// A `gogo:` primitive ([`GogoOp`]).
    Gogo(GogoOp),
    /// A `vid:` primitive ([`VidOp`]).
    Vid(VidOp),
    /// A `view2.5d:` primitive ([`View25dOp`]).
    View25d(View25dOp),
}

/// Every supported primitive by name, aliases included, as the primitive table names them.
const NAMES: &[(&str, Prim)] = &[
    ("if", Prim::If),
    ("ifelse", Prim::IfElse),
    ("if-else", Prim::IfElse),
    ("ifelse-value", Prim::IfElseValue),
    ("repeat", Prim::Repeat),
    ("while", Prim::While),
    ("loop", Prim::Loop),
    ("stop", Prim::Stop),
    ("report", Prim::Report),
    ("ask", Prim::Ask),
    ("ask-concurrent", Prim::AskConcurrent),
    ("carefully", Prim::Carefully),
    ("error-message", Prim::ErrorMessage),
    ("foreach", Prim::Foreach),
    ("run", Prim::Run),
    ("runresult", Prim::RunResult),
    ("run-result", Prim::RunResult),
    ("error", Prim::ErrorCommand),
    ("with-local-randomness", Prim::WithLocalRandomness),
    ("without-interruption", Prim::WithoutInterruption),
    ("clear-all", Prim::ClearAll),
    ("ca", Prim::ClearAll),
    ("clear-globals", Prim::ClearGlobals),
    ("clear-turtles", Prim::ClearTurtles),
    ("ct", Prim::ClearTurtles),
    ("clear-patches", Prim::ClearPatches),
    ("cp", Prim::ClearPatches),
    ("clear-links", Prim::ClearLinks),
    ("clear-ticks", Prim::ClearTicks),
    ("reset-ticks", Prim::ResetTicks),
    ("tick", Prim::Tick),
    ("tick-advance", Prim::TickAdvance),
    ("ticks", Prim::Ticks),
    ("random-seed", Prim::RandomSeed),
    ("set-default-shape", Prim::SetDefaultShape),
    ("display", Prim::Display),
    ("no-display", Prim::Ignore),
    ("watch", Prim::Watch),
    ("watch-me", Prim::WatchMe),
    ("follow", Prim::Follow),
    ("follow-me", Prim::FollowMe),
    ("ride", Prim::Ride),
    ("ride-me", Prim::RideMe),
    ("reset-perspective", Prim::ResetPerspective),
    ("rp", Prim::ResetPerspective),
    ("subject", Prim::Subject),
    ("user-message", Prim::UserMessage),
    ("user-input", Prim::UserInput),
    ("user-yes-or-no?", Prim::UserYesOrNo),
    ("user-one-of", Prim::UserOneOf),
    ("user-file", Prim::UserFile),
    ("user-new-file", Prim::UserNewFile),
    ("user-directory", Prim::UserDirectory),
    ("beep", Prim::Ignore),
    ("export-view", Prim::ExportView),
    ("export-interface", Prim::ExportInterface),
    ("__check-syntax", Prim::CheckSyntax),
    ("stamp", Prim::Stamp),
    ("stamp-erase", Prim::StampErase),
    ("clear-drawing", Prim::ClearDrawing),
    ("cd", Prim::ClearDrawing),
    ("clear-output", Prim::ClearOutput),
    ("clear-all-plots", Prim::ClearAllPlots),
    ("clear-plot", Prim::ClearPlot),
    ("setup-plots", Prim::SetupPlots),
    ("update-plots", Prim::UpdatePlots),
    ("set-current-plot", Prim::SetCurrentPlot),
    ("plot-x-min", Prim::PlotXMin),
    ("plot-x-max", Prim::PlotXMax),
    ("plot-y-min", Prim::PlotYMin),
    ("plot-y-max", Prim::PlotYMax),
    ("plot-name", Prim::PlotName),
    ("set-current-plot-pen", Prim::SetCurrentPlotPen),
    ("plot", Prim::PlotPoint),
    ("plotxy", Prim::PlotXY),
    ("plot-pen-reset", Prim::PlotPenReset),
    ("plot-pen-up", Prim::PlotPenUp),
    ("plot-pen-down", Prim::PlotPenDown),
    ("set-plot-pen-color", Prim::SetPlotPenColor),
    ("set-plot-pen-mode", Prim::SetPlotPenMode),
    ("set-plot-pen-interval", Prim::SetPlotPenInterval),
    ("set-plot-x-range", Prim::SetPlotXRange),
    ("set-plot-y-range", Prim::SetPlotYRange),
    ("set-histogram-num-bars", Prim::SetHistogramNumBars),
    ("histogram", Prim::Histogram),
    ("auto-plot-on", Prim::AutoPlotOn),
    ("auto-plot-off", Prim::AutoPlotOff),
    ("auto-plot-x-on", Prim::AutoPlotXOn),
    ("auto-plot-x-off", Prim::AutoPlotXOff),
    ("auto-plot-y-on", Prim::AutoPlotYOn),
    ("auto-plot-y-off", Prim::AutoPlotYOff),
    ("create-temporary-plot-pen", Prim::CreateTemporaryPlotPen),
    ("plot-pen-exists?", Prim::PlotPenExists),
    ("autoplot?", Prim::AutoPlot),
    ("autoplotx?", Prim::AutoPlotX),
    ("autoploty?", Prim::AutoPlotY),
    ("base-colors", Prim::BaseColors),
    ("rgb", Prim::Rgb),
    ("hsb", Prim::Hsb),
    ("extract-rgb", Prim::ExtractRgb),
    ("extract-hsb", Prim::ExtractHsb),
    ("approximate-rgb", Prim::ApproximateRgb),
    ("approximate-hsb", Prim::ApproximateHsb),
    ("modes", Prim::Modes),
    ("min-n-of", Prim::MinNOf),
    ("max-n-of", Prim::MaxNOf),
    ("in-cone", Prim::InCone),
    ("who-are-not", Prim::WhoAreNot),
    ("uphill", Prim::Uphill),
    ("uphill4", Prim::Uphill4),
    ("downhill", Prim::Downhill),
    ("downhill4", Prim::Downhill4),
    ("every", Prim::Every),
    ("timer", Prim::Timer),
    ("reset-timer", Prim::ResetTimer),
    ("behaviorspace-run-number", Prim::BehaviorspaceRunNumber),
    (
        "behaviorspace-experiment-name",
        Prim::BehaviorspaceExperimentName,
    ),
    ("netlogo-version", Prim::NetLogoVersion),
    ("file-write", Prim::FileWrite),
    ("file-print", Prim::FilePrint),
    ("file-type", Prim::FileType),
    ("file-show", Prim::FileShow),
    ("file-flush", Prim::FileFlush),
    ("file-delete", Prim::FileDelete),
    ("set-current-directory", Prim::SetCurrentDirectory),
    ("import-world", Prim::ImportWorld),
    ("import-pcolors", Prim::ImportPcolors),
    ("import-pcolors-rgb", Prim::ImportPcolorsRgb),
    ("import-drawing", Prim::ImportDrawing),
    ("export-world", Prim::ExportWorld),
    ("export-plot", Prim::ExportPlot),
    ("export-all-plots", Prim::ExportAllPlots),
    ("export-output", Prim::ExportOutput),
    ("print", Prim::Print),
    ("show", Prim::Show),
    ("type", Prim::Type),
    ("write", Prim::Write),
    ("output-print", Prim::OutputPrint),
    ("output-show", Prim::OutputShow),
    ("output-type", Prim::OutputType),
    ("output-write", Prim::OutputWrite),
    ("wait", Prim::Wait),
    ("world-width", Prim::WorldWidth),
    ("resize-world", Prim::ResizeWorld),
    ("date-and-time", Prim::DateAndTime),
    ("new-seed", Prim::NewSeed),
    ("home-directory", Prim::HomeDirectory),
    ("shapes", Prim::Shapes),
    ("link-shapes", Prim::LinkShapes),
    // The agent monitors and a shape's line thickness are the window's, which a native run
    // doesn't have.
    ("inspect", Prim::Ignore),
    ("stop-inspecting", Prim::Ignore),
    ("stop-inspecting-dead-agents", Prim::Ignore),
    ("__set-line-thickness", Prim::Ignore),
    ("set-patch-size", Prim::SetPatchSize),
    ("set-topology", Prim::SetTopology),
    ("set-plot-background-color", Prim::SetPlotBackgroundColor),
    ("patch-size", Prim::PatchSize),
    ("world-height", Prim::WorldHeight),
    ("min-pxcor", Prim::MinPxcor),
    ("max-pxcor", Prim::MaxPxcor),
    ("min-pycor", Prim::MinPycor),
    ("max-pycor", Prim::MaxPycor),
    ("netlogo-web?", Prim::NetLogoWeb),
    ("mouse-down?", Prim::MouseDown),
    ("mouse-inside?", Prim::MouseInside),
    ("mouse-xcor", Prim::MouseXcor),
    ("mouse-ycor", Prim::MouseYcor),
    ("turtles", Prim::Turtles),
    ("patches", Prim::Patches),
    ("links", Prim::Links),
    ("turtle", Prim::Turtle),
    ("patch", Prim::Patch),
    ("self", Prim::SelfAgent),
    ("myself", Prim::Myself),
    ("other", Prim::Other),
    ("with", Prim::With),
    ("of", Prim::Of),
    ("count", Prim::Count),
    ("any?", Prim::Any),
    ("all?", Prim::All),
    ("one-of", Prim::OneOf),
    ("n-of", Prim::NOf),
    ("up-to-n-of", Prim::UpToNOf),
    ("max-one-of", Prim::MaxOneOf),
    ("min-one-of", Prim::MinOneOf),
    ("with-max", Prim::WithMax),
    ("with-min", Prim::WithMin),
    ("turtles-here", Prim::TurtlesHere(BreedId::TURTLES)),
    ("turtles-on", Prim::TurtlesOn(BreedId::TURTLES)),
    ("turtles-at", Prim::TurtlesAt(BreedId::TURTLES)),
    ("patch-here", Prim::PatchHere),
    ("patch-at", Prim::PatchAt),
    ("patch-ahead", Prim::PatchAhead),
    ("patch-right-and-ahead", Prim::PatchRightAndAhead),
    ("patch-left-and-ahead", Prim::PatchLeftAndAhead),
    (
        "patch-at-heading-and-distance",
        Prim::PatchAtHeadingAndDistance,
    ),
    ("neighbors", Prim::Neighbors),
    ("neighbors4", Prim::Neighbors4),
    ("in-radius", Prim::InRadius),
    ("no-turtles", Prim::NoTurtles),
    ("no-patches", Prim::NoPatches),
    ("no-links", Prim::NoLinks),
    ("turtle-set", Prim::TurtleSet),
    ("patch-set", Prim::PatchSet),
    ("at-points", Prim::AtPoints),
    ("create-turtles", Prim::CreateTurtles(BreedId::TURTLES)),
    ("crt", Prim::CreateTurtles(BreedId::TURTLES)),
    (
        "create-ordered-turtles",
        Prim::CreateOrderedTurtles(BreedId::TURTLES),
    ),
    ("cro", Prim::CreateOrderedTurtles(BreedId::TURTLES)),
    ("sprout", Prim::Sprout(BreedId::TURTLES)),
    ("hatch", Prim::Hatch),
    ("die", Prim::Die),
    ("fd", Prim::Forward),
    ("forward", Prim::Forward),
    ("bk", Prim::Back),
    ("back", Prim::Back),
    ("jump", Prim::Jump),
    ("rt", Prim::Right),
    ("right", Prim::Right),
    ("lt", Prim::Left),
    ("left", Prim::Left),
    ("setxy", Prim::SetXY),
    ("move-to", Prim::MoveTo),
    ("face", Prim::Face),
    ("facexy", Prim::FaceXY),
    ("home", Prim::Home),
    ("hide-turtle", Prim::HideTurtle),
    ("ht", Prim::HideTurtle),
    ("show-turtle", Prim::ShowTurtle),
    ("st", Prim::ShowTurtle),
    ("pen-down", Prim::PenDown),
    ("pd", Prim::PenDown),
    ("pendown", Prim::PenDown),
    ("pen-up", Prim::PenUp),
    ("pu", Prim::PenUp),
    ("penup", Prim::PenUp),
    ("pen-erase", Prim::PenErase),
    ("pe", Prim::PenErase),
    ("distance", Prim::Distance),
    ("distancexy", Prim::DistanceXY),
    ("towards", Prim::Towards),
    ("towardsxy", Prim::TowardsXY),
    ("can-move?", Prim::CanMove),
    ("dx", Prim::Dx),
    ("dy", Prim::Dy),
    ("diffuse", Prim::Diffuse),
    ("diffuse4", Prim::Diffuse4),
    (
        "create-link-with",
        Prim::CreateLink(BreedId::LINKS, Way::Any),
    ),
    ("create-link-to", Prim::CreateLink(BreedId::LINKS, Way::Out)),
    (
        "create-link-from",
        Prim::CreateLink(BreedId::LINKS, Way::In),
    ),
    (
        "create-links-with",
        Prim::CreateLinks(BreedId::LINKS, Way::Any),
    ),
    (
        "create-links-to",
        Prim::CreateLinks(BreedId::LINKS, Way::Out),
    ),
    (
        "create-links-from",
        Prim::CreateLinks(BreedId::LINKS, Way::In),
    ),
    (
        "link-neighbors",
        Prim::LinkNeighbors(BreedId::LINKS, Way::Any),
    ),
    (
        "in-link-neighbors",
        Prim::LinkNeighbors(BreedId::LINKS, Way::In),
    ),
    (
        "out-link-neighbors",
        Prim::LinkNeighbors(BreedId::LINKS, Way::Out),
    ),
    (
        "link-neighbor?",
        Prim::IsLinkNeighbor(BreedId::LINKS, Way::Any),
    ),
    (
        "in-link-neighbor?",
        Prim::IsLinkNeighbor(BreedId::LINKS, Way::In),
    ),
    (
        "out-link-neighbor?",
        Prim::IsLinkNeighbor(BreedId::LINKS, Way::Out),
    ),
    ("my-links", Prim::MyLinks(BreedId::LINKS, Way::Any)),
    ("my-in-links", Prim::MyLinks(BreedId::LINKS, Way::In)),
    ("my-out-links", Prim::MyLinks(BreedId::LINKS, Way::Out)),
    ("link-with", Prim::LinkWith(BreedId::LINKS, Way::Any)),
    ("in-link-from", Prim::LinkWith(BreedId::LINKS, Way::In)),
    ("out-link-to", Prim::LinkWith(BreedId::LINKS, Way::Out)),
    ("link", Prim::BreedLink(BreedId::LINKS)),
    ("both-ends", Prim::BothEnds),
    ("other-end", Prim::OtherEnd),
    ("link-set", Prim::LinkSet),
    ("link-length", Prim::LinkLength),
    ("link-heading", Prim::LinkHeading),
    ("is-directed-link?", Prim::IsDirectedLink),
    ("is-undirected-link?", Prim::IsUndirectedLink),
    ("hide-link", Prim::HideLink),
    ("show-link", Prim::ShowLink),
    ("layout-circle", Prim::LayoutCircle),
    ("tie", Prim::Tie),
    ("untie", Prim::Untie),
    ("layout-spring", Prim::LayoutSpring),
    ("layout-radial", Prim::LayoutRadial),
    ("layout-tutte", Prim::LayoutTutte),
    ("file-open", Prim::FileOpen),
    ("file-close", Prim::FileClose),
    ("file-close-all", Prim::FileCloseAll),
    ("file-read", Prim::FileRead),
    ("file-read-line", Prim::FileReadLine),
    ("file-read-characters", Prim::FileReadCharacters),
    ("file-at-end?", Prim::FileAtEnd),
    ("file-exists?", Prim::FileExists),
    ("read-from-string", Prim::ReadFromString),
    ("+", Prim::Plus),
    ("-", Prim::Minus),
    ("*", Prim::Times),
    ("/", Prim::Divide),
    ("^", Prim::Power),
    ("<", Prim::Lt),
    (">", Prim::Gt),
    ("<=", Prim::Le),
    (">=", Prim::Ge),
    ("=", Prim::Eq),
    ("!=", Prim::Ne),
    ("and", Prim::And),
    ("or", Prim::Or),
    ("xor", Prim::Xor),
    ("not", Prim::Not),
    ("abs", Prim::Abs),
    ("floor", Prim::Floor),
    ("ceiling", Prim::Ceiling),
    ("round", Prim::Round),
    ("int", Prim::Int),
    ("precision", Prim::Precision),
    ("mod", Prim::Mod),
    ("remainder", Prim::Remainder),
    ("sqrt", Prim::Sqrt),
    ("exp", Prim::Exp),
    ("ln", Prim::Ln),
    ("log", Prim::Log),
    ("sin", Prim::Sin),
    ("cos", Prim::Cos),
    ("tan", Prim::Tan),
    ("asin", Prim::Asin),
    ("acos", Prim::Acos),
    ("atan", Prim::Atan),
    ("max", Prim::Max),
    ("min", Prim::Min),
    ("mean", Prim::Mean),
    ("median", Prim::Median),
    ("sum", Prim::Sum),
    ("variance", Prim::Variance),
    ("standard-deviation", Prim::StandardDeviation),
    ("random", Prim::Random),
    ("random-float", Prim::RandomFloat),
    ("random-normal", Prim::RandomNormal),
    ("random-exponential", Prim::RandomExponential),
    ("random-poisson", Prim::RandomPoisson),
    ("random-gamma", Prim::RandomGamma),
    ("random-xcor", Prim::RandomXcor),
    ("random-ycor", Prim::RandomYcor),
    ("random-pxcor", Prim::RandomPxcor),
    ("random-pycor", Prim::RandomPycor),
    ("subtract-headings", Prim::SubtractHeadings),
    ("scale-color", Prim::ScaleColor),
    ("wrap-color", Prim::WrapColor),
    ("shade-of?", Prim::ShadeOf),
    ("is-number?", Prim::IsNumber),
    ("is-string?", Prim::IsString),
    ("is-list?", Prim::IsList),
    ("is-boolean?", Prim::IsBoolean),
    ("is-agent?", Prim::IsAgent),
    ("is-agentset?", Prim::IsAgentSet),
    ("is-turtle?", Prim::IsTurtle),
    ("is-patch?", Prim::IsPatch),
    ("is-link?", Prim::IsLink),
    ("is-turtle-set?", Prim::IsTurtleSet),
    ("is-patch-set?", Prim::IsPatchSet),
    ("is-link-set?", Prim::IsLinkSet),
    ("is-anonymous-command?", Prim::IsAnonymousCommand),
    ("is-anonymous-reporter?", Prim::IsAnonymousReporter),
    ("list", Prim::List),
    ("sentence", Prim::Sentence),
    ("se", Prim::Sentence),
    ("fput", Prim::Fput),
    ("lput", Prim::Lput),
    ("first", Prim::First),
    ("last", Prim::Last),
    ("but-first", Prim::ButFirst),
    ("butfirst", Prim::Butfirst),
    ("bf", Prim::Bf),
    ("but-last", Prim::ButLast),
    ("butlast", Prim::Butlast),
    ("bl", Prim::Bl),
    ("item", Prim::Item),
    ("sublist", Prim::Sublist),
    ("substring", Prim::Substring),
    ("length", Prim::Length),
    ("empty?", Prim::Empty),
    ("member?", Prim::Member),
    ("position", Prim::Position),
    ("remove", Prim::Remove),
    ("remove-item", Prim::RemoveItem),
    ("remove-duplicates", Prim::RemoveDuplicates),
    ("replace-item", Prim::ReplaceItem),
    ("insert-item", Prim::InsertItem),
    ("reverse", Prim::Reverse),
    ("sort", Prim::Sort),
    ("sort-by", Prim::SortBy),
    ("sort-on", Prim::SortOn),
    ("n-values", Prim::NValues),
    ("map", Prim::Map),
    ("filter", Prim::Filter),
    ("reduce", Prim::Reduce),
    ("range", Prim::Range),
    ("shuffle", Prim::Shuffle),
    ("word", Prim::Word),
];

/// The primitive with this name (lower case), if the engine has it.
pub fn primitive(name: &str) -> Option<Prim> {
    NAMES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, p)| *p)
        .or_else(|| GisOp::from_name(name).map(Prim::Gis))
        .or_else(|| LandscapeOp::from_name(name).map(Prim::Landscape))
        .or_else(|| NwOp::from_name(name).map(Prim::Nw))
        .or_else(|| DataOp::from_name(name).map(Prim::Data))
        .or_else(|| RndOp::from_name(name).map(Prim::Rnd))
        .or_else(|| PaletteOp::from_name(name).map(Prim::Palette))
        .or_else(|| TimeExtOp::from_name(name).map(Prim::TimeExt))
        .or_else(|| MatrixOp::from_name(name).map(Prim::Matrix))
        .or_else(|| LsOp::from_name(name).map(Prim::Ls))
        .or_else(|| PyOp::from_name(name).map(Prim::Py))
        .or_else(|| llm_primitive(name))
        .or_else(|| SrOp::from_name(name).map(Prim::Sr))
        .or_else(|| ProfilerOp::from_name(name).map(Prim::Profiler))
        .or_else(|| SampleOp::from_name(name).map(Prim::Sample))
        .or_else(|| ResourceOp::from_name(name).map(Prim::Resource))
        .or_else(|| ImportAOp::from_name(name).map(Prim::ImportA))
        .or_else(|| FetchOp::from_name(name).map(Prim::Fetch))
        .or_else(|| BitmapOp::from_name(name).map(Prim::Bitmap))
        .or_else(|| SoundOp::from_name(name).map(Prim::Sound))
        .or_else(|| ArduinoOp::from_name(name).map(Prim::Arduino))
        .or_else(|| GogoOp::from_name(name).map(Prim::Gogo))
        .or_else(|| VidOp::from_name(name).map(Prim::Vid))
        .or_else(|| View25dOp::from_name(name).map(Prim::View25d))
        .or_else(|| HubNetOp::from_name(name).map(Prim::HubNet))
        .or_else(|| MultiplexOp::from_name(name).map(Prim::Multiplex))
}

/// The `llm:` primitive with this name, when the `llm-and-publishing` feature is built.
#[cfg(feature = "llm-and-publishing")]
fn llm_primitive(name: &str) -> Option<Prim> {
    LlmOp::from_name(name).map(Prim::Llm)
}

/// Without the `llm-and-publishing` feature the engine has no `llm:` primitives: a model that uses them stays
/// "NetLogo only".
#[cfg(not(feature = "llm-and-publishing"))]
fn llm_primitive(_: &str) -> Option<Prim> {
    None
}

/// A breed primitive from its pattern (`create-<breeds>`) for a breed, if the engine has it.
pub fn breed_primitive(pattern: &str, breed: BreedId, is_link: bool) -> Option<Prim> {
    Some(match (pattern, is_link) {
        ("<breeds>", _) => Prim::BreedSet(breed),
        ("<breed>", false) => Prim::BreedTurtle(breed),
        ("<breeds>-here", false) => Prim::TurtlesHere(breed),
        ("<breeds>-on", false) => Prim::TurtlesOn(breed),
        ("<breeds>-at", false) => Prim::TurtlesAt(breed),
        ("is-<breed>?", false) => Prim::IsBreed(breed),
        ("create-<breeds>", false) => Prim::CreateTurtles(breed),
        ("create-ordered-<breeds>", false) => Prim::CreateOrderedTurtles(breed),
        ("sprout-<breeds>", false) => Prim::Sprout(breed),
        ("hatch-<breeds>", false) => Prim::HatchBreed(breed),
        ("<breed>", true) => Prim::BreedLink(breed),
        ("is-<breed>?", true) => Prim::IsBreed(breed),
        ("create-<breed>-with", true) => Prim::CreateLink(breed, Way::Any),
        ("create-<breed>-to", true) => Prim::CreateLink(breed, Way::Out),
        ("create-<breed>-from", true) => Prim::CreateLink(breed, Way::In),
        ("create-<breeds>-with", true) => Prim::CreateLinks(breed, Way::Any),
        ("create-<breeds>-to", true) => Prim::CreateLinks(breed, Way::Out),
        ("create-<breeds>-from", true) => Prim::CreateLinks(breed, Way::In),
        ("<breed>-neighbors", true) => Prim::LinkNeighbors(breed, Way::Any),
        ("in-<breed>-neighbors", true) => Prim::LinkNeighbors(breed, Way::In),
        ("out-<breed>-neighbors", true) => Prim::LinkNeighbors(breed, Way::Out),
        ("<breed>-neighbor?", true) => Prim::IsLinkNeighbor(breed, Way::Any),
        ("in-<breed>-neighbor?", true) => Prim::IsLinkNeighbor(breed, Way::In),
        ("out-<breed>-neighbor?", true) => Prim::IsLinkNeighbor(breed, Way::Out),
        ("my-<breeds>", true) => Prim::MyLinks(breed, Way::Any),
        ("my-in-<breeds>", true) => Prim::MyLinks(breed, Way::In),
        ("my-out-<breeds>", true) => Prim::MyLinks(breed, Way::Out),
        ("<breed>-with", true) => Prim::LinkWith(breed, Way::Any),
        ("in-<breed>-from", true) => Prim::LinkWith(breed, Way::In),
        ("out-<breed>-to", true) => Prim::LinkWith(breed, Way::Out),
        _ => return None,
    })
}

impl Prim {
    /// The primitive's name, upper case as NetLogo writes it in messages.
    pub fn name(self) -> String {
        if let Prim::Time(op) = self {
            return op.name().to_owned();
        }
        if let Prim::Data(op) = self {
            return op.name();
        }
        if let Prim::Nw(op) = self {
            return op.name();
        }
        if let Prim::Gis(op) = self {
            return op.name();
        }
        if let Prim::Landscape(op) = self {
            return op.name().to_ascii_uppercase();
        }
        if let Prim::Rnd(op) = self {
            return op.name();
        }
        if let Prim::Palette(op) = self {
            return op.name();
        }
        if let Prim::TimeExt(op) = self {
            return op.name();
        }
        if let Prim::Matrix(op) = self {
            return op.name();
        }
        if let Prim::Ls(op) = self {
            return op.name().to_ascii_uppercase();
        }
        if let Prim::Py(op) = self {
            return op.name().to_ascii_uppercase();
        }
        #[cfg(feature = "llm-and-publishing")]
        if let Prim::Llm(op) = self {
            return op.name().to_ascii_uppercase();
        }
        if let Prim::Sr(op) = self {
            return op.name().to_ascii_uppercase();
        }
        if let Prim::Profiler(op) = self {
            return op.name().to_ascii_uppercase();
        }
        if let Prim::Sample(op) = self {
            return op.name().to_ascii_uppercase();
        }
        if let Prim::Resource(op) = self {
            return op.name().to_ascii_uppercase();
        }
        if let Prim::ImportA(op) = self {
            return op.name().to_ascii_uppercase();
        }
        if let Prim::Fetch(op) = self {
            return op.name().to_ascii_uppercase();
        }
        if let Prim::Bitmap(op) = self {
            return op.name().to_ascii_uppercase();
        }
        if let Prim::Sound(op) = self {
            return op.name().to_ascii_uppercase();
        }
        if let Prim::Arduino(op) = self {
            return op.name().to_ascii_uppercase();
        }
        if let Prim::Gogo(op) = self {
            return op.name().to_ascii_uppercase();
        }
        if let Prim::Vid(op) = self {
            return op.name().to_ascii_uppercase();
        }
        if let Prim::View25d(op) = self {
            return op.name().to_ascii_uppercase();
        }
        if let Prim::HubNet(op) = self {
            return op.name().to_ascii_uppercase();
        }
        if let Prim::Multiplex(op) = self {
            return op.name();
        }
        if let Prim::TurtlesOnEach(breed) = self {
            return Prim::TurtlesOn(breed).name();
        }
        NAMES
            .iter()
            .find(|(_, p)| *p == self)
            .map(|(n, _)| n.to_ascii_uppercase())
            .unwrap_or_else(|| format!("{self:?}").to_ascii_uppercase())
    }
}

impl Machine<'_> {
    /// Runs a primitive as a command.
    pub(crate) fn exec_prim(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        use Prim::*;
        match prim {
            If | IfElse | Repeat | While | Loop | Stop | StopLambda | CheckAgent(_) | Report
            | Ask | AskConcurrent | Carefully | Foreach | Run | ErrorCommand
            | WithLocalRandomness | WithoutInterruption | Every => {
                self.exec_control(prim, args, env)
            }
            ClearAll | ClearGlobals | ClearTurtles | ClearPatches | ClearLinks | ClearTicks
            | ResetTicks | Tick | TickAdvance | SetupPlots | UpdatePlots | SetCurrentPlot
            | RandomSeed | SetDefaultShape | Ignore | Display | Print | Show | Type | Write
            | OutputPrint | OutputShow | OutputType | OutputWrite | Wait | Watch | WatchMe
            | Follow | FollowMe | Ride | RideMe | ResetPerspective | Stamp | StampErase
            | ClearDrawing | ExportView | ExportInterface | ResetTimer | ResizeWorld
            | SetPatchSize | SetTopology | UserMessage | ClearOutput => {
                self.exec_world(prim, args, env)
            }
            PlotPoint
            | PlotXY
            | ClearPlot
            | ClearAllPlots
            | SetCurrentPlotPen
            | PlotPenReset
            | PlotPenUp
            | PlotPenDown
            | SetPlotPenColor
            | SetPlotBackgroundColor
            | SetPlotPenMode
            | SetPlotPenInterval
            | SetPlotXRange
            | SetPlotYRange
            | SetHistogramNumBars
            | Histogram
            | AutoPlotOn
            | AutoPlotOff
            | AutoPlotXOn
            | AutoPlotXOff
            | AutoPlotYOn
            | AutoPlotYOff
            | CreateTemporaryPlotPen => self.exec_plot(prim, args, env),
            CreateTurtles(_)
            | CreateOrderedTurtles(_)
            | Sprout(_)
            | Hatch
            | HatchBreed(_)
            | Die
            | Forward
            | Back
            | Jump
            | Right
            | Left
            | SetXY
            | MoveTo
            | Face
            | FaceXY
            | Home
            | HideTurtle
            | ShowTurtle
            | PenDown
            | PenUp
            | PenErase
            | Diffuse
            | Diffuse4
            | Uphill
            | Uphill4
            | Downhill
            | Downhill4 => self.exec_turtle(prim, args, env),
            CreateLink(..) | CreateLinks(..) | HideLink | ShowLink | LayoutCircle
            | LayoutSpring | LayoutRadial | LayoutTutte | Tie | Untie => {
                self.exec_links(prim, args, env)
            }
            FileOpen | FileClose | FileCloseAll | FileWrite | FilePrint | FileType | FileShow
            | FileFlush | FileDelete | SetCurrentDirectory | ImportWorld | ExportWorld
            | ExportPlot | ExportAllPlots | ExportOutput | ImportPcolors | ImportPcolorsRgb
            | ImportDrawing => self.exec_files(prim, args, env),
            Time(op) => self.exec_time(op, args, env),
            Gis(op) => self.exec_gis(op, args, env),
            Landscape(op) => self.exec_landscape(op, args, env),
            Nw(op) => self.exec_nw(op, args, env),
            Data(op) => self.exec_data(op, args, env),
            Matrix(op) => self.exec_matrix(op, args, env),
            TimeExt(op) => self.exec_time_ext(op, args, env),
            Palette(op) => self.exec_palette(op, args, env),
            Ls(op) => self.exec_ls(op, args, env),
            Py(op) => self
                .exec_py(op, args, env)
                .map(|()| crate::eval::Flow::Next),
            #[cfg(feature = "llm-and-publishing")]
            Llm(op) => self
                .exec_llm(op, args, env)
                .map(|()| crate::eval::Flow::Next),
            Sr(op) => self
                .exec_sr(op, args, env)
                .map(|()| crate::eval::Flow::Next),
            Profiler(op) => self.exec_profiler(op, args, env),
            Sample(op) => self.exec_sample(op, args, env),
            Bitmap(op) => self.exec_bitmap(op, args, env),
            ImportA(op) => self.exec_import_a(op, args, env),
            Fetch(op) => self.exec_fetch(op, args, env),
            Sound(op) => self.exec_sound(op, args, env),
            Arduino(op) => self.exec_arduino(op, args, env),
            Gogo(op) => self.exec_gogo(op, args, env),
            Vid(op) => self.exec_vid(op, args, env),
            View25d(op) => self.exec_view25d(op, args, env),
            HubNet(op) => self.exec_hubnet(op, args, env),
            Multiplex(op) => self.exec_multiplex(op, args, env),
            _ => Err(Error::runtime(format!(
                "{} is a reporter, not a command",
                prim.name()
            ))),
        }
    }

    /// Runs a primitive as a reporter.
    pub(crate) fn eval_prim(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        use Prim::*;
        match prim {
            IfElseValue
            | IfElse
            | If
            | RunResult
            | CheckSyntax
            | ErrorMessage
            | Ticks
            | NetLogoVersion
            | PatchSize
            | DateAndTime
            | NewSeed
            | HomeDirectory
            | Shapes
            | LinkShapes
            | UserInput
            | UserYesOrNo
            | UserOneOf
            | UserFile
            | UserNewFile
            | UserDirectory
            | WorldWidth
            | WorldHeight
            | MinPxcor
            | MaxPxcor
            | MinPycor
            | MaxPycor
            | NetLogoWeb
            | MouseDown
            | MouseInside
            | MouseXcor
            | MouseYcor
            | PlotXMin
            | PlotXMax
            | PlotYMin
            | PlotYMax
            | PlotName
            | Subject
            | Timer
            | BehaviorspaceRunNumber
            | BehaviorspaceExperimentName => self.eval_control(prim, args, env),
            NothingReported => Err(crate::eval::no_report()),
            PlotPenExists | AutoPlot | AutoPlotX | AutoPlotY => self.eval_plot(prim, args, env),
            Turtles | Patches | Links | BreedSet(_) | Turtle | BreedTurtle(_) | Patch
            | SelfAgent | Myself | ForAgents(_) | CheckAgent(_) | Other | With | Of | Count
            | Any | All | OneOf | OneOfWith | AnyWith | OtherWith | AnyOtherWith | PatchColumn
            | PatchRow | NeighborSum(_) | NeighborSum4(_) | NOf | UpToNOf | MaxOneOf | MinOneOf
            | WithMax | WithMin | TurtlesHere(_) | TurtlesOn(_) | TurtlesOnEach(_)
            | TurtlesAt(_) | Neighbors | Neighbors4 | InRadius | NoTurtles | NoPatches
            | NoLinks | TurtleSet | PatchSet | AtPoints | IsBreed(_) | MinNOf | MaxNOf | InCone
            | WhoAreNot => self.eval_agents(prim, args, env),
            PatchHere
            | PatchAt
            | PatchAhead
            | PatchRightAndAhead
            | PatchLeftAndAhead
            | PatchAtHeadingAndDistance
            | Distance
            | DistanceXY
            | Towards
            | TowardsXY
            | CanMove
            | Dx
            | Dy => self.eval_turtle(prim, args, env),
            LinkNeighbors(..) | IsLinkNeighbor(..) | MyLinks(..) | LinkWith(..) | BreedLink(_)
            | BothEnds | OtherEnd | LinkSet | LinkLength | LinkHeading | IsDirectedLink
            | IsUndirectedLink => self.eval_links(prim, args, env),
            FileRead | FileReadLine | FileReadCharacters | FileAtEnd | FileExists
            | ReadFromString => self.eval_files(prim, args, env),
            List | Sentence | Fput | Lput | First | Last | ButFirst | ButLast | Bf | Bl
            | Butfirst | Butlast | Item | Sublist | Substring | Length | Empty | Member
            | Position | Remove | RemoveItem | RemoveDuplicates | ReplaceItem | InsertItem
            | Reverse | Sort | SortBy | SortOn | NValues | Map | Filter | Reduce | Range
            | Shuffle | Word | Modes => self.eval_list(prim, args, env),
            BaseColors | Rgb | Hsb | ExtractRgb | ExtractHsb | ApproximateRgb | ApproximateHsb => {
                self.eval_color(prim, args, env)
            }
            Time(op) => self.eval_time(op, args, env),
            Gis(op) => self.eval_gis(op, args, env),
            Landscape(op) => self.eval_landscape(op, args, env),
            Nw(op) => self.eval_nw(op, args, env),
            Data(op) => self.eval_data(op, args, env),
            Rnd(op) => self.eval_rnd(op, args, env),
            Palette(op) => self.eval_palette(op, args, env),
            TimeExt(op) => self.eval_time_ext(op, args, env),
            Matrix(op) => self.eval_matrix(op, args, env),
            Ls(op) => self.eval_ls(op, args, env),
            Py(op) => self.eval_py(op, args, env),
            #[cfg(feature = "llm-and-publishing")]
            Llm(op) => self.eval_llm(op, args, env),
            Sr(op) => self.eval_sr(op, args, env),
            Profiler(op) => self.eval_profiler(op, args, env),
            Sample(op) => self.eval_sample(op, args, env),
            Resource(op) => self.eval_resource(op, args, env),
            Fetch(op) => self.eval_fetch(op, args, env),
            Bitmap(op) => self.eval_bitmap(op, args, env),
            Sound(op) => self.eval_sound(op, args, env),
            Arduino(op) => self.eval_arduino(op, args, env),
            Gogo(op) => self.eval_gogo(op, args, env),
            Vid(op) => self.eval_vid(op, args, env),
            View25d(op) => self.eval_view25d(op, args, env),
            HubNet(op) => self.eval_hubnet(op, args, env),
            Multiplex(op) => self.eval_multiplex(op, args, env),
            _ => self.eval_math(prim, args, env),
        }
    }
}
