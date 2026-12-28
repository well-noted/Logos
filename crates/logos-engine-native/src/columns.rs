//! `with`, `count ... with` and `any? ... with` when the condition is an agent variable
//! compared with a number (`patches with [ v > 4 ]`), compiled ([`crate::closure`]): the
//! members are walked in the set's order, each one's number read from its column and compared,
//! and the member kept, counted or found, with no call for each; the members kept are written
//! into one list as they are found, then into the new set. A member whose variable isn't a
//! number, or that lacks it, is tested by the condition as compiled, which reads it again and
//! gives its own result or error, and the walk goes on after it: the same members are kept, in
//! the same order, with the same errors, and nothing is drawn. The neighbors are walked the
//! same way as they are found, with no agentset made for them.

use std::sync::Arc;

use crate::code::AgentVar;
use crate::eval::{Env, Machine, Result};
use crate::prims::Prim;
use crate::value::{Agent, AgentSet, PatchId, Value, Who};
use crate::world::{PatchVar, TurtleVar, World};

/// The comparison, with the variable's value on the left.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Op {
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}

impl Op {
    #[inline(always)]
    pub(crate) fn holds(self, x: f64, k: f64) -> bool {
        match self {
            Op::Eq => x == k,
            Op::Ne => x != k,
            Op::Lt => x < k,
            Op::Gt => x > k,
            Op::Le => x <= k,
            Op::Ge => x >= k,
        }
    }

    /// The comparison `prim` makes of the variable, written before the number or after it.
    pub(crate) fn of(prim: Prim, var_first: bool) -> Option<Op> {
        Some(match (prim, var_first) {
            (Prim::Eq, _) => Op::Eq,
            (Prim::Ne, _) => Op::Ne,
            (Prim::Lt, true) | (Prim::Gt, false) => Op::Lt,
            (Prim::Gt, true) | (Prim::Lt, false) => Op::Gt,
            (Prim::Le, true) | (Prim::Ge, false) => Op::Le,
            (Prim::Ge, true) | (Prim::Le, false) => Op::Ge,
            _ => return None,
        })
    }
}

/// What the walk reports: the members kept, how many, or whether there is one.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Want {
    Set,
    Count,
    Any,
}

/// The condition as compiled, which tests a member whose variable isn't read as a number.
pub(crate) type General<'c> =
    &'c (dyn Fn(&mut Machine<'_>, &Env<'_>) -> Result<bool> + Send + Sync);

/// The members walked: a set's, or patches given by id (the neighbors, found in place).
#[derive(Clone, Copy)]
pub(crate) enum Source<'s> {
    Set(&'s AgentSet),
    Patches(&'s [PatchId]),
}

/// An agent variable compared with a number.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ColumnTest {
    pub(crate) var: AgentVar,
    pub(crate) k: f64,
    pub(crate) op: Op,
}

/// A test of a member's variable for [`every`].
pub(crate) enum Test {
    Number(ColumnTest),
    /// `=`, or with `ne` `!=`, against a value that is the same for every member.
    Same {
        var: AgentVar,
        value: Value,
        ne: bool,
    },
    /// `=`, or with `ne` `!=`, against the member itself.
    Itself {
        var: AgentVar,
        ne: bool,
    },
    /// The variable is true, or with `is` false, false.
    Truth {
        var: AgentVar,
        is: bool,
    },
    /// How far the member is from a point, compared with a number.
    Away {
        from: (f64, f64),
        k: f64,
        op: Op,
    },
    /// `shade-of?` the variable and a color, given as its shade.
    Shade {
        var: AgentVar,
        shade: f64,
    },
    /// Any of some tests, tried in order: comparisons joined by `or`. None of them is an `Any`.
    Any(Box<[Test]>),
}

/// Whether a color has a shade. Not inlined: the walks that don't ask stay small.
#[inline(never)]
fn same_shade(color: f64, shade: f64) -> bool {
    crate::prims::math::shade(color) == shade
}

/// Whether a member passes any of the tests, tried in order as `or` tries them.
#[inline]
fn any_of(tests: &[Test], one: impl Fn(&Test) -> Option<bool>) -> Option<bool> {
    for t in tests {
        if one(t)? {
            return Some(true);
        }
    }
    Some(false)
}

impl Test {
    /// The test as a comparison with a number, when it is one.
    fn of_number(&self) -> Option<ColumnTest> {
        match self {
            Test::Number(t) => Some(*t),
            Test::Same {
                var,
                value: Value::Number(k),
                ne,
            } => Some(ColumnTest {
                var: *var,
                op: if *ne { Op::Ne } else { Op::Eq },
                k: *k,
            }),
            _ => None,
        }
    }

    /// The tests this one is made of: those of an `Any`, or itself.
    fn parts(&self) -> &[Test] {
        match self {
            Test::Any(tests) => tests,
            one => std::slice::from_ref(one),
        }
    }

    /// The variable tested, when every part is a test of the same one that a number answers
    /// by itself ([`Test::holds_number`]).
    fn number_var(&self) -> Option<AgentVar> {
        let of = |t: &Test| match t {
            Test::Number(t) => Some(t.var),
            Test::Shade { var, .. } => Some(*var),
            _ => None,
        };
        let parts = self.parts();
        let var = of(parts.first()?)?;
        parts.iter().all(|t| of(t) == Some(var)).then_some(var)
    }

    /// Whether a number passes a test that has a [`Test::number_var`].
    fn holds_number(&self, x: f64) -> bool {
        match self {
            Test::Number(t) => t.holds(x),
            Test::Shade { shade, .. } => same_shade(x, *shade),
            Test::Any(tests) => tests.iter().any(|t| t.holds_number(x)),
            _ => false,
        }
    }

    /// Whether the test is an error for some values of the variable.
    fn may_fail(&self) -> bool {
        match self {
            Test::Number(t) => !t.any_value(),
            Test::Truth { .. } | Test::Shade { .. } => true,
            Test::Any(tests) => tests.iter().any(Test::may_fail),
            Test::Same { .. } | Test::Itself { .. } | Test::Away { .. } => false,
        }
    }

    /// The member's variable that is tested; `None` for where it is, or for an `Any`, whose
    /// parts are asked instead.
    fn var(&self) -> Option<AgentVar> {
        match self {
            Test::Number(t) => Some(t.var),
            Test::Shade { var, .. } => Some(*var),
            Test::Same { var, .. } | Test::Itself { var, .. } | Test::Truth { var, .. } => {
                Some(*var)
            }
            Test::Away { .. } | Test::Any(_) => None,
        }
    }

    /// Whether a member passes: its variable read by `number` when it is a number, and by
    /// `value` when it holds another value. `None` when neither reads it, or `<` and its like
    /// meet something other than a number.
    #[inline(always)]
    fn holds<'w>(
        &self,
        world: &World,
        number: impl Fn() -> Option<f64>,
        value: impl Fn() -> Option<&'w Value>,
        place: impl Fn() -> (f64, f64),
        itself: Value,
    ) -> Option<bool> {
        let (k, ne) = match self {
            Test::Away { from, k, op } => {
                let away = world.topology().distance(place(), *from);
                return Some(op.holds(away, *k));
            }
            Test::Number(t) => {
                return match number() {
                    Some(x) => Some(t.holds(x)),
                    None if t.any_value() => value().map(|_| matches!(t.op, Op::Ne)),
                    None => None,
                };
            }
            Test::Shade { shade, .. } => return number().map(|x| same_shade(x, *shade)),
            // Its parts are asked instead ([`any_of`]).
            Test::Any(_) => return None,
            Test::Same { value, ne, .. } => (value, *ne),
            Test::Itself { ne, .. } => (&itself, *ne),
            Test::Truth { is, .. } => {
                return match value() {
                    Some(Value::Boolean(b)) => Some(b == is),
                    _ => None,
                };
            }
        };
        let same = if let (Value::Number(k), Some(x)) = (k, number()) {
            x == *k
        } else if let Some(v) = value() {
            match (v, k) {
                // A string set from one written in the code is often that very string.
                (Value::String(v), Value::String(k)) => Arc::ptr_eq(v, k) || v == k,
                _ => crate::prims::math::equal(world, v, k),
            }
        } else {
            // A number is no other value.
            number()?;
            false
        };
        Some(same != ne)
    }
}

impl ColumnTest {
    /// Whether the comparison has a result whatever the variable holds.
    fn any_value(&self) -> bool {
        matches!(self.op, Op::Eq | Op::Ne)
    }

    /// Whether a member whose variable is `x` passes, as Java's doubles compare (with NaN only
    /// `!=` is true).
    #[inline(always)]
    pub(crate) fn holds(&self, x: f64) -> bool {
        self.op.holds(x, self.k)
    }

    /// How many of the patches pass, `column` being the variable's numbers.
    pub(crate) fn count_in(&self, column: &[f64], ids: &[PatchId]) -> usize {
        #[inline(always)]
        fn count(column: &[f64], ids: &[PatchId], keep: impl Fn(f64) -> bool) -> usize {
            ids.iter().filter(|p| keep(column[p.0 as usize])).count()
        }
        let k = self.k;
        match self.op {
            Op::Eq => count(column, ids, |x| x == k),
            Op::Ne => count(column, ids, |x| x != k),
            Op::Lt => count(column, ids, |x| x < k),
            Op::Gt => count(column, ids, |x| x > k),
            Op::Le => count(column, ids, |x| x <= k),
            Op::Ge => count(column, ids, |x| x >= k),
        }
    }

    /// The walk of [`ColumnTest::run`] for the members whose variable is one of the `values`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_among(
        var: AgentVar,
        values: &[f64],
        m: &mut Machine<'_>,
        env: &Env<'_>,
        set: Source<'_>,
        skip: Option<Agent>,
        want: Want,
        general: General<'_>,
    ) -> Result<Option<Value>> {
        let test = ColumnTest {
            var,
            k: 0.0,
            op: Op::Eq,
        };
        test.by(m, env, set, skip, want, general, |x| values.contains(&x))
    }

    /// The walk's result, or `None` for a set whose members aren't read here (links, or a variable
    /// of another kind of agent), which the caller walks by the general path.
    pub(crate) fn run(
        &self,
        m: &mut Machine<'_>,
        env: &Env<'_>,
        set: Source<'_>,
        skip: Option<Agent>,
        want: Want,
        general: General<'_>,
    ) -> Result<Option<Value>> {
        let k = self.k;
        // Java's doubles compare the same way round either way, NaN included.
        match self.op {
            Op::Eq => self.by(m, env, set, skip, want, general, move |x| x == k),
            Op::Ne => self.by(m, env, set, skip, want, general, move |x| x != k),
            Op::Lt => self.by(m, env, set, skip, want, general, move |x| x < k),
            Op::Gt => self.by(m, env, set, skip, want, general, move |x| x > k),
            Op::Le => self.by(m, env, set, skip, want, general, move |x| x <= k),
            Op::Ge => self.by(m, env, set, skip, want, general, move |x| x >= k),
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn by(
        &self,
        m: &mut Machine<'_>,
        env: &Env<'_>,
        set: Source<'_>,
        skip: Option<Agent>,
        want: Want,
        general: General<'_>,
        keep: impl Fn(f64) -> bool + Copy,
    ) -> Result<Option<Value>> {
        match want {
            Want::Set => {
                if let Source::Patches(ids) = set
                    && ids.len() <= FEW
                {
                    let mut sink = Few::default();
                    let kind = self.over(m, env, set, skip, general, keep, &mut sink)?;
                    return Ok(kind.map(|kind| Value::AgentSet(sink.into_set(kind))));
                }
                let mut sink = Gather::default();
                let kind = self.over(m, env, set, skip, general, keep, &mut sink)?;
                Ok(kind.map(|kind| Value::AgentSet(sink.into_set(kind))))
            }
            Want::Count => {
                let mut sink = Tally(0);
                let kind = self.over(m, env, set, skip, general, keep, &mut sink)?;
                Ok(kind.map(|_| Value::Number(sink.0 as f64)))
            }
            Want::Any => {
                let mut sink = Found(false);
                let kind = self.over(m, env, set, skip, general, keep, &mut sink)?;
                Ok(kind.map(|_| Value::Boolean(sink.0)))
            }
        }
    }

    /// Walks the set's members into `sink`: whether they were patches or turtles, or `None`
    /// when they aren't walked here.
    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn over<S: Sink>(
        &self,
        m: &mut Machine<'_>,
        env: &Env<'_>,
        set: Source<'_>,
        skip: Option<Agent>,
        general: General<'_>,
        keep: impl Fn(f64) -> bool + Copy,
        sink: &mut S,
    ) -> Result<Option<Kind>> {
        let patch_skip = match skip {
            Some(Agent::Patch(p)) => Some(p),
            _ => None,
        };
        let turtle_skip = match skip {
            Some(Agent::Turtle(w)) => Some(Placed((w, 0))),
            _ => None,
        };
        let set = match (set, self.var) {
            (Source::Set(set), _) => set,
            (Source::Patches(ids), AgentVar::Patch(v)) => {
                return patches(m, env, ids, v, keep, patch_skip, general, sink);
            }
            (Source::Patches(_), _) => return Ok(None),
        };
        if let Some(kind) = from_column(m.world, set, self.var, skip, keep, sink) {
            return Ok(Some(kind));
        }
        match (set, self.var) {
            // Patches never die, so they are walked as the set holds them.
            (AgentSet::Patches, AgentVar::Patch(v)) => {
                let n = m.world.patch_count();
                sink.begin(n);
                walk(
                    m,
                    env,
                    n,
                    |i| PatchId(i as u32),
                    Agent::Patch,
                    move |w, p| w.patch_number(p, v),
                    keep,
                    patch_skip,
                    general,
                    sink,
                )?;
                Ok(Some(Kind::Patches))
            }
            (AgentSet::PatchList(ids), AgentVar::Patch(v)) => {
                patches(m, env, ids, v, keep, patch_skip, general, sink)
            }
            (
                AgentSet::Turtles | AgentSet::TurtleBreed(_) | AgentSet::TurtleList(_),
                AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _),
            ) => {
                let number = |w: &World, who, slot| w.turtle_number_in(who, slot, v);
                if all_numbers(m.world, set, turtle_skip, number, keep, sink) {
                    return Ok(Some(Kind::Turtles));
                }
                let members = m.world.turtle_slots(set);
                sink.begin(members.len());
                walk(
                    m,
                    env,
                    members.len(),
                    |i| Placed(members[i]),
                    |t| Agent::Turtle(t.0.0),
                    move |w, t| w.turtle_number_in(t.0.0, t.slot(w)?, v),
                    keep,
                    turtle_skip,
                    general,
                    sink,
                )?;
                Ok(Some(Kind::Turtles))
            }
            // A turtle reads the patch it is on.
            (
                AgentSet::Turtles | AgentSet::TurtleBreed(_) | AgentSet::TurtleList(_),
                AgentVar::Patch(v),
            ) => {
                let number = |w: &World, _, slot| w.patch_number(w.patch_in_slot(slot), v);
                if all_numbers(m.world, set, turtle_skip, number, keep, sink) {
                    return Ok(Some(Kind::Turtles));
                }
                let members = m.world.turtle_slots(set);
                sink.begin(members.len());
                walk(
                    m,
                    env,
                    members.len(),
                    |i| Placed(members[i]),
                    |t| Agent::Turtle(t.0.0),
                    move |w, t| w.patch_number(w.patch_in_slot(t.slot(w)?), v),
                    keep,
                    turtle_skip,
                    general,
                    sink,
                )?;
                Ok(Some(Kind::Turtles))
            }
            _ => Ok(None),
        }
    }
}

/// The members of a set that pass every one of the tests (comparisons joined by `and`), in the
/// set's order, in the form asked for. `None` when some member's variable isn't a number or the
/// variables aren't the members' own: nothing has been changed or drawn, so the caller walks
/// the set by the general path, which gives the condition's own result or error.
///
/// Of all the patches, only the rows and columns that pass the tests of `pycor` and `pxcor` are
/// visited.
pub(crate) fn every(
    world: &World,
    set: &AgentSet,
    tests: &[Test],
    skip: Option<Agent>,
    want: Want,
) -> Option<Value> {
    match want {
        Want::Set => {
            let mut sink = Gather::default();
            let kind = every_into(world, set, tests, skip, &mut sink)?;
            Some(Value::AgentSet(sink.into_set(kind)))
        }
        Want::Count => {
            if let ([test], None) = (tests, skip)
                && let Some(n) = count_numbers(world, set, test)
            {
                return Some(Value::Number(n as f64));
            }
            let mut sink = Tally(0);
            every_into(world, set, tests, skip, &mut sink)?;
            Some(Value::Number(sink.0 as f64))
        }
        Want::Any => {
            let mut sink = Found(false);
            every_into(world, set, tests, skip, &mut sink)?;
            Some(Value::Boolean(sink.0))
        }
    }
}

/// How many of all the patches, all the turtles or a breed's have a number that passes a
/// comparison with a number, when the variable's column holds only numbers.
fn count_numbers(world: &World, set: &AgentSet, test: &Test) -> Option<usize> {
    let ColumnTest { var, op, k } = test.of_number()?;
    match op {
        Op::Eq => count_passing(world, set, var, |x| x == k),
        Op::Ne => count_passing(world, set, var, |x| x != k),
        Op::Lt => count_passing(world, set, var, |x| x < k),
        Op::Gt => count_passing(world, set, var, |x| x > k),
        Op::Le => count_passing(world, set, var, |x| x <= k),
        Op::Ge => count_passing(world, set, var, |x| x >= k),
    }
}

/// [`count_numbers`] for one comparison: a loop with no branch in it.
#[inline(always)]
fn count_passing(
    world: &World,
    set: &AgentSet,
    var: AgentVar,
    keep: impl Fn(f64) -> bool,
) -> Option<usize> {
    let numbers = match (set, var) {
        (AgentSet::Patches, AgentVar::Patch(v)) => world.patch_numbers(v)?,
        (AgentSet::Turtles, AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _)) => {
            let (numbers, alive) = world.turtle_numbers(v)?;
            if alive.len() == world.count(set) {
                numbers
            } else {
                let each = numbers.iter().zip(alive);
                return Some(each.map(|(x, a)| usize::from(keep(*x) & a)).sum());
            }
        }
        (AgentSet::TurtleBreed(b), AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _)) => {
            let (numbers, alive) = world.numbers_of(set, v)?;
            // A breed few of the turtles are of is walked by its own list instead.
            if world.count(set) < alive.len() / 16 {
                return None;
            }
            let each = numbers.iter().zip(alive).zip(world.turtle_breeds());
            return Some(
                each.map(|((x, a), of)| usize::from(keep(*x) & a & (of == b)))
                    .sum(),
            );
        }
        _ => return None,
    };
    Some(numbers.iter().map(|x| usize::from(keep(*x))).sum())
}

/// Walks a set into `sink` with each member's `var` read in place from a column that holds only
/// numbers. `None`, with nothing walked, where there is no such column.
#[inline(always)]
fn from_column<S: Sink>(
    world: &World,
    set: &AgentSet,
    var: AgentVar,
    skip: Option<Agent>,
    keep: impl Fn(f64) -> bool,
    sink: &mut S,
) -> Option<Kind> {
    match (set, var) {
        (AgentSet::Patches, AgentVar::Patch(v)) => {
            let numbers = world.patch_numbers(v)?;
            let skip = match skip {
                Some(Agent::Patch(p)) => Some(p),
                _ => None,
            };
            sink.begin(numbers.len());
            for (i, x) in numbers.iter().enumerate() {
                let p = PatchId(i as u32);
                if !sink.take(p, keep(*x) & (Some(p) != skip)) {
                    break;
                }
            }
            Some(Kind::Patches)
        }
        (
            AgentSet::Turtles | AgentSet::TurtleBreed(_) | AgentSet::TurtleList(_),
            AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _),
        ) => {
            let (numbers, _) = world.numbers_of(set, v)?;
            let skip = match skip {
                Some(Agent::Turtle(w)) => Some(w),
                _ => None,
            };
            sink.begin(world.count_at_most(set));
            world.each_slot(set, |w, s| {
                sink.take(w, keep(numbers[s]) & (Some(w) != skip))
            });
            Some(Kind::Turtles)
        }
        _ => None,
    }
}

/// [`from_column`] for one comparison with a number.
fn one_number<S: Sink>(
    world: &World,
    set: &AgentSet,
    test: ColumnTest,
    skip: Option<Agent>,
    sink: &mut S,
) -> Option<Kind> {
    let ColumnTest { var, op, k } = test;
    match op {
        Op::Eq => from_column(world, set, var, skip, |x| x == k, sink),
        Op::Ne => from_column(world, set, var, skip, |x| x != k, sink),
        Op::Lt => from_column(world, set, var, skip, |x| x < k, sink),
        Op::Gt => from_column(world, set, var, skip, |x| x > k, sink),
        Op::Le => from_column(world, set, var, skip, |x| x <= k, sink),
        Op::Ge => from_column(world, set, var, skip, |x| x >= k, sink),
    }
}

/// Walks a set of turtles into `sink` for one comparison of their own variable with a string,
/// read in place from a column of values. `None`, with nothing walked, where there is no such
/// column.
fn one_text<S: Sink>(
    world: &World,
    set: &AgentSet,
    var: AgentVar,
    text: &Arc<str>,
    ne: bool,
    skip: Option<Agent>,
    sink: &mut S,
) -> Option<Kind> {
    if set.kind() != crate::value::AgentKind::Turtles {
        return None;
    }
    let (AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _)) = var else {
        return None;
    };
    let values = world.values_of(set, v)?;
    let skip = match skip {
        Some(Agent::Turtle(w)) => Some(w),
        _ => None,
    };
    // Agents given the same string share it, so where the last one is kept answers for the next:
    // nothing in the columns changes during the walk.
    let mut last = (Arc::as_ptr(text), true);
    sink.begin(world.count_at_most(set));
    world.each_slot(set, |w, s| {
        let same = match &values[s] {
            Value::String(own) => {
                let at = Arc::as_ptr(own);
                if !std::ptr::addr_eq(at, last.0) {
                    last = (at, **own == **text);
                }
                last.1
            }
            // A string is equal to nothing but a string.
            _ => false,
        };
        sink.take(w, (same != ne) & (Some(w) != skip))
    });
    Some(Kind::Turtles)
}

fn every_into<S: Sink>(
    world: &World,
    set: &AgentSet,
    tests: &[Test],
    skip: Option<Agent>,
    sink: &mut S,
) -> Option<Kind> {
    if let [test] = tests
        && let Some(test) = test.of_number()
        && let Some(kind) = one_number(world, set, test, skip, sink)
    {
        return Some(kind);
    }
    // Neighbors in a column often hold the same number, whose answer is kept from one member to
    // the next. Coordinates have a faster way below.
    if let [test @ (Test::Shade { .. } | Test::Any(_))] = tests
        && let Some(var) = test.number_var()
        && !matches!(var, AgentVar::Patch(PatchVar::Pxcor | PatchVar::Pycor))
    {
        let last = std::cell::Cell::new((0.0f64.to_bits(), test.holds_number(0.0)));
        let keep = |x: f64| {
            let (bits, hit) = last.get();
            if bits == x.to_bits() {
                return hit;
            }
            let hit = test.holds_number(x);
            last.set((x.to_bits(), hit));
            hit
        };
        if let Some(kind) = from_column(world, set, var, skip, keep, sink) {
            return Some(kind);
        }
    }
    if let [
        Test::Same {
            var,
            value: Value::String(text),
            ne,
        },
    ] = tests
        && let Some(kind) = one_text(world, set, *var, text, *ne, skip, sink)
    {
        return Some(kind);
    }
    if tests.iter().any(|t| matches!(t, Test::Any(_))) {
        every_member::<S, true>(world, set, tests, skip, sink)
    } else {
        every_member::<S, false>(world, set, tests, skip, sink)
    }
}

/// [`every_into`] with the tests made of one member after another. `ANY` is whether one of them
/// may be a [`Test::Any`]: without, each member's tests are a single loop.
fn every_member<S: Sink, const ANY: bool>(
    world: &World,
    set: &AgentSet,
    tests: &[Test],
    skip: Option<Agent>,
    sink: &mut S,
) -> Option<Kind> {
    if set.kind() == crate::value::AgentKind::Turtles {
        // Where a turtle is, for a test of that, stands in for a variable.
        let own = |t: &Test| match t.var() {
            Some(AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _)) => Some(v),
            Some(_) => None,
            None => Some(TurtleVar::Xcor),
        };
        let mut parts = tests.iter().flat_map(Test::parts);
        if parts.any(|t| own(t).is_none()) {
            return None;
        }
        let skip = match skip {
            Some(Agent::Turtle(w)) => Some(w),
            _ => None,
        };
        sink.begin(world.count_at_most(set));
        let mut numbers = true;
        world.each_slot(set, |w, s| {
            if Some(w) == skip {
                return true;
            }
            let mut hit = true;
            let one = |t: &Test| {
                let v = own(t).expect("checked above");
                let number = || world.turtle_number_in(w, s, v);
                let value = || world.turtle_value_ref_in(s, v);
                let place = || world.turtle_xy_in(s);
                t.holds(world, number, value, place, Value::Turtle(w))
            };
            for t in tests {
                let holds = match t {
                    Test::Any(tests) if ANY => any_of(tests, one),
                    t => one(t),
                };
                match holds {
                    Some(true) => {}
                    Some(false) => {
                        hit = false;
                        break;
                    }
                    None => {
                        numbers = false;
                        return false;
                    }
                }
            }
            sink.take(w, hit)
        });
        return numbers.then_some(Kind::Turtles);
    }
    if !matches!(set, AgentSet::Patches) {
        return None;
    }
    let skip = match skip {
        Some(Agent::Patch(p)) => Some(p),
        _ => None,
    };
    let (mut across, mut down, mut columns) = (Vec::new(), Vec::new(), Vec::new());
    // Whether a test so far may be an error.
    let mut fails = false;
    // Where a patch is, for a test of that, stands in for a variable.
    let own = |t: &Test| match t.var() {
        Some(AgentVar::Patch(v)) => Some(v),
        Some(_) => None,
        None => Some(PatchVar::Pcolor),
    };
    for t in tests {
        let v = if let Test::Any(tests) = t {
            if tests.iter().any(|t| own(t).is_none()) {
                return None;
            }
            match t.number_var() {
                Some(AgentVar::Patch(v)) => v,
                // Not read: each part reads its own.
                _ => PatchVar::Pcolor,
            }
        } else {
            own(t)?
        };
        let by_number = t.number_var().is_some() && !matches!(t, Test::Shade { .. });
        match v {
            // A patch in a row passed over may have an error in a test before the row's.
            PatchVar::Pxcor | PatchVar::Pycor if fails => return None,
            PatchVar::Pxcor if by_number => across.push(t),
            PatchVar::Pycor if by_number => down.push(t),
            // An error must come from the first patch that has it, which may be in a row passed
            // over.
            _ => {
                if matches!(t, Test::Number(_) | Test::Shade { .. }) && t.may_fail() {
                    world.patch_numbers(v)?;
                } else {
                    fails |= t.may_fail();
                }
                columns.push((v, t));
            }
        }
    }
    let t = world.topology();
    let (width, height) = (t.width() as u32, t.height() as u32);
    let passing = |tests: &[&Test], n: u32, at: &dyn Fn(u32) -> f64| -> Vec<u32> {
        (0..n)
            .filter(|&i| tests.iter().all(|t| t.holds_number(at(i))))
            .collect()
    };
    // Patches are numbered along the rows, from the top one down.
    let xs = passing(&across, width, &|i| f64::from(t.patch_coords(PatchId(i)).0));
    let rows = passing(&down, height, &|i| {
        f64::from(t.patch_coords(PatchId(i * width)).1)
    });
    sink.begin(xs.len() * rows.len());
    for row in rows {
        for x in &xs {
            let p = PatchId(row * width + x);
            if Some(p) == skip {
                continue;
            }
            let mut hit = true;
            let one = |t: &Test, v: PatchVar| {
                let number = || world.patch_number(p, v);
                let value = || world.patch_value_ref(p, v);
                let place = || {
                    let (x, y) = world.topology().patch_coords(p);
                    (f64::from(x), f64::from(y))
                };
                t.holds(world, number, value, place, Value::Patch(p))
            };
            for (v, t) in &columns {
                let holds = match t {
                    Test::Any(tests) if ANY => any_of(tests, |t| one(t, own(t)?)),
                    t => one(t, *v),
                };
                if !holds? {
                    hit = false;
                    break;
                }
            }
            if !sink.take(p, hit) {
                return Some(Kind::Patches);
            }
        }
    }
    Some(Kind::Patches)
}

/// Walks a set of turtles into `sink` with no list of them made, while `number` reads each one's
/// variable as a number. False when one's isn't: nothing has been changed or drawn, and the walk
/// starts again another way.
#[inline(always)]
fn all_numbers<S: Sink>(
    world: &World,
    set: &AgentSet,
    skip: Option<Placed>,
    number: impl Fn(&World, Who, usize) -> Option<f64>,
    keep: impl Fn(f64) -> bool,
    sink: &mut S,
) -> bool {
    let skip = skip.map(|t| t.0.0);
    let mut numbers = true;
    sink.begin(world.count_at_most(set));
    world.each_slot(set, |who, slot| {
        if Some(who) == skip {
            return true;
        }
        match number(world, who, slot) {
            Some(x) => sink.take(who, keep(x)),
            None => {
                numbers = false;
                false
            }
        }
    });
    numbers
}

/// Walks patches given by id into `sink`, each one's `v` read from its column.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn patches<S: Sink>(
    m: &mut Machine<'_>,
    env: &Env<'_>,
    ids: &[PatchId],
    v: PatchVar,
    keep: impl Fn(f64) -> bool + Copy,
    skip: Option<PatchId>,
    general: General<'_>,
    sink: &mut S,
) -> Result<Option<Kind>> {
    sink.begin(ids.len());
    // A column that holds only numbers is read in place, with nothing to test another way.
    if let Some(column) = m.world.patch_numbers(v) {
        for &p in ids {
            if Some(p) != skip && !sink.take(p, keep(column[p.0 as usize])) {
                break;
            }
        }
        return Ok(Some(Kind::Patches));
    }
    walk(
        m,
        env,
        ids.len(),
        |i| ids[i],
        Agent::Patch,
        move |w, p| w.patch_number(p, v),
        keep,
        skip,
        general,
        sink,
    )?;
    Ok(Some(Kind::Patches))
}

impl Member for Who {
    #[inline(always)]
    fn id(self) -> u32 {
        self.0
    }
}

/// A turtle and the slot it was in when the walk began, tried first: a condition worked out
/// by the engine's code between two members may move the turtles to other slots.
#[derive(Clone, Copy)]
struct Placed((Who, u32));

impl Placed {
    /// The slot the turtle is in, while it lives.
    #[inline(always)]
    fn slot(self, world: &World) -> Option<usize> {
        world.slot_near(self.0.0, self.0.1 as usize)
    }
}

impl PartialEq for Placed {
    #[inline(always)]
    fn eq(&self, other: &Placed) -> bool {
        self.0.0 == other.0.0
    }
}

impl Member for Placed {
    #[inline(always)]
    fn id(self) -> u32 {
        self.0.0.0
    }
}

/// The kind of agents walked, which the set of those kept holds.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Kind {
    Patches,
    Turtles,
}

/// Where the walk puts each member and whether it passed; `take` answers false to stop. `begin`
/// starts a walk of at most so many, whatever a walk given up has put there.
trait Sink {
    fn begin(&mut self, members: usize);
    fn take<A: Member>(&mut self, a: A, hit: bool) -> bool;
}

/// A patch or a turtle, as the set of those kept holds it.
trait Member: Copy {
    fn id(self) -> u32;
}

impl Member for PatchId {
    #[inline(always)]
    fn id(self) -> u32 {
        self.0
    }
}

/// The members kept, written in place without a branch on the test: each member goes into the
/// next place, which only a member that passed moves past, so a test that passes about half
/// the time costs no mispredicted branches.
#[derive(Default)]
struct Gather {
    out: Vec<u32>,
    n: usize,
}

impl Gather {
    fn into_set(mut self, kind: Kind) -> AgentSet {
        self.out.truncate(self.n);
        match kind {
            Kind::Patches => {
                AgentSet::PatchList(self.out.into_iter().map(PatchId).collect::<Arc<[_]>>())
            }
            Kind::Turtles => {
                AgentSet::TurtleList(self.out.into_iter().map(Who).collect::<Arc<[_]>>())
            }
        }
    }
}

impl Sink for Gather {
    fn begin(&mut self, members: usize) {
        self.out.clear();
        self.out.resize(members, 0);
        self.n = 0;
    }

    #[inline(always)]
    fn take<A: Member>(&mut self, a: A, hit: bool) -> bool {
        if let Some(place) = self.out.get_mut(self.n) {
            *place = a.id();
        }
        self.n += usize::from(hit);
        true
    }
}

/// As many members as a patch has neighbors.
const FEW: usize = 8;

/// [`Gather`] for a few members, the neighbors, kept in place until the set is made.
#[derive(Default)]
struct Few {
    out: [u32; FEW],
    n: usize,
}

impl Few {
    fn into_set(self, kind: Kind) -> AgentSet {
        let kept = self.out[..self.n].iter().copied();
        match kind {
            Kind::Patches => AgentSet::PatchList(kept.map(PatchId).collect::<Arc<[_]>>()),
            Kind::Turtles => AgentSet::TurtleList(kept.map(Who).collect::<Arc<[_]>>()),
        }
    }
}

impl Sink for Few {
    fn begin(&mut self, _: usize) {
        self.n = 0;
    }

    #[inline(always)]
    fn take<A: Member>(&mut self, a: A, hit: bool) -> bool {
        if let Some(place) = self.out.get_mut(self.n) {
            *place = a.id();
        }
        self.n += usize::from(hit);
        true
    }
}

struct Tally(usize);

impl Sink for Tally {
    fn begin(&mut self, _: usize) {
        self.0 = 0;
    }

    #[inline(always)]
    fn take<A: Member>(&mut self, _: A, hit: bool) -> bool {
        self.0 += usize::from(hit);
        true
    }
}

struct Found(bool);

impl Sink for Found {
    fn begin(&mut self, _: usize) {
        self.0 = false;
    }

    #[inline(always)]
    fn take<A: Member>(&mut self, _: A, hit: bool) -> bool {
        self.0 = hit;
        !hit
    }
}

/// Hands `sink` the members `at(0..n)` but `skip`, in order: those whose variable reads as a
/// number are compared here, the rest tested by `general`.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn walk<A: Member + PartialEq, S: Sink>(
    m: &mut Machine<'_>,
    env: &Env<'_>,
    n: usize,
    at: impl Fn(usize) -> A,
    agent: impl Fn(A) -> Agent,
    read: impl Fn(&World, A) -> Option<f64>,
    keep: impl Fn(f64) -> bool,
    skip: Option<A>,
    general: General<'_>,
    sink: &mut S,
) -> Result<()> {
    let mut i = 0;
    while i < n {
        // A run of members read as numbers, with no call between them that could change the
        // world, so the columns are found once for the run.
        let w: &World = m.world;
        let mut other = None;
        while i < n {
            let a = at(i);
            if Some(a) != skip {
                match read(w, a) {
                    Some(x) => {
                        if !sink.take(a, keep(x)) {
                            return Ok(());
                        }
                    }
                    None => {
                        other = Some(a);
                        break;
                    }
                }
            }
            i += 1;
        }
        let Some(a) = other else {
            break;
        };
        let hit = general(m, &env.with_agent(agent(a)))?;
        if !sink.take(a, hit) {
            return Ok(());
        }
        i += 1;
    }
    Ok(())
}
