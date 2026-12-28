//! The closures `val` builds for agentset reporters: `with` and its kin, `of`, `count`, `all?`,
//! `one-of`, `max-one-of` and `with-max` and their kin, neighbors' sums, `patch-at` and `distancexy`.
//! Each works its inputs out and draws as the tree's primitive does, in the same order.

use super::*;

pub(super) fn with_reporter(cx: &Ctx, prim: &Prim, args: &[Node]) -> Val {
    let Node::Reporter(c) = &args[1] else {
        unreachable!("matched above")
    };
    let other = matches!(prim, Prim::OtherWith | Prim::AnyOtherWith);
    let first = matches!(prim, Prim::AnyWith | Prim::AnyOtherWith);
    let column = ColumnWalk::of(cx, c);
    // `neighbors with [p]`: the neighbors found in place, in their order, and those
    // that pass kept, without the agentset of all of them.
    if let Some(around) = around(&args[0]) {
        if let (Some(occupied), false) = (near::Occupied::of(c), other) {
            return Box::new(move |m, env| {
                let mut ids = [crate::value::PatchId(0); 8];
                let n = neighbors_here(m, around, env, &mut ids)?;
                if first {
                    let any = ids[..n].iter().any(|p| occupied.test(m.world, *p));
                    return Ok(Value::Boolean(any));
                }
                let mut kept = 0;
                for i in 0..n {
                    if occupied.test(m.world, ids[i]) {
                        ids[kept] = ids[i];
                        kept += 1;
                    }
                }
                Ok(Value::AgentSet(crate::value::AgentSet::PatchList(
                    ids[..kept].into(),
                )))
            });
        }
        let c = walk_cond(cx, c);
        return walked(Box::new(move |m, env| {
            let mut ids = [crate::value::PatchId(0); 8];
            let n = neighbors_here(m, around, env, &mut ids)?;
            let skip = other.then_some(env.agent);
            if let Some(column) = &column {
                let want = if first {
                    crate::columns::Want::Any
                } else {
                    crate::columns::Want::Set
                };
                let members = crate::columns::Source::Patches(&ids[..n]);
                if let Some(v) = column.run(m, env, members, skip, want, &*c)? {
                    return Ok(v);
                }
            }
            let mut kept = 0;
            for i in 0..n {
                let a = crate::value::Agent::Patch(ids[i]);
                if Some(a) == skip {
                    continue;
                }
                if c(m, &env.with_agent(a))? {
                    if first {
                        return Ok(Value::Boolean(true));
                    }
                    // Those kept move to the front, in their order.
                    ids[kept] = ids[i];
                    kept += 1;
                }
            }
            Ok(if first {
                Value::Boolean(false)
            } else {
                Value::AgentSet(crate::value::AgentSet::PatchList(ids[..kept].into()))
            })
        }));
    }
    let want = if first {
        near::Want::Any
    } else {
        near::Want::Set
    };
    if let Some(code) = near::with(cx, &args[0], c, other, want) {
        return code;
    }
    // Only for a condition with no effects: a procedure call in a later input may move
    // or kill turtles, or `myself`, after the reach is listed.
    let near = if without_effects(c) {
        near_myself(c)
    } else {
        None
    };
    let every = ColumnPlans::of(cx, c);
    let (set, c) = (val(cx, &args[0]), walk_cond(cx, c));
    walked(Box::new(move |m, env| {
        let given = set(m, env)?;
        let set = agentset(m, given)?;
        let skip = other.then_some(env.agent);
        let few = few(&set);
        if let Some(every) = &every
            && !few
        {
            let want = if first {
                crate::columns::Want::Any
            } else {
                crate::columns::Want::Set
            };
            if let Some(v) = every.walk(m, env, &set, skip, want) {
                return Ok(v);
            }
        }
        if !few && let Some(column) = &column {
            let want = if first {
                crate::columns::Want::Any
            } else {
                crate::columns::Want::Set
            };
            let members = crate::columns::Source::Set(&set);
            if let Some(v) = column.run(m, env, members, skip, want, &*c)? {
                return Ok(v);
            }
        }
        // Room for all the set has, up to a few thousand, so a large set that keeps few
        // doesn't take memory it never uses.
        let room = if first {
            1
        } else {
            m.world.count_at_most(&set).min(4096)
        };
        let mut kept = crate::prims::agents::Kept::new(set.kind(), room);
        // With a leading `distance myself <= r`, a turtle out of reach fails the
        // condition without running it ([`turtles_near`]); the others run it as before.
        let near = near.and_then(|r| turtles_near(m, env.agent, &set, r));
        let check = |m: &mut Machine<'_>, e: &Env<'_>| -> Result<bool> {
            if let (Some(near), crate::value::Agent::Turtle(w)) = (&near, e.agent)
                && near.binary_search(&w).is_err()
            {
                return Ok(false);
            }
            c(m, e)
        };
        m.each_passing_by(&set, *env, skip, &check, |a| {
            kept.push(a);
            !first
        })?;
        Ok(if first {
            Value::Boolean(!kept.is_empty())
        } else {
            Value::AgentSet(kept.into_set())
        })
    }))
}

/// `in-radius`, as `prims/agents.rs` finds the agents.
pub(super) fn in_radius(cx: &Ctx, args: &[Node]) -> Val {
    let prim = Prim::InRadius;
    let (set, r) = (val(cx, &args[0]), num_operand(cx, &args[1], prim));
    Box::new(move |m, env| {
        let set = match set(m, env)? {
            Value::AgentSet(set) => set,
            other => return Err(m.type_error(prim, "an agentset", &other)),
        };
        let r = r.get(m, env, prim)?;
        Ok(Value::AgentSet(m.in_radius(prim, &set, r, *env)?))
    })
}

/// `patch-at`, as `prims/turtles.rs` finds it: the patch at the offsets from where the
/// agent is, or nobody past an edge that doesn't wrap.
pub(super) fn patch_at(cx: &Ctx, args: &[Node]) -> Val {
    let prim = Prim::PatchAt;
    let (dx, dy) = (
        num_operand(cx, &args[0], prim),
        num_operand(cx, &args[1], prim),
    );
    Box::new(move |m, env| {
        let x = dx.get(m, env, prim)?;
        let y = dy.get(m, env, prim)?;
        Ok(match m.patch_at(prim, *env, x, y)? {
            Some(p) => Value::Patch(p),
            None => Value::Nobody,
        })
    })
}

/// `one-of neighbors`, as `prims/agents.rs` draws it: one draw among the neighbors in
/// their order.
pub(super) fn one_of_neighbors(args: &[Node]) -> Val {
    let Some(around) = around(&args[0]) else {
        unreachable!("matched above")
    };
    Box::new(move |m, env| {
        let mut ids = [crate::value::PatchId(0); 8];
        let n = neighbors_here(m, around, env, &mut ids)?;
        Ok(match crate::random::one_of(m.world.rng(), n) {
            Some(i) => Value::Patch(ids[i]),
            None => Value::Nobody,
        })
    })
}

/// `sum [ v ] of neighbors`, the neighbors' numbers added in their order; a neighbor
/// whose variable doesn't hold a number leaves it to `prims/agents.rs`, with its error.
pub(super) fn neighbor_sum(cx: &Ctx, prim: Prim, var: crate::world::PatchVar) -> Num {
    let around = if matches!(prim, Prim::NeighborSum(_)) {
        Prim::Neighbors
    } else {
        Prim::Neighbors4
    };
    let tree = tree_val(cx, &Node::Prim(prim, Box::new([])));
    Box::new(move |m, env| {
        let p = m.here(around, *env)?;
        match m.world.neighbor_sum(p, around == Prim::Neighbors, var) {
            Some(sum) => checked(sum),
            None => match tree(m, env)? {
                Value::Number(sum) => Ok(sum),
                other => unreachable!("a sum is a number, not {other:?}"),
            },
        }
    })
}

/// The members whose key is the best number so far, in the order they come: `max-one-of` and
/// `min-one-of` draw one of them. The first few are kept in place, the rest in `more`.
struct Best {
    max: bool,
    best: Option<f64>,
    few: [crate::value::Agent; 8],
    more: Vec<crate::value::Agent>,
    tied: usize,
}

impl Best {
    fn new(max: bool) -> Best {
        Best {
            max,
            best: None,
            few: [crate::value::Agent::Observer; 8],
            more: Vec::new(),
            tied: 0,
        }
    }

    #[inline(always)]
    fn offer(&mut self, a: crate::value::Agent, n: f64) {
        match self.best {
            Some(b) if (self.max && n < b) || (!self.max && n > b) => return,
            Some(b) if n == b => {}
            _ => {
                self.best = Some(n);
                self.tied = 0;
                self.more.clear();
            }
        }
        match self.few.get_mut(self.tied) {
            Some(slot) => *slot = a,
            None => self.more.push(a),
        }
        self.tied += 1;
    }

    fn draw(&self, m: &mut Machine<'_>) -> Value {
        match crate::random::one_of(m.world.rng(), self.tied) {
            Some(i) => crate::prims::lists::agent_value(match self.few.get(i) {
                Some(a) => *a,
                None => self.more[i - self.few.len()],
            }),
            None => Value::Nobody,
        }
    }
}

/// For a key `distance myself`, `distance v`, `v` a local or global variable, or `distance [ v ]
/// of myself`: what gives the agent every member measures to, asked once by the agent that runs
/// the whole reporter.
enum Measured {
    Asker,
    Named(Val),
    /// One of that agent's variables.
    Kept(AgentVar),
}

fn measured(cx: &Ctx, key: &Node) -> Option<Measured> {
    let Node::Prim(Prim::Distance, to) = key else {
        return None;
    };
    match &to[..] {
        [Node::Prim(Prim::Myself, none)] if none.is_empty() => Some(Measured::Asker),
        [Node::Prim(Prim::Of, of)] => match &of[..] {
            [Node::Reporter(what), Node::Prim(Prim::Myself, none)] if none.is_empty() => {
                match **what {
                    Node::Var(var) => Some(Measured::Kept(var)),
                    _ => None,
                }
            }
            _ => None,
        },
        [v @ (Node::Local(_) | Node::Global(_))] => Some(Measured::Named(val(cx, v))),
        _ => None,
    }
}

impl Measured {
    /// Where that agent is; `None` when it has no place (a link, the observer, a dead turtle,
    /// a value that is no agent), which the key itself refuses.
    fn place(&self, m: &mut Machine<'_>, env: &Env<'_>) -> Result<Option<(f64, f64)>> {
        let agent = match self {
            Measured::Asker => Some(env.agent),
            Measured::Named(v) => v(m, env)?.agent(),
            Measured::Kept(var) => m.var_ref(*var, env.agent).and_then(Value::agent),
        };
        Ok(match agent {
            Some(crate::value::Agent::Turtle(w)) => m.world.turtle_xy(w),
            Some(crate::value::Agent::Patch(p)) => {
                let (x, y) = m.world.topology().patch_coords(p);
                Some((f64::from(x), f64::from(y)))
            }
            _ => None,
        })
    }
}

/// `max-one-of` and `min-one-of`, as `prims/agents.rs` finds them: the members in the
/// set's order, those whose key is the best number kept, one of them drawn.
pub(super) fn max_or_min_one_of(cx: &Ctx, prim: &Prim, args: &[Node]) -> Val {
    let Node::Reporter(key) = &args[1] else {
        unreachable!("matched above")
    };
    // `min-one-of other turtles [ distance myself ]`: the turtles measured without the asker,
    // and without the set of the others. Only for a set that is named or a variable's, which
    // can be read again.
    let others = match &args[0] {
        Node::Prim(Prim::Other, inner) => match &inner[..] {
            [set @ (Node::Local(_) | Node::Global(_) | Node::Var(_))] => Some(val(cx, set)),
            [set @ Node::Prim(p, none)] if none.is_empty() && names_a_set(*p) => Some(val(cx, set)),
            _ => None,
        },
        _ => None,
    };
    let to = measured(cx, key);
    let in_slots = members::MemberNumber::of(cx, key);
    // A key that is always a number (arithmetic, a number primitive, `distance`) is
    // read as one, with no value made: it is never skipped as not a number.
    enum Key {
        Number(Num),
        Value(Val),
    }
    // Where `myself` is, and the like, is the same for every member: found once.
    let same = without_effects(key);
    let outer = cx.walk.replace(same);
    let key = match number_node(key) {
        Some(p) => Key::Number(num(cx, key, p)),
        None => Key::Value(val(cx, key)),
    };
    cx.walk.set(outer);
    let (prim, set) = (*prim, val(cx, &args[0]));
    let max = prim == Prim::MaxOneOf;
    let best: Val = Box::new(move |m, env| {
        if let (Some(to), Some(others)) = (&to, &others)
            && let Some(to) = to.place(m, env)?
            && let Value::AgentSet(set) = others(m, env)?
            && set.kind() != crate::value::AgentKind::Links
        {
            let mut best = Best::new(max);
            m.world
                .distances_to(&set, Some(env.agent), to, |a, n| best.offer(a, n));
            return Ok(best.draw(m));
        }
        let set = match set(m, env)? {
            Value::AgentSet(s) => s,
            other => return Err(m.type_error(prim, "an agentset", &other)),
        };
        let mut best = Best::new(max);
        if let Some(to) = &to
            && set.kind() != crate::value::AgentKind::Links
            && let Some(to) = to.place(m, env)?
        {
            m.world
                .distances_to(&set, None, to, |a, n| best.offer(a, n));
            return Ok(best.draw(m));
        }
        if let Some(number) = &in_slots
            && let Some(held) = number.hold(m, env)
        {
            let mut best = Best::new(max);
            if number.each(m.world, &held, &set, |a, n| best.offer(a, n)) {
                return Ok(best.draw(m));
            }
        }
        // The members listed into the machine's spare list, given back after; a key
        // that runs another such walk lists its members into a list of its own.
        let mut members = std::mem::take(&mut m.spare_agents);
        m.world.members_into(&set, &mut members);
        for &a in &members {
            let n = match &key {
                Key::Number(f) => f(m, &env.with_agent(a))?,
                Key::Value(f) => match f(m, &env.with_agent(a))? {
                    Value::Number(n) => n,
                    _ => continue,
                },
            };
            best.offer(a, n);
        }
        m.spare_agents = members;
        Ok(best.draw(m))
    });
    if same { walked(best) } else { best }
}

/// `min-n-of` and `max-n-of`, as `prims/agents.rs` finds them.
pub(super) fn min_or_max_n_of(cx: &Ctx, prim: Prim, args: &[Node]) -> Val {
    let Node::Reporter(key) = &args[2] else {
        unreachable!("matched above")
    };
    let (n, set, key) = (
        num_operand(cx, &args[0], prim),
        val(cx, &args[1]),
        val(cx, key),
    );
    Box::new(move |m, env| {
        let n = n.get(m, env, prim)?;
        let n = crate::prims::agents::how_many(prim, n)?;
        let set = match set(m, env)? {
            Value::AgentSet(set) => set,
            other => return Err(m.type_error(prim, "an agentset", &other)),
        };
        m.n_of_best(prim, n, &set, &|m, a| key(m, &env.with_agent(a)))
    })
}

/// `with-max` and `with-min`, as `prims/agents.rs` finds them: every member's key read
/// in the set's order (one that is not a number is left out), the members
/// whose key equals the best kept, in order, as an agentset of the set's kind.
pub(super) fn with_max_or_min(cx: &Ctx, prim: &Prim, args: &[Node]) -> Val {
    let Node::Reporter(key) = &args[1] else {
        unreachable!("matched above")
    };
    enum Key {
        Number(Num),
        Value(Val),
    }
    // Worked out in the members' slots where that can be, and otherwise by the key's code.
    let in_place = members::MemberNumber::of_any(cx, key);
    let key = match number_node(key) {
        Some(p) => Key::Number(num(cx, key, p)),
        None => Key::Value(val(cx, key)),
    };
    let (prim, set) = (*prim, val(cx, &args[0]));
    let max = prim == Prim::WithMax;
    Box::new(move |m, env| {
        let set = match set(m, env)? {
            Value::AgentSet(s) => s,
            other => return Err(m.type_error(prim, "an agentset", &other)),
        };
        let mut best: Option<f64> = None;
        let mut kept: Vec<crate::value::Agent> = Vec::new();
        if let Some(number) = &in_place
            && let Some(held) = number.hold(m, env)
        {
            let all = number.each(m.world, &held, &set, |a, n| {
                if best.is_none_or(|b| if max { n > b } else { n < b }) {
                    best = Some(n);
                    kept.clear();
                }
                if Some(n) == best {
                    kept.push(a);
                }
            });
            if all {
                let kept = crate::prims::agents::fixed_set(set.kind(), kept);
                return Ok(Value::AgentSet(kept));
            }
            best = None;
            kept.clear();
        }
        let mut members = std::mem::take(&mut m.spare_agents);
        m.world.members_into(&set, &mut members);
        for &a in &members {
            let n = match &key {
                Key::Number(f) => f(m, &env.with_agent(a))?,
                Key::Value(f) => {
                    // A key that is not a number takes no part (NetLogo 7.0.4).
                    match f(m, &env.with_agent(a))? {
                        Value::Number(n) => n,
                        _ => continue,
                    }
                }
            };
            // As the fold of the tree walk: the best changes only to a strictly
            // better number, and the kept are those equal to the final best (none
            // when it is not a number, which equals nothing).
            if best.is_none_or(|b| if max { n > b } else { n < b }) {
                best = Some(n);
                kept.clear();
            }
            if Some(n) == best {
                kept.push(a);
            }
        }
        m.spare_agents = members;
        Ok(Value::AgentSet(crate::prims::agents::fixed_set(
            set.kind(),
            kept,
        )))
    })
}

/// `count neighbors` and `any? neighbors4`, as `prims/agents.rs` counts them.
pub(super) fn count_or_any_neighbors(prim: &Prim, args: &[Node]) -> Val {
    let Node::Prim(around, _) = &args[0] else {
        unreachable!("matched above")
    };
    let (around, count) = (*around, *prim == Prim::Count);
    Box::new(move |m, env| {
        let p = m.here(around, *env)?;
        let n = m
            .world
            .topology()
            .neighbor_count(p, around == Prim::Neighbors);
        Ok(if count {
            Value::Number(n as f64)
        } else {
            Value::Boolean(n > 0)
        })
    })
}

/// Whether a set is a list so short that testing its members one at a time costs less than
/// preparing a test of their columns.
fn few(set: &crate::value::AgentSet) -> bool {
    use crate::value::AgentSet;
    const FEW: usize = 8;
    match set {
        AgentSet::TurtleList(l) => l.len() <= FEW,
        AgentSet::PatchList(l) => l.len() <= FEW,
        AgentSet::LinkList(l) => l.len() <= FEW,
        _ => false,
    }
}

/// `count (s with [p])`, as `prims/agents.rs` counts it.
pub(super) fn count_with(cx: &Ctx, args: &[Node]) -> Val {
    let Node::Prim(_, inner) = &args[0] else {
        unreachable!("matched above")
    };
    let Node::Reporter(c) = &inner[1] else {
        unreachable!("matched above")
    };
    // `count neighbors with [p]`: the neighbors found in place, in their order, and
    // those that pass counted.
    let column = ColumnWalk::of(cx, c);
    if let Some(around) = around(&inner[0]) {
        let c = walk_cond(cx, c);
        return walked(Box::new(move |m, env| {
            let mut ids = [crate::value::PatchId(0); 8];
            let n = neighbors_here(m, around, env, &mut ids)?;
            let members = crate::columns::Source::Patches(&ids[..n]);
            if let Some(column) = &column
                && let Some(v) =
                    column.run(m, env, members, None, crate::columns::Want::Count, &*c)?
            {
                return Ok(v);
            }
            let mut passed = 0usize;
            for &p in &ids[..n] {
                if c(m, &env.with_agent(crate::value::Agent::Patch(p)))? {
                    passed += 1;
                }
            }
            Ok(Value::Number(passed as f64))
        }));
    }
    if let Some(code) = near::with(cx, &inner[0], c, false, near::Want::Count) {
        return code;
    }
    let every = ColumnPlans::of(cx, c);
    // A set of patches that a patch keeps, by a comparison with a number written in place, is
    // counted where it is kept.
    let kept = match (&inner[0], &column) {
        (
            Node::Var(crate::code::AgentVar::Patch(set)),
            Some(ColumnWalk::One(ColumnPlan { test, k: None })),
        ) => match test.var {
            crate::code::AgentVar::Patch(var) => Some((*set, *test, var)),
            _ => None,
        },
        _ => None,
    };
    let (set, c) = (val(cx, &inner[0]), walk_cond(cx, c));
    walked(Box::new(move |m, env| {
        if let Some((set, test, var)) = &kept
            && let crate::value::Agent::Patch(p) = env.agent
            && let Some(Value::AgentSet(crate::value::AgentSet::PatchList(ids))) =
                m.world.patch_value_ref(p, *set)
            && let Some(numbers) = m.world.patch_numbers(*var)
        {
            return Ok(Value::Number(test.count_in(numbers, ids) as f64));
        }
        let given = set(m, env)?;
        let set = agentset(m, given)?;
        let few = few(&set);
        if let Some(every) = &every
            && !few
            && let Some(v) = every.walk(m, env, &set, None, crate::columns::Want::Count)
        {
            return Ok(v);
        }
        if !few
            && let Some(column) = &column
            && let Some(v) = column.run(
                m,
                env,
                crate::columns::Source::Set(&set),
                None,
                crate::columns::Want::Count,
                &*c,
            )?
        {
            return Ok(v);
        }
        let mut n = 0usize;
        m.each_passing_by(&set, *env, None, &c, |_| {
            n += 1;
            true
        })?;
        Ok(Value::Number(n as f64))
    }))
}

pub(super) fn one_of_with(cx: &Ctx, args: &[Node]) -> Val {
    let Node::Reporter(c) = &args[1] else {
        unreachable!("matched above")
    };
    let (plan, reads_only) = (column_test(cx, c), without_effects(c));
    let every = ColumnPlans::of(cx, c);
    let (set, c) = (val(cx, &args[0]), walk_cond(cx, c));
    walked(Box::new(move |m, env| {
        use crate::value::{Agent, AgentKind};
        let given = set(m, env)?;
        let set = agentset(m, given)?;
        if reads_only && set.kind() == AgentKind::Turtles {
            // When none passes, all are visited, whatever the order.
            if let Some(every) = &every
                && let Some(Value::Boolean(false)) =
                    every.walk(m, env, &set, None, crate::columns::Want::Any)
            {
                m.world.pass_over(&set);
                return Ok(Value::Nobody);
            }
            // Nothing dies while the condition only reads, so no turtle is looked for again.
            // One variable against a number is read in the turtle's slot.
            let test = plan.as_ref().and_then(|plan| {
                let (AgentVar::Turtle(var) | AgentVar::TurtleOrLink(var, _)) = plan.test.var else {
                    return None;
                };
                Some((var, plan.at(m, env)?))
            });
            let mut order = m.world.turtle_reads(&set);
            while let Some((w, s)) = m.world.next_read(&mut order) {
                let known = test.as_ref().and_then(|(var, test)| {
                    let x = m.world.turtle_number_in(w, s as usize, *var)?;
                    Some(test.holds(x))
                });
                let passes = match known {
                    Some(passes) => passes,
                    None => c(m, &env.with_agent(Agent::Turtle(w)))?,
                };
                if passes {
                    return Ok(Value::Turtle(w));
                }
            }
            return Ok(Value::Nobody);
        }
        let walk = m.world.walk(&set);
        crate::world::walk_each!(m.world, walk, |a| {
            if c(m, &env.with_agent(a))? {
                return Ok(crate::prims::lists::agent_value(a));
            }
        });
        Ok(Value::Nobody)
    }))
}

pub(super) fn all_with(cx: &Ctx, args: &[Node]) -> Val {
    /// So many patches are tested one at a time before the rest are.
    const FIRST: usize = 32;
    let Node::Reporter(c) = &args[1] else {
        unreachable!("matched above")
    };
    // `all? neighbors [p]`: the neighbors found in place, with no agentset of them.
    if let Some(around) = around(&args[0]) {
        let (occupied, c) = (near::Occupied::of(c), cond(cx, c, Prim::All));
        return Box::new(move |m, env| {
            let mut ids = [crate::value::PatchId(0); 8];
            let n = neighbors_here(m, around, env, &mut ids)?;
            if let Some(occupied) = occupied {
                let all = ids[..n].iter().all(|p| occupied.test(m.world, *p));
                return Ok(Value::Boolean(all));
            }
            for p in &ids[..n] {
                if !c(m, &env.with_agent(crate::value::Agent::Patch(*p)))? {
                    return Ok(Value::Boolean(false));
                }
            }
            Ok(Value::Boolean(true))
        });
    }
    if let Some(code) = near::all(cx, &args[0], c) {
        return code;
    }
    let every = ColumnPlans::of(cx, c).filter(|_| without_effects(c));
    let (set, c) = (val(cx, &args[0]), cond(cx, c, Prim::All));
    walked(Box::new(move |m, env| {
        let v = set(m, env)?;
        let Value::AgentSet(set) = v else {
            return Err(m.type_error(Prim::All, "an agentset", &v));
        };
        // Most often one of the first patches doesn't pass. When they all do, those that pass
        // are counted from the columns.
        if let Some(every) = &every
            && matches!(set, crate::value::AgentSet::Patches)
        {
            let n = m.world.patch_count();
            for p in 0..n.min(FIRST) {
                let p = crate::value::Agent::Patch(crate::value::PatchId(p as u32));
                if !c(m, &env.with_agent(p))? {
                    return Ok(Value::Boolean(false));
                }
            }
            if let Some(passed) = every.count(m, env, &set) {
                return Ok(Value::Boolean(passed == n));
            }
        }
        for a in m.world.members(&set) {
            if !c(m, &env.with_agent(a))? {
                return Ok(Value::Boolean(false));
            }
        }
        Ok(Value::Boolean(true))
    }))
}

/// What `of` does with its worked-out target, for the reporter `what` (`read` when it is one
/// variable alone, `of_expected` the type the target must then be, `unit` its machine code).
fn of_value_for(
    read: Option<AgentVar>,
    of_expected: Option<&'static str>,
    what: std::sync::Arc<Val>,
    #[cfg(feature = "jit")] unit: Option<std::sync::Arc<jit::Unit>>,
) -> OfValue {
    Box::new(move |m, env, target| match target {
        // A turtle variable of each turtle, read in its slot.
        Value::AgentSet(set)
            if set.kind() == crate::value::AgentKind::Turtles
                && matches!(read, Some(AgentVar::Turtle(_) | AgentVar::TurtleOrLink(..))) =>
        {
            let Some(var @ (AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _))) = read else {
                unreachable!("matched above")
            };
            if let Some(values) = m.world.turtle_column_of(&set, v) {
                return Ok(Value::list(values));
            }
            let mut order = m.world.turtle_reads(&set);
            let mut values = Vec::with_capacity(order.len());
            while let Some((w, s)) = m.world.next_read(&mut order) {
                values.push(match m.world.turtle_number_in(w, s as usize, v) {
                    Some(x) => Value::Number(x),
                    None => m.get_var(var, crate::value::Agent::Turtle(w))?,
                });
            }
            Ok(Value::list(values))
        }
        // A patch variable held in a column, of each patch.
        Value::AgentSet(set)
            if set.kind() == crate::value::AgentKind::Patches
                && matches!(read, Some(AgentVar::Patch(_))) =>
        {
            let Some(AgentVar::Patch(v)) = read else {
                unreachable!("matched above")
            };
            match m.world.patch_column_of(&set, v) {
                Some(values) => Ok(Value::list(values)),
                None => {
                    let walk = m.world.walk(&set);
                    let mut values = Vec::with_capacity(walk.len());
                    crate::world::walk_each!(m.world, walk, |a| {
                        values.push(var_value(m, AgentVar::Patch(v), a)?);
                    });
                    Ok(Value::list(values))
                }
            }
        }
        Value::AgentSet(set) => {
            let walk = m.world.walk(&set);
            #[cfg(feature = "jit")]
            if let Some(unit) = &unit
                && !unit.idle()
            {
                return unit.of(m, walk, &what, env);
            }
            let mut values = Vec::with_capacity(walk.len());
            crate::world::walk_each!(m.world, walk, |a| {
                values.push(match read {
                    Some(var) => var_value(m, var, a)?,
                    None => what(m, &env.with_agent(a))?,
                });
            });
            Ok(Value::list(values))
        }
        other => {
            if other.agent().is_none()
                && let Some(expected) = of_expected
            {
                return Err(m.type_error(Prim::Of, expected, &other));
            }
            let a = m.single_agent(Prim::Of, &other)?;
            #[cfg(feature = "jit")]
            if let Some(unit) = &unit
                && !unit.idle()
            {
                return unit.of_one(m, a, &what, &env.with_agent(a));
            }
            what(m, &env.with_agent(a))
        }
    })
}

/// `one-of [ link-neighbors ] of t` (and its kin): one of the turtles linked to one living
/// turtle, found without the set of them.
pub(super) fn one_linked(cx: &Ctx, node: &Node) -> Option<Val> {
    let Node::Prim(Prim::Of, args) = node else {
        return None;
    };
    let [Node::Reporter(what), target] = &args[..] else {
        return None;
    };
    let Node::Prim(Prim::LinkNeighbors(breed, way), none) = &**what else {
        return None;
    };
    if !none.is_empty() {
        return None;
    }
    let (breed, way) = (*breed, *way);
    let of_value = of_value_for(
        None,
        crate::eval::of_expected(what),
        std::sync::Arc::new(val(cx, what)),
        #[cfg(feature = "jit")]
        None,
    );
    let target = val(cx, target);
    Some(Box::new(move |m, env| {
        let target = target(m, env)?;
        if let Value::Turtle(w) = target
            && let Some(one) = m.one_link_neighbor(w, breed, way)
        {
            return Ok(one);
        }
        let set = of_value(m, env, target)?;
        m.one_of_value(Prim::OneOf, set)
    }))
}

pub(super) fn of_reporter(cx: &Ctx, args: &[Node]) -> Val {
    let Node::Reporter(what) = &args[0] else {
        unreachable!("matched above")
    };
    // One turtle variable asks for a turtle, as `prims/agents.rs` says.
    let of_expected = crate::eval::of_expected(what);
    // `[ v ] of ...`, the commonest, reads each member's variable with no call.
    let read = match **what {
        Node::Var(var) => Some(var),
        _ => None,
    };
    let of_myself = matches!(&args[1], Node::Prim(Prim::Myself, none) if none.is_empty());
    // With the `jit` feature, a reporter that works something out becomes machine
    // code once it has run a few times (`closure/jit.rs`).
    #[cfg(feature = "jit")]
    let unit = match read {
        None => jit::reporter(cx, what),
        Some(_) => None,
    };
    let (what, target) = (std::sync::Arc::new(val(cx, what)), val(cx, &args[1]));
    #[cfg(feature = "jit")]
    let unit_one = unit.clone();
    let what_one = std::sync::Arc::clone(&what);
    if let (Some(var), true) = (read, of_myself) {
        // `[ v ] of myself`, which a condition or a reporter often asks of each agent:
        // the variable of the agent that asked, read where it is, while that agent is
        // alive; otherwise `myself` and `of` as below, with their errors.
        return Box::new(move |m, env| match env.myself {
            Some(a) if a != crate::value::Agent::Observer && m.world.agent_alive(a) => {
                var_value(m, var, a)
            }
            _ => {
                let other = target(m, env)?;
                if other.agent().is_none()
                    && let Some(expected) = of_expected
                {
                    return Err(m.type_error(Prim::Of, expected, &other));
                }
                let a = m.single_agent(Prim::Of, &other)?;
                what(m, &env.with_agent(a))
            }
        });
    }
    // What `of` does with its worked-out target; boxed, so the common case below stays
    // a small function of its own.
    let of_value = of_value_for(
        read,
        of_expected,
        what,
        #[cfg(feature = "jit")]
        unit,
    );
    // A reporter that works something out, of `patch x y`: the patch is found with no value made
    // of it, and there is one unless the point is outside the world.
    if let (None, Node::Prim(prim @ Prim::Patch, point)) = (read, &args[1])
        && let [x, y] = &point[..]
    {
        let (prim, x, y) = (*prim, num_operand(cx, x, *prim), num_operand(cx, y, *prim));
        return Box::new(move |m, env| {
            let x = x.get(m, env, prim)?;
            let y = y.get(m, env, prim)?;
            let Some(p) = m.world.topology().patch_at_point(x, y) else {
                return of_value(m, env, Value::Nobody);
            };
            let a = crate::value::Agent::Patch(p);
            #[cfg(feature = "jit")]
            if let Some(unit) = &unit_one
                && !unit.idle()
            {
                return unit.of_one(m, a, &what_one, &env.with_agent(a));
            }
            what_one(m, &env.with_agent(a))
        });
    }
    let named = matches!(args[1], Node::Var(_) | Node::Local(_) | Node::Global(_));
    let agent = named.then(|| operand(cx, &args[1]));
    // `[ v ] of` one patch, for a patch variable, or of one living turtle, for a turtle
    // variable: `single_agent` gives the agent itself, and the reporter, a variable
    // alone, reads it as `var_value` does. Anything else goes the way above.
    Box::new(move |m, env| {
        // An agent read in place needs no copy of the value that names it.
        if let Some(var) = read
            && let Some(agent) = &agent
            && let Some(a) = agent.peek(m, env).and_then(Value::agent)
        {
            if let Some(x) = m.number_var(var, a) {
                return Ok(Value::Number(x));
            }
            if let Some(v) = m.var_ref(var, a) {
                return Ok(v.clone());
            }
        }
        let target = target(m, env)?;
        match (read, &target) {
            (Some(var @ AgentVar::Patch(_)), Value::Patch(p)) => {
                return var_value(m, var, crate::value::Agent::Patch(*p));
            }
            (Some(var @ AgentVar::Turtle(_)), Value::Turtle(w))
                if m.world.agent_alive(crate::value::Agent::Turtle(*w)) =>
            {
                return var_value(m, var, crate::value::Agent::Turtle(*w));
            }
            // A reporter that works something out, of one living turtle or link or of a patch
            // (as `[ tan heading ] of t` or `[ [ x ] of end1 ] of l`): what the last arm of
            // `of_value` does once `single_agent` has given the agent back, without its
            // matching first.
            (None, Value::Turtle(_) | Value::Link(_) | Value::Patch(_)) => {
                if let Some(a) = target.agent()
                    && m.world.agent_alive(a)
                {
                    #[cfg(feature = "jit")]
                    if let Some(unit) = &unit_one
                        && !unit.idle()
                    {
                        return unit.of_one(m, a, &what_one, &env.with_agent(a));
                    }
                    return what_one(m, &env.with_agent(a));
                }
            }
            _ => {}
        }
        of_value(m, env, target)
    })
}

/// Whether `n` is `[ expr ] of ...` for a reporter that works something out (not one
/// variable alone): what [`sum_or_mean_of_reporter`] adds up.
pub(super) fn of_computed(n: &Node) -> bool {
    matches!(n, Node::Prim(Prim::Of, args)
        if matches!(&args[..], [Node::Reporter(r), _] if !matches!(**r, Node::Var(_))))
}

/// Whether every member that `n`, [`of_computed`], asks reports a number, or the whole is an
/// error, and none dies of it: as many numbers as there are members.
pub(super) fn of_numbers(n: &Node) -> bool {
    matches!(n, Node::Prim(Prim::Of, args)
        if matches!(&args[..], [Node::Reporter(r), _]
            if number_consumer(r).is_some() && changes_no_agent(r)))
}

/// `[ v ] of ...` for one variable alone: the variable and the inputs of `of`.
pub(super) fn of_variable(n: &Node) -> Option<(AgentVar, &[Node])> {
    match n {
        Node::Prim(Prim::Of, args) => match &args[..] {
            [Node::Reporter(r), _] => match **r {
                Node::Var(var) => Some((var, args)),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// `sum [ v ] of s` and `mean [ v ] of s` with no list made: the members' numbers are added from
/// 0 in the order `of` asks them, with the same draws, and other values passed over, as the
/// primitive does with the list. `median`, `variance` and `standard-deviation` need the numbers
/// more than once, and make a list of those alone. Any other target, and a variable not read in a column, goes
/// through the list.
pub(super) fn sum_or_mean_of_variable(cx: &Ctx, prim: Prim, var: AgentVar, of: &[Node]) -> Val {
    use crate::value::AgentKind;
    /// Hands `each` the members' values, as [`crate::world::World::each_in_turtle_column`].
    #[inline(always)]
    fn in_columns(
        m: &mut Machine<'_>,
        set: &crate::value::AgentSet,
        var: AgentVar,
        each: impl FnMut(std::result::Result<f64, &Value>),
    ) -> bool {
        match (set.kind(), var) {
            (AgentKind::Turtles, AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _)) => {
                m.world.each_in_turtle_column(set, v, each)
            }
            (AgentKind::Patches, AgentVar::Patch(v)) => m.world.each_in_patch_column(set, v, each),
            _ => false,
        }
    }
    let again = !matches!(prim, Prim::Sum | Prim::Mean);
    let Node::Reporter(what) = &of[0] else {
        unreachable!("a variable's reporter")
    };
    let of_value = of_value_for(
        Some(var),
        crate::eval::of_expected(what),
        std::sync::Arc::new(val(cx, what)),
        #[cfg(feature = "jit")]
        None,
    );
    let target = val(cx, &of[1]);
    Box::new(move |m, env| {
        let target = target(m, env)?;
        if let Value::AgentSet(set) = &target
            && again
        {
            let mut numbers = Vec::new();
            // Shown by the error of too few numbers, with how many came before each.
            let mut others = Vec::new();
            let each = |v: std::result::Result<f64, &Value>| match v {
                Ok(x) => numbers.push(x),
                Err(v) => others.push((numbers.len(), v.clone())),
            };
            if in_columns(m, set, var, each) {
                return m.statistic(prim, &numbers, || {
                    let mut items: Vec<Value> = numbers.iter().map(|x| Value::Number(*x)).collect();
                    for (after, v) in others.iter().rev() {
                        items.insert(*after, v.clone());
                    }
                    items
                });
            }
        } else if let Value::AgentSet(set) = &target {
            let (mut sum, mut n) = (0.0, 0usize);
            // Named by the error of a mean of no numbers, so kept until there is one.
            let mut others = Vec::new();
            let each = |v: std::result::Result<f64, &Value>| match v {
                Ok(x) => {
                    sum += x;
                    n += 1;
                }
                Err(v) if n == 0 && prim == Prim::Mean => others.push(v.clone()),
                Err(_) => {}
            };
            if in_columns(m, set, var, each) {
                let result = match prim {
                    Prim::Mean if n == 0 => return m.statistic(prim, &[], || others.clone()),
                    Prim::Mean => sum / n as f64,
                    _ => sum,
                };
                return Ok(Value::Number(crate::prims::math::checked(result)?));
            }
        }
        let v = of_value(m, env, target)?;
        match &v {
            Value::List(items) => m.statistic_range(prim, items, 0, items.len()),
            _ => tree_with(m, prim, vec![v], env),
        }
    })
}

/// `min [ expr ] of s` and `max [ expr ] of s` when the members' numbers are worked out in their
/// slots ([`members::MemberNumber`]), with no list made. Any other target, a set with no members,
/// and a member with no number go through the list, for its result or its error; so does a result
/// of 0, which may be 0 or -0 by the order the members were asked in.
pub(super) fn least_or_most(cx: &Ctx, prim: Prim, args: &[Node]) -> Option<Val> {
    let Node::Reporter(what) = &args[0] else {
        return None;
    };
    let number = members::MemberNumber::of_any(cx, what)?;
    let read = match **what {
        Node::Var(var) => Some(var),
        _ => None,
    };
    let of_value = of_value_for(
        read,
        crate::eval::of_expected(what),
        std::sync::Arc::new(val(cx, what)),
        #[cfg(feature = "jit")]
        jit::reporter(cx, what),
    );
    let (target, max) = (val(cx, &args[1]), prim == Prim::Max);
    Some(Box::new(move |m, env| {
        let target = target(m, env)?;
        if let Value::AgentSet(set) = &target
            && set.kind() != crate::value::AgentKind::Links
            && let Some(held) = number.hold(m, env)
        {
            let mut best: Option<f64> = None;
            let all = number.each(m.world, &held, set, |_, x| {
                if best.is_none_or(|b| if max { x > b } else { x < b }) {
                    best = Some(x);
                }
            });
            if let Some(best) = best.filter(|b| all && *b != 0.0 && !b.is_nan()) {
                m.world.pass_over(set);
                return Ok(Value::Number(best));
            }
        }
        let list = of_value(m, env, target)?;
        tree_with(m, prim, vec![list], env)
    }))
}

/// `sum [ expr ] of s` ([`of_computed`]), or `mean` of one [`of_numbers`] says is all numbers, with
/// no list made. Over an agentset, the members
/// report in the order `of` asks them, with the same draws (`World::walk`), and each number
/// is added as it comes, from 0, other values passed over: what `sum` does with the list `of`
/// would make, in its order (`prims/math.rs`); the sum is checked as `sum` checks it. Any
/// other target is `of`'s, and its value is given to `sum`.
pub(super) fn sum_or_mean_of_reporter(cx: &Ctx, by: Prim, args: &[Node]) -> Val {
    let Node::Reporter(what) = &args[0] else {
        unreachable!("matched above")
    };
    let of_expected = crate::eval::of_expected(what);
    #[cfg(feature = "jit")]
    let unit = jit::reporter(cx, what);
    let (what, target) = (std::sync::Arc::new(val(cx, what)), val(cx, &args[1]));
    let of_value = of_value_for(
        None,
        of_expected,
        std::sync::Arc::clone(&what),
        #[cfg(feature = "jit")]
        unit.clone(),
    );
    let in_slots = match &args[0] {
        Node::Reporter(what) => members::MemberNumber::of(cx, what),
        _ => None,
    };
    // `my-in-links` and the like, a set made for the occasion: its members walked as the set
    // would be, without making it.
    let my_links = match &args[1] {
        Node::Prim(prim @ Prim::MyLinks(breed, way), none) if none.is_empty() => {
            Some((*prim, *breed, *way))
        }
        _ => None,
    };
    Box::new(move |m, env| {
        // What the sum gives, `n` members having reported.
        let result = |sum: f64, n: usize| {
            let x = if by == Prim::Mean {
                sum / n as f64
            } else {
                sum
            };
            Ok(Value::Number(crate::prims::math::checked(x)?))
        };
        let mut n = 0;
        let walk = match my_links {
            Some((prim, breed, way)) => {
                let keys = m.my_link_keys(prim, breed, way, *env)?;
                n = keys.len();
                if n == 0 && by == Prim::Mean {
                    return m.statistic(by, &[], Vec::new);
                }
                m.world.walk_link_list(keys)
            }
            None => {
                let target = target(m, env)?;
                let Value::AgentSet(set) = &target else {
                    let v = of_value(m, env, target)?;
                    return statistic_of(m, by, v, env);
                };
                if by == Prim::Mean {
                    n = m.world.count(set);
                    if n == 0 {
                        return m.statistic(by, &[], Vec::new);
                    }
                }
                // Nothing dies while the numbers are worked out, so no turtle is looked for
                // again.
                if let Some(number) = &in_slots
                    && set.kind() == crate::value::AgentKind::Turtles
                    && let Some(held) = number.hold(m, env)
                {
                    let mut order = m.world.turtle_reads(set);
                    let mut sum = 0.0;
                    while let Some((w, s)) = m.world.next_read(&mut order) {
                        let n = number.of_turtle(m.world, &held, w, s as usize);
                        match n {
                            Some(n) => sum += n,
                            None => {
                                let a = crate::value::Agent::Turtle(w);
                                if let Value::Number(n) = what(m, &env.with_agent(a))? {
                                    sum += n;
                                }
                            }
                        }
                    }
                    return result(sum, n);
                }
                m.world.walk(set)
            }
        };
        #[cfg(feature = "jit")]
        if let Some(unit) = &unit
            && !unit.idle()
        {
            let sum = unit.sum(m, walk, &what, env)?;
            return result(sum, n);
        }
        let mut sum = 0.0;
        crate::world::walk_each!(m.world, walk, |a| {
            if let Value::Number(x) = what(m, &env.with_agent(a))? {
                sum += x;
            }
        });
        result(sum, n)
    })
}
