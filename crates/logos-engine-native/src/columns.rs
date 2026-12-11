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
use crate::value::{Agent, AgentSet, PatchId, Value, Who};
use crate::world::{PatchVar, World};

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
enum Source<'s> {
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

impl ColumnTest {
    /// The walk's result, or `None` for a set whose members aren't read here (links, or a variable
    /// of another kind of agent), which the caller walks by the general path.
    pub(crate) fn run(
        &self,
        m: &mut Machine<'_>,
        env: &Env<'_>,
        set: &AgentSet,
        skip: Option<Agent>,
        want: Want,
        general: General<'_>,
    ) -> Result<Option<Value>> {
        self.run_from(m, env, Source::Set(set), skip, want, general)
    }

    /// [`ColumnTest::run`] over patches given by id, in their order: `None` when the variable
    /// isn't a patch's.
    pub(crate) fn run_patches(
        &self,
        m: &mut Machine<'_>,
        env: &Env<'_>,
        ids: &[PatchId],
        skip: Option<Agent>,
        want: Want,
        general: General<'_>,
    ) -> Result<Option<Value>> {
        self.run_from(m, env, Source::Patches(ids), skip, want, general)
    }

    fn run_from(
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
            Some(Agent::Turtle(w)) => Some(w),
            _ => None,
        };
        let set = match (set, self.var) {
            (Source::Set(set), _) => set,
            (Source::Patches(ids), AgentVar::Patch(v)) => {
                return patches(m, env, ids, v, keep, patch_skip, general, sink);
            }
            (Source::Patches(_), _) => return Ok(None),
        };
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
                let whos = living_turtles(m.world, set);
                sink.begin(whos.len());
                walk(
                    m,
                    env,
                    whos.len(),
                    |i| whos[i],
                    Agent::Turtle,
                    move |w, t| w.turtle_number(t, v),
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
                let whos = living_turtles(m.world, set);
                sink.begin(whos.len());
                walk(
                    m,
                    env,
                    whos.len(),
                    |i| whos[i],
                    Agent::Turtle,
                    move |w, t| w.patch_number(w.turtle_patch(t)?, v),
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

/// The set's living turtles, in its order.
fn living_turtles(world: &World, set: &AgentSet) -> Vec<Who> {
    world.turtle_members(set)
}

/// The kind of agents walked, which the set of those kept holds.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Kind {
    Patches,
    Turtles,
}

/// Where the walk puts each member and whether it passed; `take` answers false to stop.
trait Sink {
    fn begin(&mut self, _members: usize) {}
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

impl Member for Who {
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
        self.out = vec![0; members];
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
    #[inline(always)]
    fn take<A: Member>(&mut self, _: A, hit: bool) -> bool {
        self.0 += usize::from(hit);
        true
    }
}

struct Found(bool);

impl Sink for Found {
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
