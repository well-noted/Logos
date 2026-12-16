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
    let column = column_test(cx, c);
    // `neighbors with [p]`: the neighbors found in place, in their order, and those
    // that pass kept, without the agentset of all of them.
    if let Some(around) = around(&args[0]) {
        let c = walk_cond(cx, c);
        return walked(Box::new(move |m, env| {
            let mut ids = [crate::value::PatchId(0); 8];
            let n = neighbors_here(m, around, env, &mut ids)?;
            let skip = other.then_some(env.agent);
            if let Some(t) = column.as_ref().and_then(|p| p.at(m, env)) {
                let want = if first {
                    crate::columns::Want::Any
                } else {
                    crate::columns::Want::Set
                };
                if let Some(v) = t.run_patches(m, env, &ids[..n], skip, want, &*c)? {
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
    // Only for a condition with no effects: a procedure call in a later input may move
    // or kill turtles, or `myself`, after the reach is listed.
    let near = if without_effects(c) {
        near_myself(c)
    } else {
        None
    };
    let (set, c) = (val(cx, &args[0]), walk_cond(cx, c));
    walked(Box::new(move |m, env| {
        let given = set(m, env)?;
        let set = agentset(m, given)?;
        let skip = other.then_some(env.agent);
        if let Some(t) = column.as_ref().and_then(|p| p.at(m, env)) {
            let want = if first {
                crate::columns::Want::Any
            } else {
                crate::columns::Want::Set
            };
            if let Some(v) = t.run(m, env, &set, skip, want, &*c)? {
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

pub(super) fn distance_xy(cx: &Ctx, args: &[Node]) -> Val {
    let prim = Prim::DistanceXY;
    let (x, y) = (
        num_operand(cx, &args[0], prim),
        num_operand(cx, &args[1], prim),
    );
    Box::new(move |m, env| {
        let from = m.position(prim, env.agent)?;
        let to = (x.get(m, env, prim)?, y.get(m, env, prim)?);
        // Infinity is refused, as in `prims/turtles.rs`.
        Ok(Value::Number(crate::prims::math::checked(
            m.world.topology().distance(from, to),
        )?))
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
pub(super) fn neighbor_sum(
    cx: &Ctx,
    node: &Node,
    prim: &Prim,
    var: &crate::world::PatchVar,
) -> Val {
    let (around, var) = (
        if matches!(prim, Prim::NeighborSum(_)) {
            Prim::Neighbors
        } else {
            Prim::Neighbors4
        },
        *var,
    );
    let tree = tree_val(cx, node);
    Box::new(move |m, env| {
        let mut ids = [crate::value::PatchId(0); 8];
        let n = neighbors_here(m, around, env, &mut ids)?;
        let mut sum = 0.0;
        if let Some(column) = m.world.patch_numbers(var) {
            for &p in &ids[..n] {
                sum += column[p.0 as usize];
            }
        } else {
            for &p in &ids[..n] {
                match m.world.patch_number(p, var) {
                    Some(x) => sum += x,
                    None => return tree(m, env),
                }
            }
        }
        Ok(Value::Number(checked(sum)?))
    })
}

/// `max-one-of` and `min-one-of`, as `prims/agents.rs` finds them: the members in the
/// set's order, those whose key is the best number kept, one of them drawn.
pub(super) fn max_or_min_one_of(cx: &Ctx, prim: &Prim, args: &[Node]) -> Val {
    let Node::Reporter(key) = &args[1] else {
        unreachable!("matched above")
    };
    // A key that is always a number (arithmetic, a number primitive, `distance`) is
    // read as one, with no value made: it is never skipped as not a number.
    enum Key {
        Number(Num),
        Value(Val),
    }
    let key = match number_node(key) {
        Some(p) => Key::Number(num(cx, key, p)),
        None => Key::Value(val(cx, key)),
    };
    let (prim, set) = (*prim, val(cx, &args[0]));
    let max = prim == Prim::MaxOneOf;
    Box::new(move |m, env| {
        let set = match set(m, env)? {
            Value::AgentSet(s) => s,
            other => return Err(m.type_error(prim, "an agentset", &other)),
        };
        let mut best: Option<f64> = None;
        // The tied winners in order: the first few in place, the rest in `more`.
        let mut few = [crate::value::Agent::Observer; 8];
        let mut more: Vec<crate::value::Agent> = Vec::new();
        let mut tied = 0;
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
            match best {
                Some(b) if (max && n < b) || (!max && n > b) => continue,
                Some(b) if n == b => {}
                _ => {
                    best = Some(n);
                    tied = 0;
                    more.clear();
                }
            }
            match few.get_mut(tied) {
                Some(slot) => *slot = a,
                None => more.push(a),
            }
            tied += 1;
        }
        m.spare_agents = members;
        Ok(match crate::random::one_of(m.world.rng(), tied) {
            Some(i) => crate::prims::lists::agent_value(match few.get(i) {
                Some(a) => *a,
                None => more[i - few.len()],
            }),
            None => Value::Nobody,
        })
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
    let column = column_test(cx, c);
    if let Some(around) = around(&inner[0]) {
        let c = walk_cond(cx, c);
        return walked(Box::new(move |m, env| {
            let mut ids = [crate::value::PatchId(0); 8];
            let n = neighbors_here(m, around, env, &mut ids)?;
            if let Some(t) = column.as_ref().and_then(|p| p.at(m, env))
                && let Some(v) =
                    t.run_patches(m, env, &ids[..n], None, crate::columns::Want::Count, &*c)?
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
    let (set, c) = (val(cx, &inner[0]), walk_cond(cx, c));
    walked(Box::new(move |m, env| {
        let given = set(m, env)?;
        let set = agentset(m, given)?;
        if let Some(t) = column.as_ref().and_then(|p| p.at(m, env))
            && let Some(v) = t.run(m, env, &set, None, crate::columns::Want::Count, &*c)?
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
    let (set, c) = (val(cx, &args[0]), walk_cond(cx, c));
    walked(Box::new(move |m, env| {
        let given = set(m, env)?;
        let set = agentset(m, given)?;
        let mut walk = m.world.walk(&set);
        while let Some(a) = m.world.walk_next(&mut walk) {
            if c(m, &env.with_agent(a))? {
                return Ok(crate::prims::lists::agent_value(a));
            }
        }
        Ok(Value::Nobody)
    }))
}

pub(super) fn all_with(cx: &Ctx, args: &[Node]) -> Val {
    let Node::Reporter(c) = &args[1] else {
        unreachable!("matched above")
    };
    let (set, c) = (val(cx, &args[0]), cond(cx, c, Prim::All));
    Box::new(move |m, env| {
        let v = set(m, env)?;
        let Value::AgentSet(set) = v else {
            return Err(m.type_error(Prim::All, "an agentset", &v));
        };
        for a in m.world.members(&set) {
            if !c(m, &env.with_agent(a))? {
                return Ok(Value::Boolean(false));
            }
        }
        Ok(Value::Boolean(true))
    })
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
    // `[ v ] of` one patch, for a patch variable, or of one living turtle, for a turtle
    // variable: `single_agent` gives the agent itself, and the reporter, a variable
    // alone, reads it as `var_value` does. Anything else goes the way above.
    Box::new(move |m, env| {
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
            // A reporter that works something out, of one living turtle or link (as
            // `[ tan heading ] of t` or `[ [ x ] of end1 ] of l`): what the last arm of
            // `of_value` does once `single_agent` has given the agent back, without its
            // matching first.
            (None, Value::Turtle(_) | Value::Link(_)) => {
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
/// variable alone): what [`sum_of_reporter`] adds up.
pub(super) fn of_computed(n: &Node) -> bool {
    matches!(n, Node::Prim(Prim::Of, args)
        if matches!(&args[..], [Node::Reporter(r), _] if !matches!(**r, Node::Var(_))))
}

/// `sum [ expr ] of s` ([`of_computed`]) with no list made. Over an agentset, the members
/// report in the order `of` asks them, with the same draws (`World::walk`), and each number
/// is added as it comes, from 0, other values passed over: what `sum` does with the list `of`
/// would make, in its order (`prims/math.rs`); the sum is checked as `sum` checks it. Any
/// other target is `of`'s, and its value is given to `sum`.
pub(super) fn sum_of_reporter(cx: &Ctx, args: &[Node]) -> Val {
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
    // `my-in-links` and the like, a set made for the occasion: its members walked as the set
    // would be, without making it.
    let my_links = match &args[1] {
        Node::Prim(prim @ Prim::MyLinks(breed, way), none) if none.is_empty() => {
            Some((*prim, *breed, *way))
        }
        _ => None,
    };
    Box::new(move |m, env| {
        let walk = match my_links {
            Some((prim, breed, way)) => {
                let keys = m.my_link_keys(prim, breed, way, *env)?;
                m.world.walk_link_list(keys)
            }
            None => {
                let target = target(m, env)?;
                let Value::AgentSet(set) = &target else {
                    let v = of_value(m, env, target)?;
                    return sum_of(m, v, env);
                };
                m.world.walk(set)
            }
        };
        #[cfg(feature = "jit")]
        if let Some(unit) = &unit
            && !unit.idle()
        {
            let sum = unit.sum(m, walk, &what, env)?;
            return Ok(Value::Number(crate::prims::math::checked(sum)?));
        }
        let mut sum = 0.0;
        crate::world::walk_each!(m.world, walk, |a| {
            if let Value::Number(x) = what(m, &env.with_agent(a))? {
                sum += x;
            }
        });
        Ok(Value::Number(crate::prims::math::checked(sum)?))
    })
}
