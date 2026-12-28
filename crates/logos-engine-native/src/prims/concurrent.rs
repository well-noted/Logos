//! `ask-concurrent`: agents that take turns running their commands, as
//! NetLogo's Programming Guide describes it ("Ask-Concurrent") and NetLogo 7.0.4's recorded
//! runs show (`crates/logos-native-bridge/tests/ask_concurrent.rs`), with which commands end a
//! turn from NetLogo 7.0.4's behavior (the facts, no code):
//!
//! - The agents are shuffled once, as `ask` shuffles them, when their turns start, and take
//!   turns in that order, round after round, until each has run all its commands.
//! - A turn ends after a command that changes the world: setting a variable that isn't local,
//!   moving or turning, `hatch`, `die`, `ask`, `stamp`, the pen, `tick`, `display`, `every`,
//!   `wait` and the rest of [`ends_turn`]'s list. `fd` and `bk` take a turn for each step of
//!   one and one for the rest, `fd 0` too. `print`, `let` and the like don't end a turn.
//! - Turns end inside `if`, `ifelse`, `repeat`, `while`, `loop`, `every` and command
//!   procedures, and inside `carefully`'s handler. A reporter, `carefully`'s commands,
//!   `foreach`, `run` and `without-interruption` run in one go, and so do the commands of an
//!   `ask` and of new turtles, which then end the turn.
//! - An agent is done when it runs past its last command, on a turn of its own when that
//!   command ended a turn. `stop` outside a procedure is an error.
//! - Inside `ask`, `without-interruption`, a reporter or code that runs in one go,
//!   `ask-concurrent` runs as `ask` does. An agent taking turns that asks other agents
//!   concurrently waits for them: theirs is a new set of turns, each round of which comes after
//!   the rounds of the sets before it, and once they are all done the agent's next turn
//!   finishes its `ask-concurrent` and the one after goes on.
//!
//! Not as NetLogo: `run` given text runs in one go, where NetLogo takes turns inside it.

use std::rc::Rc;
use std::time::Duration;

use crate::platform::Instant;

use crate::code::{AgentVar, Node, Place, Stmt, StmtKind};
use crate::columns::Op;
use crate::eval::{Env, Error, Flow, Frame, Machine, Result, commands, report_outside, reporter};
use crate::value::{Agent, AgentSet, Value, Who};

use super::Prim;

// Distances this small are no distance, as NetLogo's `fd` takes them.
use crate::world::INFINITESIMAL;

/// Where an agent is in its commands between turns: the innermost last.
enum Step<'p> {
    /// Commands run in order, the next at `next`.
    Block {
        commands: &'p [Stmt],
        next: usize,
        frames: Rc<[Frame]>,
        kind: Block,
    },
    Repeat {
        commands: &'p [Stmt],
        left: f64,
        frames: Rc<[Frame]>,
    },
    While {
        condition: &'p Node,
        /// The condition, when it compares a variable of the agent's with a number.
        test: Option<Test>,
        /// The commands, when they are one step ([`single_step`]).
        step: Option<f64>,
        commands: &'p [Stmt],
        frames: Rc<[Frame]>,
    },
    Loop {
        commands: &'p [Stmt],
        frames: Rc<[Frame]>,
    },
    /// `fd` or `bk`: the distance left to go.
    Forward { left: f64 },
    /// `wait`: until when, or for ever.
    Wait { until: Option<Instant> },
}

/// A variable of an agent's against a number, read without evaluating the comparison.
#[derive(Clone, Copy)]
struct Test {
    var: AgentVar,
    op: Op,
    k: f64,
}

impl Test {
    fn of(condition: &Node) -> Option<Test> {
        let Node::Prim(prim, args) = condition else {
            return None;
        };
        let (var, k, var_first) = crate::closure::var_against_number(args)?;
        let op = Op::of(*prim, var_first)?;
        Some(Test { var, op, k })
    }

    /// The answer, when the variable holds a number.
    fn holds(self, m: &Machine<'_>, agent: Agent) -> Option<bool> {
        Some(self.op.holds(m.number_var(self.var, agent)?, self.k))
    }
}

impl Stepping {
    /// What the turtle's next turns step by, when it is in the middle of such commands.
    fn of(turn: &Turn<'_>) -> Option<Stepping> {
        let Agent::Turtle(who) = turn.agent else {
            return None;
        };
        let goal = match *turn.steps.last()? {
            Step::While {
                test: Some(test),
                step: Some(distance),
                ..
            } => Goal::While(test, distance),
            Step::Forward { left } => Goal::Forward(left),
            _ => return None,
        };
        Some(Stepping {
            who,
            slot: 0,
            goal,
            heading: f64::NAN,
            along: (0.0, 0.0),
        })
    }
}

/// A block that is one `fd` or `bk` of a constant that takes one step: the step.
fn single_step(commands: &[Stmt]) -> Option<f64> {
    let [stmt] = commands else {
        return None;
    };
    let StmtKind::Prim(prim @ (Prim::Forward | Prim::Back), args) = &stmt.tree().kind else {
        return None;
    };
    let Some(Node::Const(Value::Number(d))) = args.first() else {
        return None;
    };
    let one = d.abs() > INFINITESIMAL && d.abs() <= 1.0;
    one.then_some(if *prim == Prim::Back { -d } else { *d })
}

/// What a block of commands is: `stop` ends a procedure's, and the end of `carefully`'s
/// handler ends its error for `error-message`.
#[derive(Clone, Copy, PartialEq)]
enum Block {
    Plain,
    Procedure,
    Handler,
}

/// One agent's turns.
struct Turn<'p> {
    agent: Agent,
    /// The agent that asked: `myself`.
    asker: Agent,
    /// The context `every` keeps its timers by.
    context: u64,
    steps: Vec<Step<'p>>,
    /// The frames of the code the commands are in, with the slots that are this agent's own and
    /// what they hold between turns.
    frames: Rc<[Frame]>,
    own: Rc<[Own]>,
    values: Vec<Value>,
    /// The errors `carefully` handles in this agent's commands, for `error-message`.
    caught: Vec<String>,
    state: State,
}

impl Turn<'_> {
    /// Drops the step the agent is in, where it is kept.
    fn end_step(&mut self) {
        self.steps.truncate(self.steps.len().saturating_sub(1));
    }

    /// Whether the agent has no command left to run, and none of its blocks has more to do at
    /// its end.
    fn at_end(&self) -> bool {
        self.steps.iter().all(|step| match step {
            Step::Block {
                commands,
                next,
                kind,
                ..
            } => *next >= commands.len() && *kind != Block::Handler,
            _ => false,
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Ready,
    /// Waiting for the agents it asked concurrently.
    Waiting,
    /// They are done: its next turn finishes its `ask-concurrent`, and does nothing else.
    Resuming,
    Done,
}

/// The agents one `ask-concurrent` asked, and the turn that waits for them.
struct Job<'p> {
    /// What to start the turns with, until the first round shuffles the agents.
    start: Option<Start<'p>>,
    turns: Vec<Turn<'p>>,
    /// The agents not done, in order.
    left: Vec<Left>,
    /// The job and turn waiting for this one.
    waiting: Option<(usize, usize)>,
    done: bool,
}

/// An agent that isn't done: its place in the job's turns, and what it is stepping by.
struct Left {
    turn: usize,
    stepping: Option<Stepping>,
}

/// A turtle in the middle of `fd` or `bk`, or of a `while` whose condition compares a variable
/// of its own with a number and whose commands are one step: all that its turns need until it
/// has gone the distance or the condition fails, none of which has to do with its locals, its
/// context or its errors.
struct Stepping {
    who: Who,
    /// The slot it was in last, tried first.
    slot: usize,
    goal: Goal,
    /// The heading it had last, and the step of one along it.
    heading: f64,
    along: (f64, f64),
}

#[derive(Clone, Copy)]
enum Goal {
    /// Steps of this distance while the condition holds.
    While(Test, f64),
    /// `fd` or `bk`: the distance left, which [`Step::Forward`] is given when the turtle stops.
    Forward(f64),
    /// The turn before took the last of its [`Step::Forward`].
    Gone,
}

struct Start<'p> {
    set: AgentSet,
    commands: &'p [Stmt],
    frames: Rc<[Frame]>,
    asker: Agent,
    /// The slots that are each agent's own, and what they hold to begin with.
    own: Rc<[Own]>,
    values: Vec<Value>,
}

/// The local variables the commands of an `ask-concurrent` define (`let`): slots `from` up to
/// `to` of the frame at `level`. The code around shares its variables with the agents, but
/// each agent has these to itself, though they take turns in one frame; a turn holds its
/// agent's and writes them into the frame while it runs.
#[derive(Clone, Copy)]
pub(crate) struct Own {
    level: usize,
    from: usize,
    to: usize,
}

impl Own {
    /// What the compiler put after the inputs of an `ask-concurrent` that defines locals
    /// (`compile.rs`).
    pub(crate) fn of(args: &[Node]) -> Option<Own> {
        let at = |i: usize| match args.get(i) {
            Some(Node::Const(Value::Number(n))) => Some(*n as usize),
            _ => None,
        };
        Some(Own {
            level: at(2)?,
            from: at(3)?,
            to: at(4)?,
        })
    }
}

/// Writes `values` into the slots `own` names.
fn write_own(frames: &[Frame], own: &[Own], values: &[Value]) {
    let mut next = values.iter();
    for o in own {
        let mut frame = frames.get(o.level).map(crate::eval::lock);
        for i in o.from..o.to {
            let value = next.next();
            if let (Some(frame), Some(value)) = (&mut frame, value)
                && let Some(slot) = frame.get_mut(i)
            {
                *slot = value.clone();
            }
        }
    }
}

/// What the slots `own` name hold now.
fn read_own(frames: &[Frame], own: &[Own]) -> Vec<Value> {
    let mut values = Vec::new();
    read_own_into(frames, own, &mut values);
    values
}

/// [`read_own`] into `values`, in place of what it held.
fn read_own_into(frames: &[Frame], own: &[Own], values: &mut Vec<Value>) {
    values.clear();
    for o in own {
        let frame = frames.get(o.level).map(crate::eval::lock);
        for i in o.from..o.to {
            values.push(
                frame
                    .as_ref()
                    .and_then(|f| f.get(i).cloned())
                    .unwrap_or(Value::ZERO),
            );
        }
    }
}

impl<'p> Job<'p> {
    fn new(start: Start<'p>, waiting: Option<(usize, usize)>) -> Job<'p> {
        Job {
            start: Some(start),
            turns: Vec::new(),
            left: Vec::new(),
            waiting,
            done: false,
        }
    }
}

/// How a turn ended.
enum Ended<'p> {
    Turn,
    /// Only `wait` ran, and it isn't over.
    Waited,
    Done,
    /// The agent asked these agents concurrently and waits for them.
    Asks(Start<'p>),
}

impl<'a> Machine<'a> {
    /// `ask-concurrent`: the agents take turns; as `ask` where the code can't take turns.
    pub(crate) fn ask_concurrent<'p>(
        &mut self,
        prim: Prim,
        target: Value,
        block: &'p [Stmt],
        own: Option<Own>,
        env: Env,
    ) -> Result<()>
    where
        'a: 'p,
    {
        let set = self.concurrent_set(prim, target, env.agent)?;
        if self.exclusive > 0 {
            return self.ask_set(&set, block, env);
        }
        let own: Rc<[Own]> = own.into_iter().collect();
        let values = vec![Value::ZERO; own.iter().map(|o| o.to - o.from).sum()];
        let start = Start {
            set,
            commands: block,
            frames: Rc::from(env.frames),
            asker: env.agent,
            own,
            values,
        };
        let mut jobs = vec![Job::new(start, None)];
        while !jobs[0].done {
            // Every job takes a round, those asked during this one too.
            let mut waited = true;
            let mut i = 0;
            while i < jobs.len() {
                if !jobs[i].done {
                    waited &= self.round(&mut jobs, i)?;
                }
                i += 1;
            }
            if waited {
                crate::platform::nap(Duration::from_millis(1));
            }
        }
        self.stop_if_dead(env)
    }

    /// The agentset `ask-concurrent` was given, which only the observer can make all the
    /// turtles or all the patches.
    fn concurrent_set(&self, prim: Prim, target: Value, asker: Agent) -> Result<AgentSet> {
        match target {
            Value::AgentSet(set) => {
                crate::eval::only_observer_asks_all(&set, asker)?;
                Ok(set)
            }
            other => Err(self.type_error(prim, "an agentset", &other)),
        }
    }

    /// One round of a job's turns. True if its agents only waited.
    fn round<'p>(&mut self, jobs: &mut Vec<Job<'p>>, i: usize) -> Result<bool>
    where
        'a: 'p,
    {
        if let Some(start) = jobs[i].start.take() {
            jobs[i].turns = self.start_turns(start);
            jobs[i].left = (0..jobs[i].turns.len())
                .map(|turn| Left {
                    turn,
                    stepping: None,
                })
                .collect();
        }
        let mut waited = true;
        let mut finished = false;
        let mut next = 0;
        while next < jobs[i].left.len() {
            // Turtles in the middle of their steps, one after another.
            let rest = &mut jobs[i].left[next..];
            let all = rest.len();
            let stepped = rest
                .iter_mut()
                .position(|l| !l.stepping.as_mut().is_some_and(|s| self.step_turn(s)))
                .unwrap_or(all);
            if stepped > 0 {
                waited = false;
                next += stepped;
                continue;
            }
            let at = next;
            next += 1;
            let Job { left, turns, .. } = &mut jobs[i];
            let left = &mut left[at];
            let t = left.turn;
            if let Some(stepping) = &mut left.stepping {
                let steps = &mut turns[t].steps;
                match (stepping.goal, steps.last_mut()) {
                    (Goal::Forward(to_go), Some(Step::Forward { left })) => *left = to_go,
                    (Goal::Gone, Some(Step::Forward { .. })) => drop(steps.pop()),
                    _ => {}
                }
                left.stepping = None;
            }
            match jobs[i].turns[t].state {
                State::Ready => {}
                State::Resuming => {
                    jobs[i].turns[t].state = State::Ready;
                    waited = false;
                    continue;
                }
                State::Waiting | State::Done => continue,
            }
            if jobs[i].turns[t].at_end() && !self.io.halted() {
                jobs[i].turns[t].state = State::Done;
                (finished, waited) = (true, false);
                continue;
            }
            match self.take_turn(&mut jobs[i].turns[t])? {
                Ended::Waited => continue,
                Ended::Turn => jobs[i].left[at].stepping = Stepping::of(&jobs[i].turns[t]),
                Ended::Done => {
                    jobs[i].turns[t].state = State::Done;
                    finished = true;
                }
                Ended::Asks(start) => {
                    jobs[i].turns[t].state = State::Waiting;
                    jobs.push(Job::new(start, Some((i, t))));
                }
            }
            waited = false;
        }
        if finished {
            let Job { left, turns, .. } = &mut jobs[i];
            left.retain(|l| turns[l.turn].state != State::Done);
        }
        if jobs[i].left.is_empty() {
            jobs[i].done = true;
            if let Some((j, t)) = jobs[i].waiting {
                jobs[j].turns[t].state = State::Resuming;
            }
            waited = false;
        }
        Ok(waited)
    }

    /// The turns of a job's agents, in a shuffled order drawn all at once.
    fn start_turns<'p>(&mut self, start: Start<'p>) -> Vec<Turn<'p>> {
        let agents = self.world.shuffled_members(&start.set);
        let mut turns = Vec::with_capacity(agents.len());
        for agent in agents {
            // Room for the blocks of a loop and its commands.
            let mut steps = Vec::with_capacity(4);
            steps.push(Step::Block {
                commands: start.commands,
                next: 0,
                frames: start.frames.clone(),
                kind: Block::Plain,
            });
            turns.push(Turn {
                agent,
                asker: start.asker,
                context: self.io.new_context(),
                frames: start.frames.clone(),
                own: start.own.clone(),
                values: start.values.clone(),
                steps,
                caught: Vec::new(),
                state: State::Ready,
            });
        }
        turns
    }

    /// The turn of a turtle in the middle of its steps. False, with nothing done, when its
    /// condition doesn't hold, it can't move, or the turn has more to do.
    #[inline(always)]
    fn step_turn(&mut self, stepping: &mut Stepping) -> bool {
        let who = stepping.who;
        if self.io.halted() {
            return false;
        }
        let Some(slot) = self.world.slot_near(who, stepping.slot) else {
            return false;
        };
        // As NetLogo steps: the rest, or one ([`Machine::turn`]). `rest` is the
        // goal once the step is taken, when it changes.
        let (d, rest) = match stepping.goal {
            Goal::While(Test { var, op, k }, d) => {
                let value = match var {
                    AgentVar::Patch(v) => {
                        self.world.patch_number(self.world.patch_in_slot(slot), v)
                    }
                    AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _) => {
                        self.world.turtle_number_in(who, slot, v)
                    }
                    AgentVar::Link(_) => None,
                };
                if !value.is_some_and(|x| op.holds(x, k)) {
                    return false;
                }
                (d, None)
            }
            Goal::Forward(left) if left.abs() > 1.0 => {
                (left.signum(), Some(Goal::Forward(left - left.signum())))
            }
            Goal::Forward(left) if left.abs() > INFINITESIMAL => (left, Some(Goal::Gone)),
            Goal::Forward(_) | Goal::Gone => return false,
        };
        stepping.slot = slot;
        let heading = self.world.heading_in_slot(slot);
        if heading.to_bits() != stepping.heading.to_bits() {
            stepping.heading = heading;
            stepping.along = super::turtles::step(heading);
        }
        let (dx, dy) = stepping.along;
        let moved = self.world.step_in_slot(who, slot, d * dx, d * dy);
        if let Some(rest) = rest {
            if !moved && matches!(rest, Goal::Forward(_)) {
                return false;
            }
            stepping.goal = rest;
        }
        true
    }

    /// One turn of one agent, with its own context and errors.
    fn take_turn<'p>(&mut self, turn: &mut Turn<'p>) -> Result<Ended<'p>>
    where
        'a: 'p,
    {
        let outer = std::mem::replace(&mut self.io.context, turn.context);
        std::mem::swap(&mut self.caught, &mut turn.caught);
        write_own(&turn.frames, &turn.own, &turn.values);
        let ended = self.turn(turn);
        read_own_into(&turn.frames, &turn.own, &mut turn.values);
        std::mem::swap(&mut self.caught, &mut turn.caught);
        self.io.context = outer;
        match ended {
            Err(Error::Died | Error::StopRun) => Ok(Ended::Done),
            other => other,
        }
    }

    fn turn<'p>(&mut self, turn: &mut Turn<'p>) -> Result<Ended<'p>>
    where
        'a: 'p,
    {
        loop {
            if self.io.halted() {
                return Err(Error::Halted);
            }
            if !self.world.agent_alive(turn.agent) {
                return Ok(Ended::Done);
            }
            let Some(step) = turn.steps.last_mut() else {
                return Ok(Ended::Done);
            };
            match step {
                Step::Block {
                    commands,
                    next,
                    frames,
                    kind,
                } => {
                    let commands: &'p [Stmt] = commands;
                    let Some(stmt) = commands.get(*next) else {
                        if *kind == Block::Handler {
                            self.caught.pop();
                        }
                        turn.end_step();
                        continue;
                    };
                    *next += 1;
                    let frames = frames.clone();
                    if let Some(ended) = self.turn_command(turn, stmt, &frames)? {
                        return Ok(ended);
                    }
                }
                Step::Repeat {
                    commands,
                    left,
                    frames,
                } => {
                    if *left > 0.0 {
                        *left -= 1.0;
                        let block = plain(commands, frames);
                        turn.steps.push(block);
                    } else {
                        turn.end_step();
                    }
                }
                Step::While {
                    condition,
                    test,
                    step,
                    commands,
                    frames,
                } => {
                    let known = test.and_then(|t| t.holds(self, turn.agent));
                    // One step ends the turn, and the condition comes next again.
                    if let (Some(true), Some(d), Agent::Turtle(who)) = (known, *step, turn.agent) {
                        self.jump(who, d)?;
                        return Ok(Ended::Turn);
                    }
                    if known == Some(false) {
                        turn.end_step();
                        continue;
                    }
                    let (condition, block) = (*condition, plain(commands, frames));
                    let holds = known.is_some() || {
                        let frames = frames.clone();
                        let c = self.eval(condition, turn_env(turn, &frames))?;
                        self.bool_of(Prim::While, &c)?
                    };
                    if holds {
                        turn.steps.push(block);
                    } else {
                        turn.end_step();
                    }
                }
                Step::Loop { commands, frames } => {
                    let block = plain(commands, frames);
                    turn.steps.push(block);
                }
                Step::Forward { left } => {
                    let Agent::Turtle(who) = turn.agent else {
                        return Ok(Ended::Done);
                    };
                    // As NetLogo steps: nothing left, the rest, or one.
                    let d = *left;
                    if d.abs() <= INFINITESIMAL {
                        turn.end_step();
                    } else if d.abs() <= 1.0 {
                        turn.end_step();
                        self.jump(who, d)?;
                    } else if self.jump(who, d.signum())? {
                        *left -= d.signum();
                    } else {
                        turn.end_step();
                    }
                    return Ok(Ended::Turn);
                }
                Step::Wait { until } => {
                    if until.is_some_and(|until| self.io.now_polled() >= until) {
                        turn.end_step();
                        return Ok(Ended::Turn);
                    }
                    return Ok(Ended::Waited);
                }
            }
        }
    }

    /// Runs one command of a turn: `Some` when the turn ends there.
    fn turn_command<'p>(
        &mut self,
        turn: &mut Turn<'p>,
        stmt: &'p Stmt,
        frames: &Rc<[Frame]>,
    ) -> Result<Option<Ended<'p>>>
    where
        'a: 'p,
    {
        let env = turn_env(turn, frames);
        // A turn runs the statements as the tree has them, one command at a time; the closures
        // never compile the block `ask-concurrent` is given.
        let stmt = stmt.tree();
        let (prim, args) = match &stmt.kind {
            StmtKind::Prim(prim, args) => (*prim, &**args),
            StmtKind::Call(index, args) => {
                let program = self.program;
                let procedure = &program.procedures[*index];
                let frame = self.exclusively(|m| m.enter(procedure, args, env))?;
                turn.steps.push(Step::Block {
                    commands: &procedure.body,
                    next: 0,
                    frames: Rc::from([frame]),
                    kind: Block::Procedure,
                });
                return Ok(None);
            }
            StmtKind::Set(place, _) => {
                self.exclusively(|m| m.exec(stmt, env))?;
                return Ok((!local(place)).then_some(Ended::Turn));
            }
            StmtKind::Let(..) | StmtKind::Unsupported(_) | StmtKind::Compiled(_) => {
                self.exclusively(|m| m.exec(stmt, env))?;
                return Ok(None);
            }
        };
        let push = |turn: &mut Turn<'p>, block: &'p [Stmt]| turn.steps.push(plain(block, frames));
        match prim {
            Prim::If => {
                if self.bool_arg(prim, args, 0, env)? {
                    push(turn, commands(args, 1)?);
                }
            }
            Prim::IfElse => {
                // `ifelse c1 [a] [b]`, or `(ifelse c1 [a] c2 [b] ... [else])`.
                let mut i = 0;
                let chosen = loop {
                    if i + 1 >= args.len() {
                        break (i < args.len()).then_some(i);
                    }
                    if self.bool_arg(prim, args, i, env)? {
                        break Some(i + 1);
                    }
                    i += 2;
                };
                if let Some(i) = chosen {
                    push(turn, commands(args, i)?);
                }
            }
            Prim::Repeat => {
                let n = self.number_arg(prim, args, 0, env)?;
                turn.steps.push(Step::Repeat {
                    commands: commands(args, 1)?,
                    // The count's integer part, as NetLogo takes it.
                    left: n.trunc(),
                    frames: frames.clone(),
                });
            }
            Prim::While => turn.steps.push(Step::While {
                condition: reporter(args, 0)?,
                test: Test::of(reporter(args, 0)?),
                step: single_step(commands(args, 1)?),
                commands: commands(args, 1)?,
                frames: frames.clone(),
            }),
            Prim::Loop => turn.steps.push(Step::Loop {
                commands: commands(args, 0)?,
                frames: frames.clone(),
            }),
            Prim::Stop | Prim::StopLambda => self.stop_turn(turn)?,
            Prim::Forward | Prim::Back => {
                self.turtle(prim, env)?;
                let d = self.number_arg(prim, args, 0, env)?;
                let left = if prim == Prim::Back { -d } else { d };
                turn.steps.push(Step::Forward { left });
            }
            Prim::Wait => {
                let seconds = self.number_arg(prim, args, 0, env)?;
                let until = if seconds > 0.0 {
                    Duration::try_from_secs_f64(seconds)
                        .ok()
                        .and_then(|d| self.io.now().checked_add(d))
                } else {
                    Some(self.io.now())
                };
                turn.steps.push(Step::Wait { until });
            }
            Prim::Every => {
                let seconds = self.number_arg(prim, args, 0, env)?;
                let block = commands(args, 1)?;
                if self.io.every_due(args.as_ptr() as usize, seconds) {
                    push(turn, block);
                }
                return Ok(Some(Ended::Turn));
            }
            Prim::Carefully => {
                let block = commands(args, 0)?;
                match self.exclusively(|m| m.exec_block(block, env)) {
                    Err(Error::Runtime(message)) if !message.starts_with("java.") => {
                        self.caught.push(*message);
                        turn.steps.push(Step::Block {
                            commands: commands(args, 1)?,
                            next: 0,
                            frames: frames.clone(),
                            kind: Block::Handler,
                        });
                    }
                    Err(Error::StopRun) => {}
                    other => self.after(turn, other?)?,
                }
            }
            Prim::AskConcurrent => {
                let target = self.arg(args, 0, env)?;
                let set = self.concurrent_set(prim, target, turn.agent)?;
                // The agents asked see their asker's variables as they are now.
                let mut values = read_own(&turn.frames, &turn.own);
                let mut own = turn.own.to_vec();
                if let Some(o) = Own::of(args) {
                    values.resize(values.len() + o.to - o.from, Value::ZERO);
                    own.push(o);
                }
                return Ok(Some(Ended::Asks(Start {
                    set,
                    commands: commands(args, 1)?,
                    frames: frames.clone(),
                    asker: turn.agent,
                    own: own.into(),
                    values,
                })));
            }
            _ => {
                let flow = self.exclusively(|m| m.exec(stmt, env))?;
                self.after(turn, flow)?;
                if ends_turn(prim) {
                    return Ok(Some(Ended::Turn));
                }
            }
        }
        Ok(None)
    }

    /// After code that ran in one go: its `stop`, or a `report` where none can be.
    fn after(&mut self, turn: &mut Turn<'_>, flow: Flow) -> Result<()> {
        match flow {
            Flow::Next => Ok(()),
            Flow::Stop => self.stop_turn(turn),
            Flow::Report(_) => Err(report_outside()),
        }
    }

    /// `stop`: the procedure it is in ends. Outside one it is an error, as in NetLogo.
    fn stop_turn(&mut self, turn: &mut Turn<'_>) -> Result<()> {
        while let Some(step) = turn.steps.pop() {
            if let Step::Block { kind, .. } = step {
                if kind == Block::Handler {
                    self.caught.pop();
                }
                if kind == Block::Procedure {
                    return Ok(());
                }
            }
        }
        let kind = match turn.agent {
            Agent::Turtle(_) => "turtle",
            Agent::Patch(_) => "patch",
            Agent::Link(_) => "link",
            Agent::Observer => "observer",
        };
        Err(Error::runtime(format!(
            "this code can't be run by a {kind}, only by the observer"
        )))
    }
}

/// A block of commands, with the frames of the code around it.
fn plain<'p>(commands: &'p [Stmt], frames: &Rc<[Frame]>) -> Step<'p> {
    Step::Block {
        commands,
        next: 0,
        frames: frames.clone(),
        kind: Block::Plain,
    }
}

fn turn_env<'f>(turn: &Turn<'_>, frames: &'f Rc<[Frame]>) -> Env<'f> {
    Env {
        agent: turn.agent,
        myself: Some(turn.asker),
        frames,
    }
}

/// Whether `set` changes only local variables, which doesn't end a turn.
fn local(place: &Place) -> bool {
    match place {
        Place::Local(_) => true,
        Place::Many(inner) => inner.iter().all(local),
        Place::Global(_) | Place::Var(_) => false,
    }
}

/// Whether a command that runs in one go ends the turn of the agent running it: the commands
/// NetLogo marks so, those that change the world (as NetLogo 7.0.4 does).
/// `fd`, `bk`, `wait`, `every` and `ask-concurrent` end turns as [`Machine::turn_command`]
/// says.
fn ends_turn(prim: Prim) -> bool {
    use Prim::*;
    matches!(
        prim,
        Ask | CreateTurtles(_)
            | CreateOrderedTurtles(_)
            | Sprout(_)
            | Hatch
            | HatchBreed(_)
            | Die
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
            | Stamp
            | StampErase
            | ClearAll
            | ClearGlobals
            | ClearTurtles
            | ClearPatches
            | ClearLinks
            | ClearTicks
            | ClearDrawing
            | ResetTicks
            | Tick
            | TickAdvance
            | Diffuse
            | Diffuse4
            | Uphill
            | Uphill4
            | Downhill
            | Downhill4
            | CreateLink(..)
            | CreateLinks(..)
            | HideLink
            | ShowLink
            | LayoutCircle
            | LayoutSpring
            | LayoutRadial
            | LayoutTutte
            | Tie
            | Untie
            | ImportWorld
            | ImportPcolors
            | ImportPcolorsRgb
            | ImportDrawing
            | ResizeWorld
            | SetPatchSize
            | SetTopology
            | Watch
            | WatchMe
            | Follow
            | FollowMe
            | Ride
            | RideMe
            | ResetPerspective
            | Display
    )
}
