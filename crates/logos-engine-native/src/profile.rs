//! Where a model's time goes, with the `profile` feature: calls and time
//! for each primitive and each procedure, on the thread that runs the code. Each place in the
//! code a primitive runs from is counted on its own and summed by primitive in [`report`]. A
//! primitive's own time leaves out the primitives and procedures it ran; its total time
//! includes them. Counting costs time of its own, about as much as a cheap primitive takes;
//! [`report`] measures that cost and takes it off. Asks that run on parallel mode's threads
//! are not counted.
//!
//! Without the feature the module isn't there, and the evaluator counts nothing.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::time::Instant;

use crate::prims::Prim;

/// What a record counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Site {
    Prim(Prim),
    Procedure(usize),
}

#[derive(Debug, Clone, Copy)]
struct Record {
    site: Site,
    calls: u64,
    total_ns: u64,
    own_ns: u64,
    /// Calls made directly from this one's calls, and calls made from them at any depth
    /// (counted where the total is), whose counting cost is in this one's times.
    direct: u64,
    inside: u64,
}

/// A call running: its record, when it began, and the time and number of the calls it made.
struct Open {
    record: usize,
    start: Instant,
    inner_ns: u64,
    direct: u64,
    inside: u64,
}

/// A hasher for the records' keys, which are addresses: hashing them as `HashMap` does by
/// default would cost more than some primitives do.
#[derive(Default)]
struct AddressHasher(u64);

impl Hasher for AddressHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 << 8 | u64::from(*b)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
    }

    fn write_usize(&mut self, n: usize) {
        self.0 = (n as u64)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .rotate_left(29);
    }
}

#[derive(Default)]
struct State {
    records: Vec<Record>,
    by_key: HashMap<usize, usize, BuildHasherDefault<AddressHasher>>,
    stack: Vec<Open>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Ends its call's timing when dropped, however the call ended.
pub(crate) struct Guard(());

/// A call begins at `key`: a primitive's place in the compiled code, or a procedure's number.
pub(crate) fn enter(site: Site, key: usize) -> Guard {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let key = match site {
            // Procedures are numbered from 0, places in the code are addresses: odd keys for
            // procedures keep them apart.
            Site::Procedure(i) => (i << 1) | 1,
            Site::Prim(_) => key & !1,
        };
        let next = s.records.len();
        let record = *s.by_key.entry(key).or_insert(next);
        if record == next {
            s.records.push(Record {
                site,
                calls: 0,
                total_ns: 0,
                own_ns: 0,
                direct: 0,
                inside: 0,
            });
        }
        s.stack.push(Open {
            record,
            start: Instant::now(),
            inner_ns: 0,
            direct: 0,
            inside: 0,
        });
    });
    Guard(())
}

impl Drop for Guard {
    fn drop(&mut self) {
        let end = Instant::now();
        STATE.with(|s| {
            let s = &mut *s.borrow_mut();
            let Some(open) = s.stack.pop() else {
                return;
            };
            let total = end.duration_since(open.start).as_nanos() as u64;
            // A recursive call's time is in its caller's total already.
            let outer_same = s.stack.iter().any(|o| o.record == open.record);
            let r = &mut s.records[open.record];
            r.calls += 1;
            if !outer_same {
                r.total_ns += total;
                r.inside += open.inside;
            }
            r.own_ns += total.saturating_sub(open.inner_ns);
            r.direct += open.direct;
            if let Some(parent) = s.stack.last_mut() {
                parent.inner_ns += total;
                parent.direct += 1;
                parent.inside += 1 + open.inside;
            }
        });
    }
}

/// Forgets what was counted on this thread.
pub fn reset() {
    STATE.with(|s| *s.borrow_mut() = State::default());
}

/// What counting one call costs, in nanoseconds: the part in the time of the code that made
/// the call, and the part in the call's own time. Measured on this thread, with what was
/// counted so far put aside.
fn counting_cost() -> (f64, f64) {
    const CALLS: u64 = 200_000;
    let kept = STATE.with(|s| std::mem::take(&mut *s.borrow_mut()));
    {
        let _outer = enter(Site::Procedure(0), 0);
        for i in 0..CALLS {
            // A few places, as code has.
            let _inner = enter(Site::Prim(Prim::Forward), 0x1000 + 16 * (i % 8) as usize);
        }
    }
    let (outer, inner) = STATE.with(|s| {
        let s = s.borrow();
        let own = |site: Site| -> u64 {
            s.records
                .iter()
                .filter(|r| r.site == site)
                .map(|r| r.own_ns)
                .sum()
        };
        (own(Site::Procedure(0)), own(Site::Prim(Prim::Forward)))
    });
    STATE.with(|s| *s.borrow_mut() = kept);
    (outer as f64 / CALLS as f64, inner as f64 / CALLS as f64)
}

/// One line of the report.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The primitive's name, or the procedure's in upper case after `to `.
    pub name: String,
    pub calls: u64,
    pub total_secs: f64,
    pub own_secs: f64,
}

/// What was counted on this thread since the last [`reset`], by own time, largest first, with
/// the cost of counting taken off. `procedures` names the program's procedures by number.
pub fn report(procedures: &[String]) -> Vec<Line> {
    let (in_caller, in_call) = counting_cost();
    let mut by_name: HashMap<String, Line> = HashMap::new();
    STATE.with(|s| {
        for r in &s.borrow().records {
            let name = match r.site {
                Site::Prim(p) => p.name(),
                Site::Procedure(i) => format!(
                    "to {}",
                    procedures.get(i).map(String::as_str).unwrap_or("?")
                ),
            };
            let line = by_name.entry(name.clone()).or_insert(Line {
                name,
                calls: 0,
                total_secs: 0.0,
                own_secs: 0.0,
            });
            let calls = r.calls as f64;
            let own = r.own_ns as f64 - r.direct as f64 * in_caller - calls * in_call;
            let total =
                r.total_ns as f64 - r.inside as f64 * (in_caller + in_call) - calls * in_call;
            line.calls += r.calls;
            line.total_secs += total.max(0.0) / 1e9;
            line.own_secs += own.max(0.0) / 1e9;
        }
    });
    let mut lines: Vec<Line> = by_name.into_values().collect();
    lines.sort_by(|a, b| b.own_secs.total_cmp(&a.own_secs));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_time_leaves_out_inner_calls_and_recursion_counts_once() {
        reset();
        {
            let _outer = enter(Site::Procedure(0), 0);
            for _ in 0..3 {
                let _inner = enter(Site::Prim(Prim::Forward), 0x1000);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            let _again = enter(Site::Procedure(0), 0);
        }
        let lines = report(&["GO".into()]);
        let go = lines.iter().find(|l| l.name == "to GO").unwrap();
        let fd = lines
            .iter()
            .find(|l| l.name == Prim::Forward.name())
            .unwrap();
        assert_eq!((go.calls, fd.calls), (2, 3));
        assert!(fd.own_secs >= 0.006, "{lines:?}");
        assert!(go.total_secs >= fd.total_secs, "{lines:?}");
        assert!(go.own_secs < fd.own_secs, "{lines:?}");
        reset();
        assert!(report(&[]).is_empty());
    }

    #[test]
    fn the_cost_of_counting_is_taken_off() {
        reset();
        {
            let _outer = enter(Site::Procedure(0), 0);
            for i in 0..100_000 {
                let _inner = enter(Site::Prim(Prim::Forward), 0x2000 + 16 * (i % 4));
            }
        }
        // Empty calls: what is left is small next to what counting them cost.
        let (in_caller, in_call) = counting_cost();
        let raw: u64 = STATE.with(|s| s.borrow().records.iter().map(|r| r.own_ns).sum());
        let lines = report(&["GO".into()]);
        let left: f64 = lines.iter().map(|l| l.own_secs).sum::<f64>() * 1e9;
        assert!(in_caller + in_call > 0.0);
        assert!(
            left < raw as f64 / 2.0,
            "{left} of {raw} ns left: {lines:?}"
        );
        reset();
    }
}
