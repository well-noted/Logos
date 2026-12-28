//! Multi-core runs: in parallel mode, an `ask` whose agents can't
//! affect one another runs them on several threads, and the results are the same, bit for bit,
//! for any number of threads. It has two modes ([`ParallelMode`]). In the exact mode, the
//! default, an ask whose agents draw random numbers runs as NetLogo runs it, so the results are
//! NetLogo's. In the fast mode such an ask runs on several threads too, each agent drawing from
//! a generator of its own: fast and reproducible, but not NetLogo's numbers.
//!
//! Before an `ask` with an agentset runs in parallel mode, its commands are read once
//! ([`Verdict`]) to see whether its agents are independent. They are when each agent sets only
//! variables of its own, and no agent reads a variable of another agent that the agents set.
//! Code that makes, kills or moves agents, sets a global, a variable of another agent or of
//! the patch a turtle is on, a local variable from outside the commands, changes a breed,
//! writes output, uses files, plots, the tick counter, the event queue or `random-seed`, keeps
//! an anonymous procedure as a value, or runs code given as text or a value, makes the agents
//! depend on one another, and the `ask` runs as it does in NetLogo. In the exact mode so does
//! code that draws random numbers, which includes an `ask` or `of` given an agentset (they
//! visit it in a shuffled order), `one-of`, `n-of`, `max-one-of` and `min-one-of` (one draw
//! among ties), `sort-on`, `shuffle` and the `random` primitives, also inside
//! `with-local-randomness`. Procedures the commands call are read too, as the agent that calls
//! them runs them. Positions, links and who belongs to which agentset can't change during an
//! independent ask, so what the commands find from them (`neighbors`, `turtles-here`,
//! `in-radius`, `distance`) is the same in any order. Every primitive has its verdict in
//! [`Walk::prim`], whose `match` has no default arm: a new primitive doesn't compile until it
//! is given one.
//!
//! An independent ask runs this way. The agents are put in their shuffled order from the
//! model's generator, which draws as NetLogo's `ask` does. On several threads the order is cut
//! into one run of agents per thread; each thread runs its agents on a copy of the world, and
//! the variables they set are copied back, in order. As no agent reads what another sets, each
//! agent sees the world as it was before the ask, on any number of threads, so the world after
//! the ask is the same. When an agent's commands fail, the agents before it in the order keep
//! what they set, the failing agent keeps what it set before the error, and the rest set
//! nothing, as on one thread; the error is the first in the order.
//!
//! In the exact mode the agents draw nothing, so the model's generator draws only the shuffle
//! and the results are NetLogo's. On one thread the ask runs as NetLogo's does. On several,
//! each thread's copy of the generator is checked after its agents ran: if any of them drew
//! (which the verdict should have seen), the threads' work is thrown away and the ask runs
//! again as NetLogo's, from the generator as it was before the shuffle, and so does that ask
//! from then on ([`ParallelStats::redone_asks`] counts these). It runs again so too when an
//! agent failed, as NetLogo's shuffle has drawn only up to the failing agent by then.
//!
//! In the fast mode each agent runs the commands drawing from its own [`AgentStream`]:
//! Philox's outputs for the ask's key (from the seed, the tick counter and how many such asks
//! came before it since the seed was set) and the agent. Each agent draws the same numbers on
//! any number of threads, so the world is still the same. An ask whose agents draw differs
//! from NetLogo, by design: those draws come from the agents' streams, not from the
//! model's generator. One whose agents draw nothing gives NetLogo's results.
//!
//! Other asks, and the asks inside an agent's commands, are not changed in either mode.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use rayon::prelude::*;

use crate::code::{
    AgentVar, Lambda, LambdaBody, Node, Pattern, Place, Program, Slot, Stmt, StmtKind,
};
use crate::eval::{Env, Error, Frame, Io, Machine, Result, lock};
use crate::prims::Prim;
use crate::rng::AgentStream;
use crate::value::{Agent, AgentKind, AgentSet};
use crate::world::{
    LINK_BUILTINS, Layout, LinkVar, PATCH_BUILTINS, PatchVar, TURTLE_BUILTINS, TurtleVar, World,
};

/// How a model runs in parallel mode ([`crate::Model::set_parallel`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parallel {
    /// The most threads one ask may use. With 1, every ask runs on the model's own thread, with
    /// the same results as on more.
    pub threads: usize,
    /// The fewest agents a thread is given: an ask of fewer than twice this many runs on one
    /// thread, where copying the world would take longer than running the agents.
    pub min_agents: usize,
    /// What an ask whose agents draw random numbers does.
    pub mode: ParallelMode,
}

impl Parallel {
    /// This many threads in the exact mode, with a thread for every 64 agents at most.
    pub fn threads(threads: usize) -> Parallel {
        Parallel {
            threads,
            min_agents: 64,
            mode: ParallelMode::Exact,
        }
    }
}

/// What parallel mode does with an ask whose agents draw random numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParallelMode {
    /// NetLogo's results: such an ask runs as NetLogo runs it, on the model's thread, its agents
    /// drawing from the model's generator one after another. Only asks whose agents draw
    /// nothing run on several threads.
    #[default]
    Exact,
    /// Fast, reproducible, not NetLogo-identical: such an ask runs on several threads too, each
    /// agent drawing from a generator of its own, so the results are the same on any
    /// number of threads but differ from NetLogo's wherever those agents draw.
    Fast,
}

impl ParallelMode {
    /// The name `logos.toml` and the settings use: `exact` or `fast`.
    pub fn as_str(self) -> &'static str {
        match self {
            ParallelMode::Exact => "exact",
            ParallelMode::Fast => "fast",
        }
    }

    pub fn parse(s: &str) -> Option<ParallelMode> {
        match s {
            "exact" => Some(ParallelMode::Exact),
            "fast" => Some(ParallelMode::Fast),
            _ => None,
        }
    }
}

/// What parallel mode has done since it was turned on, for checks and reports.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParallelStats {
    /// Asks whose agents ran independently.
    pub independent_asks: u64,
    /// Those of them that ran on more than one thread, and how many agents those had.
    pub threaded_asks: u64,
    pub threaded_agents: u64,
    /// In the exact mode, those of them whose agents drew random numbers all the same, which
    /// ran again as in NetLogo. The verdict should have seen the draws, so this stays 0.
    pub redone_asks: u64,
    /// Asks that ran as in NetLogo because their agents depend on one another, by the first
    /// reason found.
    pub dependent_asks: BTreeMap<String, u64>,
}

/// Why an exact-mode ask whose agents draw runs as in NetLogo.
const DRAWS: &str = "draws random numbers";

/// Whether an ask's agents are independent, from its commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// They are: each sets only these variables of its own.
    Independent(Arc<[AgentVar]>),
    /// They aren't, for this reason.
    Dependent(String),
}

/// Where an ask is: its commands (by their address, as the program and the compiled snippets
/// keep them for the model's life), the kind of agents asked, and how many frames of local
/// variables are around it.
type Site = (usize, usize, u8, usize);

/// Parallel mode's state in a running model: the settings, the threads, the verdicts so far.
pub(crate) struct Runner {
    settings: Parallel,
    pool: Option<rayon::ThreadPool>,
    verdicts: HashMap<Site, Verdict>,
    stats: ParallelStats,
    /// Verdicts that don't see draws, for the test of the exact mode's check.
    #[cfg(test)]
    blind: bool,
}

impl std::fmt::Debug for Runner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Runner")
            .field("settings", &self.settings)
            .field("verdicts", &self.verdicts.len())
            .finish_non_exhaustive()
    }
}

impl Runner {
    /// The state for these settings; more than one thread starts a pool of threads, each with
    /// a stack as large as the model's own thread needs (models recurse).
    pub(crate) fn new(settings: Parallel) -> std::result::Result<Runner, String> {
        let pool = if settings.threads > 1 {
            Some(
                rayon::ThreadPoolBuilder::new()
                    .num_threads(settings.threads)
                    .stack_size(512 << 20)
                    .thread_name(|i| format!("logos-ask-{i}"))
                    .build()
                    .map_err(|e| format!("cannot start {} threads: {e}", settings.threads))?,
            )
        } else {
            None
        };
        Ok(Runner {
            settings,
            pool,
            verdicts: HashMap::new(),
            stats: ParallelStats::default(),
            #[cfg(test)]
            blind: false,
        })
    }

    pub(crate) fn settings(&self) -> Parallel {
        self.settings
    }

    pub(crate) fn stats(&self) -> &ParallelStats {
        &self.stats
    }

    /// The verdict for an ask, worked out the first time it runs.
    fn verdict(
        &mut self,
        program: &Program,
        layout: &Layout,
        block: &[Stmt],
        kind: AgentKind,
        depth: usize,
    ) -> &Verdict {
        let mode = self.settings.mode;
        #[cfg(test)]
        let mode = if self.blind { ParallelMode::Fast } else { mode };
        self.verdicts
            .entry(site(block, kind, depth))
            .or_insert_with(|| verdict(program, layout, block, kind, depth, mode))
    }

    /// How many threads an ask of this many agents runs on.
    fn threads_for(&self, agents: usize) -> usize {
        match self.pool {
            Some(_) => (agents / self.settings.min_agents.max(1)).clamp(1, self.settings.threads),
            None => 1,
        }
    }
}

fn site(block: &[Stmt], kind: AgentKind, depth: usize) -> Site {
    (block.as_ptr() as usize, block.len(), kind as u8, depth)
}

/// Reads an ask's commands, run by agents of this kind with `depth` frames of local variables
/// around them, and says whether its agents are independent in this mode.
pub fn verdict(
    program: &Program,
    layout: &Layout,
    block: &[Stmt],
    kind: AgentKind,
    depth: usize,
    mode: ParallelMode,
) -> Verdict {
    if kind == AgentKind::Observer {
        return Verdict::Dependent("asks the observer".into());
    }
    let mut walk = Walk {
        program,
        kind,
        exact: mode == ParallelMode::Exact,
        floor: depth.saturating_sub(1),
        bound: Vec::new(),
        writes: Vec::new(),
        reads: Vec::new(),
        entered: Vec::new(),
    };
    let at = At {
        own: true,
        body: true,
    };
    if let Err(reason) = walk.block(block, at) {
        return Verdict::Dependent(reason);
    }
    if let Some(var) = walk.reads.iter().find(|v| walk.writes.contains(*v)) {
        return Verdict::Dependent(format!(
            "reads {} of other agents, which the agents set",
            var_name(layout, *var)
        ));
    }
    Verdict::Independent(walk.writes.into())
}

/// Where code runs: as the asked agent itself (`own`) or as another agent (in `of`, `with`, a
/// nested `ask` and the like); and in the ask's own commands (`body`) or in a procedure they
/// call, whose local variables are its own for each call.
#[derive(Debug, Clone, Copy)]
struct At {
    own: bool,
    body: bool,
}

impl At {
    fn other(self) -> At {
        At { own: false, ..self }
    }
}

type Check = std::result::Result<(), String>;

struct Walk<'p> {
    program: &'p Program,
    kind: AgentKind,
    /// The exact mode, where drawing random numbers makes the agents depend on one another.
    exact: bool,
    /// The frame the ask's commands define their local variables in.
    floor: usize,
    /// The local variables the commands define (`let`), which each agent has to itself.
    bound: Vec<Slot>,
    /// The asked agents' own variables the commands set.
    writes: Vec<AgentVar>,
    /// The variables the commands read from other agents.
    reads: Vec<AgentVar>,
    /// The procedures read so far, and whether as the asked agent.
    entered: Vec<(usize, bool)>,
}

impl Walk<'_> {
    fn block(&mut self, block: &[Stmt], at: At) -> Check {
        block.iter().try_for_each(|s| self.stmt(s, at))
    }

    fn stmt(&mut self, stmt: &Stmt, at: At) -> Check {
        match &stmt.kind {
            StmtKind::Let(pattern, value) => {
                self.node(value, at)?;
                self.bind(pattern, at);
                Ok(())
            }
            StmtKind::Set(place, value) => {
                self.node(value, at)?;
                self.place(place, at)
            }
            StmtKind::Call(i, args) => {
                self.args(args, at)?;
                self.procedure(*i, at)
            }
            StmtKind::Prim(prim, args) => self.prim(*prim, args, at),
            StmtKind::Unsupported(name) => Err(format!("uses {name}, which the engine lacks")),
            // As for compiled inputs: these exist only in the closures' copies of the code, so
            // none should arrive here; if one does, its statement gets the verdict it would.
            StmtKind::Compiled(c) => self.stmt(&c.stmt, at),
        }
    }

    fn bind(&mut self, pattern: &Pattern, at: At) {
        match pattern {
            Pattern::One(slot) => {
                if at.body {
                    self.bound.push(*slot);
                }
            }
            Pattern::Many(inner) => inner.iter().for_each(|p| self.bind(p, at)),
        }
    }

    fn place(&mut self, place: &Place, at: At) -> Check {
        match place {
            Place::Local(slot) => {
                // Inside an anonymous procedure (a deeper frame) and in a called procedure,
                // local variables are new for each call.
                let own =
                    !at.body || usize::from(slot.level) > self.floor || self.bound.contains(slot);
                if own {
                    Ok(())
                } else {
                    Err("sets a local variable defined outside the ask".into())
                }
            }
            Place::Global(_) => Err("sets a global variable".into()),
            Place::Var(var) => self.write(*var, at),
            Place::Many(inner) => inner.iter().try_for_each(|p| self.place(p, at)),
        }
    }

    /// The variable as the asked agents have it, or `None` if they don't (which is an error
    /// when it runs). For turtles a patch variable is the patch they are on.
    fn own_var(&self, var: AgentVar) -> Option<AgentVar> {
        match (self.kind, var) {
            (AgentKind::Turtles, AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _)) => {
                Some(AgentVar::Turtle(v))
            }
            (AgentKind::Turtles | AgentKind::Patches, AgentVar::Patch(v)) => {
                Some(AgentVar::Patch(v))
            }
            (AgentKind::Links, AgentVar::Link(v) | AgentVar::TurtleOrLink(_, v)) => {
                Some(AgentVar::Link(v))
            }
            _ => None,
        }
    }

    fn write(&mut self, var: AgentVar, at: At) -> Check {
        if !at.own {
            return Err("sets a variable of another agent".into());
        }
        let var = self
            .own_var(var)
            .ok_or("sets a variable its agents don't have")?;
        match var {
            AgentVar::Turtle(TurtleVar::Xcor | TurtleVar::Ycor) => {
                return Err("moves a turtle".into());
            }
            AgentVar::Turtle(TurtleVar::Breed) | AgentVar::Link(LinkVar::Breed) => {
                return Err("changes an agent's breed".into());
            }
            AgentVar::Turtle(TurtleVar::Who)
            | AgentVar::Patch(PatchVar::Pxcor | PatchVar::Pycor)
            | AgentVar::Link(LinkVar::End1 | LinkVar::End2) => {
                return Err("sets a variable that can't be set".into());
            }
            AgentVar::Patch(_) if self.kind == AgentKind::Turtles => {
                return Err("sets a variable of the patch a turtle is on".into());
            }
            _ => {}
        }
        if !self.writes.contains(&var) {
            self.writes.push(var);
        }
        Ok(())
    }

    fn read(&mut self, var: AgentVar, at: At) -> Check {
        if at.own {
            match self.own_var(var) {
                Some(AgentVar::Patch(v)) if self.kind == AgentKind::Turtles => {
                    self.read_other(AgentVar::Patch(v));
                }
                Some(_) => {}
                None => return Err("reads a variable its agents don't have".into()),
            }
        } else if let AgentVar::TurtleOrLink(t, l) = var {
            self.read_other(AgentVar::Turtle(t));
            self.read_other(AgentVar::Link(l));
        } else {
            self.read_other(var);
        }
        Ok(())
    }

    fn read_other(&mut self, var: AgentVar) {
        if !self.reads.contains(&var) {
            self.reads.push(var);
        }
    }

    fn node(&mut self, node: &Node, at: At) -> Check {
        match node {
            Node::Const(_) | Node::Local(_) | Node::Global(_) | Node::Scope(_) => Ok(()),
            Node::Var(var) => self.read(*var, at),
            Node::Call(i, args) => {
                self.args(args, at)?;
                self.procedure(*i, at)
            }
            Node::Prim(prim, args) => self.prim(*prim, args, at),
            // Blocks are taken where the primitive that runs them is known; elsewhere they are
            // read as run by other agents, which allows less.
            Node::Commands(block) => self.block(block, at.other()),
            Node::Reporter(node) => self.node(node, at.other()),
            Node::Lambda(_) => Err("keeps an anonymous procedure as a value".into()),
            Node::Unsupported(name) => Err(format!("uses {name}, which the engine lacks")),
            // Compiled inputs exist only in the closures' copies of the code, and an ask
            // hands parallel mode its original block, so none should arrive here; if one
            // does, the tree it was compiled from gets the verdict it would have had.
            Node::Compiled(c) => self.node(&c.node, at),
        }
    }

    fn args(&mut self, args: &[Node], at: At) -> Check {
        args.iter().try_for_each(|a| self.node(a, at))
    }

    /// Arguments whose blocks run `as`: as the same agent, or as others.
    fn args_with_blocks(&mut self, args: &[Node], at: At, blocks: At) -> Check {
        for a in args {
            match a {
                Node::Commands(block) => self.block(block, blocks)?,
                Node::Reporter(node) => self.node(node, blocks)?,
                other => self.node(other, at)?,
            }
        }
        Ok(())
    }

    /// Arguments of a primitive that runs the anonymous procedures it is given there and then,
    /// as the agent running it, so they are read as part of the commands.
    fn args_with_lambdas(&mut self, args: &[Node], at: At) -> Check {
        for a in args {
            match a {
                Node::Lambda(lambda) => self.lambda(lambda, at)?,
                other => self.node(other, at)?,
            }
        }
        Ok(())
    }

    fn lambda(&mut self, lambda: &Lambda, at: At) -> Check {
        match &lambda.body {
            LambdaBody::Commands(block) => self.block(block, at),
            LambdaBody::Reporter(node) => self.node(node, at),
        }
    }

    fn procedure(&mut self, index: usize, at: At) -> Check {
        // A procedure read once as the same kind of caller adds nothing the second time, so
        // recursion ends here.
        if self.entered.contains(&(index, at.own)) {
            return Ok(());
        }
        self.entered.push((index, at.own));
        let program = self.program;
        self.block(&program.procedures[index].body, At { body: false, ..at })
    }

    /// A command the asked agent runs that sets one of its own variables.
    fn own_command(&mut self, kind: AgentKind, var: AgentVar, args: &[Node], at: At) -> Check {
        self.args(args, at)?;
        if !at.own {
            return Err("changes another agent".into());
        }
        if self.kind != kind {
            return Err("runs a command its agents can't run".into());
        }
        if !self.writes.contains(&var) {
            self.writes.push(var);
        }
        Ok(())
    }

    /// Random numbers are drawn here: in the exact mode the agents depend on one another.
    fn draws(&self) -> Check {
        if self.exact {
            Err(DRAWS.into())
        } else {
            Ok(())
        }
    }

    /// Each primitive's verdict. There is no default arm, so a primitive added to [`Prim`]
    /// doesn't compile until it is given one here.
    fn prim(&mut self, prim: Prim, args: &[Node], at: At) -> Check {
        use Prim::*;
        match prim {
            If | IfElse | IfElseValue | Repeat | While | Loop | Carefully | WithLocalRandomness
            | WithoutInterruption => self.args_with_blocks(args, at, at),
            // These visit the agentset in its order, with no draw.
            With | All | AnyWith | OtherWith | AnyOtherWith | WithMax | WithMin => {
                self.args_with_blocks(args, at, at.other())
            }
            // These visit it in a shuffled order, or draw one of the agents tied for the best.
            OneOfWith | MaxOneOf | MinOneOf | SortOn | MinNOf | MaxNOf => {
                self.draws()?;
                self.args_with_blocks(args, at, at.other())
            }
            // An agentset is visited in a shuffled order; one agent needs no draw.
            // Agents taking turns depend on one another.
            AskConcurrent => Err("makes agents take turns".into()),
            Ask | Of => {
                let target = if prim == Ask { 0 } else { 1 };
                if !args.get(target).is_some_and(one_agent) {
                    self.draws()?;
                }
                self.args_with_blocks(args, at, at.other())
            }
            // The anonymous procedure these run must be written there, or its code is unknown.
            // `sort-by` given an agentset shuffles it first.
            Foreach | Map | Filter | Reduce | SortBy | NValues | Run | RunResult => {
                if prim == SortBy && !args.get(1).is_some_and(known_list) {
                    self.draws()?;
                }
                let at_closure = match prim {
                    Foreach => args.len().checked_sub(1),
                    NValues => Some(1),
                    _ => Some(0),
                };
                match at_closure.and_then(|i| args.get(i)) {
                    Some(Node::Lambda(_)) => self.args_with_lambdas(args, at),
                    _ => Err("runs code given as text or as a value".into()),
                }
            }
            Right | Left | Face | FaceXY => self.own_command(
                AgentKind::Turtles,
                AgentVar::Turtle(TurtleVar::Heading),
                args,
                at,
            ),
            HideTurtle | ShowTurtle => self.own_command(
                AgentKind::Turtles,
                AgentVar::Turtle(TurtleVar::Hidden),
                args,
                at,
            ),
            PenDown | PenUp | PenErase => self.own_command(
                AgentKind::Turtles,
                AgentVar::Turtle(TurtleVar::PenMode),
                args,
                at,
            ),
            HideLink | ShowLink => {
                self.own_command(AgentKind::Links, AgentVar::Link(LinkVar::Hidden), args, at)
            }
            NeighborSum(var) | NeighborSum4(var) => {
                self.read_other(AgentVar::Patch(var));
                self.args(args, at)
            }
            // These read the heading of the turtle running them.
            PatchAhead | PatchRightAndAhead | PatchLeftAndAhead | CanMove | Dx | Dy => {
                if !at.own {
                    self.read_other(AgentVar::Turtle(TurtleVar::Heading));
                }
                self.args(args, at)
            }
            CreateTurtles(_) | CreateOrderedTurtles(_) | Sprout(_) | Hatch | HatchBreed(_) => {
                Err("makes turtles".into())
            }
            NothingReported => Err("ends a reporter with nothing reported".into()),
            Die => Err("kills an agent".into()),
            Forward | Back | Jump | SetXY | MoveTo | Home => Err("moves a turtle".into()),
            CreateLink(..) | CreateLinks(..) => Err("makes links".into()),
            Diffuse | Diffuse4 => Err("diffuses a patch variable".into()),
            LayoutCircle | LayoutSpring | LayoutRadial | LayoutTutte => Err("moves turtles".into()),
            Tie | Untie => Err("ties turtles together".into()),
            ResizeWorld | SetPatchSize | SetTopology => Err("changes the world's size".into()),
            UserMessage | UserInput | UserYesOrNo | UserOneOf | UserFile | UserNewFile
            | UserDirectory => Err("asks the user".into()),
            ClearAll | ClearGlobals | ClearTurtles | ClearPatches | ClearLinks | ClearTicks
            | ResetTicks | Tick | TickAdvance => {
                Err("clears the world or changes the tick counter".into())
            }
            SetupPlots
            | UpdatePlots
            | SetCurrentPlot
            | PlotXMin
            | PlotXMax
            | PlotYMin
            | PlotYMax
            | PlotName
            | PlotPoint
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
            | CreateTemporaryPlotPen
            | PlotPenExists
            | AutoPlot
            | AutoPlotX
            | AutoPlotY => Err("uses plots".into()),
            RandomSeed => Err("sets the random seed".into()),
            SetDefaultShape => Err("sets a default shape".into()),
            Print | Show | Type | Write | OutputPrint | OutputShow | OutputType | OutputWrite => {
                Err("writes output".into())
            }
            Wait => Err("waits".into()),
            Watch | WatchMe | Follow | FollowMe | Ride | RideMe | ResetPerspective | Subject => {
                Err("uses the view's perspective".into())
            }
            Stamp | StampErase | ClearDrawing => Err("draws in the drawing layer".into()),
            ExportView | ExportInterface => Err("writes a file".into()),
            // The host draws a frame of the view there (a run recorder, a view stream), which
            // a worker has no hook for: the code runs one agent at a time.
            Display => Err("redraws the view".into()),
            CheckSyntax => Err("compiles code given as text".into()),
            Uphill | Uphill4 | Downhill | Downhill4 => Err("moves a turtle".into()),
            Every | Timer | ResetTimer => Err("uses the timer".into()),
            // Each read is counted, so a replay must make them in the same order
            // (`crate::mouse`).
            MouseDown | MouseInside | MouseXcor | MouseYcor => Err("reads the mouse".into()),
            FileOpen | FileClose | FileCloseAll | FileRead | FileReadLine | FileReadCharacters
            | FileAtEnd | FileExists | FileWrite | FilePrint | FileType | FileShow | FileFlush
            | FileDelete | SetCurrentDirectory => Err("uses files".into()),
            ImportWorld => Err("replaces the world".into()),
            ImportPcolors | ImportPcolorsRgb | ImportDrawing => Err("reads an image".into()),
            ExportWorld | ExportPlot | ExportAllPlots | ExportOutput => Err("writes a file".into()),
            ClearOutput => Err("clears the output area".into()),
            Time(_) => Err("uses the event queue".into()),
            Gis(_) => Err("uses the gis extension".into()),
            Landscape(_) => Err("uses the landscape extension".into()),
            Nw(_) => Err("uses the nw extension".into()),
            Data(_) => Err("uses a table, an array or the csv extension".into()),
            Rnd(_) => Err("uses the rnd extension".into()),
            Palette(_) => Err("uses the palette extension".into()),
            TimeExt(_) => Err("uses the time extension".into()),
            Matrix(_) => Err("uses the matrix extension".into()),
            Ls(_) => Err("runs LevelSpace's models".into()),
            Py(_) => Err("runs Python".into()),
            #[cfg(feature = "llm-and-publishing")]
            Llm(_) => Err("calls a language model".into()),
            Sr(_) => Err("runs R".into()),
            Profiler(_) => Err("uses the profiler extension".into()),
            Sample(crate::prims::SampleOp::CreateRedTurtles) => Err("creates turtles".into()),
            // The sample extensions' lists draw nothing and change nothing.
            Sample(_) => self.args(args, at),
            // A resource is read from the model and changes nothing.
            Resource(_) => self.args(args, at),
            Bitmap(_) => Err("uses the bitmap extension".into()),
            ImportA(_) => Err("imports into the world".into()),
            Fetch(_) => Err("uses the fetch extension".into()),
            Sound(_) => Err("uses the sound extension".into()),
            Arduino(_) => Err("uses the arduino extension".into()),
            Gogo(_) => Err("uses the gogo extension".into()),
            Vid(_) => Err("uses the vid extension".into()),
            View25d(_) => Err("uses the view2.5d extension".into()),
            HubNet(_) => Err("uses HubNet".into()),
            Multiplex(_) => Err("uses the multiplex extension".into()),
            // These draw random numbers. `link-with` and its kin draw when more than one link
            // joins the two turtles.
            Random | RandomFloat | RandomNormal | RandomExponential | RandomPoisson
            | RandomGamma | RandomXcor | RandomYcor | RandomPxcor | RandomPycor | OneOf | NOf
            | UpToNOf | Shuffle | LinkWith(..) => {
                self.draws()?;
                self.args(args, at)
            }
            // It can end the procedure around the anonymous one, which no agent's turn can.
            StopLambda => Err("stops the procedure".into()),
            // A refusal of the agent running it, which the checks of the agents asked leave out.
            CheckAgent(_) => self.args(args, at),
            // These compute or read, and draw nothing. `Ignore`'s commands change nothing.
            Stop
            | Report
            | ErrorMessage
            | ErrorCommand
            | Ticks
            | NetLogoVersion
            | Ignore
            | PatchSize
            | DateAndTime
            | NewSeed
            | HomeDirectory
            | Shapes
            | LinkShapes
            | WorldWidth
            | WorldHeight
            | MinPxcor
            | MaxPxcor
            | MinPycor
            | MaxPycor
            | NetLogoWeb
            | Turtles
            | Patches
            | Links
            | BreedSet(_)
            | Turtle
            | BreedTurtle(_)
            | Patch
            | SelfAgent
            | Myself
            | ForAgents(_)
            | Other
            | Count
            | Any
            | PatchColumn
            | PatchRow
            | TurtlesHere(_)
            | TurtlesOn(_)
            | TurtlesOnEach(_)
            | TurtlesAt(_)
            | PatchHere
            | PatchAt
            | PatchAtHeadingAndDistance
            | Neighbors
            | Neighbors4
            | InRadius
            | InCone
            | WhoAreNot
            | BaseColors
            | Rgb
            | Hsb
            | ExtractRgb
            | ExtractHsb
            | ApproximateRgb
            | ApproximateHsb
            | Modes
            | BehaviorspaceRunNumber
            | BehaviorspaceExperimentName
            | NoTurtles
            | NoPatches
            | NoLinks
            | TurtleSet
            | PatchSet
            | AtPoints
            | IsBreed(_)
            | Distance
            | DistanceXY
            | Towards
            | TowardsXY
            | LinkNeighbors(..)
            | IsLinkNeighbor(..)
            | MyLinks(..)
            | BreedLink(_)
            | BothEnds
            | OtherEnd
            | LinkSet
            | LinkLength
            | LinkHeading
            | IsDirectedLink
            | IsUndirectedLink
            | ReadFromString
            | Plus
            | Minus
            | Negate
            | Times
            | Divide
            | Power
            | Lt
            | Gt
            | Le
            | Ge
            | Eq
            | Ne
            | And
            | Or
            | Xor
            | Not
            | Abs
            | Floor
            | Ceiling
            | Round
            | Int
            | Precision
            | Mod
            | Remainder
            | Sqrt
            | Exp
            | Ln
            | Log
            | Sin
            | Cos
            | Tan
            | Asin
            | Acos
            | Atan
            | Max
            | Min
            | Mean
            | Median
            | Sum
            | Variance
            | StandardDeviation
            | SubtractHeadings
            | ScaleColor
            | WrapColor
            | ShadeOf
            | IsNumber
            | IsString
            | IsList
            | IsBoolean
            | IsAgent
            | IsAgentSet
            | IsTurtle
            | IsPatch
            | IsLink
            | IsTurtleSet
            | IsPatchSet
            | IsLinkSet
            | IsAnonymousCommand
            | IsAnonymousReporter
            | List
            | Sentence
            | Fput
            | Lput
            | First
            | Last
            | ButFirst
            | ButLast
            | Bf
            | Bl
            | Butfirst
            | Butlast
            | Item
            | Sublist
            | Substring
            | Length
            | Empty
            | Member
            | Position
            | Remove
            | RemoveItem
            | RemoveDuplicates
            | ReplaceItem
            | InsertItem
            | Reverse
            | Sort
            | Range
            | Word => self.args(args, at),
        }
    }
}

/// Whether the node reports one agent (or nobody), never an agentset, whatever it is given:
/// `ask` and `of` given it draw nothing.
fn one_agent(node: &Node) -> bool {
    use Prim::*;
    match node {
        Node::Prim(ForAgents(_), inner) => inner.first().is_some_and(one_agent),
        Node::Prim(prim, _) => matches!(
            prim,
            SelfAgent
                | Myself
                | Turtle
                | BreedTurtle(_)
                | Patch
                | PatchHere
                | PatchAt
                | PatchAhead
                | PatchRightAndAhead
                | PatchLeftAndAhead
                | PatchAtHeadingAndDistance
                | OtherEnd
                | BreedLink(_)
        ),
        Node::Var(AgentVar::Link(LinkVar::End1 | LinkVar::End2)) => true,
        Node::Compiled(c) => one_agent(&c.node),
        _ => false,
    }
}

/// Whether the node reports a list, never an agentset: `sort-by` given it draws nothing.
fn known_list(node: &Node) -> bool {
    use Prim::*;
    match node {
        Node::Const(_) => true,
        Node::Compiled(c) => known_list(&c.node),
        Node::Prim(prim, _) => matches!(
            prim,
            List | Sentence
                | Fput
                | Lput
                | ButFirst
                | ButLast
                | Bf
                | Bl
                | Butfirst
                | Butlast
                | Sublist
                | Remove
                | RemoveItem
                | RemoveDuplicates
                | ReplaceItem
                | InsertItem
                | Reverse
                | Sort
                | SortBy
                | SortOn
                | Map
                | Filter
                | NValues
                | Range
                | Shuffle
        ),
        _ => false,
    }
}

/// A variable's name as the model's code writes it.
fn var_name(layout: &Layout, var: AgentVar) -> String {
    let breed_own = |link: bool, column: usize| {
        layout
            .breeds
            .iter()
            .filter(|b| b.is_link == link)
            .find_map(|b| column.checked_sub(b.own_start).and_then(|i| b.owns.get(i)))
            .cloned()
            .unwrap_or_else(|| format!("breed variable {column}"))
    };
    let name = match var {
        AgentVar::Turtle(TurtleVar::Own(i)) => layout.turtles_own[i].clone(),
        AgentVar::Turtle(TurtleVar::BreedOwn(c)) => breed_own(false, c),
        AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _) => {
            let i = [
                TurtleVar::Who,
                TurtleVar::Color,
                TurtleVar::Heading,
                TurtleVar::Xcor,
                TurtleVar::Ycor,
                TurtleVar::Shape,
                TurtleVar::Label,
                TurtleVar::LabelColor,
                TurtleVar::Breed,
                TurtleVar::Hidden,
                TurtleVar::Size,
                TurtleVar::PenSize,
                TurtleVar::PenMode,
            ]
            .iter()
            .position(|b| *b == v)
            .unwrap_or(0);
            TURTLE_BUILTINS[i].to_owned()
        }
        AgentVar::Patch(PatchVar::Own(i)) => layout.patches_own[i].clone(),
        AgentVar::Patch(v) => {
            let i = [
                PatchVar::Pxcor,
                PatchVar::Pycor,
                PatchVar::Pcolor,
                PatchVar::Plabel,
                PatchVar::PlabelColor,
            ]
            .iter()
            .position(|b| *b == v)
            .unwrap_or(0);
            PATCH_BUILTINS[i].to_owned()
        }
        AgentVar::Link(LinkVar::Own(i)) => layout.links_own[i].clone(),
        AgentVar::Link(LinkVar::BreedOwn(c)) => breed_own(true, c),
        AgentVar::Link(v) => {
            let i = [
                LinkVar::End1,
                LinkVar::End2,
                LinkVar::Color,
                LinkVar::Label,
                LinkVar::LabelColor,
                LinkVar::Hidden,
                LinkVar::Breed,
                LinkVar::Thickness,
                LinkVar::Shape,
                LinkVar::TieMode,
            ]
            .iter()
            .position(|b| *b == v)
            .unwrap_or(0);
            LINK_BUILTINS[i].to_owned()
        }
    };
    name.to_ascii_lowercase()
}

/// The three words that name an agent in its stream's counters: its kind, then its who number
/// (and 0, where a wider who number's upper half was), patch number, or a link's breed with its
/// ends' who numbers.
fn agent_words(agent: Agent) -> [u32; 3] {
    match agent {
        Agent::Turtle(w) => [0, w.0, 0],
        Agent::Patch(p) => [1, p.0, 0],
        Agent::Link(k) => [2 | (u32::from(k.breed.0) << 2), k.end1.0, k.end2.0],
        Agent::Observer => [3, 0, 0],
    }
}

/// What a thread did with its run of agents: its copy of the world, how many agents ran (the
/// last of them the one that failed, if one did), the error, and how many times its copy of
/// the generator had been drawn from at the end.
struct Part {
    world: World,
    ran: usize,
    error: Option<Error>,
    drawn: u64,
}

impl Machine<'_> {
    /// `ask` with an agentset, in parallel mode when the agents are independent. `None` when
    /// it isn't run here: not in parallel mode, inside an agent's commands in another parallel
    /// ask, or with agents that depend on one another.
    pub(crate) fn ask_in_parallel(
        &mut self,
        set: &AgentSet,
        block: &[Stmt],
        env: Env,
    ) -> Option<Result<()>> {
        let program = self.program;
        let runner = self.io.parallel.as_mut()?;
        if self.world.rng().in_agent_stream() {
            return None;
        }
        // A turtle that moves moves the turtles tied to it, which other threads may run.
        if self.world.has_ties() {
            *runner
                .stats
                .dependent_asks
                .entry("tied turtles move together".into())
                .or_default() += 1;
            return None;
        }
        let writes = match runner.verdict(
            program,
            self.world.layout(),
            block,
            set.kind(),
            env.frames.len(),
        ) {
            Verdict::Independent(writes) => writes.clone(),
            Verdict::Dependent(reason) => {
                let reason = reason.clone();
                *runner.stats.dependent_asks.entry(reason).or_default() += 1;
                return None;
            }
        };
        runner.stats.independent_asks += 1;
        let site = site(block, set.kind(), env.frames.len());
        Some(self.ask_independent(set, block, env, &writes, site))
    }

    fn ask_independent(
        &mut self,
        set: &AgentSet,
        block: &[Stmt],
        env: Env,
        writes: &[AgentVar],
        site: Site,
    ) -> Result<()> {
        let runner = self.io.parallel.as_ref().expect("parallel mode");
        let threads = runner.threads_for(self.world.count(set));
        let exact = runner.settings.mode == ParallelMode::Exact;
        if exact && threads <= 1 {
            // As NetLogo runs it, with the asks inside the agents' commands run so too, as on
            // several threads.
            let runner = self.io.parallel.take();
            let result = self.ask_in_turn(set, block, env);
            self.io.parallel = runner;
            return result;
        }
        let before = exact.then(|| self.world.rng().clone());
        let order = self.world.shuffled_members(set);
        let key = if exact {
            None
        } else {
            let ticks = self.world.ticks();
            Some(self.world.rng().next_ask(ticks))
        };
        let runner = self.io.parallel.as_mut().expect("parallel mode");
        if threads <= 1 {
            let key = key.expect("the fast mode on one thread");
            for &agent in &order {
                let before = self
                    .world
                    .rng()
                    .enter_agent(AgentStream::new(key, agent_words(agent)));
                let result = self.run_as(agent, block, env);
                self.world.rng().leave_agent(before);
                result?;
            }
            return Ok(());
        }
        runner.stats.threaded_asks += 1;
        runner.stats.threaded_agents += order.len() as u64;
        let size = order.len().div_ceil(threads);
        let pool = runner
            .pool
            .as_ref()
            .expect("a pool for more than one thread");
        let (program, world, caught): (&Program, &World, &[String]) =
            (self.program, &*self.world, &self.caught);
        let parts: Vec<Part> = pool.install(|| {
            order
                .par_chunks(size)
                .map(|agents| run_part(program, world, caught, env, block, key, agents))
                .collect()
        });
        if let Some(before) = before {
            // NetLogo's shuffle draws as the agents run, between their own draws, and so has
            // drawn only up to the failing agent when one fails. So when an agent drew from its
            // copy of the model's generator (which the verdict should have seen) or failed,
            // the ask runs again as NetLogo's, from before the shuffle.
            let drawn = self.world.rng().drawn();
            let drew = parts.iter().any(|p| p.drawn != drawn);
            if drew {
                runner.stats.redone_asks += 1;
                runner
                    .verdicts
                    .insert(site, Verdict::Dependent(DRAWS.into()));
            }
            if drew || parts.iter().any(|p| p.error.is_some()) {
                *self.world.rng() = before;
                return self.ask_in_turn(set, block, env);
            }
        }
        for (agents, part) in order.chunks(size).zip(&parts) {
            for &agent in &agents[..part.ran] {
                for &var in writes {
                    self.world.copy_var(&part.world, agent, var)?;
                }
            }
            if let Some(e) = &part.error {
                return Err(e.clone());
            }
        }
        Ok(())
    }
}

/// One thread's run of agents, on its own copy of the world, with its own copy of the local
/// variables around the ask (the agents' `let`s go there) and of the errors `carefully` is
/// handling around it. It stops at the first agent whose commands fail. With the ask's key
/// (the fast mode) each agent draws from its own stream; without it, from the copy of the
/// model's generator.
fn run_part(
    program: &Program,
    world: &World,
    caught: &[String],
    env: Env,
    block: &[Stmt],
    key: Option<[u32; 2]>,
    agents: &[Agent],
) -> Part {
    let mut world = world.clone();
    let mut io = Io::default();
    let frames: Vec<Frame> = env
        .frames
        .iter()
        .map(|f| Arc::new(Mutex::new(lock(f).clone())))
        .collect();
    let env = Env {
        frames: &frames,
        ..env
    };
    let mut m = Machine::new(program, &mut world, &mut io);
    m.caught = caught.to_vec();
    let mut ran = 0;
    let mut error = None;
    for &agent in agents {
        let result = match key {
            Some(key) => {
                let before = m
                    .world
                    .rng()
                    .enter_agent(AgentStream::new(key, agent_words(agent)));
                let result = m.run_as(agent, block, env);
                m.world.rng().leave_agent(before);
                result
            }
            None => m.run_as(agent, block, env),
        };
        ran += 1;
        if let Err(e) = result {
            error = Some(e);
            break;
        }
    }
    let drawn = world.rng().drawn();
    Part {
        world,
        ran,
        error,
        drawn,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use logos_protocol::PrimitivesResult;
    use logos_syntax::Language;

    use super::{DRAWS, Parallel, ParallelMode, Verdict, verdict};
    use crate::code::{Node, Stmt, StmtKind};
    use crate::value::AgentKind;
    use crate::{Interface, Model, Topology};

    /// A model with this code in a 33 by 33 world that wraps, compiled with the primitive table
    /// saved from NetLogo 7.0.4, or Logos's own where it isn't (it is never published).
    fn model(code: &str) -> Model {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/reference/conformance/primitives.json"
        );
        let table: PrimitivesResult = match std::fs::read_to_string(path) {
            Ok(text) => {
                let file: serde_json::Value = serde_json::from_str(&text).unwrap();
                serde_json::from_value(file["primitives"].clone()).unwrap()
            }
            Err(_) => logos_syntax::builtin::table(),
        };
        let language = Arc::new(Language::from_table(&table).unwrap());
        let interface = Interface {
            globals: Vec::new(),
            plots: Vec::new(),
        };
        let topology = Topology::new((-16, 16), (-16, 16), true, true).unwrap();
        Model::new(language, &[code], &interface, topology, 0).unwrap()
    }

    /// Every primitive has an explicit verdict: `Walk::prim`'s `match` has no
    /// default arm, so a primitive added to `Prim` doesn't compile until it is given one, and
    /// this fails if a default arm is put back. The arms of that `match` are the lines
    /// indented by 12 spaces.
    #[test]
    fn every_primitive_has_an_explicit_verdict() {
        let source = include_str!("parallel.rs").replace("\r\n", "\n");
        let start = source
            .find("    fn prim(&mut self, prim: Prim")
            .expect("Walk::prim");
        let end = start + source[start..].find("\n    }\n").expect("its end");
        let defaults: Vec<&str> = source[start..end]
            .lines()
            .filter(|l| {
                let arm = l.trim_start();
                l.len() - arm.len() == 12 && (arm.starts_with("_ =>") || arm.starts_with("_ |"))
            })
            .collect();
        assert!(defaults.is_empty(), "a default arm: {defaults:?}");
        assert!(source[start..end].contains("| Word => self.args(args, at),"));
    }

    /// A block whose inputs are compiled, as the closures compile the inputs of primitives they
    /// leave to the tree, gets the verdict of the block it was compiled from.
    #[test]
    fn compiled_inputs_get_the_verdict_of_their_tree() {
        const CODE: &str = "patches-own [ x ] turtles-own [ y ]
            to a ask patches [ set x random-float 1 set pcolor x + 1 ] end
            to b ask patches [ set x [ x ] of one-of neighbors ] end
            to c ask patches [ set x count neighbors with [ x > 0 ] ] end
            to d ask patches [ if x > 0 [ set pcolor red ] ] end
            to e ask turtles [ move-to patch 0 0 set y [ pxcor ] of patch 1 1 ] end
            to f ask turtles [ set y sort-by < (list y 1) ] end";
        let m = model(CODE);
        let program = m.program();
        fn input(node: &Node) -> Node {
            match node {
                Node::Prim(..) | Node::Call(..) | Node::Global(_) | Node::Local(_) => {
                    Node::Compiled(Arc::new(crate::closure::Compiled {
                        val: Box::new(|_, _| Ok(crate::value::Value::ZERO)),
                        node: node.clone(),
                    }))
                }
                // Each statement compiled, as the closures compile the blocks the tree runs.
                Node::Commands(block) => Node::Commands(
                    compile(block)
                        .into_iter()
                        .map(|st| Stmt {
                            span: st.span.clone(),
                            kind: StmtKind::Compiled(Arc::new(crate::closure::CompiledStmt {
                                cmd: Box::new(|_, _| Ok(crate::eval::Flow::Next)),
                                stmt: st,
                            })),
                        })
                        .collect(),
                ),
                other => other.clone(),
            }
        }
        fn compile(block: &[Stmt]) -> Vec<Stmt> {
            block
                .iter()
                .map(|st| {
                    let kind = match &st.kind {
                        StmtKind::Set(place, value) => StmtKind::Set(place.clone(), input(value)),
                        StmtKind::Prim(p, args) => {
                            StmtKind::Prim(*p, args.iter().map(input).collect())
                        }
                        other => other.clone(),
                    };
                    Stmt {
                        kind,
                        span: st.span.clone(),
                    }
                })
                .collect()
        }
        let mut verdicts = Vec::new();
        for (name, kind) in [
            ("A", AgentKind::Patches),
            ("B", AgentKind::Patches),
            ("C", AgentKind::Patches),
            ("D", AgentKind::Patches),
            ("E", AgentKind::Turtles),
            ("F", AgentKind::Turtles),
        ] {
            let i = program.procedure(name).unwrap();
            let StmtKind::Prim(_, args) = &program.procedures[i].body[0].kind else {
                panic!("{name} starts with its ask");
            };
            let Node::Commands(block) = &args[1] else {
                panic!("{name}'s ask has a block");
            };
            for mode in [ParallelMode::Exact, ParallelMode::Fast] {
                let at =
                    |block: &[Stmt]| verdict(program, m.world().layout(), block, kind, 1, mode);
                let tree = at(block);
                assert_eq!(at(&compile(block)), tree, "{name}, {mode:?}");
                verdicts.push(matches!(tree, Verdict::Independent(_)));
            }
        }
        // Both verdicts are among those compared.
        assert!(
            verdicts.contains(&true) && verdicts.contains(&false),
            "{verdicts:?}"
        );
    }

    /// The exact mode's check: an ask the verdict calls independent whose agents draw all the
    /// same (here because the verdict is made blind to draws) runs again as NetLogo's, and as
    /// NetLogo's from then on.
    #[test]
    fn an_ask_whose_agents_draw_after_all_runs_again_as_netlogos() {
        const CODE: &str = "patches-own [ x ] to go ask patches [ set x random 1000 ] end";
        const STATE: &str = "map [p -> [x] of p] sort patches";
        let mut netlogo = model(CODE);
        netlogo.run("random-seed 4 go go").unwrap();
        let expected = netlogo.report(STATE).unwrap();
        let mut m = model(CODE);
        m.set_parallel(Some(Parallel {
            threads: 8,
            min_agents: 1,
            mode: ParallelMode::Exact,
        }))
        .unwrap();
        m.io.parallel.as_mut().unwrap().blind = true;
        m.run("random-seed 4 go go").unwrap();
        assert_eq!(m.report(STATE).unwrap(), expected);
        let stats = m.parallel_stats().unwrap();
        assert_eq!(stats.independent_asks, 1);
        assert_eq!(stats.threaded_asks, 1);
        assert_eq!(stats.redone_asks, 1);
        assert_eq!(stats.dependent_asks.get(DRAWS), Some(&1));
    }
}
