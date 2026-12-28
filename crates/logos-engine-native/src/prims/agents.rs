//! Agents and agentsets.
//!
//! An agentset made here (by `with`, `n-of`, `other`, `turtles-here`, ...) keeps the order its
//! members were found in, and that order is where the shuffles of `ask` and `of` start from, so
//! it decides which agent goes first. The orders below are NetLogo's dictionary where it says,
//! and what NetLogo 7.0.4 does otherwise; `tests/conformance.rs` checks them against
//! recorded models.

use std::sync::Arc;

use crate::code::{AgentVar, Node};
use crate::dump::dump;
use crate::eval::{Env, Error, Machine, Result, reporter};
use crate::random;
use crate::topology::Topology;
use crate::value::{Agent, AgentKind, AgentSet, BreedId, LinkKey, PatchId, Value, Who};

use super::Prim;
use super::lists::agent_value;

/// A list whose items are kept on the stack while they are no more than `N`.
pub(crate) struct Few<T, const N: usize> {
    few: [T; N],
    count: usize,
    /// All the items, once there are more than `N`.
    many: Vec<T>,
}

impl<T: Copy, const N: usize> Few<T, N> {
    /// An empty list; `none` fills the places not taken.
    #[inline(always)]
    pub(crate) fn new(none: T) -> Few<T, N> {
        Few {
            few: [none; N],
            count: 0,
            many: Vec::new(),
        }
    }

    #[inline(always)]
    pub(crate) fn push(&mut self, item: T) {
        if self.count < N {
            self.few[self.count] = item;
            self.count += 1;
        } else {
            self.push_many(item);
        }
    }

    #[cold]
    fn push_many(&mut self, item: T) {
        if self.many.is_empty() {
            self.many.reserve(4 * N);
            self.many.extend_from_slice(&self.few);
        }
        self.many.push(item);
    }
}

impl<T, const N: usize> std::ops::Deref for Few<T, N> {
    type Target = [T];

    #[inline(always)]
    fn deref(&self) -> &[T] {
        if self.many.is_empty() {
            &self.few[..self.count]
        } else {
            &self.many
        }
    }
}

impl<const N: usize> From<Vec<PatchId>> for Few<PatchId, N> {
    fn from(many: Vec<PatchId>) -> Few<PatchId, N> {
        Few {
            many,
            ..Few::new(PatchId(0))
        }
    }
}

impl<T: Copy, const N: usize> From<Few<T, N>> for Arc<[T]> {
    #[inline]
    fn from(items: Few<T, N>) -> Arc<[T]> {
        Arc::from(&*items)
    }
}

/// The members an agentset of one kind keeps, gathered one by one into the list the set
/// will hold, with room for `capacity` from the start.
pub(crate) enum Kept {
    Patches(Vec<PatchId>),
    Turtles(Vec<Who>),
    Links(Vec<LinkKey>),
}

impl Kept {
    pub(crate) fn new(kind: AgentKind, capacity: usize) -> Kept {
        match kind {
            AgentKind::Patches => Kept::Patches(Vec::with_capacity(capacity)),
            AgentKind::Links => Kept::Links(Vec::with_capacity(capacity)),
            _ => Kept::Turtles(Vec::with_capacity(capacity)),
        }
    }

    /// Keeps an agent of the set's kind; one of another kind is passed over, as
    /// [`fixed_set`] passes over it.
    #[inline]
    pub(crate) fn push(&mut self, agent: Agent) {
        match (self, agent) {
            (Kept::Patches(v), Agent::Patch(p)) => v.push(p),
            (Kept::Turtles(v), Agent::Turtle(w)) => v.push(w),
            (Kept::Links(v), Agent::Link(k)) => v.push(k),
            _ => {}
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        match self {
            Kept::Patches(v) => v.is_empty(),
            Kept::Turtles(v) => v.is_empty(),
            Kept::Links(v) => v.is_empty(),
        }
    }

    pub(crate) fn into_set(self) -> AgentSet {
        match self {
            Kept::Patches(v) => AgentSet::PatchList(Arc::from(v)),
            Kept::Turtles(v) => AgentSet::TurtleList(Arc::from(v)),
            Kept::Links(v) => AgentSet::LinkList(Arc::from(v)),
        }
    }
}

/// The number of agents `min-n-of` and `max-n-of` are asked for, or the error when it is
/// negative.
pub(crate) fn how_many(prim: Prim, n: f64) -> Result<usize> {
    if n < 0.0 {
        return Err(Error::runtime(format!(
            "First input to {} can't be negative.",
            prim.name()
        )));
    }
    Ok(n as usize)
}

pub(crate) fn fixed_set(kind: AgentKind, agents: Vec<Agent>) -> AgentSet {
    match kind {
        AgentKind::Patches => AgentSet::PatchList(Arc::from(
            agents
                .into_iter()
                .filter_map(|a| match a {
                    Agent::Patch(p) => Some(p),
                    _ => None,
                })
                .collect::<Vec<PatchId>>(),
        )),
        AgentKind::Links => AgentSet::LinkList(Arc::from(
            agents
                .into_iter()
                .filter_map(|a| match a {
                    Agent::Link(k) => Some(k),
                    _ => None,
                })
                .collect::<Vec<LinkKey>>(),
        )),
        _ => AgentSet::TurtleList(Arc::from(
            agents
                .into_iter()
                .filter_map(|a| match a {
                    Agent::Turtle(w) => Some(w),
                    _ => None,
                })
                .collect::<Vec<Who>>(),
        )),
    }
}

/// A condition that `with`, `all?` and `one-of ... with` evaluate for each member, read
/// once: comparisons with `=`, `!=`, `<`, `>`, `<=` or `>=` (an agent variable on either
/// side read directly, anything else evaluated), and agent variables alone, joined by `and`,
/// `or` and `not`. Each member's test takes the steps evaluating the condition takes, in the
/// same order and with the same errors, without going through the evaluator for each part;
/// anything else is evaluated.
enum Test<'n> {
    /// An agent variable alone, which must be true or false.
    Var(AgentVar),
    Not(Box<Test<'n>>),
    And(Box<Test<'n>>, Box<Test<'n>>),
    Or(Box<Test<'n>>, Box<Test<'n>>),
    /// `=` (or with `ne`, `!=`).
    Equal {
        ne: bool,
        a: Operand<'n>,
        b: Operand<'n>,
    },
    /// `<`, `>`, `<=` or `>=`.
    Order {
        prim: Prim,
        a: Operand<'n>,
        b: Operand<'n>,
    },
    Other(&'n Node),
}

enum Operand<'n> {
    Var(AgentVar),
    /// Anything else, evaluated: each side of a comparison is evaluated once, in order, as
    /// the comparison itself would.
    Other(&'n Node),
}

impl<'n> Test<'n> {
    fn of(node: &'n Node) -> Test<'n> {
        let operand = |n: &'n Node| match n {
            Node::Var(v) => Operand::Var(*v),
            _ => Operand::Other(n),
        };
        match node {
            Node::Var(v) => Test::Var(*v),
            Node::Prim(Prim::Not, args) if args.len() == 1 => {
                Test::Not(Box::new(Test::of(&args[0])))
            }
            Node::Prim(p @ (Prim::And | Prim::Or), args) if args.len() == 2 => {
                let (l, r) = (Box::new(Test::of(&args[0])), Box::new(Test::of(&args[1])));
                if *p == Prim::And {
                    Test::And(l, r)
                } else {
                    Test::Or(l, r)
                }
            }
            Node::Prim(p @ (Prim::Eq | Prim::Ne), args) if args.len() == 2 => Test::Equal {
                ne: *p == Prim::Ne,
                a: operand(&args[0]),
                b: operand(&args[1]),
            },
            Node::Prim(p @ (Prim::Lt | Prim::Gt | Prim::Le | Prim::Ge), args)
                if args.len() == 2 =>
            {
                Test::Order {
                    prim: *p,
                    a: operand(&args[0]),
                    b: operand(&args[1]),
                }
            }
            _ => Test::Other(node),
        }
    }
}

/// `self`: the agent running the code, or the error for the observer.
pub(crate) fn self_value(agent: Agent) -> Result<Value> {
    match agent {
        Agent::Observer => Err(Error::runtime("Only turtles, patches and links have SELF.")),
        a => Ok(agent_value(a)),
    }
}

/// An offset in whole patches, when it is one and small enough for a patch's coordinates plus it
/// to be exact.
#[inline]
fn whole_offset(d: f64) -> Option<i32> {
    let whole = d as i32;
    (f64::from(whole) == d && whole.unsigned_abs() < 1 << 24).then_some(whole)
}

impl Machine<'_> {
    /// Whether the agent of `env` passes the test; a value that isn't true or false is an
    /// error of `parent`, the primitive the test's value goes to, as it would be.
    fn passes(&mut self, test: &Test, parent: Prim, env: Env) -> Result<bool> {
        match test {
            Test::Var(v) => {
                let value = self.get_var(*v, env.agent)?;
                self.bool_cond(parent, &value, env.agent)
            }
            Test::Not(inner) => Ok(!self.passes(inner, Prim::Not, env)?),
            Test::And(l, r) => {
                Ok(self.passes(l, Prim::And, env)? && self.passes(r, Prim::And, env)?)
            }
            Test::Or(l, r) => Ok(self.passes(l, Prim::Or, env)? || self.passes(r, Prim::Or, env)?),
            Test::Equal { ne, a, b } => {
                let a = self.test_operand(a, env)?;
                let b = self.test_operand(b, env)?;
                Ok(super::math::equal(self.world, &a, &b) != *ne)
            }
            Test::Order { prim, a, b } => {
                let a = self.test_operand(a, env)?;
                let b = self.test_operand(b, env)?;
                super::math::ordered(self.world, *prim, &a, &b)
            }
            Test::Other(node) => {
                let value = self.eval(node, env)?;
                self.bool_cond(parent, &value, env.agent)
            }
        }
    }

    fn test_operand(&mut self, operand: &Operand, env: Env) -> Result<Value> {
        match operand {
            Operand::Var(v) => self.get_var(*v, env.agent),
            Operand::Other(node) => self.eval(node, env),
        }
    }
}

/// `neighbors` or `neighbors4` as the only input, which `one-of` draws among without making
/// the agentset.
fn neighbors_arg(args: &[Node]) -> Option<Prim> {
    match args {
        [Node::Prim(p @ (Prim::Neighbors | Prim::Neighbors4), none)] if none.is_empty() => Some(*p),
        _ => None,
    }
}

/// Whether the only input is `s with [p]`, which `count` counts without making the agentset.
fn counts_with(args: &[Node]) -> bool {
    matches!(args, [Node::Prim(Prim::With, inner)] if inner.len() == 2)
}

/// Whether the only input is `turtles-here` or `<breeds>-here`, or `turtles-on` or
/// `<breeds>-on` something, which `count` and `any?` count without making the agentset.
fn counts_here(args: &[Node]) -> bool {
    match args {
        [Node::Prim(Prim::TurtlesHere(_), inner)] => inner.is_empty(),
        [Node::Prim(Prim::TurtlesOn(_) | Prim::TurtlesOnEach(_), inner)] => inner.len() == 1,
        _ => false,
    }
}

pub(crate) fn breed_filter(world: &crate::world::World, breed: BreedId, who: Who) -> bool {
    breed == BreedId::TURTLES || world.turtle_breed(who) == Some(breed)
}

/// A whole coordinate brought into the world, or `None` past an edge that doesn't wrap.
fn wrap_whole(c: i32, min: i32, size: i32, wraps: bool) -> Option<i32> {
    let offset = c - min;
    if (0..size).contains(&offset) {
        Some(c)
    } else if wraps {
        Some(min + offset.rem_euclid(size))
    } else {
        None
    }
}

/// The patches of the square of half-width `reach` around the patch at `(cx, cy)` that exist,
/// once each, in patch order (rows from the top, left to right): a world that wraps brings
/// the square's far side round, one that doesn't drops what is off the edge. The set is the
/// product of its columns and its rows, so they are found (a few numbers each, sorted and
/// made distinct) and combined in order, with no sort of the patches.
fn square_patches(t: &Topology, cx: i32, cy: i32, reach: i32) -> Vec<PatchId> {
    let mut columns: Vec<u32> = Vec::with_capacity((2 * reach + 1) as usize);
    let mut rows: Vec<u32> = Vec::with_capacity((2 * reach + 1) as usize);
    for d in -reach..=reach {
        if let Some(x) = wrap_whole(cx + d, t.min_pxcor, t.width(), t.wrap_x) {
            columns.push((x - t.min_pxcor) as u32);
        }
        if let Some(y) = wrap_whole(cy + d, t.min_pycor, t.height(), t.wrap_y) {
            rows.push((t.max_pycor - y) as u32);
        }
    }
    columns.sort_unstable();
    columns.dedup();
    rows.sort_unstable();
    rows.dedup();
    let width = t.width() as u32;
    let mut region = Vec::with_capacity(columns.len() * rows.len());
    for row in rows {
        region.extend(columns.iter().map(|c| PatchId(row * width + c)));
    }
    region
}

impl Machine<'_> {
    pub(crate) fn eval_agents(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        use Prim::*;
        Ok(match prim {
            Turtles => Value::AgentSet(AgentSet::Turtles),
            Patches => Value::AgentSet(AgentSet::Patches),
            Links => Value::AgentSet(AgentSet::Links),
            BreedSet(b) => Value::AgentSet(self.world.breed_set(b)),
            NoTurtles => Value::AgentSet(fixed_set(AgentKind::Turtles, Vec::new())),
            NoPatches => Value::AgentSet(fixed_set(AgentKind::Patches, Vec::new())),
            NoLinks => Value::AgentSet(fixed_set(AgentKind::Links, Vec::new())),
            Turtle | BreedTurtle(_) => self.turtle_by_who(prim, args, env)?,
            Patch => {
                let x = self.number_arg(prim, args, 0, env)?;
                let y = self.number_arg(prim, args, 1, env)?;
                match self.world.topology().patch_at_point(x, y) {
                    Some(p) => Value::Patch(p),
                    None => Value::Nobody,
                }
            }
            SelfAgent => self_value(env.agent)?,
            // As a reporter, the check of the one an anonymous reporter is given.
            CheckAgent(who) => {
                crate::eval::refuse_agent_running(env.agent, who)?;
                self.eval(&args[0], env)?
            }
            ForAgents(who) => {
                let value = self.eval(&args[0], env)?;
                crate::eval::refuse_agent(&value, who)?;
                value
            }
            Myself => match env.myself {
                Some(a) if a != Agent::Observer => agent_value(a),
                _ => {
                    return Err(Error::runtime("There is no agent for MYSELF to refer to."));
                }
            },
            Other => self.other_agents(prim, args, env)?,
            With | OtherWith | AnyWith | AnyOtherWith => self.with_condition(prim, args, env)?,
            PatchColumn | PatchRow => self.patch_column_or_row(prim, args, env)?,
            NeighborSum(var) | NeighborSum4(var) => self.neighbor_sum(prim, var, env)?,
            Of => self.of_reporter(prim, args, env)?,
            Count if counts_with(args) => self.count_with(args, env)?,
            Count | Any if counts_here(args) => {
                let n = self.count_here(args, env, prim == Any)?;
                if prim == Any {
                    Value::Boolean(n > 0)
                } else {
                    Value::Number(n as f64)
                }
            }
            Count | Any if neighbors_arg(args).is_some() => {
                self.count_or_any_neighbors(prim, args, env)?
            }
            Count => {
                let set = self.agentset_arg(prim, args, 0, env)?;
                Value::Number(self.world.count(&set) as f64)
            }
            Any => {
                let set = self.agentset_arg(prim, args, 0, env)?;
                Value::Boolean(self.world.count(&set) > 0)
            }
            All => self.all_pass(prim, args, env)?,
            OneOf if neighbors_arg(args).is_some() => self.one_of_neighbors(args, env)?,
            OneOf => self.one_of(prim, args, env)?,
            OneOfWith => self.one_of_with(args, env)?,
            NOf | UpToNOf => self.n_of(prim, args, env)?,
            MaxOneOf | MinOneOf => {
                let set = self.agentset_arg(prim, args, 0, env)?;
                let key = reporter(args, 1)?;
                self.best_one_of(prim == MaxOneOf, &set, key, env)?
            }
            WithMax | WithMin => self.with_max_or_min(prim, args, env)?,
            TurtlesHere(breed) => self.turtles_here(prim, breed, env)?,
            TurtlesAt(breed) => self.turtles_at(prim, breed, args, env)?,
            TurtlesOn(breed) | TurtlesOnEach(breed) => {
                let target = self.arg(args, 0, env)?;
                let patches = self.patches_under(prim, &target)?;
                let found = self.turtles_on_patches(&patches, breed);
                Value::AgentSet(fixed_set(AgentKind::Turtles, found))
            }
            Neighbors | Neighbors4 => {
                let p = self.here(prim, env)?;
                let mut around = [PatchId(0); 8];
                let n = self.neighbors_into(p, prim == Neighbors, &mut around);
                Value::AgentSet(AgentSet::PatchList(Arc::from(&around[..n])))
            }
            InRadius => {
                let set = self.agentset_arg(prim, args, 0, env)?;
                let r = self.number_arg(prim, args, 1, env)?;
                Value::AgentSet(self.in_radius(prim, &set, r, env)?)
            }
            TurtleSet | PatchSet => self.turtle_or_patch_set(prim, args, env)?,
            AtPoints => self.at_points(prim, args, env)?,
            IsBreed(b) => {
                let v = self.arg(args, 0, env)?;
                Value::Boolean(match v {
                    Value::Turtle(w) => self.world.turtle_breed(w) == Some(b),
                    Value::Link(k) => {
                        self.world.link_alive(k) && self.world.current_link(k).breed == b
                    }
                    _ => false,
                })
            }
            MinNOf | MaxNOf => self.min_or_max_n_of(prim, args, env)?,
            InCone => {
                let set = self.agentset_arg(prim, args, 0, env)?;
                let r = self.number_arg(prim, args, 1, env)?;
                let angle = self.number_arg(prim, args, 2, env)?;
                self.in_cone(prim, &set, r, angle, env)?
            }
            WhoAreNot => self.who_are_not(prim, args, env)?,
            _ => unreachable!("{prim:?} is not an agent reporter"),
        })
    }

    fn turtle_by_who(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        use Prim::*;
        // NetLogo's answers, recorded: a fraction is an error, a negative number or
        // one no turtle has is nobody, and a turtle of another breed is an error.
        let n = self.number_arg(prim, args, 0, env)?;
        if n.fract() != 0.0 {
            return Err(Error::runtime(format!(
                "{} is not an integer",
                crate::dump::number(n)
            )));
        }
        let who = Who(n as u32);
        if n < 0.0 || !self.world.turtle_alive(who) {
            return Ok(Value::Nobody);
        }
        if let BreedTurtle(b) = prim
            && self.world.turtle_breed(who) != Some(b)
        {
            let shown = crate::dump::dump(self.world, &Value::Turtle(who), false);
            return Err(Error::runtime(format!(
                "{} is not a {}",
                shown.trim_start_matches('(').trim_end_matches(')'),
                self.world.layout().breed(b).singular.to_uppercase()
            )));
        }
        Ok(Value::Turtle(who))
    }

    fn other_agents(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        let set = self.agentset_arg(prim, args, 0, env)?;
        Ok(self.others_in(&set, env.agent))
    }

    /// The members of a set but `asker`, for `other`.
    pub(crate) fn others_in(&self, set: &AgentSet, asker: Agent) -> Value {
        // A list of turtles (`other turtles-here`) is filtered as it is, without
        // listing its members as agents first.
        if let AgentSet::TurtleList(whos) = set {
            let kept: Vec<Who> = whos
                .iter()
                .copied()
                .filter(|w| self.world.turtle_alive(*w) && Agent::Turtle(*w) != asker)
                .collect();
            return Value::AgentSet(AgentSet::TurtleList(Arc::from(kept)));
        }
        let asker = self.world.current(asker);
        let members: Vec<Agent> = self
            .world
            .members(set)
            .into_iter()
            .filter(|a| *a != asker)
            .collect();
        Value::AgentSet(fixed_set(set.kind(), members))
    }

    fn with_condition(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        use Prim::*;
        let set = self.agentset_arg(With, args, 0, env)?;
        let condition = reporter(args, 1)?;
        let skip = matches!(prim, OtherWith | AnyOtherWith).then_some(env.agent);
        let first = matches!(prim, AnyWith | AnyOtherWith);
        let kept = self.passing(&set, condition, env, skip, first)?;
        Ok(if first {
            Value::Boolean(!kept.is_empty())
        } else {
            Value::AgentSet(fixed_set(set.kind(), kept))
        })
    }

    fn patch_column_or_row(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        use Prim::*;
        let v = self.number_arg(With, args, 0, env)?;
        let t = self.world.topology();
        let mut found = Vec::new();
        if v.fract() == 0.0 {
            // Outside i32 the coordinate is off the world anyway.
            let c = v.clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32;
            if prim == PatchColumn {
                for y in t.min_pycor..=t.max_pycor {
                    found.extend(t.patch_id(c, y).map(Agent::Patch));
                }
            } else {
                for x in t.min_pxcor..=t.max_pxcor {
                    found.extend(t.patch_id(x, c).map(Agent::Patch));
                }
            }
        }
        Ok(Value::AgentSet(fixed_set(AgentKind::Patches, found)))
    }

    fn neighbor_sum(&mut self, prim: Prim, var: crate::world::PatchVar, env: Env) -> Result<Value> {
        use Prim::*;
        let eight = matches!(prim, NeighborSum(_));
        let p = self.here(if eight { Neighbors } else { Neighbors4 }, env)?;
        let mut sum = 0.0;
        let mut around = [PatchId(0); 8];
        let len = self.neighbors_into(p, eight, &mut around);
        for &n in &around[..len] {
            match self.world.get_patch(n, var) {
                Value::Number(x) => sum += x,
                other => {
                    return Err(Error::runtime(format!(
                        "Can't find the sum of a list that contains non-numbers: {} is a {}.",
                        crate::dump::dump(self.world, &other, true),
                        other.type_name()
                    )));
                }
            }
        }
        Ok(Value::Number(super::math::checked(sum)?))
    }

    fn of_reporter(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        let what = reporter(args, 0)?;
        Ok(match self.arg(args, 1, env)? {
            Value::AgentSet(set) => {
                let walk = self.world.walk(&set);
                let mut values = Vec::with_capacity(walk.len());
                crate::world::walk_each!(self.world, walk, |a| {
                    values.push(self.eval_as(a, what, env)?);
                });
                Value::list(values)
            }
            other => {
                // NetLogo names the kinds of agent the reporter can run for: "OF expected
                // input to be a turtle agentset or turtle but got NOBODY instead." for
                // `[who] of nobody`, "a link agentset or link" for `[end1] of nobody`.
                if other.agent().is_none()
                    && let Some(expected) = crate::eval::of_expected(what)
                {
                    return Err(self.type_error(prim, expected, &other));
                }
                let a = self.single_agent(prim, &other)?;
                self.eval_as(a, what, env)?
            }
        })
    }

    /// `count (s with [p])`: the members that pass, counted without the agentset.
    fn count_with(&mut self, args: &[Node], env: Env) -> Result<Value> {
        use Prim::*;
        let Some(Node::Prim(_, inner)) = args.first() else {
            unreachable!("counts_with checked the input");
        };
        let set = self.agentset_arg(With, inner, 0, env)?;
        let condition = reporter(inner, 1)?;
        let mut n = 0usize;
        self.each_passing(&set, condition, env, None, |_| {
            n += 1;
            true
        })?;
        Ok(Value::Number(n as f64))
    }

    /// `count neighbors` and `any? neighbors4`: the neighbors counted without the
    /// agentset.
    fn count_or_any_neighbors(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        use Prim::*;
        let around = neighbors_arg(args).unwrap_or(Neighbors);
        let p = self.here(around, env)?;
        let n = self.world.topology().neighbor_count(p, around == Neighbors);
        Ok(if prim == Count {
            Value::Number(n as f64)
        } else {
            Value::Boolean(n > 0)
        })
    }

    fn all_pass(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        let set = self.agentset_arg(prim, args, 0, env)?;
        let condition = Test::of(reporter(args, 1)?);
        for a in self.world.members(&set) {
            if !self.passes(&condition, prim, env.with_agent(a))? {
                return Ok(Value::Boolean(false));
            }
        }
        Ok(Value::Boolean(true))
    }

    /// `one-of neighbors` and `one-of neighbors4`: the same draw among the neighbors
    /// in the same order, without making the agentset.
    fn one_of_neighbors(&mut self, args: &[Node], env: Env) -> Result<Value> {
        use Prim::*;
        let around = neighbors_arg(args).unwrap_or(Neighbors);
        let p = self.here(around, env)?;
        let mut ids = [PatchId(0); 8];
        let n = self.neighbors_into(p, around == Neighbors, &mut ids);
        Ok(match random::one_of(self.world.rng(), n) {
            Some(i) => agent_value(Agent::Patch(ids[i])),
            None => Value::Nobody,
        })
    }

    fn one_of(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        let v = self.arg(args, 0, env)?;
        self.one_of_value(prim, v)
    }

    /// `one-of` a list or an agentset already worked out.
    pub(crate) fn one_of_value(&mut self, prim: Prim, v: Value) -> Result<Value> {
        Ok(match v {
            Value::List(items) => match random::one_of(self.world.rng(), items.len()) {
                Some(i) => items[i].clone(),
                None => return Err(Error::runtime("ONE-OF got an empty list as input.")),
            },
            // All the patches, or a fixed list of them, are picked from by place without
            // listing them (patches never die): Rock Paper Scissors asks `one-of patches`
            // once for each patch every tick.
            Value::AgentSet(AgentSet::Patches) => {
                let n = self.world.patch_count();
                match random::one_of(self.world.rng(), n) {
                    Some(i) => agent_value(Agent::Patch(PatchId(i as u32))),
                    None => Value::Nobody,
                }
            }
            Value::AgentSet(AgentSet::PatchList(ids)) => {
                match random::one_of(self.world.rng(), ids.len()) {
                    Some(i) => agent_value(Agent::Patch(ids[i])),
                    None => Value::Nobody,
                }
            }
            // All the turtles, or a breed: the draw is among as many as the world counts,
            // which is as many as it lists, and the one drawn is found by its place without
            // listing the rest (Hydrogen Gas Production asks `one-of` of a breed for each
            // of its molecules).
            Value::AgentSet(set) if matches!(set, AgentSet::Turtles | AgentSet::TurtleBreed(_)) => {
                let n = self.world.count(&set);
                debug_assert_eq!(n, self.world.members(&set).len());
                match random::one_of(self.world.rng(), n) {
                    Some(i) => match self.world.nth_turtle(&set, i) {
                        Some(w) => agent_value(Agent::Turtle(w)),
                        // Not reached while the count and the list agree; the list's
                        // member at that place otherwise.
                        None => self
                            .world
                            .members(&set)
                            .get(i)
                            .map_or(Value::Nobody, |a| agent_value(*a)),
                    },
                    None => Value::Nobody,
                }
            }
            // A list of turtles: the living ones counted, and the one drawn found among them.
            Value::AgentSet(AgentSet::TurtleList(whos)) => {
                let n = self.world.living(&whos).count();
                match random::one_of(self.world.rng(), n) {
                    Some(i) if n == whos.len() => agent_value(Agent::Turtle(whos[i])),
                    Some(i) => self
                        .world
                        .living(&whos)
                        .nth(i)
                        .map_or(Value::Nobody, |w| agent_value(Agent::Turtle(w))),
                    None => Value::Nobody,
                }
            }
            Value::AgentSet(set) => {
                let members = self.world.members(&set);
                match random::one_of(self.world.rng(), members.len()) {
                    Some(i) => agent_value(members[i]),
                    None => Value::Nobody,
                }
            }
            other => return Err(self.type_error(prim, "a list or agentset", &other)),
        })
    }

    fn one_of_with(&mut self, args: &[Node], env: Env) -> Result<Value> {
        use Prim::*;
        let set = self.agentset_arg(With, args, 0, env)?;
        let condition = Test::of(reporter(args, 1)?);
        let mut walk = self.world.walk(&set);
        while let Some(a) = self.world.walk_next(&mut walk) {
            if self.passes(&condition, With, env.with_agent(a))? {
                return Ok(agent_value(a));
            }
        }
        Ok(Value::Nobody)
    }

    fn n_of(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        use Prim::*;
        let n = self.number_arg(prim, args, 0, env)?;
        let n = random::n_of_count(n, prim == UpToNOf)?;
        Ok(match self.arg(args, 1, env)? {
            Value::List(items) => {
                let n = if prim == UpToNOf {
                    n.min(items.len())
                } else {
                    n
                };
                // A whole list is itself, with no draws, in NetLogo 7.0.4 (`n-of 5` and
                // `up-to-n-of 9` of a list of 5, measured); a part of it is chosen.
                if n == items.len() {
                    return Ok(Value::List(items));
                }
                // NetLogo's words, recorded; no plural is made ("1 random items").
                if n > items.len() {
                    return Err(Error::runtime(format!(
                        "Requested {n} random items from a list of length {}.",
                        items.len()
                    )));
                }
                let picked = random::n_of(self.world.rng(), n, items.len())?;
                Value::list(picked.into_iter().map(|i| items[i].clone()).collect())
            }
            Value::AgentSet(set) => {
                // All the turtles or patches are counted and picked from without being listed.
                let members = match set {
                    AgentSet::Turtles | AgentSet::Patches => None,
                    _ => Some(self.world.members(&set)),
                };
                let len = members
                    .as_ref()
                    .map_or_else(|| self.world.count(&set), Vec::len);
                // `up-to-n-of` of at least the agentset's count is the agentset itself
                // (`up-to-n-of 9 turtles` prints `turtles`, and a turtle running `ask`
                // over it is refused as over `turtles`), with no draws; `n-of` of all of
                // it draws once per member and makes a new set, as any other n-of
                // (NetLogo 7.0.4, measured).
                if prim == UpToNOf && n >= len {
                    return Ok(Value::AgentSet(set));
                }
                if n > len {
                    return Err(Error::runtime(format!(
                        "Requested {n} random agents from a set of only {len} agents."
                    )));
                }
                let picked = random::n_of_agents(self.world.rng(), n, len)?;
                let picked = match members {
                    Some(members) => picked.into_iter().map(|i| members[i]).collect(),
                    None => self.world.members_at(&set, &picked),
                };
                Value::AgentSet(fixed_set(set.kind(), picked))
            }
            // NetLogo 7.0.4's `up-to-n-of` reports the exception it should throw for a
            // second input that is neither (a number, `nobody`), as the object itself,
            // which prints and joins as this text (probed); `n-of` throws.
            _ if prim == UpToNOf => Value::string("<ArgumentTypeException>"),
            other => return Err(self.type_error(prim, "a list or agentset", &other)),
        })
    }

    fn with_max_or_min(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        use Prim::*;
        let set = self.agentset_arg(prim, args, 0, env)?;
        let key = reporter(args, 1)?;
        let mut values = Vec::new();
        for a in self.world.members(&set) {
            // A value that is not a number takes no part, as for `max-one-of` (NetLogo
            // 7.0.4, probed with TRUE/FALSE, text, lists and `nobody`).
            if let Value::Number(n) = self.eval_as(a, key, env)? {
                values.push((a, n));
            }
        }
        let best = values
            .iter()
            .map(|(_, v)| *v)
            .fold(None, |b: Option<f64>, v| {
                Some(b.map_or(v, |b| {
                    if (prim == WithMax && v > b) || (prim == WithMin && v < b) {
                        v
                    } else {
                        b
                    }
                }))
            });
        let kept = values
            .into_iter()
            .filter(|(_, v)| Some(*v) == best)
            .map(|(a, _)| a)
            .collect();
        Ok(Value::AgentSet(fixed_set(set.kind(), kept)))
    }

    fn turtles_here(&mut self, prim: Prim, breed: BreedId, env: Env) -> Result<Value> {
        let p = self.here(prim, env)?;
        let found: Vec<Who> = self
            .world
            .turtles_on(p)
            .iter()
            .copied()
            .filter(|w| breed_filter(self.world, breed, *w))
            .collect();
        Ok(Value::AgentSet(AgentSet::TurtleList(Arc::from(found))))
    }

    fn turtles_at(&mut self, prim: Prim, breed: BreedId, args: &[Node], env: Env) -> Result<Value> {
        let dx = self.number_arg(prim, args, 0, env)?;
        let dy = self.number_arg(prim, args, 1, env)?;
        Ok(match self.patch_at(prim, env, dx, dy)? {
            Some(p) => {
                let found = self.turtles_on_patches(&[p], breed);
                Value::AgentSet(fixed_set(AgentKind::Turtles, found))
            }
            None => Value::AgentSet(fixed_set(AgentKind::Turtles, Vec::new())),
        })
    }

    fn turtle_or_patch_set(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        use Prim::*;
        let kind = if prim == TurtleSet {
            AgentKind::Turtles
        } else {
            AgentKind::Patches
        };
        let mut found = Distinct::default();
        for i in 0..args.len() {
            let v = self.arg(args, i, env)?;
            self.collect_agents(prim, kind, &v, &mut found)?;
        }
        Ok(Value::AgentSet(fixed_set(kind, found.agents)))
    }

    fn at_points(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        // The members on the patches at the offsets `[dx dy]` from the agent (from
        // 0 0 for the observer), point by point, each patch once; turtles on each
        // patch in the order they arrived. Sugarscape 3 matches its recording in this
        // order.
        let set = self.agentset_arg(prim, args, 0, env)?;
        let points = self.list_arg(prim, args, 1, env)?;
        let origin = match env.agent {
            Agent::Observer => (0.0, 0.0),
            a => self.position(prim, a)?,
        };
        let t = *self.world.topology();
        let mut patches: Vec<PatchId> = Vec::new();
        for point in points.iter() {
            let offset = match point {
                Value::List(xy) if xy.len() == 2 => xy[0].as_number().zip(xy[1].as_number()),
                _ => None,
            };
            let Some((dx, dy)) = offset else {
                return Err(Error::runtime(format!(
                    "Invalid list of points: {}",
                    crate::dump::dump(self.world, &Value::List(points.clone()), true)
                )));
            };
            if let Some(p) = t.patch_at_point(origin.0 + dx, origin.1 + dy)
                && !patches.contains(&p)
            {
                patches.push(p);
            }
        }
        let found: Vec<Agent> = match &set {
            AgentSet::Patches => patches.into_iter().map(Agent::Patch).collect(),
            AgentSet::PatchList(ids) => patches
                .into_iter()
                .filter(|p| ids.contains(p))
                .map(Agent::Patch)
                .collect(),
            AgentSet::Turtles => self.turtles_on_patches(&patches, BreedId::TURTLES),
            AgentSet::TurtleBreed(b) => self.turtles_on_patches(&patches, *b),
            AgentSet::TurtleList(whos) => self
                .turtles_on_patches(&patches, BreedId::TURTLES)
                .into_iter()
                .filter(|a| matches!(a, Agent::Turtle(w) if whos.contains(w)))
                .collect(),
            _ => {
                return Err(self.type_error(
                    prim,
                    "a turtle agentset or patch agentset",
                    &Value::AgentSet(set.clone()),
                ));
            }
        };
        Ok(Value::AgentSet(fixed_set(set.kind(), found)))
    }

    fn min_or_max_n_of(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        let n = self.number_arg(prim, args, 0, env)?;
        let n = how_many(prim, n)?;
        let set = self.agentset_arg(prim, args, 1, env)?;
        let key = reporter(args, 2)?;
        self.n_of_best(prim, n, &set, &|m, a| m.eval_as(a, key, env))
    }

    /// `min-n-of` and `max-n-of` with everything worked out but each member's value.
    pub(crate) fn n_of_best(
        &mut self,
        prim: Prim,
        n: usize,
        set: &AgentSet,
        key: &dyn Fn(&mut Machine<'_>, Agent) -> Result<Value>,
    ) -> Result<Value> {
        let living = self.world.count(set);
        if n > living {
            return Err(Error::runtime(format!(
                "Requested {n} random agents from a set of only {living} agents."
            )));
        }
        // Each agent's value, in the shuffled order `of` uses; then the agents by
        // value, those with the same value in that order, until there are `n`.
        let mut walk = self.world.walk(set);
        let mut found: Vec<(f64, Agent)> = Vec::new();
        while let Some(agent) = self.world.walk_next(&mut walk) {
            if let Value::Number(v) = key(self, agent)? {
                found.push((v, agent));
            }
        }
        // The sorts keep the order of those with the same value.
        if prim == Prim::MaxNOf {
            found.sort_by(|a, b| b.0.total_cmp(&a.0));
        } else {
            found.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        let chosen: Vec<Agent> = found.into_iter().take(n).map(|(_, a)| a).collect();
        Ok(Value::AgentSet(fixed_set(set.kind(), chosen)))
    }

    fn who_are_not(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        let set = self.agentset_arg(prim, args, 0, env)?;
        let other = self.arg(args, 1, env)?;
        let excluded: Vec<Agent> = match &other {
            Value::AgentSet(o) => self.world.members(o),
            v => match v.agent() {
                Some(a) => vec![a],
                None => {
                    return Err(self.type_error(prim, "an agent or agentset", v));
                }
            },
        };
        let kept = self
            .world
            .members(&set)
            .into_iter()
            .filter(|a| !excluded.contains(a))
            .collect();
        Ok(Value::AgentSet(fixed_set(set.kind(), kept)))
    }

    /// The members of a set for which a condition reports true, in the set's order. `skip` is
    /// passed over without running the condition for it, and with `first` the visit stops at
    /// the first member that passes.
    fn passing(
        &mut self,
        set: &AgentSet,
        condition: &Node,
        env: Env,
        skip: Option<Agent>,
        first: bool,
    ) -> Result<Vec<Agent>> {
        let mut kept = Vec::new();
        self.each_passing(set, condition, env, skip, |a| {
            kept.push(a);
            !first
        })?;
        Ok(kept)
    }

    /// Hands `pass` each member of `set` but `skip` for which `condition` holds, in the set's
    /// order, until it answers false.
    fn each_passing(
        &mut self,
        set: &AgentSet,
        condition: &Node,
        env: Env,
        skip: Option<Agent>,
        pass: impl FnMut(Agent) -> bool,
    ) -> Result<()> {
        let condition = Test::of(condition);
        self.each_passing_by(
            set,
            env,
            skip,
            &|m, e| m.passes(&condition, Prim::With, *e),
            pass,
        )
    }

    /// [`Machine::each_passing`] with the condition as a function of the agent's environment:
    /// the tree's [`Test`], or the condition compiled to a closure ([`crate::closure`]).
    pub(crate) fn each_passing_by(
        &mut self,
        set: &AgentSet,
        env: Env,
        skip: Option<Agent>,
        check: &dyn Fn(&mut Machine<'_>, &Env<'_>) -> Result<bool>,
        mut pass: impl FnMut(Agent) -> bool,
    ) -> Result<()> {
        // Patches, all of them or a list, and lists of turtles and links are visited in order
        // without listing them first as agents: the dead ones are passed over below.
        let listed = match set {
            AgentSet::Patches
            | AgentSet::PatchList(_)
            | AgentSet::TurtleList(_)
            | AgentSet::LinkList(_) => None,
            _ => Some(self.world.members(set)),
        };
        let count = match (&listed, set) {
            (Some(members), _) => members.len(),
            (None, AgentSet::PatchList(ids)) => ids.len(),
            (None, AgentSet::TurtleList(whos)) => whos.len(),
            (None, AgentSet::LinkList(links)) => links.len(),
            (None, _) => self.world.patch_count(),
        };
        let skip = skip.map(|a| self.world.current(a));
        for i in 0..count {
            let a = match (&listed, set) {
                (Some(members), _) => members[i],
                (None, AgentSet::PatchList(ids)) => Agent::Patch(ids[i]),
                (None, AgentSet::TurtleList(whos)) => Agent::Turtle(whos[i]),
                (None, AgentSet::LinkList(links)) => Agent::Link(self.world.current_link(links[i])),
                (None, _) => Agent::Patch(PatchId(i as u32)),
            };
            if Some(a) == skip || !self.world.agent_alive(a) {
                continue;
            }
            if check(self, &env.with_agent(a))? && !pass(a) {
                break;
            }
        }
        Ok(())
    }

    /// The agent among the set's members with the highest (or lowest) value of the reporter:
    /// the members are visited in the set's order, those tied for the best value are kept, and
    /// one of them is chosen with one draw, even when there is only one. Values that aren't
    /// numbers are passed over. Heatbugs (`max-one-of neighbors [temp]`) and Flocking
    /// (`min-one-of flockmates [distance myself]`) match their recordings only this way; a
    /// shuffled visit, or no draw for a single winner, does not.
    fn best_one_of(&mut self, max: bool, set: &AgentSet, key: &Node, env: Env) -> Result<Value> {
        let mut best: Option<f64> = None;
        let mut winners: Vec<Agent> = Vec::new();
        for a in self.world.members(set) {
            let v = self.eval_as(a, key, env)?;
            let Value::Number(n) = v else {
                continue;
            };
            match best {
                Some(b) if (max && n < b) || (!max && n > b) => {}
                Some(b) if n == b => winners.push(a),
                _ => {
                    best = Some(n);
                    winners.clear();
                    winners.push(a);
                }
            }
        }
        Ok(match random::one_of(self.world.rng(), winners.len()) {
            Some(i) => agent_value(winners[i]),
            None => Value::Nobody,
        })
    }

    /// `in-radius`: the members of the set within `r` of the agent running it, found patch by
    /// patch as NetLogo finds them, which decides their order (and so where the shuffles of
    /// `ask` and `of` start): the patches near the agent ([`Machine::radius_patches`]), and
    /// on each patch its turtles in the order they arrived. Flocking matches its recording in
    /// this order; in the set's own order it does not.
    pub(crate) fn in_radius(
        &mut self,
        prim: Prim,
        set: &AgentSet,
        r: f64,
        env: Env,
    ) -> Result<AgentSet> {
        if r < 0.0 {
            return Err(Error::runtime("IN-RADIUS cannot take a negative radius."));
        }
        let center = self.position(prim, env.agent)?;
        let here = self.here(prim, env)?;
        let candidates = self.radius_patches(center, here, r);
        match set {
            AgentSet::Turtles | AgentSet::TurtleBreed(_) | AgentSet::TurtleList(_) => {
                // A short list is searched as it is; a long one is hashed once.
                let hashed: Option<Listed> = match set {
                    AgentSet::TurtleList(whos) if whos.len() > 8 => {
                        Some(Listed::of(whos.iter().map(|w| w.0)))
                    }
                    _ => None,
                };
                let mut near = Few::<Who, 24>::new(Who(0));
                self.world
                    .each_turtle_near(&candidates, center, r, |breed, w| {
                        let member = match set {
                            AgentSet::Turtles => true,
                            AgentSet::TurtleBreed(b) => breed == *b,
                            AgentSet::TurtleList(whos) => match &hashed {
                                Some(h) => h.contains(w.0),
                                None => whos.contains(&w),
                            },
                            _ => false,
                        };
                        if member {
                            near.push(w);
                        }
                    });
                Ok(AgentSet::TurtleList(near.into()))
            }
            AgentSet::Patches | AgentSet::PatchList(_) => {
                let hashed: Option<Listed> = match set {
                    AgentSet::PatchList(ids) if ids.len() > 8 => {
                        Some(Listed::of(ids.iter().map(|p| p.0)))
                    }
                    _ => None,
                };
                let t = *self.world.topology();
                let mut found: Vec<PatchId> = Vec::new();
                for p in candidates.iter().copied() {
                    let listed = match set {
                        AgentSet::PatchList(ids) => match &hashed {
                            Some(h) => h.contains(p.0),
                            None => ids.contains(&p),
                        },
                        _ => true,
                    };
                    if listed {
                        let (x, y) = t.patch_coords(p);
                        if t.within((f64::from(x), f64::from(y)), center, r) {
                            found.push(p);
                        }
                    }
                }
                Ok(AgentSet::PatchList(Arc::from(found)))
            }
            _ => Err(crate::eval::unsupported("in-radius on links")),
        }
    }

    /// `turtles in-radius r`, or a breed's: the turtles that [`Machine::in_radius`] finds, but
    /// `skip`, with no set made of them.
    pub(crate) fn turtles_in_radius(
        &self,
        breed: BreedId,
        r: f64,
        env: Env,
        skip: Option<Agent>,
    ) -> Result<Few<Who, 24>> {
        let prim = Prim::InRadius;
        if r < 0.0 {
            return Err(Error::runtime("IN-RADIUS cannot take a negative radius."));
        }
        let center = self.position(prim, env.agent)?;
        let here = self.here(prim, env)?;
        let candidates = self.radius_patches(center, here, r);
        if self.world.breed_set(breed).kind() != AgentKind::Turtles {
            return Err(crate::eval::unsupported("in-radius on links"));
        }
        let mut near = Few::<Who, 24>::new(Who(0));
        let every = breed == BreedId::TURTLES;
        self.world.each_turtle_near(&candidates, center, r, |b, w| {
            if (every || b == breed) && skip != Some(Agent::Turtle(w)) {
                near.push(w);
            }
        });
        Ok(near)
    }

    /// `in-cone`: the members of `set` within `r` of the turtle and within half of `angle`
    /// either side of its heading, looking at each place an agent is shown in a world that
    /// wraps; the turtle's own place counts (the NetLogo Dictionary). Found patch by patch, as
    /// `in-radius` finds them.
    fn in_cone(
        &mut self,
        prim: Prim,
        set: &AgentSet,
        r: f64,
        angle: f64,
        env: Env,
    ) -> Result<Value> {
        let me = self.turtle(prim, env)?;
        let center = self.position(prim, env.agent)?;
        let heading = match self
            .world
            .get_turtle(me, crate::world::TurtleVar::Heading)?
        {
            Value::Number(h) => h,
            _ => 0.0,
        };
        let here = self.here(prim, env)?;
        let candidates = self.radius_patches(center, here, r);
        let t = *self.world.topology();
        let half = angle / 2.0;
        let (w, h) = (f64::from(t.width()), f64::from(t.height()));
        // The world's copies to look in: this one, those beside it, and those beyond when `r`
        // reaches past a whole world (NetLogo 7.0.4, measured: `tests/measured.rs` in the
        // native bridge). The first is no copy away, then come one before, one after, two
        // before.
        let reach = |wraps: bool, size: f64| match wraps {
            true => (r / size).ceil().clamp(1.0, 1e18) as i64,
            false => 0,
        };
        let away = |i: i64| (if i % 2 == 1 { -(i + 1) / 2 } else { i / 2 }) as f64;
        let (xs, ys) = (0..=2 * reach(t.wrap_x, w), 0..=2 * reach(t.wrap_y, h));
        // An offset along one axis longer than `r` is too far whatever the other is; below the
        // floor its square could be 0, so the distance decides.
        let too_far = |d: f64| d.abs() > r.max(1e-100);
        let in_cone = |p: (f64, f64)| {
            xs.clone().map(away).any(|kx| {
                let dx = p.0 + kx * w - center.0;
                !too_far(dx)
                    && ys.clone().map(away).any(|ky| {
                        let dy = p.1 + ky * h - center.1;
                        !too_far(dy)
                            && (dx * dx + dy * dy).sqrt() <= r
                            && super::turtles::heading_within(dx, dy, heading, half)
                    })
            })
        };
        let mut found = Vec::new();
        match set {
            AgentSet::Turtles | AgentSet::TurtleBreed(_) | AgentSet::TurtleList(_) => {
                let listed: Option<Listed> = match set {
                    AgentSet::TurtleList(whos) => Some(Listed::of(whos.iter().map(|w| w.0))),
                    _ => None,
                };
                for p in candidates.iter().copied() {
                    for &who in self.world.turtles_on(p) {
                        let member = match set {
                            AgentSet::Turtles => true,
                            AgentSet::TurtleBreed(b) => self.world.turtle_breed(who) == Some(*b),
                            _ => listed.as_ref().is_some_and(|l| l.contains(who.0)),
                        };
                        if member
                            && let Some(xy) = self.world.turtle_xy(who)
                            && in_cone(xy)
                        {
                            found.push(Agent::Turtle(who));
                        }
                    }
                }
            }
            AgentSet::Patches | AgentSet::PatchList(_) => {
                let listed: Option<Listed> = match set {
                    AgentSet::PatchList(ids) => Some(Listed::of(ids.iter().map(|p| p.0))),
                    _ => None,
                };
                for p in candidates.iter().copied() {
                    if listed.as_ref().is_none_or(|l| l.contains(p.0)) {
                        let (x, y) = t.patch_coords(p);
                        if in_cone((f64::from(x), f64::from(y))) {
                            found.push(Agent::Patch(p));
                        }
                    }
                }
            }
            _ => return Err(crate::eval::unsupported("in-cone on links")),
        }
        Ok(Value::AgentSet(fixed_set(set.kind(), found)))
    }

    /// The patches `in-radius` looks at, in NetLogo's order (research into its source): up to
    /// radius 1, the agent's patch then its neighbors; up to 2, those then the sixteen around
    /// them, ring by ring as listed below (or, in a world narrower than 5 or near an edge that
    /// doesn't wrap, the agent's patch, its neighbors clockwise from the north, then the
    /// neighbors of each of its neighbors in the same way, each patch once); beyond that,
    /// every patch of the square of half-width `trunc(r) + 1` around the agent's rounded
    /// position, in patch order.
    fn radius_patches(&self, center: (f64, f64), here: PatchId, r: f64) -> Few<PatchId, 25> {
        let t = *self.world.topology();
        // `here` and its eight neighbors in the order `neighbors` gives them.
        let mut out = Few::new(PatchId(0));
        if r <= 2.0 {
            let mut around = [PatchId(0); 8];
            let n = self.neighbors_into(here, true, &mut around);
            out.push(here);
            around[..n].iter().for_each(|p| out.push(*p));
        }
        if r <= 1.0 {
            return out;
        }
        if r <= 2.0 {
            let (x, y) = t.patch_coords(here);
            let narrow = (t.wrap_x && t.width() < 5) || (t.wrap_y && t.height() < 5);
            let near_edge = (!t.wrap_x && (x - t.min_pxcor < 2 || t.max_pxcor - x < 2))
                || (!t.wrap_y && (y - t.min_pycor < 2 || t.max_pycor - y < 2));
            if narrow || near_edge {
                // The agent's patch, its neighbors clockwise from the north, then the neighbors
                // of each of those, clockwise too, with the eight taken in the order
                // `neighbors` gives them (beside, then diagonal). `patches in-radius` shows
                // only the clockwise order; the order of the eight shows through turtles
                // standing on the corners two patches away (NetLogo 7.0.4, measured through the
                // order a seeded `ask` shuffles: `tests/in_radius_edge.rs`,
                // `tests/speed_risk.rs`, and `tests/measured.rs` in the native bridge).
                const CLOCKWISE: [(i32, i32); 8] = [
                    (0, 1),
                    (1, 1),
                    (1, 0),
                    (1, -1),
                    (0, -1),
                    (-1, -1),
                    (-1, 0),
                    (-1, 1),
                ];
                const NEIGHBORS: [(i32, i32); 8] = [
                    (0, 1),
                    (1, 0),
                    (0, -1),
                    (-1, 0),
                    (1, 1),
                    (1, -1),
                    (-1, -1),
                    (-1, 1),
                ];
                // A world a few patches across wraps onto itself: each patch is taken once.
                let mut out = Few::new(PatchId(0));
                out.push(here);
                let mut add_around = |p: PatchId| {
                    for (dx, dy) in CLOCKWISE {
                        if let Some(n) = t.patch_at_offset(p, dx, dy)
                            && !out.contains(&n)
                        {
                            out.push(n);
                        }
                    }
                };
                add_around(here);
                for (dx, dy) in NEIGHBORS {
                    if let Some(p) = t.patch_at_offset(here, dx, dy) {
                        add_around(p);
                    }
                }
                return out;
            }
            // The ring at distance 2: beyond each orthogonal neighbor, then around each
            // diagonal one.
            const RING: [(i32, i32); 16] = [
                (0, 2),
                (2, 0),
                (0, -2),
                (-2, 0),
                (1, 2),
                (2, 2),
                (2, 1),
                (2, -1),
                (2, -2),
                (1, -2),
                (-1, -2),
                (-2, -2),
                (-2, -1),
                (-2, 1),
                (-2, 2),
                (-1, 2),
            ];
            RING.iter()
                .filter_map(|(dx, dy)| t.patch_at_offset(here, *dx, *dy))
                .for_each(|p| out.push(p));
            return out;
        }
        let reach = r.trunc() as i32 + 1;
        let (cx, cy) = (
            super::math::round(center.0) as i32,
            super::math::round(center.1) as i32,
        );
        // A square wholly inside the world: its patches taken row by row from the top, left to
        // right, are already in patch order, with none twice (no sort, no dedup).
        if cx - reach >= t.min_pxcor
            && cx + reach <= t.max_pxcor
            && cy - reach >= t.min_pycor
            && cy + reach <= t.max_pycor
        {
            let width = t.width() as u32;
            let side = (2 * reach + 1) as usize;
            let mut region = Vec::with_capacity(side * side);
            for dy in (-reach..=reach).rev() {
                let row = (t.max_pycor - (cy + dy)) as u32;
                let first = row * width + (cx - reach - t.min_pxcor) as u32;
                region.extend((first..first + side as u32).map(PatchId));
            }
            return Few::from(region);
        }
        Few::from(square_patches(&t, cx, cy, reach))
    }

    /// The turtles on these patches, patch by patch, each patch's in the order they arrived.
    /// The patches `turtles-on` (and `<breeds>-on`) looks at: a patch, the patch a turtle is
    /// on, or those of an agentset's members, in the members' order: each once, or for
    /// [`Prim::TurtlesOnEach`] once for each member.
    pub(crate) fn patches_under(&self, prim: Prim, target: &Value) -> Result<Vec<PatchId>> {
        Ok(match target {
            Value::Patch(p) => vec![*p],
            Value::Turtle(w) => vec![self.turtle_patch(*w)?],
            Value::AgentSet(set) if matches!(prim, Prim::TurtlesOnEach(_)) => self
                .world
                .members(set)
                .into_iter()
                .map(|a| match a {
                    Agent::Patch(p) => Ok(p),
                    Agent::Turtle(w) => self.turtle_patch(w),
                    _ => Err(self.type_error(prim, "turtles or patches", target)),
                })
                .collect::<Result<_>>()?,
            Value::AgentSet(set) => {
                // Each patch once, where it is first met: looked for among those met so far
                // for a few members (as `neighbors` gives), noted in a table of the world's
                // patches for more.
                let members = self.world.members(set);
                let mut met = if members.len() > 16 {
                    vec![false; self.world.patch_count()]
                } else {
                    Vec::new()
                };
                let mut seen = Vec::with_capacity(members.len());
                for a in members {
                    let p = match a {
                        Agent::Patch(p) => p,
                        Agent::Turtle(w) => self.turtle_patch(w)?,
                        _ => {
                            return Err(self.type_error(prim, "turtles or patches", target));
                        }
                    };
                    let new = if met.is_empty() {
                        !seen.contains(&p)
                    } else {
                        !std::mem::replace(&mut met[p.0 as usize], true)
                    };
                    if new {
                        seen.push(p);
                    }
                }
                seen
            }
            other => return Err(self.type_error(prim, "an agent or agentset", other)),
        })
    }

    /// For `count` or `any?` of `turtles-here`, `<breeds>-here`, or `turtles-on` (and
    /// `<breeds>-on`), as [`counts_here`] finds them: how many turtles that set would have
    /// (with `any`, 0 or 1), without making it.
    fn count_here(&mut self, args: &[Node], env: Env, any: bool) -> Result<usize> {
        let (on, breed, inner) = match args.first() {
            Some(Node::Prim(p @ Prim::TurtlesHere(b), inner)) if inner.is_empty() => (*p, *b, None),
            Some(Node::Prim(p @ (Prim::TurtlesOn(b) | Prim::TurtlesOnEach(b)), inner))
                if inner.len() == 1 =>
            {
                (*p, *b, Some(inner))
            }
            _ => return Err(Error::runtime("expected turtles here or on")),
        };
        let count = |m: &Machine, p: PatchId| {
            let here = m.world.turtles_on(p).iter();
            let mut found = here.filter(|w| breed_filter(m.world, breed, **w));
            if any {
                usize::from(found.next().is_some())
            } else {
                found.count()
            }
        };
        let Some(inner) = inner else {
            let p = self.here(on, env)?;
            return Ok(count(self, p));
        };
        // `turtles-on neighbors` (and `neighbors4`): the turtles on each neighbor, which are
        // different patches, found without making the agentset or its list of patches.
        if let Some(around) = neighbors_arg(inner) {
            let p = self.here(around, env)?;
            let mut ids = [PatchId(0); 8];
            let k = self.neighbors_into(p, around == Prim::Neighbors, &mut ids);
            let mut n = 0;
            for q in &ids[..k] {
                n += count(self, *q);
                if any && n > 0 {
                    break;
                }
            }
            return Ok(n);
        }
        let target = self.arg(inner, 0, env)?;
        let patches = self.patches_under(on, &target)?;
        let mut n = 0;
        for p in patches {
            n += count(self, p);
            if any && n > 0 {
                break;
            }
        }
        Ok(n)
    }

    fn turtles_on_patches(&self, patches: &[PatchId], breed: BreedId) -> Vec<Agent> {
        let mut found = Vec::new();
        for p in patches {
            for w in self.world.turtles_on(*p) {
                if breed_filter(self.world, breed, *w) {
                    found.push(Agent::Turtle(*w));
                }
            }
        }
        found
    }

    /// A patch's neighbors in NetLogo's order: north, east, south, west, then for `neighbors`
    /// north-east, south-east, south-west and north-west. Past the edge of a world that
    /// doesn't wrap there is none. The order is the only one of the 24 for `neighbors4` that
    /// matches Rumor Mill's recording, and of the twelve orders tried for `neighbors`, the one
    /// that matches Heatbugs' setup (`face one-of neighbors` for 100 bugs).
    ///
    /// Writes them into `out` and gives how many there are.
    pub(crate) fn neighbors_into(&self, p: PatchId, eight: bool, out: &mut [PatchId; 8]) -> usize {
        self.world.neighbors_into(p, eight, out)
    }

    /// Where an agent is: a turtle's coordinates, a patch's center.
    pub(crate) fn position(&self, prim: Prim, agent: Agent) -> Result<(f64, f64)> {
        match agent {
            Agent::Turtle(w) => self
                .world
                .turtle_xy(w)
                .ok_or_else(|| crate::eval::dead(&self.world.dead_turtle_word(w))),
            Agent::Patch(p) => {
                let (x, y) = self.world.topology().patch_coords(p);
                Ok((f64::from(x), f64::from(y)))
            }
            // A link given as the agent to measure to (`distance myself` of a link), in NetLogo's
            // words; a link running the code is refused before ([`Prim::CheckAgent`]).
            Agent::Link(_) => Err(Error::runtime(
                "Expected a turtle or a patch but got a link.",
            )),
            other => Err(crate::eval::context_error(prim, other, "turtle or patch")),
        }
    }

    /// The patch `dx` and `dy` from an agent: from a turtle's exact position, or a patch's
    /// center.
    pub(crate) fn patch_at(
        &self,
        prim: Prim,
        env: Env,
        dx: f64,
        dy: f64,
    ) -> Result<Option<PatchId>> {
        if let Agent::Patch(p) = env.agent
            && let (Some(dx), Some(dy)) = (whole_offset(dx), whole_offset(dy))
        {
            return Ok(self.world.topology().patch_at_offset(p, dx, dy));
        }
        let (x, y) = self.position(prim, env.agent)?;
        Ok(self.world.topology().patch_at_point(x + dx, y + dy))
    }

    /// The agents of one kind in a value, added to `found` once each: an agent, an agentset,
    /// `nobody`, or a list holding any of them, as `turtle-set`, `patch-set` and `link-set`
    /// take them.
    pub(crate) fn collect_agents(
        &self,
        prim: Prim,
        kind: AgentKind,
        v: &Value,
        found: &mut Distinct,
    ) -> Result<()> {
        self.collect_agents_in(prim, kind, v, None, found)
    }

    /// [`Machine::collect_agents`] for a value that may be an item of `list`: a wrong item is
    /// named with the list that holds it.
    fn collect_agents_in(
        &self,
        prim: Prim,
        kind: AgentKind,
        v: &Value,
        list: Option<&Value>,
        found: &mut Distinct,
    ) -> Result<()> {
        match v {
            Value::Nobody => {}
            Value::List(items) => {
                for i in items.iter() {
                    self.collect_agents_in(prim, kind, i, Some(v), found)?;
                }
            }
            Value::AgentSet(set) if set.kind() == kind => {
                for a in self.world.members(set) {
                    found.add(a);
                }
            }
            // A dead turtle or link given by itself or in a list goes into the set, which has it
            // as it has a member that dies later: it counts for nothing but is shuffled with the
            // others. The dead of a set given stay out (NetLogo 7.0.4, measured).
            Value::Turtle(w) if kind == AgentKind::Turtles => found.add(Agent::Turtle(*w)),
            Value::Patch(p) if kind == AgentKind::Patches => found.add(Agent::Patch(*p)),
            Value::Link(k) if kind == AgentKind::Links => {
                found.add(Agent::Link(self.world.current_link(*k)));
            }
            other if list.is_some() => {
                let word = match kind {
                    AgentKind::Turtles => "turtle",
                    AgentKind::Patches => "patch",
                    _ => "link",
                };
                return Err(Error::runtime(format!(
                    "List inputs to {} must only contain {word}, {word} agentset, or list elements.  The list {} contained {} which is NOT a {word} or {word} agentset.",
                    prim.name(),
                    dump(self.world, list.unwrap_or(v), false),
                    dump(self.world, other, false)
                )));
            }
            other => {
                return Err(self.type_error(
                    prim,
                    match kind {
                        AgentKind::Turtles => "a turtle agentset or turtle",
                        AgentKind::Patches => "a patch agentset or patch",
                        _ => "a link agentset or link",
                    },
                    other,
                ));
            }
        }
        Ok(())
    }
}

/// Agents of one kind, each once, in the order they first came: what `turtle-set` and its kin
/// make.
#[derive(Default)]
pub(crate) struct Distinct {
    pub(crate) agents: Vec<Agent>,
    /// How many of `agents` are noted below, which none is while they are few.
    noted: usize,
    /// One bit for each who number or patch number below [`Distinct::BITS`].
    bits: Vec<u64>,
    /// The others.
    others: std::collections::HashSet<Agent>,
}

impl Distinct {
    /// No more than so many are looked through one by one.
    const FEW: usize = 16;
    const BITS: u32 = 1 << 18;

    pub(crate) fn add(&mut self, agent: Agent) {
        if self.agents.len() < Self::FEW {
            if !self.agents.contains(&agent) {
                self.agents.push(agent);
            }
            return;
        }
        while let Some(a) = self.agents.get(self.noted) {
            let a = *a;
            self.note(a);
            self.noted += 1;
        }
        if self.note(agent) {
            self.agents.push(agent);
            self.noted += 1;
        }
    }

    /// Notes an agent; false when it was noted before.
    fn note(&mut self, agent: Agent) -> bool {
        let id = match agent {
            Agent::Turtle(Who(id)) | Agent::Patch(PatchId(id)) if id < Self::BITS => id as usize,
            _ => return self.others.insert(agent),
        };
        if self.bits.len() <= id / 64 {
            self.bits.resize((id / 64 + 1).next_power_of_two(), 0);
        }
        let (word, bit) = (&mut self.bits[id / 64], 1 << (id % 64));
        let new = *word & bit == 0;
        *word |= bit;
        new
    }
}

/// Which numbers (who numbers or patch numbers) a list of agents holds, for `in-radius` and
/// `in-cone` to test each agent they find: one bit each over the span of the list's numbers,
/// or a hash set when they are too spread out for that.
enum Listed {
    Bits { low: u32, bits: Vec<u64> },
    Hashed(std::collections::HashSet<u32>),
}

impl Listed {
    fn of<I: Iterator<Item = u32> + Clone>(ids: I) -> Listed {
        let (mut low, mut high, mut n) = (u32::MAX, 0, 0usize);
        for i in ids.clone() {
            low = low.min(i);
            high = high.max(i);
            n += 1;
        }
        if n == 0 {
            return Listed::Bits {
                low: 0,
                bits: Vec::new(),
            };
        }
        let span = (high - low) as usize + 1;
        if span > 64 * n + 4096 {
            return Listed::Hashed(ids.collect());
        }
        let mut bits = vec![0u64; span.div_ceil(64)];
        for i in ids {
            let k = (i - low) as usize;
            bits[k / 64] |= 1 << (k % 64);
        }
        Listed::Bits { low, bits }
    }

    fn contains(&self, id: u32) -> bool {
        match self {
            Listed::Bits { low, bits } => {
                let k = id.wrapping_sub(*low) as usize;
                bits.get(k / 64).is_some_and(|b| (b >> (k % 64)) & 1 == 1)
            }
            Listed::Hashed(h) => h.contains(&id),
        }
    }
}

#[cfg(test)]
mod square_tests {
    use super::*;

    /// The square's patches as they were found before: each (x, y) wrapped or dropped, then
    /// sorted and made distinct.
    fn by_sorting(t: &Topology, cx: i32, cy: i32, reach: i32) -> Vec<PatchId> {
        let mut region = Vec::new();
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let x = wrap_whole(cx + dx, t.min_pxcor, t.width(), t.wrap_x);
                let y = wrap_whole(cy + dy, t.min_pycor, t.height(), t.wrap_y);
                if let (Some(x), Some(y)) = (x, y)
                    && let Some(p) = t.patch_id(x, y)
                {
                    region.push(p);
                }
            }
        }
        region.sort();
        region.dedup();
        region
    }

    #[test]
    fn square_patches_is_the_sorted_square() {
        for (wx, wy) in [(false, false), (true, false), (false, true), (true, true)] {
            for (xs, ys) in [
                ((-2, 2), (-1, 1)),
                ((-5, 5), (-5, 5)),
                ((0, 16), (-3, 9)),
                ((-16, 16), (-16, 16)),
            ] {
                let t = Topology::new(xs, ys, wx, wy).unwrap();
                for reach in 3..=9 {
                    for cx in xs.0 - 2..=xs.1 + 2 {
                        for cy in ys.0 - 2..=ys.1 + 2 {
                            assert_eq!(
                                square_patches(&t, cx, cy, reach),
                                by_sorting(&t, cx, cy, reach),
                                "{xs:?} {ys:?} wrap {wx} {wy} at ({cx}, {cy}) reach {reach}"
                            );
                        }
                    }
                }
            }
        }
    }
}
