//! The `profiler` extension's primitives: the calls of the model's own
//! procedures, counted and timed while the profiler runs, as NetLogo's profiler counts and
//! times them. What each primitive does is the extension's documentation and the answers
//! NetLogo 7.0.4 gives (`crates/logos-native-bridge/tests/profiler.rs`); how the tracer keeps
//! its times, and the order `profiler:data` gives, are from research into its source (no
//! code taken).
//!
//! The tracer is there from the start when the model uses the extension, as NetLogo installs
//! it when the extension loads, and keeps the procedures that are running whether it runs or
//! not, so a procedure's time ends as it would in NetLogo. Calls are those of the model's own
//! procedures; the code a command runs and the strings `run` runs aren't procedures of its own.

use crate::platform::Instant;
use std::collections::HashMap;
use std::fmt::Write as _;

use crate::code::Node;
use crate::eval::{Env, Exec, Flow, Machine, Result};
use crate::value::Value;

use super::Prim;

/// A `profiler:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfilerOp {
    Start,
    Stop,
    Reset,
    Report,
    Data,
    Calls,
    ExclusiveTime,
    InclusiveTime,
}

const NAMES: &[(&str, ProfilerOp)] = &[
    ("profiler:start", ProfilerOp::Start),
    ("profiler:stop", ProfilerOp::Stop),
    ("profiler:reset", ProfilerOp::Reset),
    ("profiler:report", ProfilerOp::Report),
    ("profiler:data", ProfilerOp::Data),
    ("profiler:calls", ProfilerOp::Calls),
    ("profiler:exclusive-time", ProfilerOp::ExclusiveTime),
    ("profiler:inclusive-time", ProfilerOp::InclusiveTime),
];

impl ProfilerOp {
    /// The `profiler:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<ProfilerOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| *n)
            .expect("every op has a name")
    }
}

/// What the tracer keeps of a procedure, in nanoseconds.
#[derive(Debug, Clone)]
struct Record {
    /// Upper case; empty for the top level.
    name: String,
    /// How many of its calls are running.
    running: u32,
    inclusive: u64,
    exclusive: u64,
    /// When the first of its running calls began.
    invoked: Instant,
    calls: u64,
}

impl Record {
    fn new(name: &str, now: Instant) -> Record {
        Record {
            name: name.to_owned(),
            running: 0,
            inclusive: 0,
            exclusive: 0,
            invoked: now,
            calls: 0,
        }
    }
}

/// Nanoseconds from one time to a later one.
fn nanos(from: Instant, to: Instant) -> u64 {
    to.saturating_duration_since(from).as_nanos() as u64
}

/// The profiler's tracer: the records, the one whose time runs, and the procedures running.
#[derive(Debug)]
pub(crate) struct Tracer {
    enabled: bool,
    /// The top level first, then each procedure in the order of its first call.
    records: Vec<Record>,
    /// Each procedure's record, by its place in the program.
    by_procedure: HashMap<usize, usize>,
    /// The record whose exclusive time runs.
    current: usize,
    /// When its exclusive time last began to run.
    resumed: Instant,
    /// The procedures running, innermost last, recorded or not.
    frames: Vec<usize>,
}

impl Default for Tracer {
    fn default() -> Tracer {
        let now = Instant::now();
        Tracer {
            enabled: false,
            records: vec![Record::new("", now)],
            by_procedure: HashMap::new(),
            current: 0,
            resumed: now,
            frames: Vec::new(),
        }
    }
}

impl Tracer {
    /// A procedure's call begins.
    pub(crate) fn open(&mut self, procedure: usize, name: &str) {
        self.frames.push(procedure);
        if !self.enabled {
            return;
        }
        let now = Instant::now();
        let r = match self.by_procedure.get(&procedure) {
            Some(&r) => r,
            None => {
                self.records.push(Record::new(name, now));
                self.by_procedure.insert(procedure, self.records.len() - 1);
                self.records.len() - 1
            }
        };
        if self.records[r].running == 0 {
            self.records[r].invoked = now;
        }
        self.records[r].running += 1;
        let current = self.current;
        self.records[current].exclusive += nanos(self.resumed, now);
        self.records[r].calls += 1;
        self.current = r;
        self.resumed = now;
    }

    /// A procedure's call ends.
    pub(crate) fn close(&mut self, procedure: usize) {
        self.frames.pop();
        if self.enabled {
            self.end(procedure, self.frames.len());
        }
    }

    /// Ends a call of the procedure whose caller is the frame below `depth`: its time stops,
    /// and the caller's runs again if it is recorded (a call made before the profiler started
    /// isn't, and then the top level's does).
    fn end(&mut self, procedure: usize, depth: usize) {
        let Some(&r) = self.by_procedure.get(&procedure) else {
            return;
        };
        let now = Instant::now();
        let record = &mut self.records[r];
        record.running = record.running.saturating_sub(1);
        if record.running == 0 {
            record.inclusive += nanos(record.invoked, now);
        }
        let current = self.current;
        self.records[current].exclusive += nanos(self.resumed, now);
        self.current = depth
            .checked_sub(1)
            .and_then(|caller| self.by_procedure.get(&self.frames[caller]))
            .copied()
            .filter(|&c| self.records[c].running > 0)
            .unwrap_or(0);
        self.resumed = now;
    }

    /// `profiler:start`: the top level's time runs from now.
    fn enable(&mut self) {
        let now = Instant::now();
        self.current = 0;
        self.resumed = now;
        self.records[0].invoked = now;
        self.enabled = true;
    }

    /// `profiler:stop`: the calls running end for the tracer, which can't follow them after.
    fn disable(&mut self) {
        if !self.enabled {
            return;
        }
        let mut depth = self.frames.len();
        while self.current != 0 && depth > 0 {
            depth -= 1;
            self.end(self.frames[depth], depth);
        }
        let now = Instant::now();
        self.current = 0;
        let top = &mut self.records[0];
        top.exclusive += nanos(self.resumed, now);
        top.inclusive += nanos(top.invoked, now);
        self.enabled = false;
    }

    /// `profiler:reset`: no records, and the profiler stopped.
    fn reset(&mut self) {
        let frames = std::mem::take(&mut self.frames);
        *self = Tracer {
            frames,
            ..Tracer::default()
        };
    }

    /// The record of a procedure by name, in any case.
    fn find(&self, name: &str) -> Option<&Record> {
        let name = name.to_uppercase();
        // The last record of the name, as NetLogo's map of names keeps the last.
        self.records[1..].iter().rev().find(|r| r.name == name)
    }

    /// The procedures' records in the order Java's `HashMap` of their names gives them, as
    /// NetLogo's `profiler:data` lists them (research into `java.util.HashMap`): by
    /// bucket of the table the map has grown to, then in the order they went in.
    fn data_order(&self) -> Vec<&Record> {
        let recorded = &self.records[1..];
        let mut capacity = 16;
        while recorded.len() > capacity * 3 / 4 {
            capacity *= 2;
        }
        let bucket = |name: &str| {
            let h = name
                .encode_utf16()
                .fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(u32::from(c)));
            ((h ^ (h >> 16)) as usize) & (capacity - 1)
        };
        let mut order: Vec<usize> = (0..recorded.len()).collect();
        order.sort_by_key(|&i| (bucket(&recorded[i].name), i));
        order.into_iter().map(|i| &recorded[i]).collect()
    }

    /// `profiler:report`: NetLogo's dump of the records, sorted by exclusive time, by
    /// inclusive time and by calls, each of the three sorts starting from the one before. Its
    /// lines end as Java ends a printed line on this system, its rows with `\n`.
    fn report(&self) -> String {
        let nl = if cfg!(windows) { "\r\n" } else { "\n" };
        let mut rows: Vec<&Record> = self.records[1..].iter().collect();
        let mut out = String::new();
        let section = |out: &mut String, rows: &[&Record]| {
            for r in rows {
                let ms = |n: u64| n as f64 / 1e6;
                let _ = writeln!(
                    out,
                    "{:<30}{:>10} {:>10.3} {:>10.3} {:>10.3}",
                    r.name,
                    r.calls,
                    ms(r.inclusive),
                    ms(r.exclusive),
                    ms(r.exclusive) / r.calls as f64
                );
            }
        };
        out.push_str(&format!(
            "BEGIN PROFILING DUMP{nl}Sorted by Exclusive Time{nl}"
        ));
        let _ = writeln!(
            out,
            "{:<30}{:>10} {:>10} {:>10} {:>10}",
            "Name", "Calls", "Incl T(ms)", "Excl T(ms)", "Excl/calls"
        );
        rows.sort_by_key(|r| std::cmp::Reverse(r.exclusive));
        section(&mut out, &rows);
        out.push_str(&format!("{nl}Sorted by Inclusive Time{nl}"));
        rows.sort_by_key(|r| std::cmp::Reverse(r.inclusive));
        section(&mut out, &rows);
        out.push_str(&format!("{nl}Sorted by Number of Calls{nl}"));
        rows.sort_by_key(|r| std::cmp::Reverse(r.calls));
        section(&mut out, &rows);
        out.push_str(&format!("END PROFILING DUMP{nl}"));
        out
    }
}

impl Machine<'_> {
    pub(super) fn exec_profiler(&mut self, op: ProfilerOp, _args: &[Node], _env: Env) -> Exec {
        // The tracer is told of every call: from here on none is made by machine code alone.
        #[cfg(feature = "jit")]
        {
            self.direct = 0;
        }
        let tracer = self.io.profiler.get_or_insert_with(Default::default);
        match op {
            ProfilerOp::Start => tracer.enable(),
            ProfilerOp::Stop => tracer.disable(),
            ProfilerOp::Reset => tracer.reset(),
            _ => unreachable!("{op:?} is a reporter"),
        }
        Ok(Flow::Next)
    }

    pub(super) fn eval_profiler(
        &mut self,
        op: ProfilerOp,
        args: &[Node],
        env: Env,
    ) -> Result<Value> {
        let prim = Prim::Profiler(op);
        let name = match op {
            ProfilerOp::Calls | ProfilerOp::ExclusiveTime | ProfilerOp::InclusiveTime => {
                Some(self.string_arg(prim, args, 0, env)?)
            }
            _ => None,
        };
        #[cfg(feature = "jit")]
        {
            self.direct = 0;
        }
        let tracer = self.io.profiler.get_or_insert_with(Default::default);
        let ms = |n: u64| Value::Number(n as f64 / 1e6);
        let record = name.as_deref().and_then(|n| tracer.find(n));
        Ok(match op {
            ProfilerOp::Calls => Value::Number(record.map_or(0.0, |r| r.calls as f64)),
            ProfilerOp::InclusiveTime => ms(record.map_or(0, |r| r.inclusive)),
            ProfilerOp::ExclusiveTime => ms(record.map_or(0, |r| r.exclusive)),
            ProfilerOp::Report => Value::string(&tracer.report()),
            ProfilerOp::Data => {
                let mut rows = vec![Value::list(
                    ["procedure", "calls", "inclusive_time", "exclusive_time"]
                        .into_iter()
                        .map(Value::string)
                        .collect(),
                )];
                rows.extend(tracer.data_order().into_iter().map(|r| {
                    Value::list(vec![
                        Value::string(&r.name),
                        Value::Number(r.calls as f64),
                        ms(r.inclusive),
                        ms(r.exclusive),
                    ])
                }));
                Value::list(rows)
            }
            _ => unreachable!("{op:?} is a command"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_calls_and_lists_them_as_java_orders_them() {
        let mut t = Tracer::default();
        t.open(0, "BEFORE");
        t.close(0);
        t.enable();
        for (i, name) in ["SETUP", "GO", "STEP", "HELPER", "DOUBLE"]
            .into_iter()
            .enumerate()
        {
            t.open(i, name);
            t.close(i);
        }
        t.open(2, "STEP");
        t.open(3, "HELPER");
        t.close(3);
        t.close(2);
        t.disable();
        let names: Vec<&str> = t.data_order().iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["HELPER", "GO", "STEP", "DOUBLE", "SETUP"]);
        assert_eq!(t.find("step").map(|r| r.calls), Some(2));
        assert!(t.find("before").is_none());
        // Started inside a call: the call isn't counted, and its end leaves the top level's
        // time running.
        t.reset();
        t.open(7, "OUTER");
        t.enable();
        t.open(2, "STEP");
        t.close(2);
        t.close(7);
        t.disable();
        assert!(t.find("OUTER").is_none());
        assert_eq!(t.current, 0);
        assert!(t.frames.is_empty());
    }
}
