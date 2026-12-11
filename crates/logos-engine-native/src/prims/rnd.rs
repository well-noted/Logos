//! The `rnd` extension NetLogo bundles: agents and list items drawn with probabilities in
//! proportion to weights. What each primitive does is the extension's
//! documentation in NetLogo's manual. How it draws, which decides what comes out for a seed,
//! is from research into the extension's source (the extension is in the public domain),
//! and `tests/rnd.rs` in the native bridge compares it with NetLogo 7.0.4.

use std::collections::BTreeSet;

use crate::code::Node;
use crate::dump::dump;
use crate::eval::{Env, Error, Machine, Result, reporter};
use crate::random;
use crate::rng::Draws;
use crate::value::{Agent, Value};

use super::Prim;
use super::agents::fixed_set;
use super::lists::agent_value;

/// A primitive of the extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RndOp {
    OneOf,
    NOf,
    NOfWithRepeats,
    OneOfList,
    NOfList,
    NOfListWithRepeats,
}

const NAMES: &[(&str, RndOp)] = &[
    ("rnd:weighted-one-of", RndOp::OneOf),
    ("rnd:weighted-n-of", RndOp::NOf),
    ("rnd:weighted-n-of-with-repeats", RndOp::NOfWithRepeats),
    ("rnd:weighted-one-of-list", RndOp::OneOfList),
    ("rnd:weighted-n-of-list", RndOp::NOfList),
    (
        "rnd:weighted-n-of-list-with-repeats",
        RndOp::NOfListWithRepeats,
    ),
];

impl RndOp {
    pub fn from_name(name: &str) -> Option<RndOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    /// The name, upper case as NetLogo writes it in messages.
    pub fn name(self) -> String {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| n.to_ascii_uppercase())
            .unwrap_or_default()
    }
}

/// An error of the extension, which NetLogo shows with this prefix.
fn failed(message: impl Into<String>) -> Error {
    Error::runtime(format!("Extension exception: {}", message.into()))
}

fn bound(len: usize) -> i32 {
    i32::try_from(len).expect("more than 2^31 - 1 candidates")
}

/// Vose's alias method (Keith Schwarz, "Darts, Dice, and Coins"), as the extension builds it
/// (research): the probabilities in the order given; the positions whose probability is
/// below the average `1 / n` and those from it up kept as two stacks, each step taking the
/// last of each, giving the small one its share (`p * n`) and the large one as its alias, and
/// lowering the large one's probability to `(p_large + p_small) - 1 / n` before it goes back
/// on the stack the same test picks; what is left on either stack is certain. A draw is
/// `nextInt(n)` for a column, then `nextDouble()` against its share: below it, the column,
/// otherwise its alias.
struct Alias {
    share: Vec<f64>,
    alias: Vec<usize>,
}

impl Alias {
    fn new(mut p: Vec<f64>) -> Alias {
        let n = p.len();
        let average = 1.0 / n as f64;
        let mut share = vec![0.0; n];
        let mut alias = vec![0; n];
        let (mut small, mut large) = (Vec::new(), Vec::new());
        for (i, &q) in p.iter().enumerate() {
            if q >= average {
                large.push(i);
            } else {
                small.push(i);
            }
        }
        while !small.is_empty() && !large.is_empty() {
            let (less, more) = (small.pop().unwrap(), large.pop().unwrap());
            share[less] = p[less] * n as f64;
            alias[less] = more;
            p[more] = (p[more] + p[less]) - average;
            if p[more] >= average {
                large.push(more);
            } else {
                small.push(more);
            }
        }
        for i in small.into_iter().chain(large) {
            share[i] = 1.0;
        }
        Alias { share, alias }
    }

    fn draw(&self, rng: &mut impl Draws) -> usize {
        let column = rng.next_int(bound(self.share.len())) as usize;
        if rng.next_double() < self.share[column] {
            column
        } else {
            self.alias[column]
        }
    }
}

/// Draws one of `among` (positions in the weights) with the probability of its weight over
/// their sum, taken from the first to the last; when the sum is exactly 0, with `nextInt` over
/// them, each as likely (research).
struct Picker {
    among: Vec<usize>,
    alias: Option<Alias>,
}

impl Picker {
    fn new(weights: &[f64], among: Vec<usize>) -> Picker {
        let sum = among.iter().fold(0.0, |s, &i| s + weights[i]);
        let alias =
            (sum != 0.0).then(|| Alias::new(among.iter().map(|&i| weights[i] / sum).collect()));
        Picker { among, alias }
    }

    fn pick(&self, rng: &mut impl Draws) -> usize {
        let at = match &self.alias {
            Some(a) => a.draw(rng),
            None => rng.next_int(bound(self.among.len())) as usize,
        };
        self.among[at]
    }
}

/// `n` positions in the weights, repeats allowed, in ascending order: `n` draws from one
/// picker over all the positions in their order.
fn with_repeats(rng: &mut impl Draws, weights: &[f64], n: usize) -> Vec<usize> {
    let picker = Picker::new(weights, (0..weights.len()).collect());
    let mut chosen: Vec<usize> = (0..n).map(|_| picker.pick(rng)).collect();
    chosen.sort_unstable();
    chosen
}

/// `n` different positions in the weights, in ascending order. A draw of a position already
/// chosen is passed over; at the 65th in a row the picker is built again over the positions
/// not chosen yet (research). The picker takes the positions in the order the
/// extension's set of them gives ([`set_order`]).
fn without_repeats(rng: &mut impl Draws, weights: &[f64], n: usize) -> Vec<usize> {
    let mut left: Vec<usize> = (0..weights.len()).collect();
    let small = left.len() <= 4;
    let mut chosen = BTreeSet::new();
    let mut picker = Picker::new(weights, set_order(&left, small));
    let mut misses = 0;
    while chosen.len() < n {
        let i = picker.pick(rng);
        if chosen.contains(&i) {
            if misses == 64 {
                picker = Picker::new(weights, set_order(&left, small));
                misses = 0;
            } else {
                misses += 1;
            }
        } else {
            chosen.insert(i);
            left.retain(|&l| l != i);
            misses = 0;
        }
    }
    chosen.into_iter().collect()
}

/// The order in which Scala's immutable set of these positions (`left`, ascending) gives them,
/// which is the order of the extension's picker (research into Scala 2.13's collections,
/// which NetLogo 7.0.4 runs on). A set that started with up to 4 members keeps the order
/// they were put in. A larger one is a hash trie (CHAMP): each member's hash is Scala's
/// improvement of the number; a node takes 5 bits of it, from the lowest, and gives first its
/// members whose bits there no other member shares, in the order of those bits, then, in the
/// same order, the members that share bits, the next 5 bits apart.
fn set_order(left: &[usize], small: bool) -> Vec<usize> {
    if small {
        return left.to_vec();
    }
    let mut items: Vec<(u32, usize)> = left.iter().map(|&i| (improve(i as u32), i)).collect();
    let mut out = Vec::with_capacity(items.len());
    trie_order(&mut items, 0, &mut out);
    out
}

/// Scala 2.13's `Hashing.improve` of a hash code.
fn improve(code: u32) -> u32 {
    let mut h = code.wrapping_add(!(code << 9));
    h ^= h >> 14;
    h = h.wrapping_add(h << 4);
    h ^ (h >> 10)
}

fn trie_order(items: &mut [(u32, usize)], shift: u32, out: &mut Vec<usize>) {
    if shift >= 32 {
        // Equal hashes, which different whole numbers don't have.
        out.extend(items.iter().map(|(_, i)| *i));
        return;
    }
    let bits = |h: u32| (h >> shift) & 31;
    items.sort_by_key(|(h, _)| bits(*h));
    let groups: Vec<&mut [(u32, usize)]> =
        items.chunk_by_mut(|a, b| bits(a.0) == bits(b.0)).collect();
    for g in &groups {
        if g.len() == 1 {
            out.push(g[0].1);
        }
    }
    for g in groups {
        if g.len() > 1 {
            trie_order(g, shift + 5, out);
        }
    }
}

impl Machine<'_> {
    /// A weight, as the extension checks it (a negative one is shown as Java writes a number,
    /// "-1.0", recorded).
    fn weight(&self, v: Value) -> Result<f64> {
        match v {
            Value::Number(n) if n < 0.0 => Err(failed(format!(
                "Got {} as a weight but all weights must be >= 0.0.",
                crate::dump::java_double(n)
            ))),
            Value::Number(n) => Ok(n),
            other => Err(failed(format!(
                "Got {} as a weight but all weights must be numbers.",
                dump(self.world, &other, false)
            ))),
        }
    }

    /// The count of an `n-of` primitive: its whole part, not negative (the extension's
    /// message names the primitive without `rnd:`).
    fn rnd_count_arg(&mut self, op: RndOp, args: &[Node], env: Env) -> Result<usize> {
        let n = self.number_arg(Prim::Rnd(op), args, 0, env)? as i32;
        usize::try_from(n).map_err(|_| {
            let name = op.name();
            failed(format!(
                "First input to {} can't be negative.",
                name.trim_start_matches("RND:")
            ))
        })
    }

    pub(crate) fn eval_rnd(&mut self, op: RndOp, args: &[Node], env: Env) -> Result<Value> {
        let prim = Prim::Rnd(op);
        let list = matches!(
            op,
            RndOp::OneOfList | RndOp::NOfList | RndOp::NOfListWithRepeats
        );
        let one = matches!(op, RndOp::OneOf | RndOp::OneOfList);
        let repeats = matches!(op, RndOp::NOfWithRepeats | RndOp::NOfListWithRepeats);
        let n = if one {
            1
        } else {
            self.rnd_count_arg(op, args, env)?
        };
        let at = usize::from(!one);
        // The candidates: a list's items in order, or an agentset's members in the shuffled
        // order `ask` uses (an empty agentset gives nobody to `weighted-one-of` before that).
        let (items, agents) = if list {
            let items = self.list_arg(prim, args, at, env)?;
            (items.to_vec(), None)
        } else {
            let set = self.agentset_arg(prim, args, at, env)?;
            let members = self.world.members(&set);
            if one && members.is_empty() {
                return Ok(Value::Nobody);
            }
            let order = random::shuffled(self.world.rng(), members);
            (
                order.iter().map(|a| agent_value(*a)).collect(),
                Some((set.kind(), order)),
            )
        };
        // With repeats, one candidate is enough, and the message says so (recorded).
        let needed = if repeats && n >= 1 { 1 } else { n };
        if items.len() < needed {
            return Err(failed(format!(
                "Requested {needed} random {} from {} {}.",
                if needed == 1 { "item" } else { "items" },
                items.len(),
                if items.len() == 1 {
                    "candidate"
                } else {
                    "candidates"
                }
            )));
        }
        let mut weights = Vec::with_capacity(items.len());
        if let Some((_, order)) = &agents {
            let node = reporter(args, at + 1)?;
            for a in order {
                let v = self.eval_as(*a, node, env)?;
                weights.push(self.weight(v)?);
            }
        } else {
            let closure = self.closure_arg(prim, args, at + 1, env)?;
            for item in &items {
                let v = self.report_closure(&closure, std::slice::from_ref(item), env)?;
                weights.push(self.weight(v)?);
            }
        }
        let chosen = if repeats || one {
            with_repeats(self.world.rng(), &weights, n)
        } else {
            without_repeats(self.world.rng(), &weights, n)
        };
        Ok(match (one, op, agents) {
            (true, ..) => items[chosen[0]].clone(),
            (false, RndOp::NOf, Some((kind, order))) => Value::AgentSet(fixed_set(
                kind,
                chosen.iter().map(|&i| order[i]).collect::<Vec<Agent>>(),
            )),
            _ => Value::list(chosen.iter().map(|&i| items[i].clone()).collect()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_sets_keep_their_order_and_large_ones_follow_the_hash_trie() {
        assert_eq!(set_order(&[0, 1, 2, 3], true), [0, 1, 2, 3]);
        let order = set_order(&(0..40).collect::<Vec<_>>(), false);
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..40).collect::<Vec<_>>());
    }

    #[test]
    fn the_alias_table_keeps_each_probability() {
        let p = vec![0.1, 0.2, 0.3, 0.4];
        let a = Alias::new(p.clone());
        // Each column's share stays in place, the rest goes to its alias.
        let mut total = [0.0; 4];
        for (i, s) in a.share.iter().enumerate() {
            total[i] += s / 4.0;
            total[a.alias[i]] += (1.0 - s) / 4.0;
        }
        for (t, q) in total.iter().zip(p) {
            assert!((t - q).abs() < 1e-12, "{t} {q}");
        }
    }
}
