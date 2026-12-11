//! The `time` extension NetLogo bundles: its LogoTimes
//! ([`super::logotime`]) and its discrete event schedule. What each primitive does is the
//! extension's documentation in NetLogo's manual; the order events run in, how the tick counter
//! follows them, how times become ticks and the messages are from research into the
//! extension's source, and `crates/logos-native-bridge/tests/time_ext.rs` and
//! `tests/logotime.rs` compare them with NetLogo 7.0.4.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::code::Node;
use crate::eval::{Env, Error, Exec, Flow, Machine, Result};
use crate::random;
use crate::value::{Agent, AgentKind, AgentSet, Closure, Value};

use super::Prim;
use super::agents::fixed_set;
use super::data::ExtValue;
use super::lists::agent_value;
use super::logotime::{self, LogoTime, Unit};
use crate::dump::{dump, java_double};

/// A primitive of the extension that the engine has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeExtOp {
    Create,
    CreateWithFormat,
    Show,
    Get,
    Plus,
    IsBefore,
    IsAfter,
    IsEqual,
    IsBetween,
    DifferenceBetween,
    AnchorToTicks,
    Copy,
    AnchorSchedule,
    ScheduleEvent,
    ScheduleEventShuffled,
    ScheduleRepeatingEvent,
    ScheduleRepeatingEventShuffled,
    ScheduleRepeatingEventWithPeriod,
    ScheduleRepeatingEventShuffledWithPeriod,
    ClearSchedule,
    Go,
    GoUntil,
    SizeOfSchedule,
    ShowSchedule,
}

const NAMES: &[(&str, TimeExtOp)] = &[
    ("time:create", TimeExtOp::Create),
    ("time:create-with-format", TimeExtOp::CreateWithFormat),
    ("time:show", TimeExtOp::Show),
    ("time:get", TimeExtOp::Get),
    ("time:plus", TimeExtOp::Plus),
    ("time:is-before?", TimeExtOp::IsBefore),
    ("time:is-after?", TimeExtOp::IsAfter),
    ("time:is-equal?", TimeExtOp::IsEqual),
    ("time:is-between?", TimeExtOp::IsBetween),
    ("time:difference-between", TimeExtOp::DifferenceBetween),
    ("time:anchor-to-ticks", TimeExtOp::AnchorToTicks),
    ("time:copy", TimeExtOp::Copy),
    ("time:anchor-schedule", TimeExtOp::AnchorSchedule),
    ("time:schedule-event", TimeExtOp::ScheduleEvent),
    (
        "time:schedule-event-shuffled",
        TimeExtOp::ScheduleEventShuffled,
    ),
    (
        "time:schedule-repeating-event",
        TimeExtOp::ScheduleRepeatingEvent,
    ),
    (
        "time:schedule-repeating-event-shuffled",
        TimeExtOp::ScheduleRepeatingEventShuffled,
    ),
    (
        "time:schedule-repeating-event-with-period",
        TimeExtOp::ScheduleRepeatingEventWithPeriod,
    ),
    (
        "time:schedule-repeating-event-shuffled-with-period",
        TimeExtOp::ScheduleRepeatingEventShuffledWithPeriod,
    ),
    ("time:clear-schedule", TimeExtOp::ClearSchedule),
    ("time:go", TimeExtOp::Go),
    ("time:go-until", TimeExtOp::GoUntil),
    ("time:size-of-schedule", TimeExtOp::SizeOfSchedule),
    ("time:show-schedule", TimeExtOp::ShowSchedule),
];

impl TimeExtOp {
    pub fn from_name(name: &str) -> Option<TimeExtOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    /// The name, upper case as NetLogo writes it in messages.
    pub fn name(self) -> String {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| n.to_ascii_uppercase())
            .unwrap_or_default()
    }

    /// The name the extension's messages give a scheduling primitive (recorded).
    fn inner_name(self) -> &'static str {
        match self {
            TimeExtOp::ScheduleEventShuffled => "add-shuffled",
            TimeExtOp::ScheduleRepeatingEvent | TimeExtOp::ScheduleRepeatingEventWithPeriod => {
                "repeat"
            }
            TimeExtOp::ScheduleRepeatingEventShuffled
            | TimeExtOp::ScheduleRepeatingEventShuffledWithPeriod => "repeat-shuffled",
            _ => "add",
        }
    }
}

/// The tick counter as the extension sees it: -1 before `reset-ticks` (recorded), so events
/// can be scheduled and run then, and running one starts the counter.
fn ticks_now(world: &crate::world::World) -> f64 {
    world.ticks().unwrap_or(-1.0)
}

fn kind_of(a: Agent) -> AgentKind {
    match a {
        Agent::Patch(_) => AgentKind::Patches,
        Agent::Link(_) => AgentKind::Links,
        _ => AgentKind::Turtles,
    }
}

/// An error of the extension, which NetLogo shows with this prefix.
fn failed(message: impl Into<String>) -> Error {
    Error::runtime(format!("Extension exception: {}", message.into()))
}

/// A pattern or a field Java refuses: NetLogo ends the run with the exception's class and text,
/// which `carefully` does not catch ([`Error::java`]).
fn java_failed(message: String) -> Error {
    let class = if message.starts_with("Cannot print as output")
        || message.starts_with("Unable to extract ZoneId")
    {
        "java.time.DateTimeException"
    } else if message.starts_with("Unsupported field") {
        "java.time.temporal.UnsupportedTemporalTypeException"
    } else {
        "java.lang.IllegalArgumentException"
    };
    Error::java(class, &message)
}

fn time_value(t: LogoTime) -> Value {
    Value::Ext(Arc::new(ExtValue::Time(t)))
}

/// Who runs an event's commands.
#[derive(Debug, Clone)]
enum Runner {
    Observer,
    /// An agentset as it is when the event runs (a single agent is a set of one).
    Agents(AgentSet),
}

/// How a repeating event comes again: a number of ticks after it ran, or a number of months
/// or years of the anchored schedule's time.
#[derive(Debug, Clone, Copy)]
enum Every {
    Ticks(f64),
    Period(f64, Unit),
}

/// An event of the schedule.
#[derive(Debug, Clone)]
struct Event {
    runner: Runner,
    task: Arc<Closure>,
    shuffled: bool,
    every: Option<Every>,
}

/// The extension's schedule: its events by tick, then by the order they were made in, which
/// `clear-all` and `time:clear-schedule` don't start again (research); and the time it
/// is anchored to, with the time a tick stands for (`time:anchor-schedule`).
#[derive(Debug, Clone, Default)]
pub struct EventSchedule {
    events: BTreeMap<(Tick, u64), Event>,
    made: u64,
    anchor: Option<(LogoTime, f64, Unit)>,
}

impl EventSchedule {
    /// `clear-all` and `time:clear-schedule`: the events go.
    pub fn clear(&mut self) {
        self.events.clear();
    }

    fn add(&mut self, tick: f64, event: Event) {
        self.made += 1;
        self.events.insert((Tick(tick), self.made), event);
    }
}

/// A tick number ordered as Java orders doubles.
#[derive(Debug, Clone, Copy)]
struct Tick(f64);

impl PartialEq for Tick {
    fn eq(&self, other: &Tick) -> bool {
        self.0.total_cmp(&other.0).is_eq()
    }
}

impl Eq for Tick {}

impl PartialOrd for Tick {
    fn partial_cmp(&self, other: &Tick) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Tick {
    fn cmp(&self, other: &Tick) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl Machine<'_> {
    /// A LogoTime argument, at the tick counter's value when it follows it; text is read as
    /// `time:create` reads it (recorded).
    fn time_arg(&mut self, args: &[Node], i: usize, env: Env) -> Result<LogoTime> {
        let v = self.arg(args, i, env)?;
        match &v {
            Value::Ext(e) => {
                if let ExtValue::Time(t) = &**e {
                    return Ok(t.at_ticks(ticks_now(self.world)));
                }
            }
            Value::String(s) => return logotime::parse(s).map_err(failed),
            _ => {}
        }
        let shown = match &v {
            Value::Number(n) => crate::dump::java_double(*n),
            other => crate::dump::dump(self.world, other, false),
        };
        Err(failed(format!(
            "time was expecting a LogoTime object as argument {}, found this instead: {shown}",
            i + 1
        )))
    }

    fn unit_arg(&mut self, prim: Prim, args: &[Node], i: usize, env: Env) -> Result<Unit> {
        let text = self.string_arg(prim, args, i, env)?;
        Unit::parse(&text).map_err(failed)
    }

    /// The tick a time of the anchored schedule is at: the time since the anchor in the
    /// anchor's unit, over the length of a tick (research).
    fn tick_of(&self, t: &LogoTime) -> Result<f64> {
        let (anchor, amount, unit) = self.io.events.anchor.as_ref().ok_or_else(|| {
            failed(
                "A LogoEvent can only be scheduled to occur at a LogoTime\r\n            if the \
                 discrete event schedule has been anchored to a LogoTime, see \
                 time:anchor-schedule",
            )
        })?;
        if anchor.kind != t.kind {
            return Err(failed(format!(
                "Cannot schedule event to occur at a LogoTime of type {} because the schedule is \
                 anchored to a LogoTime of type {}.  Types must be consistent.",
                t.kind.name(),
                anchor.kind.name()
            )));
        }
        Ok(anchor.difference(t, *unit).map_err(failed)? / amount)
    }

    /// The anchored schedule's time with the tick counter at `ticks`.
    fn schedule_time(&self, ticks: f64) -> Option<LogoTime> {
        let (anchor, amount, unit) = self.io.events.anchor.as_ref()?;
        anchor.plus(ticks * amount, *unit).ok()
    }

    /// The tick an event is for: a number, or a LogoTime of the anchored schedule, not before
    /// the present tick. The message has the line break and indentation of the extension's
    /// (recorded).
    fn event_tick(&mut self, op: TimeExtOp, args: &[Node], i: usize, env: Env) -> Result<f64> {
        let tick = match self.arg(args, i, env)? {
            Value::Number(n) => n,
            Value::Ext(e) if matches!(&*e, ExtValue::Time(_)) => {
                let ExtValue::Time(t) = &*e else {
                    unreachable!("a LogoTime")
                };
                self.tick_of(&t.at_ticks(ticks_now(self.world)))?
            }
            _ => {
                return Err(failed(format!(
                    "time: {} expecting a number or logotime as the third argument",
                    op.inner_name()
                )));
            }
        };
        let now = ticks_now(self.world);
        if tick < now {
            return Err(failed(format!(
                "Attempted to schedule an event for tick {} which is\r\n        before the present \
                 'moment' of {}",
                crate::dump::java_double(tick),
                crate::dump::java_double(now)
            )));
        }
        Ok(tick)
    }

    fn event_runner(&mut self, op: TimeExtOp, args: &[Node], env: Env) -> Result<Runner> {
        Ok(match self.arg(args, 0, env)? {
            Value::AgentSet(set) => Runner::Agents(set),
            Value::String(s) if s.eq_ignore_ascii_case("observer") => Runner::Observer,
            v => match v.agent() {
                Some(a) => Runner::Agents(fixed_set(kind_of(a), vec![a])),
                None => {
                    return Err(failed(format!(
                        "time: {} expected an agent, agentset, or the string 'observer' as the first argument",
                        op.inner_name()
                    )));
                }
            },
        })
    }

    /// How a repeating event with a period comes again: months and years stay a period;
    /// other units become the ticks they span from the anchored schedule's time at tick 0.
    fn period_every(&self, amount: f64, unit: Unit) -> Result<Every> {
        let Some((anchor, tick_amount, tick_unit)) = self.io.events.anchor.as_ref() else {
            return Err(failed(
                "A LogoEvent can only be scheduled to repeat using a period type if the discrete\r\n\
                 \x20             event schedule has been anchored to a LogoTime, see \
                 time:anchor-schedule",
            ));
        };
        if matches!(unit, Unit::Month | Unit::Year) {
            return Ok(Every::Period(amount, unit));
        }
        let later = anchor.plus(amount, unit).map_err(failed)?;
        let ticks = anchor.difference(&later, *tick_unit).map_err(failed)? / tick_amount;
        Ok(Every::Ticks(ticks))
    }

    pub(crate) fn exec_time_ext(&mut self, op: TimeExtOp, args: &[Node], env: Env) -> Exec {
        use TimeExtOp::*;
        let prim = Prim::TimeExt(op);
        match op {
            ScheduleEvent
            | ScheduleEventShuffled
            | ScheduleRepeatingEvent
            | ScheduleRepeatingEventShuffled
            | ScheduleRepeatingEventWithPeriod
            | ScheduleRepeatingEventShuffledWithPeriod => {
                let runner = self.event_runner(op, args, env)?;
                let task = self.closure_arg(prim, args, 1, env)?;
                let tick = self.event_tick(op, args, 2, env)?;
                let every = match op {
                    ScheduleRepeatingEvent | ScheduleRepeatingEventShuffled => {
                        let n = self.number_arg(prim, args, 3, env)?;
                        if n <= 0.0 {
                            return Err(failed(
                                "time repeat the repeat interval must be a positive number",
                            ));
                        }
                        Some(Every::Ticks(n))
                    }
                    ScheduleRepeatingEventWithPeriod | ScheduleRepeatingEventShuffledWithPeriod => {
                        let n = self.number_arg(prim, args, 3, env)?;
                        let unit = self.unit_arg(prim, args, 4, env)?;
                        Some(self.period_every(n, unit)?)
                    }
                    _ => None,
                };
                let shuffled = matches!(
                    op,
                    ScheduleEventShuffled
                        | ScheduleRepeatingEventShuffled
                        | ScheduleRepeatingEventShuffledWithPeriod
                );
                self.io.events.add(
                    tick,
                    Event {
                        runner,
                        task,
                        shuffled,
                        every,
                    },
                );
            }
            AnchorSchedule => {
                let t = self.time_arg(args, 0, env)?;
                let amount = self.number_arg(prim, args, 1, env)?;
                let unit = self.unit_arg(prim, args, 2, env)?;
                self.io.events.anchor = Some((
                    LogoTime {
                        anchor: None,
                        pattern: None,
                        ..t
                    },
                    amount,
                    unit,
                ));
            }
            ClearSchedule => self.io.events.clear(),
            Go => self.run_events(None, env)?,
            GoUntil => {
                let until = match self.arg(args, 0, env)? {
                    Value::Number(n) => n,
                    Value::Ext(e) if self.io.events.anchor.is_some() => match &*e {
                        ExtValue::Time(t) => self.tick_of(&t.at_ticks(ticks_now(self.world)))?,
                        _ => return Err(self.type_error(prim, "a number", &Value::Ext(e.clone()))),
                    },
                    _ => {
                        return Err(failed(
                            "time:go-until can only accept a LogoTime as a stopping time if the \
                             schedule is anchored\r\n         using time:anchor-schedule",
                        ));
                    }
                };
                self.run_events(Some(until), env)?;
            }
            _ => {
                return Err(Error::runtime(format!(
                    "{} is a reporter, not a command",
                    op.name()
                )));
            }
        }
        Ok(Flow::Next)
    }

    pub(crate) fn eval_time_ext(
        &mut self,
        op: TimeExtOp,
        args: &[Node],
        env: Env,
    ) -> Result<Value> {
        use TimeExtOp::*;
        let prim = Prim::TimeExt(op);
        Ok(match op {
            SizeOfSchedule => Value::Number(self.io.events.events.len() as f64),
            // Each event's tick, its agents (none for the observer's) and its commands, as
            // NetLogo 7.0.4 shows them: " [ 1.5: turtle 1(anonymous command: [ -> fd 1 ])
            // 2.0: (anonymous command: [ -> go ]) ]" (`tests/time_ext.rs` in the native
            // bridge).
            ShowSchedule => {
                let mut text = String::from(" [");
                for ((tick, _), event) in &self.io.events.events {
                    let agents: Vec<String> = match &event.runner {
                        Runner::Observer => Vec::new(),
                        Runner::Agents(set) => self
                            .world
                            .members(set)
                            .into_iter()
                            .map(|a| {
                                let shown = dump(self.world, &agent_value(a), false);
                                shown.trim_matches(|c| c == '(' || c == ')').to_owned()
                            })
                            .collect(),
                    };
                    let task = dump(self.world, &Value::Anonymous(event.task.clone()), false);
                    text.push_str(&format!(
                        " {}: {}{task}",
                        java_double(tick.0),
                        agents.join(";")
                    ));
                }
                text.push_str(" ]");
                Value::string(&text)
            }
            Create => {
                let text = self.string_arg(prim, args, 0, env)?;
                time_value(logotime::parse(&text).map_err(failed)?)
            }
            CreateWithFormat => {
                let text = self.string_arg(prim, args, 0, env)?;
                let pattern = self.string_arg(prim, args, 1, env)?;
                time_value(logotime::parse_with(&text, &pattern).map_err(failed)?)
            }
            Show => {
                let t = self.time_arg(args, 0, env)?;
                let pattern = self.string_arg(prim, args, 1, env)?;
                Value::string(&logotime::format(t.at, &pattern).map_err(java_failed)?)
            }
            Get => {
                let unit = self.unit_arg(prim, args, 0, env)?;
                let t = self.time_arg(args, 1, env)?;
                Value::Number(t.get(unit))
            }
            Plus => {
                let t = self.time_arg(args, 0, env)?;
                let amount = self.number_arg(prim, args, 1, env)?;
                let unit = self.unit_arg(prim, args, 2, env)?;
                time_value(t.plus(amount, unit).map_err(failed)?)
            }
            IsBefore | IsAfter | IsEqual => {
                let a = self.time_arg(args, 0, env)?;
                let b = self.time_arg(args, 1, env)?;
                let order = a.compare(&b).map_err(failed)?;
                Value::Boolean(match op {
                    IsBefore => order == Ordering::Less,
                    IsAfter => order == Ordering::Greater,
                    _ => order == Ordering::Equal,
                })
            }
            IsBetween => {
                // Between the other two in either order, them included (recorded).
                let t = self.time_arg(args, 0, env)?;
                let a = self.time_arg(args, 1, env)?;
                let b = self.time_arg(args, 2, env)?;
                if t.kind != a.kind || a.kind != b.kind {
                    return Err(failed(format!(
                        "time comparisons only work if the LogoTime's are the same variety, but you called with a {}, a {}, and a {}",
                        t.kind.name(),
                        a.kind.name(),
                        b.kind.name()
                    )));
                }
                let (lo, hi) = if a.compare(&b).map_err(failed)? == Ordering::Greater {
                    (b, a)
                } else {
                    (a, b)
                };
                Value::Boolean(
                    t.compare(&lo).map_err(failed)? != Ordering::Less
                        && t.compare(&hi).map_err(failed)? != Ordering::Greater,
                )
            }
            DifferenceBetween => {
                let a = self.time_arg(args, 0, env)?;
                let b = self.time_arg(args, 1, env)?;
                let unit = self.unit_arg(prim, args, 2, env)?;
                Value::Number(a.difference(&b, unit).map_err(failed)?)
            }
            AnchorToTicks => {
                let t = self.time_arg(args, 0, env)?;
                let amount = self.number_arg(prim, args, 1, env)?;
                let unit = self.unit_arg(prim, args, 2, env)?;
                if unit == Unit::DayOfWeek {
                    return Err(failed("DayOfWeek type is not a supported tick type"));
                }
                time_value(LogoTime {
                    anchor: Some((amount, unit)),
                    ..t
                })
            }
            Copy => time_value(self.time_arg(args, 0, env)?),
            _ => {
                return Err(Error::runtime(format!(
                    "{} is a command, not a reporter",
                    op.name()
                )));
            }
        })
    }

    /// Runs the events up to `until` (all of them without it), each at its tick: the tick
    /// counter goes forward to the event's tick first. Afterwards the counter goes to `until`
    /// if that is later (research).
    fn run_events(&mut self, until: Option<f64>, env: Env) -> Result<()> {
        while let Some((&(Tick(tick), id), _)) = self.io.events.events.first_key_value() {
            if until.is_some_and(|u| tick > u) {
                break;
            }
            let event = self
                .io
                .events
                .events
                .remove(&(Tick(tick), id))
                .expect("the first event");
            let now = ticks_now(self.world);
            self.world.set_ticks(now + (tick - now));
            self.run_event(&event, env)?;
            let next = match event.every {
                Some(Every::Ticks(every)) => Some(tick + every),
                // The months or years from the schedule's time now, in ticks (research).
                Some(Every::Period(amount, unit)) => {
                    let now = ticks_now(self.world);
                    let (_, tick_amount, tick_unit) =
                        self.io.events.anchor.clone().expect("an anchored schedule");
                    let from = self.schedule_time(now).ok_or_else(|| failed("no time"))?;
                    let to = from.plus(amount, unit).map_err(failed)?;
                    Some(tick + from.difference(&to, tick_unit).map_err(failed)? / tick_amount)
                }
                None => None,
            };
            if let Some(next) = next {
                // The same event again, keeping its place among events of one tick.
                self.io.events.events.insert((Tick(next), id), event);
            }
        }
        if let Some(u) = until {
            let now = ticks_now(self.world);
            if u > now {
                self.world.set_ticks(now + (u - now));
            }
        }
        Ok(())
    }

    /// An event's commands: run by the observer, or by each agent of its set in the set's
    /// order (shuffled, as `ask` shuffles, for the shuffled kinds). An agent that has died
    /// ends the event (research).
    fn run_event(&mut self, event: &Event, env: Env) -> Result<()> {
        let observer = Env {
            agent: Agent::Observer,
            myself: None,
            frames: env.frames,
        };
        match &event.runner {
            Runner::Observer => {
                self.run_closure(&event.task, &[], observer)?;
            }
            Runner::Agents(set) => {
                let members = self.world.members(set);
                let members = if event.shuffled {
                    random::shuffled(self.world.rng(), members)
                } else {
                    members
                };
                for a in members {
                    if !self.world.agent_alive(a) {
                        break;
                    }
                    let as_agent = Env {
                        agent: a,
                        myself: None,
                        frames: env.frames,
                    };
                    match self.run_closure(&event.task, &[], as_agent) {
                        Ok(_) | Err(Error::Died) => {}
                        Err(e) => return Err(e),
                    }
                }
            }
        }
        Ok(())
    }
}
