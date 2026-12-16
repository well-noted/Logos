//! The closures `val` builds for list reporters: `map`, `filter`, `reduce`, `sort-by` and
//! `n-values` with a reporter that runs in the slots, statistics of a part of a list read in
//! place, `item`, `sublist`, `first` and the rest, `max` and `min` of a list, and `list`.
//! Each works its inputs out as the tree's primitive does, in the same order, with its errors.

use super::*;

/// `map`, `filter`, `reduce`, `sort-by` and `n-values` with an anonymous reporter that
/// runs in the slots (`closure/inline.rs`): the inputs worked out in the order
/// `prims/lists.rs` works them out, with its errors, then its loop.
pub(super) fn map_inline(cx: &Ctx, args: &[Node]) -> Val {
    let Some(f) = Inline::of(cx, &args[0]) else {
        unreachable!("matched above")
    };
    let lists = vals(cx, &args[1..]);
    Box::new(move |m, env| {
        let lists = list_inputs(m, env, Prim::Map, &lists)?;
        m.map_items(&lists, crate::eval::Callee::Inline(&f), *env)
    })
}

pub(super) fn filter_or_reduce_inline(cx: &Ctx, prim: &Prim, args: &[Node]) -> Val {
    let Some(f) = Inline::of(cx, &args[0]) else {
        unreachable!("matched above")
    };
    let (prim, list) = (*prim, val(cx, &args[1]));
    Box::new(move |m, env| {
        let items = match list(m, env)? {
            Value::List(items) => items,
            other => return Err(m.type_error(prim, "a list", &other)),
        };
        let f = crate::eval::Callee::Inline(&f);
        if prim == Prim::Filter {
            m.filter_items(&items, f, *env)
        } else {
            m.reduce_items(&items, f, *env)
        }
    })
}

pub(super) fn sort_by_inline(cx: &Ctx, args: &[Node]) -> Val {
    let Some(f) = Inline::of(cx, &args[0]) else {
        unreachable!("matched above")
    };
    let given = val(cx, &args[1]);
    Box::new(move |m, env| {
        let given = given(m, env)?;
        let items = m.sort_by_input(given)?;
        m.sort_by_items(items, crate::eval::Callee::Inline(&f), *env)
    })
}

pub(super) fn n_values_inline(cx: &Ctx, args: &[Node]) -> Val {
    let Some(f) = Inline::of(cx, &args[1]) else {
        unreachable!("matched above")
    };
    let n = val(cx, &args[0]);
    Box::new(move |m, env| {
        let n = n(m, env)?;
        let n = m.number_of(Prim::NValues, &n)?;
        m.n_values_items(n, crate::eval::Callee::Inline(&f), *env)
    })
}

/// `sum` of such a `map`: the numbers added as the reporter gives them, in the list's
/// order, as `sum` adds the list `map` would make, without making it.
pub(super) fn sum_of_map(cx: &Ctx, args: &[Node]) -> Val {
    let Some((lambda, lists)) = slotted_map(&args[0]) else {
        unreachable!("matched above")
    };
    let (lambda, lists) = (lambda.clone(), list_args(cx, lists));
    Box::new(move |m, env| {
        let mut sum = 0.0;
        let made = map_slotted(m, env, &lambda, &lists, |v| {
            if let Value::Number(x) = v {
                sum += x;
            }
        })?;
        match made {
            Mapped::Each => Ok(Value::Number(checked(sum)?)),
            Mapped::Whole(v) => sum_of(m, v, env),
        }
    })
}

/// `reduce sentence xs` (or an anonymous reporter that is `sentence` of its two inputs
/// in order), as `prims/lists.rs` folds it: `sentence` puts a list's items and anything
/// else as it is, so with two or more items the fold is each item's items (or the item)
/// one after the other, made in one list instead of a list joined to at every step.
/// Fewer items, or an input that isn't a list, go to the primitive with their errors.
pub(super) fn reduce_sentence(cx: &Ctx, args: &[Node]) -> Val {
    let (reporter, list) = (val(cx, &args[0]), val(cx, &args[1]));
    Box::new(move |m, env| {
        let reporter = reporter(m, env)?;
        let v = list(m, env)?;
        if let Value::List(items) = &v
            && items.len() >= 2
        {
            let mut joined = Vec::new();
            for item in items.iter() {
                match item {
                    Value::List(inner) => joined.extend(inner.iter().cloned()),
                    other => joined.push(other.clone()),
                }
            }
            return Ok(Value::list(joined));
        }
        tree_with(m, Prim::Reduce, vec![reporter, v], env)
    })
}

/// `map` with an anonymous reporter written in place that reads only its own inputs,
/// as `prims/lists.rs` maps: the lists read in turn, then the reporter run on each
/// item with its inputs in the slots, without making the anonymous procedure. A list
/// given as `but-first`, `but-last` or `sublist` of a list is read in place
/// ([`ListArg`]).
pub(super) fn map_in_place(cx: &Ctx, node: &Node) -> Val {
    let Some((lambda, lists)) = slotted_map(node) else {
        unreachable!("matched above")
    };
    let (lambda, lists) = (lambda.clone(), list_args(cx, lists));
    Box::new(move |m, env| {
        let mut items = Vec::new();
        match map_slotted(m, env, &lambda, &lists, |v| items.push(v))? {
            Mapped::Each => Ok(Value::list(items)),
            Mapped::Whole(v) => Ok(v),
        }
    })
}

/// `mean`, `sum`, `max`, `min`, `median`, `variance`, `standard-deviation` and `length` of a
/// `sublist`, a `but-first` or a `but-last`, or of a list kept in a variable or written in
/// the code: the items read where they are, by index, with no list made and no item
/// copied. The inputs are worked out in the order `sublist` works them out, a part that
/// `sublist` would refuse is left to the tree for its error, and the numbers come from
/// `Machine::statistic_range`, which the tree's evaluator uses too.
pub(super) fn statistic_of_part(cx: &Ctx, prim: &Prim, args: &[Node]) -> Val {
    let prim = *prim;
    let input = match &args[0] {
        Node::Prim(Prim::Sublist | Prim::ButFirst | Prim::ButLast, _) => RangeIn::Part(
            list_args(cx, &args[..1])
                .into_vec()
                .pop()
                .expect("one input"),
        ),
        other => RangeIn::Read(operand(cx, other)),
    };
    Box::new(move |m, env| {
        let part = match &input {
            RangeIn::Read(o) => {
                if let Some(Value::List(items)) = o.peek(m, env) {
                    return reduce_range(m, prim, items, 0, items.len());
                }
                match o.get(m, env)? {
                    Value::List(list) => Ok(Part::whole(list)),
                    other => Err(other),
                }
            }
            RangeIn::Part(p) => p.get(m, env)?,
        };
        match part {
            Ok(p) => reduce_range(m, prim, &p.list, p.start, p.start + p.len),
            Err(other) => tree_with(m, prim, vec![other], env),
        }
    })
}

/// `first`, `last`, `but-first`, `but-last`, `length` and `sum` of a list, as
/// `prims/lists.rs` and `prims/math.rs` work them out; anything else (a string, an empty
/// list, an input of another type) is left to them with the input already worked out.
pub(super) fn list_reporter(cx: &Ctx, prim: &Prim, args: &[Node]) -> Val {
    let (prim, list, constant) = (*prim, val(cx, &args[0]), crate::fold::is_constant(&args[0]));
    Box::new(move |m, env| {
        let v = list(m, env)?;
        if let Value::List(items) = &v {
            let len = items.len();
            match prim {
                Prim::Length => return Ok(Value::Number(len as f64)),
                // The numbers added in the list's order; other items are passed over.
                Prim::Sum => return sum_of(m, v, env),
                _ if len == 0 => {}
                Prim::First => return Ok(items[0].clone()),
                Prim::Last => return Ok(items[len - 1].clone()),
                Prim::ButFirst => return Ok(Value::List(items.part(1, len))),
                _ => return Ok(Value::List(items.part(0, len - 1))),
            }
        }
        tree_with_input(m, prim, v, constant, env)
    })
}

/// `one-of` a list written in the code: the one draw `one-of` makes, with no copy of the
/// list; an empty one is left to the tree, for its error.
pub(super) fn one_of_list(args: &[Node]) -> Val {
    let Node::Const(Value::List(list)) = &args[0] else {
        unreachable!("matched above")
    };
    let list = list.clone();
    Box::new(
        move |m, _| match crate::random::one_of(m.world.rng(), list.len()) {
            Some(i) => Ok(list[i].clone()),
            None => unreachable!("the list has items"),
        },
    )
}

/// `item` of a list, its inputs worked out left to right (the index, then the list), as
/// NetLogo does, and `item` of a string of ASCII characters, whose characters are its
/// bytes; another string or an index out of range is left to `prims/lists.rs`.
pub(super) fn item_of(cx: &Ctx, args: &[Node]) -> Val {
    let index = val(cx, &args[0]);
    // Read in place only what reading has no effect on; anything else is worked out.
    let list = match &args[1] {
        Node::Const(_) | Node::Local(_) | Node::Global(_) | Node::Var(_) => operand(cx, &args[1]),
        other => Operand::Code(val(cx, other)),
    };
    Box::new(move |m, env| {
        // The index first, then the list, as NetLogo does. A list read in place (a constant, a
        // variable) is not copied to take an item.
        let i = index(m, env)?;
        match (list.peek(m, env), &i) {
            (Some(Value::List(items)), Value::Number(n)) => {
                let n = n.trunc();
                if n >= 0.0 && n < items.len() as f64 {
                    return Ok(items[n as usize].clone());
                }
            }
            (Some(Value::String(s)), Value::Number(n)) => {
                if let Some(c) = ascii_item(s, *n) {
                    return Ok(c);
                }
            }
            _ => {}
        }
        let seq = list.get(m, env)?;
        match (&seq, &i) {
            (Value::List(items), Value::Number(n)) => {
                let n = n.trunc();
                if n >= 0.0 && n < items.len() as f64 {
                    return Ok(items[n as usize].clone());
                }
            }
            (Value::String(s), Value::Number(n)) => {
                if let Some(c) = ascii_item(s, *n) {
                    return Ok(c);
                }
            }
            _ => {}
        }
        tree_with(m, Prim::Item, vec![i, seq], env)
    })
}

/// `sublist` of a list, its inputs worked out and checked in order, as `prims/lists.rs`
/// does (`sublist_inputs`); a part it would refuse gets its error from `part_range`.
pub(super) fn sublist_of(cx: &Ctx, args: &[Node]) -> Val {
    let (list, from, to) = (val(cx, &args[0]), val(cx, &args[1]), val(cx, &args[2]));
    Box::new(move |m, env| {
        let (items, start, end) = sublist_inputs(m, &list, &from, &to, env)?;
        if start >= 0.0 && start <= end && end <= items.len() as f64 {
            return Ok(Value::List(items.part(start as usize, end as usize)));
        }
        let (start, end) = part_range(items.len(), None, start, end)?;
        Ok(Value::List(items.part(start, end)))
    })
}

/// `max (list a b)` and `min (list ...)`, as `prims/math.rs` finds them, with no list
/// made while every item is a number.
pub(super) fn max_or_min_of_list(cx: &Ctx, prim: &Prim, args: &[Node]) -> Val {
    let Node::Prim(_, items) = &args[0] else {
        unreachable!("matched above")
    };
    let prim = *prim;
    let items: Box<[Operand]> = items.iter().map(|n| operand(cx, n)).collect();
    Box::new(move |m, env| {
        let mut numbers = [0.0; 8];
        let mut n = 0;
        for (i, o) in items.iter().enumerate() {
            let v = match o.number(m, env) {
                Some(x) => Value::Number(x),
                None => o.get(m, env)?,
            };
            if let Value::Number(x) = v {
                numbers[n] = x;
                n += 1;
                continue;
            }
            // An item that isn't a number: the list as `list` makes it, the items
            // after it read in turn, and `max` or `min` of that.
            let mut values: Vec<Value> = numbers[..n].iter().map(|x| Value::Number(*x)).collect();
            values.push(v);
            for o in &items[i + 1..] {
                values.push(o.get(m, env)?);
            }
            let numbers: Vec<f64> = values.iter().filter_map(Value::as_number).collect();
            return m.statistic(prim, &numbers, &values);
        }
        let mut best = numbers[0];
        for &x in &numbers[1..n] {
            if (prim == Prim::Max && x > best) || (prim == Prim::Min && x < best) {
                best = x;
            }
        }
        Ok(Value::Number(best))
    })
}

/// `list a b ...`: its inputs worked out left to right, as `prims/lists.rs` does, into
/// one array, without going through the tree's evaluator for the primitive.
pub(super) fn list_of(cx: &Ctx, items: &[Node]) -> Val {
    let items = vals(cx, items);
    Box::new(move |m, env| {
        let mut out = Vec::with_capacity(items.len());
        for item in items.iter() {
            out.push(item(m, env)?);
        }
        Ok(Value::list(out))
    })
}
