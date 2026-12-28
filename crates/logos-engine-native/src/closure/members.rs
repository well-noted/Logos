//! A number worked out for each member of a set, `price + distance myself` in
//! `min-one-of stores [ price + distance myself ]`, from the member's columns: its own variables
//! and how far it is from a place read in its slot, and the parts that are the same for every
//! member worked out once before the walk.
//!
//! Only parts with no effects and no draws are taken, so working one out early, or again, changes
//! nothing. A member whose number can't be worked out here (a variable that isn't a number, an
//! error in the arithmetic) gives `None`, and the caller works that member's, or the whole walk's,
//! out by the reporter as compiled, which gives its result or its error.

use super::*;
use crate::value::{Agent, AgentSet, PatchId, Who};
use crate::world::World;

/// The most parts of each kind that are worked out once.
const PARTS: usize = 4;

/// The number of one member, and the parts that are the same for every member.
pub(super) struct MemberNumber {
    number: Part,
    same: Vec<Num>,
    places: Vec<Spot>,
}

enum Part {
    Const(f64),
    /// One of [`MemberNumber::same`].
    Same(usize),
    Var(AgentVar),
    /// The distance to one of [`MemberNumber::places`].
    Away(usize),
    /// A variable and such a distance: `price + distance myself`.
    VarAway(Prim, AgentVar, usize),
    One(Prim, Box<Part>),
    Two(Prim, Box<(Part, Part)>),
}

/// What the parts that are the same for every member gave for one walk.
pub(super) struct Held {
    same: [f64; PARTS],
    places: [(f64, f64); PARTS],
}

impl MemberNumber {
    /// The number `node` gives, when it is arithmetic with a part read from the member. A
    /// variable or a distance alone is left to the walks that read only that.
    pub(super) fn of(cx: &Ctx, node: &Node) -> Option<MemberNumber> {
        MemberNumber::of_any(cx, node)
            .filter(|found| !matches!(found.number, Part::Var(_) | Part::Away(_)))
    }

    /// The number `node` gives, when a part of it is read from the member.
    pub(super) fn of_any(cx: &Ctx, node: &Node) -> Option<MemberNumber> {
        let mut found = MemberNumber {
            number: Part::Const(0.0),
            same: Vec::new(),
            places: Vec::new(),
        };
        let number = found.part(cx, node)?;
        found.number = number;
        let of_member = !matches!(found.number, Part::Const(_) | Part::Same(_));
        (of_member && found.same.len() <= PARTS && found.places.len() <= PARTS).then_some(found)
    }

    fn part(&mut self, cx: &Ctx, node: &Node) -> Option<Part> {
        if let Node::Const(v) = node {
            return match v {
                Value::Number(n) => Some(Part::Const(*n)),
                _ => None,
            };
        }
        if let Some(place) = away_from(cx, node) {
            self.places.push(place);
            return Some(Part::Away(self.places.len() - 1));
        }
        if same_for_every_member(node) && without_effects(node) {
            self.same.push(num(cx, node, Prim::Plus));
            return Some(Part::Same(self.same.len() - 1));
        }
        match node {
            Node::Var(var) => Some(Part::Var(*var)),
            Node::Prim(
                p @ (Prim::Negate
                | Prim::Abs
                | Prim::Sqrt
                | Prim::Exp
                | Prim::Ln
                | Prim::Round
                | Prim::Floor
                | Prim::Ceiling),
                args,
            ) if args.len() == 1 => Some(Part::One(*p, Box::new(self.part(cx, &args[0])?))),
            Node::Prim(
                p @ (Prim::Plus
                | Prim::Minus
                | Prim::Times
                | Prim::Divide
                | Prim::Power
                | Prim::Precision),
                args,
            ) if args.len() == 2 => {
                Some(match (self.part(cx, &args[0])?, self.part(cx, &args[1])?) {
                    (Part::Var(v), Part::Away(i)) => Part::VarAway(*p, v, i),
                    parts => Part::Two(*p, Box::new(parts)),
                })
            }
            _ => None,
        }
    }

    /// Works out the parts that are the same for every member, whose `myself` is `env`'s agent.
    #[inline]
    pub(super) fn hold(&self, m: &mut Machine<'_>, env: &Env<'_>) -> Option<Held> {
        let env = &env.with_agent(env.agent);
        let mut held = Held {
            same: [0.0; PARTS],
            places: [(0.0, 0.0); PARTS],
        };
        for (to, part) in held.same.iter_mut().zip(&self.same) {
            *to = part(m, env).ok()?;
        }
        for (to, place) in held.places.iter_mut().zip(&self.places) {
            *to = place.find(m, env)?;
        }
        Some(held)
    }

    /// The number of the living turtle `who` in slot `s`.
    #[inline(always)]
    pub(super) fn of_turtle(&self, world: &World, held: &Held, who: Who, s: usize) -> Option<f64> {
        let var = |v: AgentVar| match v {
            AgentVar::Turtle(v) | AgentVar::TurtleOrLink(v, _) => world.turtle_number_in(who, s, v),
            _ => None,
        };
        self.number.get(held, &var, &|to| {
            world.topology().distance(world.turtle_xy_in(s), to)
        })
    }

    /// The number of patch `p`.
    #[inline(always)]
    pub(super) fn of_patch(&self, world: &World, held: &Held, p: PatchId) -> Option<f64> {
        let var = |v: AgentVar| match v {
            AgentVar::Patch(v) => world.patch_number(p, v),
            _ => None,
        };
        self.number.get(held, &var, &|to| {
            let (x, y) = world.topology().patch_coords(p);
            world.topology().distance((f64::from(x), f64::from(y)), to)
        })
    }

    /// Hands `each` the members of a set of turtles or patches in the set's order, each with its
    /// number. False when a member has none here, at which the walk ends, and for links.
    pub(super) fn each(
        &self,
        world: &World,
        held: &Held,
        set: &AgentSet,
        mut each: impl FnMut(Agent, f64),
    ) -> bool {
        let patch = |p: PatchId| match self.of_patch(world, held, p) {
            Some(n) => {
                each(Agent::Patch(p), n);
                true
            }
            None => false,
        };
        match set {
            AgentSet::Patches => (0..world.patch_count() as u32).map(PatchId).all(patch),
            AgentSet::PatchList(ids) => ids.iter().copied().all(patch),
            _ if set.kind() == crate::value::AgentKind::Turtles => {
                let mut all = true;
                world.each_slot(set, |w, s| {
                    match self.of_turtle(world, held, w, s) {
                        Some(n) => each(Agent::Turtle(w), n),
                        None => all = false,
                    }
                    all
                });
                all
            }
            _ => false,
        }
    }
}

/// Arithmetic on two numbers; `None` where it is an error.
#[inline(always)]
fn two(prim: Prim, a: f64, b: f64) -> Option<f64> {
    let n = match prim {
        Prim::Plus => a + b,
        Prim::Minus => a - b,
        Prim::Times => a * b,
        Prim::Divide if b != 0.0 => a / b,
        Prim::Divide => return None,
        _ => return crate::prims::math::number_op2(prim, a, b).ok(),
    };
    n.is_finite().then_some(n)
}

impl Part {
    /// The number, when no arithmetic makes it: the outer `None` is for a part that some does.
    #[inline(always)]
    fn read(
        &self,
        held: &Held,
        var: &impl Fn(AgentVar) -> Option<f64>,
        away: &impl Fn((f64, f64)) -> f64,
    ) -> Option<Option<f64>> {
        Some(match self {
            Part::Const(k) => Some(*k),
            Part::Same(i) => Some(held.same[*i]),
            Part::Var(v) => var(*v),
            Part::Away(i) => Some(away(held.places[*i])),
            Part::VarAway(..) | Part::One(..) | Part::Two(..) => return None,
        })
    }

    /// The number, with what is read worked out in place, and arithmetic inside arithmetic by a
    /// call.
    #[inline(always)]
    fn get(
        &self,
        held: &Held,
        var: &impl Fn(AgentVar) -> Option<f64>,
        away: &impl Fn((f64, f64)) -> f64,
    ) -> Option<f64> {
        if let Some(read) = self.read(held, var, away) {
            return read;
        }
        let of = |part: &Part| match part.read(held, var, away) {
            Some(read) => read,
            None => part.worked_out(held, var, away),
        };
        match self {
            Part::VarAway(prim, v, i) => two(*prim, var(*v)?, away(held.places[*i])),
            Part::Two(prim, parts) => two(*prim, of(&parts.0)?, of(&parts.1)?),
            Part::One(prim, x) => crate::prims::math::number_op1(*prim, of(x)?).ok(),
            _ => None,
        }
    }

    #[inline(never)]
    fn worked_out(
        &self,
        held: &Held,
        var: &impl Fn(AgentVar) -> Option<f64>,
        away: &impl Fn((f64, f64)) -> f64,
    ) -> Option<f64> {
        self.get(held, var, away)
    }
}
