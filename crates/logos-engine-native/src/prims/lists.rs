//! Lists and strings. Lists are values: every primitive makes a new list and leaves its input
//! as it was.

use std::cmp::Ordering;
use std::sync::Arc;

use crate::code::Node;
use crate::dump::dump;
use crate::eval::{Callee, Env, Error, Machine, Result, reporter};
use crate::value::{Agent, PatchId, Value};

use super::Prim;
use super::math::{compare, equal};

/// A list or a string, the two kinds of sequence most list primitives take.
pub(crate) enum Seq {
    List(crate::value::List),
    Str(Arc<str>),
}

impl Seq {
    fn len(&self) -> usize {
        match self {
            Seq::List(items) => items.len(),
            Seq::Str(s) => s.chars().count(),
        }
    }
}

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

impl Machine<'_> {
    /// The items `sort-by` sorts: a list's, or an agentset's in a random order (the world
    /// shuffles its members, as NetLogo does).
    pub(crate) fn sort_by_input(&mut self, given: Value) -> Result<Vec<Value>> {
        Ok(match given {
            Value::List(items) => items.to_vec(),
            Value::AgentSet(set) => self
                .world
                .shuffled_members(&set)
                .into_iter()
                .map(agent_value)
                .collect(),
            other => return Err(self.type_error(Prim::SortBy, "a list or agentset", &other)),
        })
    }

    /// `sort-by` once its items are worked out, `f` the predicate.
    ///
    /// The items' positions are sorted rather than the items: each position stands for its
    /// item, so the predicate is called with the same pairs in the same order, and an item is
    /// never copied to be moved or compared, only lent to the predicate for the call
    /// ([`Machine::report_pair`]). The items are then taken out in the sorted order.
    pub(crate) fn sort_by_items(
        &mut self,
        mut items: Vec<Value>,
        f: Callee<'_>,
        env: Env,
    ) -> Result<Value> {
        let positions: Vec<usize> = (0..items.len()).collect();
        let mut before = |a: &usize, b: &usize, m: &mut Machine| -> Result<bool> {
            let r = m.report_pair(f, &mut items, *a, *b, env)?;
            m.bool_of(Prim::SortBy, &r)
        };
        // NetLogo calls the predicate in a fixed order, which a predicate that draws random
        // numbers makes visible: see `sortby`.
        let order = super::sortby::sort_by(self, positions, &mut before)?;
        Ok(Value::list(
            order
                .into_iter()
                .map(|i| std::mem::replace(&mut items[i], Value::Nobody))
                .collect(),
        ))
    }

    /// The length of the list `n-values` makes from its count: the count cut to a whole
    /// number, after the error for a negative one.
    pub(crate) fn n_values_count(n: f64) -> Result<usize> {
        if n < 0.0 {
            return Err(Error::runtime("N-VALUES cannot take a negative number."));
        }
        Ok(n.trunc() as usize)
    }

    /// `n-values` once its count is worked out, `f` the reporter.
    pub(crate) fn n_values_items(&mut self, n: f64, f: Callee<'_>, env: Env) -> Result<Value> {
        let n = Machine::n_values_count(n)?;
        let mut items = Vec::with_capacity(n);
        for i in 0..n {
            items.push(self.report_callee(f, &[Value::Number(i as f64)], env)?);
        }
        Ok(Value::list(items))
    }

    /// `map` once its lists are worked out, `f` the reporter.
    pub(crate) fn map_items(
        &mut self,
        lists: &[crate::value::List],
        f: Callee<'_>,
        env: Env,
    ) -> Result<Value> {
        let len = lists.first().map_or(0, |l| l.len());
        if lists.iter().any(|l| l.len() != len) {
            return Err(Error::runtime(
                "All the list arguments to MAP must be the same length.",
            ));
        }
        if let Callee::Inline(f) = f {
            return f.map(self, lists, len, env);
        }
        let mut items = Vec::with_capacity(len);
        let mut inputs = Vec::with_capacity(lists.len());
        for i in 0..len {
            inputs.clear();
            inputs.extend(lists.iter().map(|l| l[i].clone()));
            items.push(self.report_callee(f, &inputs, env)?);
        }
        Ok(Value::list(items))
    }

    /// `filter` once its list is worked out, `f` the reporter.
    pub(crate) fn filter_items(
        &mut self,
        items: &crate::value::List,
        f: Callee<'_>,
        env: Env,
    ) -> Result<Value> {
        let mut out = Vec::new();
        for i in items.iter() {
            let keep = self.report_callee(f, std::slice::from_ref(i), env)?;
            if self.bool_of(Prim::Filter, &keep)? {
                out.push(i.clone());
            }
        }
        Ok(Value::list(out))
    }

    /// `reduce` once its list is worked out, `f` the reporter.
    pub(crate) fn reduce_items(
        &mut self,
        items: &crate::value::List,
        f: Callee<'_>,
        env: Env,
    ) -> Result<Value> {
        let Some(first) = items.first() else {
            return Err(Error::runtime(
                "The list argument to reduce must not be empty.",
            ));
        };
        if let Callee::Inline(f) = f {
            return f.reduce(self, first, items.iter().skip(1), env);
        }
        let mut acc = first.clone();
        for i in items.iter().skip(1) {
            acc = self.report_callee(f, &[acc, i.clone()], env)?;
        }
        Ok(acc)
    }

    /// `replace-item` or `insert-item` with its three inputs worked out: the index, the
    /// sequence (already checked to be a list or a string), then the value.
    pub(crate) fn replace_item_of(&self, prim: Prim, n: f64, seq: Seq, v: Value) -> Result<Value> {
        let insert = prim == Prim::InsertItem;
        Ok(match &seq {
            Seq::List(items) => {
                let i = self.index_in(prim, n, &seq, insert)?;
                Value::List(if insert {
                    items.with_inserted(i, v)
                } else {
                    items.with_item(i, v)
                })
            }
            Seq::Str(s) => {
                let Value::String(text) = &v else {
                    return Err(self.type_error(prim, "a string", &v));
                };
                let c = chars(s);
                let i = self.index_in(prim, n, &seq, insert)?;
                let skip = if insert { 0 } else { 1 };
                let mut out: String = c[..i].iter().collect();
                out.push_str(text);
                out.extend(c[i + skip..].iter());
                Value::string(&out)
            }
        })
    }

    /// The second input of `replace-item` or `insert-item`, checked only after the value has been
    /// worked out: a list or a string, or NetLogo's error, which names the types "a string or
    /// list" (recorded in `tests/data/speed_paths_netlogo.txt`).
    pub(crate) fn replace_seq(&self, prim: Prim, v: Value) -> Result<Seq> {
        match v {
            Value::List(items) => Ok(Seq::List(items)),
            Value::String(s) => Ok(Seq::Str(s)),
            other => Err(self.type_error(prim, "a string or list", &other)),
        }
    }

    /// A list or a string, or the error for another value, as the sequence primitives take it.
    pub(crate) fn seq_of(&self, prim: Prim, v: Value) -> Result<Seq> {
        match (prim, v) {
            // `sublist` takes only a list and `substring` only a string, as NetLogo 7.0.4 says.
            (Prim::Sublist, Value::List(items)) => Ok(Seq::List(items)),
            (Prim::Substring, Value::String(s)) => Ok(Seq::Str(s)),
            (Prim::Sublist, other) => Err(self.type_error(prim, "a list", &other)),
            (Prim::Substring, other) => Err(self.type_error(prim, "a string", &other)),
            (_, Value::List(items)) => Ok(Seq::List(items)),
            (_, Value::String(s)) => Ok(Seq::Str(s)),
            (_, other) => Err(self.type_error(prim, "a string or list", &other)),
        }
    }

    /// What `word` makes of one input: a string as it is, anything else as `dump` shows it.
    pub(crate) fn word_push(&self, text: &mut String, v: &Value) {
        match v {
            Value::String(s) => text.push_str(s),
            Value::Number(n) => crate::dump::push_number(text, *n),
            v => text.push_str(&dump(self.world, v, false)),
        }
    }
}

/// `items` with the next input of `sentence` joined to it: a list's items, or anything else as
/// one item.
#[inline]
pub(crate) fn join(items: crate::value::List, next: Value) -> crate::value::List {
    match next {
        Value::List(inner) if items.is_empty() => inner,
        Value::List(inner) => items.append(&inner),
        other => items.push_last(other),
    }
}

/// `fput` or `lput` of a value onto a list. A list held by nothing else (one just made, such as
/// `but-last L`) gets the item in place; one held elsewhere is copied ([`List::push_last`]).
///
/// [`List::push_last`]: crate::value::List::push_last
pub(crate) fn fput_lput(prim: Prim, item: Value, list: crate::value::List) -> Value {
    Value::List(if prim == Prim::Fput {
        list.push_first(item)
    } else {
        list.push_last(item)
    })
}

/// Whether `set G v` is `set G lput x G`, `set G fput x G` or `set G remove x G` on global `g`,
/// which [`Machine::put_on_global`] does in place.
pub(crate) fn puts_on_global(g: usize, value: &Node) -> bool {
    matches!(value, Node::Prim(Prim::Lput | Prim::Fput | Prim::Remove, args)
        if args.len() == 2 && matches!(&args[1], Node::Global(h) if *h == g))
}

impl Machine<'_> {
    /// The end of `set G lput x G` (or `fput`, or `remove`), with the item `x` already worked out: as NetLogo
    /// works inputs out left to right, the global is read after the item, which may have changed
    /// it. The list is taken out of the global while the item is put on, so a list nothing else
    /// holds gets it in place ([`crate::value::List::push_last`]) instead of being copied. A value
    /// that isn't a list is put back before the type error `lput` gives, or for `remove` to take
    /// from a string.
    pub(crate) fn put_on_global(&mut self, prim: Prim, g: usize, item: Value) -> Result<()> {
        match self.world.take_global(g) {
            Value::List(items) => {
                let made = if prim == Prim::Remove {
                    Value::List(removed(self.world, items, &item))
                } else {
                    fput_lput(prim, item, items)
                };
                self.world.set_global(g, made);
                Ok(())
            }
            other if prim == Prim::Remove => {
                self.world.set_global(g, other.clone());
                let made = self.remove_from(&item, other)?;
                self.world.set_global(g, made);
                Ok(())
            }
            other => {
                let e = self.type_error(prim, "a list", &other);
                self.world.set_global(g, other);
                Err(e)
            }
        }
    }

    /// `remove` with its inputs worked out.
    fn remove_from(&self, v: &Value, seq: Value) -> Result<Value> {
        Ok(match self.seq_of(Prim::Remove, seq)? {
            Seq::List(items) => Value::List(removed(self.world, items, v)),
            Seq::Str(s) => match v {
                Value::String(sub) if !sub.is_empty() => Value::string(&s.replace(&**sub, "")),
                Value::String(_) => Value::String(s),
                other => return Err(self.type_error(Prim::Remove, "a string", other)),
            },
        })
    }

    fn seq_arg(&mut self, prim: Prim, args: &[Node], i: usize, env: Env) -> Result<Seq> {
        let v = self.arg(args, i, env)?;
        self.seq_of(prim, v)
    }

    /// A whole-number index into `seq`, for `item` and the primitives that change one item;
    /// `inclusive` allows the index just past the end. NetLogo's messages, recorded: the index
    /// is cut to a whole number first, and `item` calls a string a list.
    /// The index `n` (input 0, worked out before the list, as NetLogo works inputs out left to
    /// right) checked against `seq`.
    fn index_in(&self, prim: Prim, n: f64, seq: &Seq, inclusive: bool) -> Result<usize> {
        let n = n.trunc();
        let len = seq.len();
        let limit = if inclusive {
            len as f64
        } else {
            len as f64 - 1.0
        };
        if n < 0.0 {
            return Err(Error::runtime(format!(
                "{} isn't greater than or equal to zero.",
                int_text(n)
            )));
        }
        if n > limit {
            let (kind, shown) = match seq {
                Seq::List(items) => ("list", dump(self.world, &Value::List(items.clone()), false)),
                Seq::Str(s) if prim == Prim::Item => ("list", s.to_string()),
                Seq::Str(s) => ("string", s.to_string()),
            };
            return Err(Error::runtime(format!(
                "Can't find element {} of the {kind} {shown}, which is only of length {len}.",
                int_text(n)
            )));
        }
        Ok(n as usize)
    }

    pub(crate) fn eval_list(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        use Prim::*;
        Ok(match prim {
            List => {
                let mut items = Vec::with_capacity(args.len());
                for i in 0..args.len() {
                    items.push(self.arg(args, i, env)?);
                }
                Value::list(items)
            }
            Sentence => {
                // Lists joined as they are, sharing their items; anything else put last.
                let mut items = crate::value::List::new();
                for i in 0..args.len() {
                    items = join(items, self.arg(args, i, env)?);
                }
                Value::List(items)
            }
            Fput | Lput => {
                let item = self.arg(args, 0, env)?;
                let list = self.list_arg(prim, args, 1, env)?;
                fput_lput(prim, item, list)
            }
            First | Last | ButFirst | ButLast | Bf | Bl | Butfirst | Butlast => {
                let seq = self.seq_arg(prim, args, 0, env)?;
                // NetLogo's messages, recorded (`but-first` and `but-last` of an empty string
                // name `report`).
                let empty = || {
                    Error::runtime(match (&seq, prim) {
                        (Seq::List(_), First | Last) => "List is empty.".to_owned(),
                        (Seq::List(_), _) => format!("{} got an empty list as input.", prim.name()),
                        (Seq::Str(_), First | Last) => "String is empty.".to_owned(),
                        // A string typed into the code, or one NetLogo folded from constants, names the primitive; a computed one
                        // names the instruction that was running (`report`, `set`), which the
                        // engine doesn't know here, so it keeps `report` (recorded).
                        (Seq::Str(_), _) if args.first().is_some_and(crate::fold::is_constant) => {
                            format!(
                                "{} got an empty string as input.",
                                prim.name().to_ascii_lowercase()
                            )
                        }
                        (Seq::Str(_), _) => {
                            crate::code::note_empty_prim(prim);
                            "report got an empty string as input.".to_owned()
                        }
                    })
                };
                match &seq {
                    Seq::List(items) => {
                        if items.is_empty() {
                            return Err(empty());
                        }
                        match prim {
                            First => items[0].clone(),
                            Last => items[items.len() - 1].clone(),
                            ButFirst | Bf | Butfirst => Value::List(items.part(1, items.len())),
                            _ => Value::List(items.part(0, items.len() - 1)),
                        }
                    }
                    Seq::Str(s) => {
                        let c = chars(s);
                        if c.is_empty() {
                            return Err(empty());
                        }
                        let text: String = match prim {
                            First => c[..1].iter().collect(),
                            Last => c[c.len() - 1..].iter().collect(),
                            ButFirst | Bf | Butfirst => c[1..].iter().collect(),
                            _ => c[..c.len() - 1].iter().collect(),
                        };
                        Value::string(&text)
                    }
                }
            }
            Item => {
                let n = self.number_arg(prim, args, 0, env)?;
                let seq = self.seq_arg(prim, args, 1, env)?;
                let i = self.index_in(prim, n, &seq, false)?;
                match seq {
                    Seq::List(items) => items[i].clone(),
                    Seq::Str(s) => Value::string(&chars(&s)[i].to_string()),
                }
            }
            Sublist | Substring => {
                let seq = self.seq_arg(prim, args, 0, env)?;
                let len = seq.len();
                let start = self.number_arg(prim, args, 1, env)?.trunc();
                let end = self.number_arg(prim, args, 2, env)?.trunc();
                let text = match &seq {
                    Seq::List(_) => None,
                    Seq::Str(s) => Some(&**s),
                };
                let (start, end) = part_range(len, text, start, end)?;
                match seq {
                    Seq::List(items) => Value::List(items.part(start, end)),
                    Seq::Str(s) => Value::string(&chars(&s)[start..end].iter().collect::<String>()),
                }
            }
            // `length` of a `sublist`: the sublist's inputs worked out and checked as `sublist`
            // does, and its length read from them, with no list made.
            Length if matches!(args, [Node::Prim(Sublist, sub)] if sub.len() == 3) => {
                let [Node::Prim(_, sub)] = args else {
                    unreachable!("matched above")
                };
                let (_, start, end) = self.sublist_range(sub, env)?;
                Value::Number((end - start) as f64)
            }
            Length => match self.seq_arg(prim, args, 0, env)? {
                Seq::List(items) => Value::Number(items.len() as f64),
                Seq::Str(s) => Value::Number(s.chars().count() as f64),
            },
            Empty => match self.seq_arg(prim, args, 0, env)? {
                Seq::List(items) => Value::Boolean(items.is_empty()),
                Seq::Str(s) => Value::Boolean(s.is_empty()),
            },
            Member => {
                // The list (or string or agentset) first, then the value: NetLogo 7.0.4 works
                // `member?`'s and `position`'s inputs out right to left (measured: `member?
                // (random 10) (list random 10 ...)` draws for the list first).
                let seq = self.arg(args, 1, env)?;
                let v = self.arg(args, 0, env)?;
                match (self.member_in(&v, &seq), &seq) {
                    (Some(found), _) => Value::Boolean(found),
                    (None, Value::String(_)) => return Err(self.type_error(prim, "a string", &v)),
                    (None, Value::AgentSet(_)) => {
                        return Err(match self.single_agent(prim, &v) {
                            Err(dead) if v.agent().is_some() => dead,
                            _ => self.type_error(prim, "an agent", &v),
                        });
                    }
                    (None, other) => {
                        return Err(self.type_error(prim, "a string or list or agentset", other));
                    }
                }
            }
            Position => {
                // Right to left, as `member?`.
                let seq = self.seq_arg(prim, args, 1, env)?;
                let v = self.arg(args, 0, env)?;
                match seq {
                    Seq::List(items) => match items.iter().position(|i| equal(self.world, i, &v)) {
                        Some(i) => Value::Number(i as f64),
                        None => Value::Boolean(false),
                    },
                    Seq::Str(s) => match &v {
                        Value::String(sub) => match s.find(&**sub) {
                            Some(byte) => Value::Number(s[..byte].chars().count() as f64),
                            None => Value::Boolean(false),
                        },
                        other => return Err(self.type_error(prim, "a string", other)),
                    },
                }
            }
            Remove => {
                let v = self.arg(args, 0, env)?;
                let seq = self.arg(args, 1, env)?;
                self.remove_from(&v, seq)?
            }
            RemoveItem => {
                let n = self.number_arg(prim, args, 0, env)?;
                let seq = self.seq_arg(prim, args, 1, env)?;
                let i = self.index_in(prim, n, &seq, false)?;
                match seq {
                    Seq::List(items) => Value::List(items.without(i)),
                    Seq::Str(s) => {
                        let mut c = chars(&s);
                        c.remove(i);
                        Value::string(&c.into_iter().collect::<String>())
                    }
                }
            }
            RemoveDuplicates => {
                let items = self.list_arg(prim, args, 0, env)?;
                Value::list(remove_duplicates(self.world, &items))
            }
            ReplaceItem | InsertItem => {
                // Left to right, as NetLogo works inputs out: `replace-item (2 * random 6) s
                // one-of items` draws the index first (Simple Machine Learning). The index is
                // checked as soon as it is worked out, but NetLogo works out the value before it
                // checks the second input, and names the types "a string or list" (recorded in
                // `tests/data/speed_paths_netlogo.txt`).
                let n = self.number_arg(prim, args, 0, env)?;
                let seq = self.arg(args, 1, env)?;
                let v = self.arg(args, 2, env)?;
                let seq = self.replace_seq(prim, seq)?;
                self.replace_item_of(prim, n, seq, v)?
            }
            Reverse => match self.seq_arg(prim, args, 0, env)? {
                Seq::List(items) => Value::list(items.iter().rev().cloned().collect()),
                Seq::Str(s) => Value::string(&s.chars().rev().collect::<String>()),
            },
            Sort => match self.arg(args, 0, env)? {
                Value::List(items) => Value::list(self.sorted(&items.to_vec())),
                Value::AgentSet(set) => {
                    let mut members = self.world.members(&set);
                    members.sort_by(agent_order);
                    Value::list(members.into_iter().map(agent_value).collect())
                }
                other => return Err(self.type_error(prim, "a list or agentset", &other)),
            },
            SortBy => {
                let closure = self.closure_arg(prim, args, 0, env)?;
                let given = self.arg(args, 1, env)?;
                let items = self.sort_by_input(given)?;
                self.sort_by_items(items, Callee::Closure(&closure), env)?
            }
            SortOn => {
                // Ties are broken randomly (NetLogo's dictionary): the agents are shuffled,
                // then sorted stably.
                let key = reporter(args, 0)?;
                let set = self.agentset_arg(prim, args, 1, env)?;
                // The shuffle goes one member ahead of the key (`of` and `ask` walk it so), so
                // a key that draws numbers or fails sees the draws of the members fetched.
                let mut walk = self.world.walk(&set);
                let mut keyed = Vec::with_capacity(walk.len());
                while let Some(a) = self.world.walk_next(&mut walk) {
                    let k = self.eval_as(a, key, env)?;
                    keyed.push((k, agent_value(a)));
                }
                let mut before = |a: &(Value, Value),
                                  b: &(Value, Value),
                                  m: &mut Machine|
                 -> Result<bool> {
                    compare(m.world, &a.0, &b.0)
                            .map(|o| o == Ordering::Less)
                            .ok_or_else(|| {
                                Error::runtime(format!(
                                    "SORT-ON works on numbers, strings, or agents of the same type, but not on {} and {}",
                                    sort_on_type(&a.0),
                                    sort_on_type(&b.0)
                                ))
                            })
                };
                let sorted = if keyed.len() < 32 {
                    java_small_sort(self, keyed, &mut before)?
                } else {
                    merge_sort(self, keyed, &mut before)?
                };
                Value::list(sorted.into_iter().map(|(_, v)| v).collect())
            }
            NValues => {
                let n = self.number_arg(prim, args, 0, env)?;
                let closure = self.closure_arg(prim, args, 1, env)?;
                self.n_values_items(n, Callee::Closure(&closure), env)?
            }
            Map => {
                let closure = self.closure_arg(prim, args, 0, env)?;
                let mut lists = Vec::with_capacity(args.len() - 1);
                for i in 1..args.len() {
                    lists.push(self.list_arg(prim, args, i, env)?);
                }
                self.map_items(&lists, Callee::Closure(&closure), env)?
            }
            Filter => {
                let closure = self.closure_arg(prim, args, 0, env)?;
                let items = self.list_arg(prim, args, 1, env)?;
                self.filter_items(&items, Callee::Closure(&closure), env)?
            }
            Reduce => {
                let closure = self.closure_arg(prim, args, 0, env)?;
                let items = self.list_arg(prim, args, 1, env)?;
                self.reduce_items(&items, Callee::Closure(&closure), env)?
            }
            Range => {
                let mut bounds = Vec::with_capacity(3);
                for i in 0..args.len() {
                    bounds.push(self.number_arg(prim, args, i, env)?);
                }
                let (start, stop, step) = match bounds.as_slice() {
                    [stop] => (0.0, *stop, 1.0),
                    [start, stop] => (*start, *stop, 1.0),
                    [start, stop, step] => (*start, *stop, *step),
                    _ => return Err(Error::runtime("RANGE takes one to three inputs.")),
                };
                if step == 0.0 {
                    return Err(Error::runtime("The step-size for RANGE must be non-zero."));
                }
                let count = ((stop - start) / step).ceil().max(0.0) as usize;
                Value::list(
                    (0..count)
                        .map(|i| Value::Number(start + i as f64 * step))
                        .collect(),
                )
            }
            Shuffle => {
                let items = self.list_arg(prim, args, 0, env)?;
                Value::list(shuffle(self.world.rng(), items.to_vec()))
            }
            Word => {
                let mut text = String::with_capacity(32);
                for i in 0..args.len() {
                    let v = self.arg(args, i, env)?;
                    self.word_push(&mut text, &v);
                }
                if let Some(e) = super::data::stack_overflow() {
                    return Err(e);
                }
                Value::string(&text)
            }
            // The most common items, in the order each first appears; items are the same as `=`
            // has it, so turtles that have died are all `nobody` (NetLogo 7.0.4, measured).
            Modes => {
                let items = self.list_arg(prim, args, 0, env)?;
                let mut counts: Vec<(Value, usize)> = Vec::new();
                // Where each number is counted, plus one: the small whole ones and the others.
                let mut whole = [0usize; 256];
                let mut numbers = std::collections::HashMap::<u64, usize>::new();
                for v in items.iter() {
                    // (What is not a number at all equals nothing, not even itself.)
                    if let Value::Number(x) = v
                        && !x.is_nan()
                    {
                        let small = *x as u8;
                        let at = if f64::from(small) == *x {
                            &mut whole[usize::from(small)]
                        } else {
                            numbers.entry(x.to_bits()).or_default()
                        };
                        if *at == 0 {
                            counts.push((v.clone(), 0));
                            *at = counts.len();
                        }
                        counts[*at - 1].1 += 1;
                        continue;
                    }
                    // A living turtle or a patch is the same only as itself.
                    let mut counted = counts.iter();
                    let at = match v {
                        Value::Turtle(w) if self.world.turtle_alive(*w) => {
                            counted.position(|(x, _)| matches!(x, Value::Turtle(t) if t == w))
                        }
                        Value::Patch(p) => {
                            counted.position(|(x, _)| matches!(x, Value::Patch(q) if q == p))
                        }
                        _ => counted.position(|(x, _)| equal(self.world, x, v)),
                    };
                    match at {
                        Some(i) => counts[i].1 += 1,
                        None => counts.push((v.clone(), 1)),
                    }
                }
                let most = counts.iter().map(|c| c.1).max().unwrap_or(0);
                Value::list(
                    counts
                        .into_iter()
                        .filter(|c| c.1 == most)
                        .map(|c| c.0)
                        .collect(),
                )
            }
            _ => unreachable!("{prim:?} is not a list reporter"),
        })
    }

    /// `sort` of a list: its numbers if it has any, otherwise its strings, otherwise its
    /// agents; other items are left out.
    fn sorted(&self, items: &[Value]) -> Vec<Value> {
        let mut numbers: Vec<f64> = items.iter().filter_map(Value::as_number).collect();
        if !numbers.is_empty() && !numbers.iter().any(|x| x.is_nan()) {
            // Equal numbers keep their order: 0 and -0 are equal.
            numbers.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
            return numbers.into_iter().map(Value::Number).collect();
        }
        let mut chosen = if !numbers.is_empty() {
            numbers.into_iter().map(Value::Number).collect()
        } else {
            let strings: Vec<Value> = items
                .iter()
                .filter(|v| matches!(v, Value::String(_)))
                .cloned()
                .collect();
            if !strings.is_empty() {
                strings
            } else {
                items
                    .iter()
                    .filter(|v| v.agent().is_some())
                    .cloned()
                    .collect()
            }
        };
        chosen.sort_by(|a, b| {
            compare(self.world, a, b).unwrap_or_else(|| {
                // Agents of different kinds: turtles, then patches, then links.
                let rank = |v: &Value| match v {
                    Value::Turtle(_) => 0,
                    Value::Patch(_) => 1,
                    _ => 2,
                };
                rank(a).cmp(&rank(b))
            })
        });
        chosen
    }
}

/// Agents in `sort` order: turtles by who number, patches in patch order, links by their ends.
pub(crate) fn agent_order(a: &Agent, b: &Agent) -> Ordering {
    let rank = |x: &Agent| match x {
        Agent::Observer => 0,
        Agent::Turtle(_) => 1,
        Agent::Patch(_) => 2,
        Agent::Link(_) => 3,
    };
    match (a, b) {
        (Agent::Turtle(x), Agent::Turtle(y)) => x.cmp(y),
        (Agent::Patch(x), Agent::Patch(y)) => x.cmp(y),
        (Agent::Link(x), Agent::Link(y)) => x.cmp(y),
        _ => rank(a).cmp(&rank(b)),
    }
}

/// A list without the items equal to `v` (`remove`). Without one it is the same list. One item
/// goes from a list nothing else holds in place, and from a long changed list so that the rest is
/// shared with it.
fn removed(
    world: &crate::world::World,
    items: crate::value::List,
    v: &Value,
) -> crate::value::List {
    /// Where the items that `is` picks are.
    fn places(items: &crate::value::List, is: impl Fn(&Value) -> bool) -> Vec<usize> {
        let (mut places, mut at) = (Vec::new(), 0);
        items.each_run(|run| {
            places.extend((at..).zip(run).filter(|(_, x)| is(x)).map(|(i, _)| i));
            at += run.len();
        });
        places
    }
    let gone = match v {
        // Only itself is equal to a living turtle, and only a number to a number.
        Value::Turtle(w) if world.turtle_alive(*w) => {
            places(&items, |x| matches!(x, Value::Turtle(y) if y == w))
        }
        Value::Number(n) => places(&items, |x| matches!(x, Value::Number(y) if y == n)),
        _ => places(&items, |x| equal(world, x, v)),
    };
    match gone[..] {
        [] => items,
        [one] => items.take_out(one),
        _ => {
            let mut gone = gone.into_iter().peekable();
            let kept = items.iter().enumerate();
            let kept = kept.filter(|(i, _)| gone.next_if_eq(i).is_none());
            kept.map(|(_, x)| x.clone()).collect::<Vec<_>>().into()
        }
    }
}

pub(crate) fn agent_value(a: Agent) -> Value {
    match a {
        Agent::Turtle(w) => Value::Turtle(w),
        Agent::Patch(p) => Value::Patch(p),
        Agent::Link(k) => Value::Link(k),
        Agent::Observer => Value::Nobody,
    }
}

/// A stable merge sort with a "comes before" test that may fail: an item from the right half
/// goes first only when the test says it comes before the left half's next item.
/// Java's `Arrays.sort` of fewer than 32 items (TimSort's own part: the first run, then binary
/// insertion), which asks `before(a, b)` (is `compare(a, b)` below 0) of the same pairs in the same
/// order. Where two keys can't be compared, the error names the pair asked first.
fn java_small_sort<T: Clone>(
    m: &mut Machine,
    mut a: Vec<T>,
    before: &mut dyn FnMut(&T, &T, &mut Machine) -> Result<bool>,
) -> Result<Vec<T>> {
    let n = a.len();
    if n < 2 {
        return Ok(a);
    }
    // `countRunAndMakeAscending`.
    let mut run = 2;
    if before(&a[1], &a[0], m)? {
        while run < n && before(&a[run], &a[run - 1], m)? {
            run += 1;
        }
        a[..run].reverse();
    } else {
        while run < n && !before(&a[run], &a[run - 1], m)? {
            run += 1;
        }
    }
    // `binarySort` from the end of the run.
    for start in run..n {
        let pivot = a[start].clone();
        let (mut left, mut right) = (0, start);
        while left < right {
            let mid = (left + right) / 2;
            if before(&pivot, &a[mid], m)? {
                right = mid;
            } else {
                left = mid + 1;
            }
        }
        a[left..=start].rotate_right(1);
        a[left] = pivot;
    }
    Ok(a)
}

/// How `sort-on` says what a key was that it can't sort, as NetLogo 7.0.4 does.
fn sort_on_type(v: &Value) -> &'static str {
    match v {
        Value::Number(_) => "a number",
        Value::Boolean(_) => "a TRUE/FALSE",
        Value::String(_) => "a string",
        Value::List(_) => "a list",
        Value::Nobody => "NOBODY",
        Value::Turtle(_) => "a turtle",
        Value::Patch(_) => "a patch",
        Value::Link(_) => "a link",
        Value::AgentSet(_) => "an agentset",
        Value::Anonymous(c) if c.lambda.is_reporter() => "an anonymous reporter",
        Value::Anonymous(_) => "an anonymous command",
        Value::Gis(_) | Value::Ext(_) => "an extension object",
    }
}

fn merge_sort<T: Clone>(
    m: &mut Machine,
    items: Vec<T>,
    before: &mut dyn FnMut(&T, &T, &mut Machine) -> Result<bool>,
) -> Result<Vec<T>> {
    if items.len() <= 1 {
        return Ok(items);
    }
    let mut items = items;
    let right = items.split_off(items.len() / 2);
    let left = merge_sort(m, items, before)?;
    let right = merge_sort(m, right, before)?;
    let mut out = Vec::with_capacity(left.len() + right.len());
    let (mut i, mut j) = (0, 0);
    while i < left.len() && j < right.len() {
        if before(&right[j], &left[i], m)? {
            out.push(right[j].clone());
            j += 1;
        } else {
            out.push(left[i].clone());
            i += 1;
        }
    }
    out.extend_from_slice(&left[i..]);
    out.extend_from_slice(&right[j..]);
    Ok(out)
}

/// `shuffle`: Fisher-Yates from the end of the list, one `nextInt` per position, as Java's
/// `Collections.shuffle` documents it.
pub(crate) fn shuffle(rng: &mut impl crate::rng::Draws, mut items: Vec<Value>) -> Vec<Value> {
    for i in (1..items.len()).rev() {
        let j = rng.next_int((i + 1) as i32) as usize;
        items.swap(i, j);
    }
    items
}

/// One list of patches [`Machine::patch_in_list`] keeps: the list, the number of patches when it
/// was first asked about, and its bits once it is asked about a second time.
pub(crate) struct PatchIndex {
    ids: Arc<[PatchId]>,
    count: usize,
    bits: Option<Vec<u64>>,
}

/// How many lists of patches a machine keeps for `member?`.
const PATCH_INDEXES: usize = 4;

impl Machine<'_> {
    /// Whether `v` is in a list, a string or an agentset, as `member?` answers; `None` when it
    /// is an error: something else to look in, or something a string or an agentset can't hold
    /// (an agentset only agents, not `nobody`, nor a turtle or link that has died, not even one
    /// that was in it: NetLogo 7.0.4, measured; a list is asked for a dead one as `nobody`).
    pub(crate) fn member_in(&mut self, v: &Value, seq: &Value) -> Option<bool> {
        match (seq, v) {
            (Value::List(items), _) => Some(items.iter().any(|i| equal(self.world, i, v))),
            (Value::String(s), Value::String(part)) => Some(s.contains(&**part)),
            (Value::AgentSet(set), _) => {
                let agent = v.agent().filter(|a| self.world.agent_alive(*a))?;
                Some(match (set, agent) {
                    (crate::value::AgentSet::PatchList(ids), Agent::Patch(p)) => {
                        self.patch_in_list(ids, p)
                    }
                    _ => self.world.is_member(set, agent),
                })
            }
            _ => None,
        }
    }

    /// Whether patch `p` is in the list of patches `ids`, as [`crate::world::World::is_member`]
    /// finds it (`ids.contains(&p)`). A list of more than 16 patches asked about again gets an
    /// index, one bit per patch, kept while it is among the last [`PATCH_INDEXES`] lists asked
    /// about (Habitat Preference Behavior asks `member? patch-here` of two lists of patches, in
    /// turn, for every turtle each step); a list asked about once (one made fresh for each
    /// question) is scanned. A list never changes, so the index gives the answer the
    /// scan gives; a list holding a patch number the world doesn't have (made before a
    /// `resize-world`) is scanned.
    pub(crate) fn patch_in_list(&mut self, ids: &Arc<[PatchId]>, p: PatchId) -> bool {
        if ids.len() <= 16 {
            return ids.contains(&p);
        }
        let n = self.world.patch_count();
        let Some(at) = self
            .patch_index
            .iter()
            .position(|k| Arc::ptr_eq(&k.ids, ids) && k.count == n)
        else {
            // First sight: kept without bits, in place of the oldest.
            if self.patch_index.len() == PATCH_INDEXES {
                self.patch_index.remove(0);
            }
            self.patch_index.push(PatchIndex {
                ids: ids.clone(),
                count: n,
                bits: None,
            });
            return ids.contains(&p);
        };
        if self.patch_index[at].bits.is_none() {
            let mut bits = vec![0u64; n.div_ceil(64)];
            for q in ids.iter() {
                let i = q.0 as usize;
                if i >= n {
                    return ids.contains(&p);
                }
                bits[i / 64] |= 1 << (i % 64);
            }
            self.patch_index[at].bits = Some(bits);
        }
        let i = p.0 as usize;
        match &self.patch_index[at].bits {
            Some(bits) if i < n => bits[i / 64] & (1 << (i % 64)) != 0,
            _ => ids.contains(&p),
        }
    }
}

/// The part of a list (or, with `text`, of a string) of length `len` that `sublist` (or
/// `substring`) takes from `start` to `end`, the inputs cut to whole numbers: NetLogo's
/// messages, recorded, in the order it checks. The one place every `sublist` is checked, whether
/// the tree builds the part or a reduction reads it in place.
pub(crate) fn part_range(
    len: usize,
    text: Option<&str>,
    start: f64,
    end: f64,
) -> Result<(usize, usize)> {
    let number = int_text;
    if start < 0.0 {
        return Err(Error::runtime(format!(
            "{} is less than zero.",
            number(start)
        )));
    }
    // The end is checked against the start first (cut to an int, as NetLogo does).
    if (end as i32) < (start as i32) {
        return Err(Error::runtime(format!(
            "{} is less than {}.",
            number(end),
            number(start)
        )));
    }
    if end > len as f64 {
        return Err(Error::runtime(match text {
            None => format!(
                "{} is greater than the length of the input list ({len}).",
                number(end)
            ),
            Some(s) => format!(
                "{} is too big for {s}, which is only of length {len}.",
                number(end)
            ),
        }));
    }
    if end < start {
        return Err(Error::runtime(format!(
            "{} is less than {}.",
            number(end),
            number(start)
        )));
    }
    Ok((start as usize, end as usize))
}

impl Machine<'_> {
    /// The inputs of a `sublist` of a list worked out and checked as `sublist` does, in its
    /// order: the list and where its part starts and ends, with the part itself not made.
    pub(crate) fn sublist_range(
        &mut self,
        args: &[Node],
        env: Env,
    ) -> Result<(crate::value::List, usize, usize)> {
        let items = self.list_arg(Prim::Sublist, args, 0, env)?;
        let start = self.number_arg(Prim::Sublist, args, 1, env)?.trunc();
        let end = self.number_arg(Prim::Sublist, args, 2, env)?.trunc();
        let (start, end) = part_range(items.len(), None, start, end)?;
        Ok((items, start, end))
    }
}

/// A whole number as NetLogo's messages show an index: cut to an int, thousands set apart by
/// commas ("Can't find element 2,147,483,647 of the list [1 2 3], which is only of length 3.").
fn int_text(n: f64) -> String {
    let n = n as i32;
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 {
        out.insert(0, '-');
    }
    out
}

/// `remove-duplicates`: the first of each group of items `=` calls equal ([`equal`]), in their
/// order. Each item kept goes in a bucket by [`same_hash`], so an item is compared only with
/// those kept in its bucket, not with every one kept, and `equal` still decides.
pub(crate) fn remove_duplicates(
    world: &crate::world::World,
    items: &crate::value::List,
) -> Vec<Value> {
    use std::collections::HashMap;
    const END: u32 = u32::MAX;
    if let Some(few) = few_numbers(items) {
        return few;
    }
    let mut out: Vec<Value> = Vec::with_capacity(items.len());
    // The last item kept in each bucket, and for each item kept the one kept before it in its
    // bucket.
    let mut last: HashMap<u64, u32> = HashMap::with_capacity(items.len());
    let mut before: Vec<u32> = Vec::with_capacity(items.len());
    for item in items.iter() {
        let h = same_hash(world, item);
        let head = last.get(&h).copied().unwrap_or(END);
        let mut k = head;
        let mut seen = false;
        while k != END {
            if equal(world, &out[k as usize], item) {
                seen = true;
                break;
            }
            k = before[k as usize];
        }
        if !seen {
            last.insert(h, out.len() as u32);
            before.push(head);
            out.push(item.clone());
        }
    }
    out
}

/// [`remove_duplicates`] of a list of numbers with few different ones, each looked for among those
/// kept. `None` for any other list.
fn few_numbers(items: &crate::value::List) -> Option<Vec<Value>> {
    const FEW: usize = 16;
    let mut kept = [0.0; FEW];
    let mut n = 0;
    for item in items.iter() {
        let Value::Number(x) = item else {
            return None;
        };
        if !kept[..n].contains(x) {
            *kept.get_mut(n)? = *x;
            n += 1;
        }
    }
    Some(kept[..n].iter().map(|x| Value::Number(*x)).collect())
}

/// A hash that two values [`equal`] calls equal always share: numbers by value (0 and -0
/// alike), booleans and strings by value, lists by their items, live turtles and links and
/// patches by identity, and `nobody` with every dead turtle or link. Agentsets, anonymous
/// procedures and extension values all share one hash, so `equal` alone tells those apart.
fn same_hash(world: &crate::world::World, v: &Value) -> u64 {
    use std::hash::{Hash, Hasher};
    fn feed(
        world: &crate::world::World,
        v: &Value,
        h: &mut std::collections::hash_map::DefaultHasher,
    ) {
        match v {
            Value::Number(x) => {
                1u8.hash(h);
                (if *x == 0.0 { 0.0f64 } else { *x }).to_bits().hash(h);
            }
            Value::Boolean(b) => {
                2u8.hash(h);
                b.hash(h);
            }
            Value::String(s) => {
                3u8.hash(h);
                s.hash(h);
            }
            Value::List(l) => {
                4u8.hash(h);
                l.len().hash(h);
                for i in l.iter() {
                    feed(world, i, h);
                }
            }
            Value::Turtle(w) if world.turtle_alive(*w) => {
                5u8.hash(h);
                w.hash(h);
            }
            Value::Link(k) if world.link_alive(*k) => {
                6u8.hash(h);
                world.current_link(*k).hash(h);
            }
            Value::Patch(p) => {
                7u8.hash(h);
                p.hash(h);
            }
            Value::Nobody | Value::Turtle(_) | Value::Link(_) => 0u8.hash(h),
            Value::AgentSet(_) | Value::Anonymous(_) | Value::Ext(_) | Value::Gis(_) => {
                8u8.hash(h);
            }
        }
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    feed(world, v, &mut h);
    h.finish()
}
