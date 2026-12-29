//! Events at any time and state interrupts.
//!
//! A model gets them by including `logos-time.nls` ([`SHIM`]), whose procedures are plain
//! NetLogo code, so the model runs on NetLogo as it is and export only has to give the file
//! with it. When a model includes the file as Logos writes it ([`is_shim`]), the engine runs
//! the queue here in place of the file's public procedures (`install`): their bodies become
//! one [`Prim::Time`] each. Every step below follows the file's code in the same order, with the
//! same arithmetic and the same messages, so both give the same results; the comments name the
//! procedure of the file each step copies. `tests/time.rs` compares the two in NetLogo 7.0.4.
//!
//! The clock is ticks. An event's time is kept in whole microseconds (`logos-time-key`), and
//! events fire in order of time, priority (lower first), agent (the observer, turtles by who
//! number, patches in NetLogo's order) and the order they were scheduled in.

use std::cmp::Ordering;
use std::collections::{BTreeMap, VecDeque};
use std::mem::take;
use std::sync::Arc;

use crate::code::{Node, Program, Slot, Stmt, StmtKind};
use crate::eval::{self, Env, Error, Exec, Flow, Machine, Result};
use crate::value::{Agent, Closure, Value};

use super::Prim;
use super::control::ticks_not_started;
use super::math::checked;

/// `logos-time.nls` as Logos writes it.
pub const SHIM: &str = include_str!("logos-time.nls");

/// The file's name, as a model's `__includes` names it.
pub const SHIM_FILE: &str = "logos-time.nls";

/// True if this source is `logos-time.nls` as Logos writes it, whatever its line endings. An
/// edited copy runs as the NetLogo code it is.
pub fn is_shim(source: &str) -> bool {
    fn text(s: &str) -> String {
        s.trim_start_matches('\u{feff}')
            .replace("\r\n", "\n")
            .trim_end()
            .to_owned()
    }
    text(source) == text(SHIM)
}

/// The public procedures of `logos-time.nls`, which the engine runs itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeOp {
    ScheduleAt,
    ScheduleIn,
    ScheduleAtPriority,
    ScheduleInPriority,
    WhenState,
    RunUntil,
    RunNextEvent,
    AnyEvents,
    NextEventTime,
    CancelEvents,
    ClearEvents,
}

/// Each procedure's name and number of inputs.
const PROCEDURES: &[(&str, TimeOp, usize)] = &[
    ("SCHEDULE-AT", TimeOp::ScheduleAt, 2),
    ("SCHEDULE-IN", TimeOp::ScheduleIn, 2),
    ("SCHEDULE-AT-PRIORITY", TimeOp::ScheduleAtPriority, 3),
    ("SCHEDULE-IN-PRIORITY", TimeOp::ScheduleInPriority, 3),
    ("WHEN-STATE", TimeOp::WhenState, 2),
    ("RUN-UNTIL", TimeOp::RunUntil, 1),
    ("RUN-NEXT-EVENT", TimeOp::RunNextEvent, 0),
    ("ANY-EVENTS?", TimeOp::AnyEvents, 0),
    ("NEXT-EVENT-TIME", TimeOp::NextEventTime, 0),
    ("CANCEL-EVENTS", TimeOp::CancelEvents, 0),
    ("CLEAR-EVENTS", TimeOp::ClearEvents, 0),
];

impl TimeOp {
    /// The procedure's name, upper case as NetLogo writes it in messages.
    pub fn name(self) -> &'static str {
        PROCEDURES
            .iter()
            .find(|(_, op, _)| *op == self)
            .map(|(name, _, _)| *name)
            .unwrap_or("LOGOS-TIME")
    }

    fn reports(self) -> bool {
        matches!(self, TimeOp::AnyEvents | TimeOp::NextEventTime)
    }
}

/// Makes the public procedures of `logos-time.nls` run the engine's queue: each body becomes
/// the operation on the procedure's inputs. A procedure whose inputs don't match keeps its code.
/// Called after the program is compiled, so the compiled forms of the replaced bodies go too.
pub(crate) fn install(program: &mut Program) {
    for &(name, op, inputs) in PROCEDURES {
        let Some(i) = program.procedure(name) else {
            continue;
        };
        let procedure = &mut program.procedures[i];
        if procedure.params != inputs || procedure.reporter != op.reports() {
            continue;
        }
        let args: Box<[Node]> = (0..inputs)
            .map(|index| {
                Node::Local(Slot {
                    level: 0,
                    index: index as u16,
                })
            })
            .collect();
        let kind = if op.reports() {
            StmtKind::Prim(Prim::Report, Box::new([Node::Prim(Prim::Time(op), args)]))
        } else {
            StmtKind::Prim(Prim::Time(op), args)
        };
        let span = procedure
            .body
            .first()
            .map(|s| s.span.clone())
            .unwrap_or(0..0);
        procedure.body = Arc::from(vec![Stmt { kind, span }]);
        // The closures (and so the machine code) were made from the file's own code before
        // this: left in place they would run it in place of the queue, with no context
        // checks and not the engine's own events. The body is one primitive call, which the
        // tree runs, so the procedure has none.
        procedure.closures = None;
        procedure.slotted = None;
        procedure.steady = Default::default();
    }
}

/// Where an event goes in the queue: `[time priority kind id number]` of the file's events,
/// compared as `logos-time-before?` compares them. The number is unique, so no two are equal.
#[derive(Debug, Clone, Copy)]
struct EventKey {
    /// Whole microseconds.
    time: f64,
    priority: f64,
    /// 0 for the observer, 1 for a turtle, 2 for a patch.
    kind: u8,
    /// -1 for the observer, the who number, or the patch's place in NetLogo's order.
    id: i64,
    number: u64,
}

impl Ord for EventKey {
    fn cmp(&self, other: &Self) -> Ordering {
        // NetLogo's `!=` and `<` on numbers, so -0 and 0 are the same.
        let by = |a: f64, b: f64| (a != b).then(|| a.partial_cmp(&b).unwrap_or(Ordering::Equal));
        by(self.time, other.time)
            .or_else(|| by(self.priority, other.priority))
            .unwrap_or_else(|| {
                (self.kind, self.id, self.number).cmp(&(other.kind, other.id, other.number))
            })
    }
}

impl PartialOrd for EventKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for EventKey {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for EventKey {}

#[derive(Debug, Clone)]
struct Event {
    agent: Agent,
    commands: Arc<Closure>,
}

#[derive(Debug, Clone)]
struct Interrupt {
    agent: Agent,
    condition: Arc<Closure>,
    commands: Arc<Closure>,
}

/// The events and state interrupts of a model: the file's globals.
#[derive(Debug, Default)]
pub struct Schedule {
    /// `logos-time-queue`.
    events: BTreeMap<EventKey, Event>,
    /// `logos-time-states`, in the order they were made.
    states: Vec<Interrupt>,
    /// `logos-time-pass`.
    pass: VecDeque<Interrupt>,
    /// `logos-time-kept`.
    kept: Vec<Interrupt>,
    /// `logos-time-next`.
    next: u64,
    /// `logos-time-running`.
    running: bool,
}

impl Schedule {
    /// `clear-all` and `clear-globals`, which set the file's globals back to 0.
    pub fn clear(&mut self) {
        *self = Schedule::default();
    }

    /// `clear-turtles`. Who numbers start again from 0, and the file's references to the old
    /// turtles are `nobody`, so their events and interrupts go.
    pub fn drop_turtles(&mut self) {
        let turtle = |a: &Agent| matches!(a, Agent::Turtle(_));
        self.events.retain(|_, e| !turtle(&e.agent));
        self.states.retain(|s| !turtle(&s.agent));
        self.pass.retain(|s| !turtle(&s.agent));
        self.kept.retain(|s| !turtle(&s.agent));
    }

    /// `clear-events`.
    fn clear_events(&mut self) {
        self.events.clear();
        self.states.clear();
        self.pass.clear();
        self.kept.clear();
    }

    /// `cancel-events`.
    fn cancel(&mut self, agent: Agent) {
        self.events.retain(|_, e| e.agent != agent);
        self.states.retain(|s| s.agent != agent);
        self.pass.retain(|s| s.agent != agent);
        self.kept.retain(|s| s.agent != agent);
    }

    /// `logos-time-recover`: after an error, the interrupts the check had not finished with stay.
    fn recover(&mut self) {
        let mut states = take(&mut self.kept);
        states.extend(take(&mut self.pass));
        states.append(&mut self.states);
        self.states = states;
        self.running = false;
    }
}

/// `logos-time-key`: a time in whole microseconds.
fn key(time: f64) -> Result<f64> {
    Ok(checked(checked(time * 1_000_000.0)? + 0.5)?.floor())
}

/// `logos-time-owner`: the kind and id of an agent that can schedule.
fn owner(agent: Agent) -> Result<(u8, i64)> {
    match agent {
        Agent::Observer => Ok((0, -1)),
        Agent::Turtle(w) => Ok((1, w.0 as i64)),
        Agent::Patch(p) => Ok((2, i64::from(p.0))),
        Agent::Link(_) => Err(Error::runtime(
            "Only the observer, turtles and patches can schedule events and state interrupts.",
        )),
    }
}

fn anonymous(value: &Value, reporter: bool) -> Option<Arc<Closure>> {
    match value {
        Value::Anonymous(c) if c.lambda.is_reporter() == reporter => Some(c.clone()),
        _ => None,
    }
}

impl Machine<'_> {
    /// Runs a procedure of `logos-time.nls` that is a command.
    pub(crate) fn exec_time(&mut self, op: TimeOp, args: &[Node], env: Env) -> Exec {
        match op {
            TimeOp::ScheduleAt | TimeOp::ScheduleAtPriority => {
                let time = self.arg(args, 0, env)?;
                let (priority, commands) = if op == TimeOp::ScheduleAt {
                    (Value::ZERO, self.arg(args, 1, env)?)
                } else {
                    (self.arg(args, 1, env)?, self.arg(args, 2, env)?)
                };
                self.schedule(op, &time, &priority, &commands, env)?;
            }
            TimeOp::ScheduleIn | TimeOp::ScheduleInPriority => {
                let Value::Number(delay) = self.arg(args, 0, env)? else {
                    return Err(Error::runtime(format!(
                        "{} expects a number for the delay.",
                        op.name()
                    )));
                };
                let time = Value::Number(checked(self.ticks()? + delay)?);
                let (priority, commands) = if op == TimeOp::ScheduleIn {
                    (Value::ZERO, self.arg(args, 1, env)?)
                } else {
                    (self.arg(args, 1, env)?, self.arg(args, 2, env)?)
                };
                self.schedule(op, &time, &priority, &commands, env)?;
            }
            TimeOp::WhenState => {
                let condition = self.arg(args, 0, env)?;
                let commands = self.arg(args, 1, env)?;
                let condition = anonymous(&condition, true).ok_or_else(|| {
                    Error::runtime(
                        "WHEN-STATE expects an anonymous reporter for the condition, such as \
                         [ [] -> energy < 0 ].",
                    )
                })?;
                let commands = anonymous(&commands, false).ok_or_else(|| {
                    Error::runtime(
                        "WHEN-STATE expects an anonymous command, such as [ [] -> die ].",
                    )
                })?;
                owner(env.agent)?;
                let schedule = &mut self.io.schedule;
                schedule.states.push(Interrupt {
                    agent: env.agent,
                    condition,
                    commands,
                });
                schedule.next += 1;
            }
            TimeOp::RunUntil => {
                let time = self.arg(args, 0, env)?;
                self.run_until(&time, env)?;
            }
            TimeOp::RunNextEvent => {
                self.begin(op, env)?;
                self.io.schedule.running = true;
                let fired = self.check_states(env).and_then(|()| {
                    self.drop_dead();
                    if self.io.schedule.events.is_empty() {
                        Ok(())
                    } else {
                        self.fire(env)
                    }
                });
                self.end(fired)?;
            }
            TimeOp::CancelEvents => self.io.schedule.cancel(env.agent),
            TimeOp::ClearEvents => self.io.schedule.clear_events(),
            TimeOp::AnyEvents | TimeOp::NextEventTime => {
                return Err(Error::runtime(format!(
                    "{} is a reporter, not a command",
                    op.name()
                )));
            }
        }
        Ok(Flow::Next)
    }

    /// Runs a procedure of `logos-time.nls` that reports.
    pub(crate) fn eval_time(&mut self, op: TimeOp, _args: &[Node], _env: Env) -> Result<Value> {
        match op {
            TimeOp::AnyEvents => {
                self.drop_dead();
                Ok(Value::Boolean(!self.io.schedule.events.is_empty()))
            }
            TimeOp::NextEventTime => {
                self.drop_dead();
                match self.io.schedule.events.first_key_value() {
                    Some((key, _)) => Ok(Value::Number(checked(key.time / 1_000_000.0)?)),
                    None => Err(Error::runtime("There are no events scheduled.")),
                }
            }
            _ => Err(Error::runtime(format!(
                "{} is a command, not a reporter",
                op.name()
            ))),
        }
    }

    fn ticks(&self) -> Result<f64> {
        self.world.ticks().ok_or_else(ticks_not_started)
    }

    fn tick_advance(&mut self, by: f64) -> Result<()> {
        self.world.tick_advance(by).map_err(|_| ticks_not_started())
    }

    /// `logos-time-add`.
    fn schedule(
        &mut self,
        op: TimeOp,
        time: &Value,
        priority: &Value,
        commands: &Value,
        env: Env,
    ) -> Result<()> {
        let name = op.name();
        let Value::Number(time) = *time else {
            return Err(Error::runtime(format!(
                "{name} expects a number for the time."
            )));
        };
        let Value::Number(priority) = *priority else {
            return Err(Error::runtime(format!(
                "{name} expects a number for the priority."
            )));
        };
        let commands = anonymous(commands, false).ok_or_else(|| {
            Error::runtime(format!(
                "{name} expects an anonymous command, such as [ [] -> fd 1 ]."
            ))
        })?;
        let time = key(time)?;
        if time < key(self.ticks()?)? {
            return Err(Error::runtime(format!(
                "{name} can't schedule an event before the current time."
            )));
        }
        let (kind, id) = owner(env.agent)?;
        let schedule = &mut self.io.schedule;
        let key = EventKey {
            time,
            // Adding 0 turns a priority of -0 into 0, as the file does.
            priority: priority + 0.0,
            kind,
            id,
            number: schedule.next,
        };
        schedule.next += 1;
        schedule.events.insert(
            key,
            Event {
                agent: env.agent,
                commands,
            },
        );
        Ok(())
    }

    /// `run-until`.
    fn run_until(&mut self, time: &Value, env: Env) -> Result<()> {
        let op = TimeOp::RunUntil;
        self.begin(op, env)?;
        let Value::Number(time) = *time else {
            return Err(Error::runtime(format!(
                "{} expects a number for the time.",
                op.name()
            )));
        };
        let limit = key(time)?;
        if limit < key(self.ticks()?)? {
            return Err(Error::runtime(format!(
                "{} can't go back to an earlier time.",
                op.name()
            )));
        }
        self.io.schedule.running = true;
        let ran = self.check_states(env).and_then(|()| {
            self.drop_dead();
            while self
                .io
                .schedule
                .events
                .first_key_value()
                .is_some_and(|(key, _)| key.time <= limit)
            {
                self.fire(env)?;
                self.drop_dead();
            }
            let ticks = self.ticks()?;
            if time > ticks {
                self.tick_advance(checked(time - ticks)?)?;
            }
            Ok(())
        });
        self.end(ran)
    }

    /// `logos-time-begin`, and the observer-only check NetLogo makes when it compiles
    /// (`tick-advance` is observer-only).
    fn begin(&mut self, op: TimeOp, env: Env) -> Result<()> {
        if env.agent != Agent::Observer {
            return Err(eval::context_error(Prim::Time(op), env.agent, "observer"));
        }
        if self.io.schedule.running {
            return Err(Error::runtime(format!(
                "{} can't run inside an event or a state interrupt.",
                op.name()
            )));
        }
        self.ticks()?;
        Ok(())
    }

    /// The end of `run-until` and `run-next-event`: `carefully`'s handler recovers and raises
    /// the error again with its message.
    fn end(&mut self, ran: Result<()>) -> Result<()> {
        match ran {
            Ok(()) => {
                self.io.schedule.running = false;
                Ok(())
            }
            Err(Error::Runtime(message)) => {
                self.io.schedule.recover();
                Err(Error::Runtime(message))
            }
            Err(other) => Err(other),
        }
    }

    /// `logos-time-drop-dead`: drops the events at the front whose turtle has died.
    fn drop_dead(&mut self) {
        while let Some(entry) = self.io.schedule.events.first_entry() {
            if self.world.agent_alive(entry.get().agent) {
                break;
            }
            entry.remove();
        }
    }

    /// `logos-time-fire`: the first event, which the caller has checked is there.
    fn fire(&mut self, env: Env) -> Result<()> {
        let Some((key, event)) = self.io.schedule.events.pop_first() else {
            return Ok(());
        };
        let time = checked(key.time / 1_000_000.0)?;
        let ticks = self.ticks()?;
        if time > ticks {
            self.tick_advance(checked(time - ticks)?)?;
        }
        self.run_for(event.agent, &event.commands, env)?;
        self.check_states(env)
    }

    /// `logos-time-run`: the observer's commands run with `run`, an agent's with `ask` and
    /// `run`. In NetLogo 7.0.4 a `stop` in an anonymous command an agent runs this way is an
    /// error with these words (`tests/time.rs`); the observer's ends its commands.
    fn run_for(&mut self, agent: Agent, commands: &Closure, env: Env) -> Result<()> {
        let flow = match agent {
            Agent::Observer => match self.aside(|m| m.run_closure(commands, &[], env)) {
                Err(Error::Died) => return Err(Error::runtime("only turtles and links can die")),
                // `stop` ends the procedure around the commands, which for the file's code is
                // the one that runs them: the event, and the queue goes on.
                Err(Error::StopProcedure) => Flow::Next,
                flow => flow?,
            },
            _ => {
                if !self.world.agent_alive(agent) {
                    return Err(eval::dead("turtle"));
                }
                let inner = Env {
                    agent,
                    myself: Some(env.agent),
                    frames: env.frames,
                };
                match self.run_closure(commands, &[], inner) {
                    Err(Error::Died) => Flow::Next,
                    Ok(Flow::Stop) | Err(Error::StopProcedure) => {
                        let kind = if matches!(agent, Agent::Patch(_)) {
                            "patch"
                        } else {
                            "turtle"
                        };
                        return Err(Error::runtime(format!(
                            "this code can't be run by a {kind}, only by the observer"
                        )));
                    }
                    flow => flow?,
                }
            }
        };
        match flow {
            Flow::Report(_) => Err(eval::report_outside()),
            _ => Ok(()),
        }
    }

    /// `logos-time-check-states`: each interrupt made before the check, in order; one whose
    /// agent has died is dropped, and one whose condition holds is removed, then runs.
    fn check_states(&mut self, env: Env) -> Result<()> {
        let schedule = &mut self.io.schedule;
        schedule.pass = take(&mut schedule.states).into();
        schedule.kept.clear();
        while let Some(state) = self.io.schedule.pass.pop_front() {
            if !self.world.agent_alive(state.agent) {
                continue;
            }
            if self.holds(&state, env)? {
                self.run_for(state.agent, &state.commands, env)?;
            } else {
                self.io.schedule.kept.push(state);
            }
        }
        let schedule = &mut self.io.schedule;
        let mut states = take(&mut schedule.kept);
        states.append(&mut schedule.states);
        schedule.states = states;
        Ok(())
    }

    /// `logos-time-holds?`: the condition, as the observer with `runresult` or as the agent
    /// with `of`.
    fn holds(&mut self, state: &Interrupt, env: Env) -> Result<bool> {
        let inner = match state.agent {
            Agent::Observer => env,
            agent => Env {
                agent,
                myself: Some(env.agent),
                frames: env.frames,
            },
        };
        match self.report_closure(&state.condition, &[], inner)? {
            Value::Boolean(holds) => Ok(holds),
            _ => Err(Error::runtime(
                "WHEN-STATE's condition must report true or false.",
            )),
        }
    }
}
