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
    let n = val(cx, &args[0]);
    // A reporter of no inputs that is a constant (`n-values k [ 1 ]`) reports the constant at
    // every call and has no effect, so the list is the constant k times.
    if let Node::Lambda(l) = &args[1]
        && l.params == 0
        && let crate::code::LambdaBody::Reporter(Node::Const(c)) = &l.body
    {
        let c = c.clone();
        return Box::new(move |m, env| {
            let n = n(m, env)?;
            let n = m.number_of(Prim::NValues, &n)?;
            let n = crate::eval::Machine::n_values_count(n)?;
            Ok(Value::list(vec![c.clone(); n]))
        });
    }
    let Some(f) = Inline::of(cx, &args[1]) else {
        unreachable!("matched above")
    };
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
        let made = map_slotted(m, env, &lambda, &lists, |m, f| {
            match f {
                ReporterCode::Number(f) => sum += f(m, env)?,
                ReporterCode::Value(f) => {
                    if let Value::Number(x) = f(m, env)? {
                        sum += x;
                    }
                }
            }
            Ok(())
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
        let made = map_slotted(m, env, &lambda, &lists, |m, f| {
            items.push(f.report(m, env)?);
            Ok(())
        })?;
        match made {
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
    if let (Prim::Length, Node::Prim(Prim::Word, parts)) = (prim, &args[0]) {
        return length_of_word(cx, parts);
    }
    let (prim, list, constant) = (*prim, val(cx, &args[0]), crate::fold::is_constant(&args[0]));
    Box::new(move |m, env| {
        let v = list(m, env)?;
        if let (Value::String(s), Prim::Length) = (&v, prim) {
            return Ok(Value::Number(s.chars().count() as f64));
        }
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

/// `Ok` of a copy of an item, made in a function of its own so that the copy is written straight
/// to the caller's result. Written in place as `return Ok(item.clone())`, the copy goes to a
/// temporary that is then moved to the result, and reading that temporary back waits on the
/// narrower writes that made it: `item` of a list of numbers took about a fifth longer.
#[inline(never)]
fn cloned_item(item: &Value) -> Result<Value> {
    Ok(item.clone())
}

/// `item` of a list, its inputs worked out left to right (the index, then the list), as
/// NetLogo does, and `item` of a string of ASCII characters, whose characters are its
/// bytes; another string or an index out of range is left to `prims/lists.rs`.
pub(super) fn item_of(cx: &Ctx, args: &[Node]) -> Val {
    let index = operand(cx, &args[0]);
    // Read in place only what reading has no effect on; anything else is worked out.
    let list = match &args[1] {
        Node::Const(_) | Node::Local(_) | Node::Global(_) | Node::Var(_) => operand(cx, &args[1]),
        // `item i item j L`: the inner item read where it is when it can be.
        Node::Prim(Prim::Item, _) => operand(cx, &args[1]),
        other => Operand::Code(val(cx, other)),
    };
    Box::new(move |m, env| {
        // The common case first: an index read in place as a number (a constant, a variable)
        // and a list read in place, neither of which reading has an effect on. An index from 0
        // to the length less one after it is cut to a whole number is one above -1 that the
        // cast cuts and `get` finds; anything else goes the way below, which reads both again.
        if let Some(n) = index.number(m, env)
            && n > -1.0
            && let Some(Value::List(items)) = list.peek(m, env)
            && let Some(v) = items.get(n as usize)
        {
            return cloned_item(v);
        }
        // The index first, then the list, as NetLogo does. A list read in place (a constant, a
        // variable) is not copied to take an item.
        let i = index.get(m, env)?;
        match (list.peek(m, env), &i) {
            (Some(Value::List(items)), Value::Number(n)) => {
                // One look at the list for the bounds and the item: an index past the end
                // (the cast saturates) finds nothing and is left to the error below.
                let n = n.trunc();
                if n >= 0.0
                    && let Some(v) = items.get(n as usize)
                {
                    return cloned_item(v);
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
                if n >= 0.0
                    && let Some(v) = items.get(n as usize)
                {
                    return Ok(v.clone());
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
            return m.statistic(prim, &numbers, || values.clone());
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

/// `empty?`, as `prims/lists.rs` has it: a list or a string read in place where it is one,
/// anything else worked out and given to the tree, which gives the same error.
pub(super) fn empty_of(cx: &Ctx, args: &[Node]) -> Val {
    let x = operand(cx, &args[0]);
    Box::new(move |m, env| {
        match x.peek(m, env) {
            Some(Value::List(items)) => return Ok(Value::Boolean(items.is_empty())),
            Some(Value::String(s)) => return Ok(Value::Boolean(s.is_empty())),
            _ => {}
        }
        let v = x.get(m, env)?;
        match &v {
            Value::List(items) => Ok(Value::Boolean(items.is_empty())),
            Value::String(s) => Ok(Value::Boolean(s.is_empty())),
            _ => tree_with(m, Prim::Empty, vec![v], env),
        }
    })
}

/// `member?` of a value in a list, as `prims/lists.rs` has it: the list worked out first, then
/// the value, and the value found by `=`. A list read where it is (a constant, a slot or a
/// global) is read after the value instead, which changes nothing, as reading it has no effect
/// and can't fail; the value too is read in place when it can be. In a string or an agentset
/// it is looked for with both inputs worked out, as the tree looks ([`Machine::member_in`]).
///
/// The value `(list a b ...)` of inputs read in place (constants, slots, globals), looked for
/// in a list read in place, is compared with each item where it is, with no list made: an item
/// is equal to it when it is a list of as many items, each equal to its input.
///
/// A patch looked for in `[ neighbors ] of` a patch read in place is looked for among
/// their ids, with no agentset made.
pub(super) fn member_of(cx: &Ctx, args: &[Node]) -> Val {
    let (x, seq) = (operand(cx, &args[0]), operand(cx, &args[1]));
    if let Node::Prim(Prim::Of, of) = &args[1]
        && let [Node::Reporter(r), target] = &of[..]
        && let Some(prim) = around(r)
        && matches!(target, Node::Var(_) | Node::Local(_) | Node::Global(_))
    {
        let target = operand(cx, target);
        return Box::new(move |m, env| {
            let middle = match target.peek(m, env) {
                Some(Value::Patch(p)) => Some(*p),
                _ => None,
            };
            let Some(p) = middle else {
                let s = seq.get(m, env)?;
                let v = x.get(m, env)?;
                return member_elsewhere(m, v, s, env);
            };
            let v = x.get(m, env)?;
            if let Value::Patch(q) = v {
                let mut ids = [crate::value::PatchId(0); 8];
                let n = m.neighbors_into(p, prim == Prim::Neighbors, &mut ids);
                return Ok(Value::Boolean(ids[..n].contains(&q)));
            }
            let s = seq.get(m, env)?;
            member_elsewhere(m, v, s, env)
        });
    }
    let seq_in_place = matches!(
        seq,
        Operand::Const(_) | Operand::Slot(_) | Operand::Global(_)
    );
    if seq_in_place
        && let Node::Prim(Prim::List, parts) = &args[0]
        && !parts.is_empty()
    {
        let parts: Box<[Operand]> = parts.iter().map(|n| operand(cx, n)).collect();
        if parts
            .iter()
            .all(|o| matches!(o, Operand::Const(_) | Operand::Slot(_) | Operand::Global(_)))
        {
            return Box::new(move |m, env| {
                if let Some(Value::List(items)) = seq.peek(m, env) {
                    let same = |i: &Value| match i {
                        Value::List(l) => {
                            l.len() == parts.len()
                                && l.iter().zip(parts.iter()).all(|(p, o)| {
                                    o.peek(m, env).is_some_and(|w| equal(m.world, p, w))
                                })
                        }
                        _ => false,
                    };
                    return Ok(Value::Boolean(items.iter().any(same)));
                }
                let v = x.get(m, env)?;
                let s = seq.get(m, env)?;
                tree_with(m, Prim::Member, vec![v, s], env)
            });
        }
    }
    Box::new(move |m, env| {
        if seq_in_place {
            if let Some(v) = x.peek(m, env)
                && let Some(Value::List(items)) = seq.peek(m, env)
            {
                return Ok(Value::Boolean(list_has(m.world, items, v)));
            }
            let v = x.get(m, env)?;
            if let Some(Value::List(items)) = seq.peek(m, env) {
                return Ok(Value::Boolean(list_has(m.world, items, &v)));
            }
            let s = seq.get(m, env)?;
            return member_elsewhere(m, v, s, env);
        }
        let s = seq.get(m, env)?;
        let v = x.get(m, env)?;
        if let Value::List(items) = &s {
            return Ok(Value::Boolean(list_has(m.world, items, &v)));
        }
        member_elsewhere(m, v, s, env)
    })
}

/// `member?` with both inputs worked out, when what is looked in isn't a list: the tree is
/// left only the errors.
fn member_elsewhere(m: &mut Machine<'_>, v: Value, seq: Value, env: &Env) -> Result<Value> {
    match m.member_in(&v, &seq) {
        Some(found) => Ok(Value::Boolean(found)),
        None => tree_with(m, Prim::Member, vec![v, seq], env),
    }
}

/// Whether a list has an item equal to `v` by `=` ([`equal`]). A number is equal only to a
/// number of the same value, and a living turtle only to itself, so they are compared where the
/// items are, with no call per item.
#[inline(always)]
fn list_has(world: &crate::world::World, items: &crate::value::List, v: &Value) -> bool {
    match v {
        Value::Number(n) => items
            .iter()
            .any(|i| matches!(i, Value::Number(x) if x == n)),
        Value::Turtle(w) if world.turtle_alive(*w) => items
            .iter()
            .any(|i| matches!(i, Value::Turtle(x) if x == w)),
        _ => items.iter().any(|i| equal(world, i, v)),
    }
}

/// `table:get-or-default` and `table:has-key?`, as `prims/data.rs` has them: the table, then
/// the key, read in place where it can be; the default is worked out only when the key isn't
/// in the table.
pub(super) fn table_read(cx: &Ctx, op: crate::prims::DataOp, args: &[Node]) -> Val {
    let prim = Prim::Data(op);
    let (t, k) = (operand(cx, &args[0]), operand(cx, &args[1]));
    let default = (op == crate::prims::DataOp::TableGetOrDefault).then(|| val(cx, &args[2]));
    Box::new(move |m, env| {
        let t = t.get(m, env)?;
        let t = m.table_of(prim, t)?;
        let found = match k.peek(m, env) {
            Some(k) => crate::prims::table_find(&t, k),
            None => {
                let k = k.get(m, env)?;
                crate::prims::table_find(&t, &k)
            }
        };
        match (&default, found) {
            (None, found) => Ok(Value::Boolean(found.is_some())),
            (Some(_), Some(v)) => Ok(v),
            (Some(d), None) => d(m, env),
        }
    })
}

/// `table:put`, as `prims/data.rs` has it: the table, the key, then the value.
pub(super) fn table_put(cx: &Ctx, args: &[Node]) -> Cmd {
    let prim = Prim::Data(crate::prims::DataOp::TablePut);
    let (t, k, v) = (
        operand(cx, &args[0]),
        operand(cx, &args[1]),
        val(cx, &args[2]),
    );
    Box::new(move |m, env| {
        let t = t.get(m, env)?;
        let t = m.table_of(prim, t)?;
        let k = k.get(m, env)?;
        let v = v(m, env)?;
        m.table_put(&t, k, v)?;
        Ok(Flow::Next)
    })
}

/// `word`: its inputs joined as text, each added as soon as it is worked out.
pub(super) fn word_of(cx: &Ctx, parts: &[Node]) -> Val {
    let write = word_text(cx, parts);
    Box::new(move |m, env| {
        let mut text = String::with_capacity(32);
        write(m, env, &mut text)?;
        Ok(Value::string(&text))
    })
}

/// Adds the text of a `word` to a string.
type WriteText = Box<dyn Fn(&mut Machine<'_>, &Env<'_>, &mut String) -> Result<()> + Send + Sync>;

fn word_text(cx: &Ctx, parts: &[Node]) -> WriteText {
    let parts: Box<[Operand]> = parts.iter().map(|n| operand(cx, n)).collect();
    Box::new(move |m, env, text| {
        for part in parts.iter() {
            match part.peek(m, env) {
                Some(v) => m.word_push(text, v),
                None => {
                    let v = part.get(m, env)?;
                    m.word_push(text, &v);
                }
            }
        }
        crate::prims::data::stack_overflow().map_or(Ok(()), Err)
    })
}

/// `length` of a `word`: its text is written where the last one was, and no value is made of it.
fn length_of_word(cx: &Ctx, parts: &[Node]) -> Val {
    let write = word_text(cx, parts);
    Box::new(move |m, env| {
        // Taken while it is in use: an input may write another such text.
        let mut text = std::mem::take(&mut m.spare_text);
        text.clear();
        let written = write(m, env, &mut text);
        let length = text.chars().count();
        m.spare_text = text;
        written.map(|()| Value::Number(length as f64))
    })
}

/// `runresult` of a `word`: its text is written where the last one was, and no value is made
/// of it.
pub(super) fn run_result_of_word(
    cx: &Ctx,
    parts: &[Node],
    scope: std::sync::Arc<[(std::sync::Arc<str>, crate::code::Slot)]>,
    own: Option<u16>,
) -> Val {
    let write = word_text(cx, parts);
    Box::new(move |m, env| {
        // Taken while it is in use: the text may run another such `runresult`.
        let mut text = std::mem::take(&mut m.spare_text);
        text.clear();
        let written = write(m, env, &mut text);
        let result = written.and_then(|()| m.report_text(&text, &scope, own, *env));
        m.spare_text = text;
        result
    })
}

/// `list` of its inputs, left to right: an input read in place ([`operand`]) is copied
/// straight into the list, with no call.
pub(super) fn list_of<'n>(cx: &Ctx, items: impl Iterator<Item = &'n Node>) -> Val {
    let items: Box<[Operand]> = items.map(|n| operand(cx, n)).collect();
    Box::new(move |m, env| {
        let mut out = Vec::with_capacity(items.len());
        for item in items.iter() {
            out.push(item.get(m, env)?);
        }
        Ok(Value::list(out))
    })
}
