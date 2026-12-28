//! The turtles on a patch, compiled: `turtles-here`, `turtles-on` and `turtles-at` (and a
//! breed's), with or without `other`, as sets, and under `count`, `any?` and `one-of`, which look
//! at the patch's turtles where they are and make no set. `turtles in-radius` (and a breed's) and
//! `link-neighbors` and its kin, the turtles
//! at the other ends of a turtle's links, likewise. Also those three and `other` of any other
//! agentset. The results, the errors and the draws are those of `prims/agents.rs` and
//! `prims/links.rs`.

use super::*;
use crate::prims::Way;
use crate::prims::agents::{Few, breed_filter};
use crate::prims::lists::agent_value;
use crate::value::{Agent, AgentSet, BreedId, PatchId, Who};

/// The turtles a node names on patches or at the ends of links: the primitive, the breed of the
/// turtles or the links, whether the asker is left out, and the primitive's inputs.
fn named(node: &Node) -> Option<(Prim, BreedId, bool, &[Node])> {
    let (node, other) = match node {
        Node::Prim(Prim::Other, inner) => match &inner[..] {
            [set] => (set, true),
            _ => return None,
        },
        _ => (node, false),
    };
    match node {
        Node::Prim(p @ Prim::TurtlesHere(b), none) if none.is_empty() => {
            Some((*p, *b, other, none))
        }
        Node::Prim(p @ Prim::LinkNeighbors(b, _), none) if none.is_empty() => {
            Some((*p, *b, other, none))
        }
        Node::Prim(p @ Prim::InRadius, set) => match &set[..] {
            [Node::Prim(Prim::Turtles, none), _] if none.is_empty() => {
                Some((*p, BreedId::TURTLES, other, &set[1..]))
            }
            [Node::Prim(Prim::BreedSet(b), none), _] if none.is_empty() => {
                Some((*p, *b, other, &set[1..]))
            }
            _ => None,
        },
        Node::Prim(p @ (Prim::TurtlesOn(b) | Prim::TurtlesOnEach(b)), on) if on.len() == 1 => {
            Some((*p, *b, other, on))
        }
        Node::Prim(p @ Prim::TurtlesAt(b), at) if at.len() == 2 => Some((*p, *b, other, at)),
        _ => None,
    }
}

/// How many turtles are on the patch the agent is on, or whether there is one (`any`).
#[derive(Clone, Copy)]
#[cfg_attr(not(feature = "jit"), allow(dead_code))] // read by machine code
pub(super) struct Here {
    prim: Prim,
    breed: BreedId,
    other: bool,
    any: bool,
}

impl Here {
    /// `count` or `any?` of `turtles-here`, or a breed's, with or without `other`.
    pub(super) fn of(node: &Node) -> Option<Here> {
        let Node::Prim(asks @ (Prim::Count | Prim::Any), args) = node else {
            return None;
        };
        let [set] = &args[..] else {
            return None;
        };
        let (prim @ Prim::TurtlesHere(_), breed, other, _) = named(set)? else {
            return None;
        };
        Some(Here {
            prim,
            breed,
            other,
            any: *asks == Prim::Any,
        })
    }

    /// The count, or for `any?` 1 or 0.
    #[inline]
    #[cfg_attr(not(feature = "jit"), allow(dead_code))] // only machine code calls it
    pub(super) fn count(&self, m: &Machine<'_>, env: &Env<'_>) -> Result<usize> {
        let patch = m.here(self.prim, *env)?;
        let skip = self.other.then_some(env.agent);
        let patches = [patch];
        let mut on = on(m.world, &patches, self.breed, skip);
        Ok(if self.any {
            usize::from(on.next().is_some())
        } else {
            on.count()
        })
    }
}

/// `any? turtles-here`, or a breed's, asked of a patch, or `not any? turtles-here`.
#[derive(Clone, Copy)]
pub(super) struct Occupied {
    breed: BreedId,
    is: bool,
}

impl Occupied {
    pub(super) fn of(node: &Node) -> Option<Occupied> {
        let (node, is) = match node {
            Node::Prim(Prim::Not, args) => (args.first()?, false),
            _ => (node, true),
        };
        let here = Here::of(node).filter(|h| h.any && !h.other)?;
        Some(Occupied {
            breed: here.breed,
            is,
        })
    }

    #[inline(always)]
    pub(super) fn test(self, world: &crate::world::World, patch: PatchId) -> bool {
        let turtles = world.turtles_on(patch);
        let any = if self.breed == BreedId::TURTLES {
            !turtles.is_empty()
        } else {
            !turtles.is_empty() && {
                let start = world.breed_start(self.breed);
                let mut turtles = turtles.iter().filter(|w| **w >= start);
                turtles.any(|w| world.turtle_breed(*w) == Some(self.breed))
            }
        };
        any == self.is
    }
}

/// The turtles of a breed on these patches, patch by patch, each patch's in the order they
/// arrived, but `skip`.
#[inline(always)]
fn on<'w>(
    world: &'w crate::world::World,
    patches: &'w [PatchId],
    breed: BreedId,
    skip: Option<Agent>,
) -> impl Iterator<Item = Who> + 'w {
    let turtles = patches.iter().flat_map(|p| world.turtles_on(*p).iter());
    let start = world.breed_start(breed);
    turtles
        .copied()
        .filter(move |w| *w >= start)
        .filter(move |w| skip != Some(Agent::Turtle(*w)) && breed_filter(world, breed, *w))
}

/// Where the turtles are looked for.
enum At {
    Here,
    /// Under an agent or agentset.
    On(Val),
    /// `turtles-on neighbors` or `neighbors4`.
    Around(Prim),
    /// Under the patch at an offset.
    Offset(NumOperand, NumOperand),
    /// Within a distance of the asker.
    Radius(NumOperand),
    /// At the other ends of the asker's links of a breed.
    Linked(BreedId, Way),
}

/// The patches looked at, or the turtle whose links are followed.
enum Found {
    One([PatchId; 1]),
    Few([PatchId; 8], usize),
    Many(Vec<PatchId>),
    Linked(Who, BreedId, Way),
    /// The turtles themselves, where some may be linked more than once and count once.
    Listed(std::sync::Arc<[Who]>),
    /// The turtles themselves, those within a distance.
    Within(Few<Who, 24>),
}

impl Found {
    fn patches(&self) -> &[PatchId] {
        match self {
            Found::One(p) => p,
            Found::Few(ids, n) => &ids[..*n],
            Found::Many(ids) => ids,
            Found::Linked(..) | Found::Listed(_) | Found::Within(_) => &[],
        }
    }
}

/// The turtles a node names, compiled.
struct Near {
    prim: Prim,
    breed: BreedId,
    other: bool,
    at: At,
}

impl Near {
    fn of(cx: &Ctx, node: &Node) -> Option<Near> {
        let (prim, breed, other, args) = named(node)?;
        if let Prim::LinkNeighbors(links, way) = prim {
            return Some(Near {
                prim,
                breed: BreedId::TURTLES,
                other,
                at: At::Linked(links, way),
            });
        }
        let at = match args {
            [] => At::Here,
            [r] if prim == Prim::InRadius => At::Radius(num_operand(cx, r, prim)),
            [set] => match around(set) {
                Some(around) => At::Around(around),
                None => At::On(val(cx, set)),
            },
            [dx, dy, ..] => At::Offset(num_operand(cx, dx, prim), num_operand(cx, dy, prim)),
        };
        Some(Near {
            prim,
            breed,
            other,
            at,
        })
    }

    #[inline]
    fn found(&self, m: &mut Machine<'_>, env: &Env<'_>) -> Result<Found> {
        Ok(match &self.at {
            At::Here => Found::One([m.here(self.prim, *env)?]),
            At::On(target) => match target(m, env)? {
                Value::Patch(p) => Found::One([p]),
                other => Found::Many(m.patches_under(self.prim, &other)?),
            },
            At::Around(around) => {
                let mut ids = [PatchId(0); 8];
                let n = neighbors_here(m, *around, env, &mut ids)?;
                Found::Few(ids, n)
            }
            At::Radius(r) => {
                let r = r.get(m, env, self.prim)?;
                let skip = self.other.then_some(env.agent);
                Found::Within(m.turtles_in_radius(self.breed, r, *env, skip)?)
            }
            At::Linked(breed, way) => {
                if *breed == BreedId::LINKS && m.world.links_breeded() {
                    match m.link_neighbors_of(self.prim, *breed, *way, *env)? {
                        Value::AgentSet(AgentSet::TurtleList(whos)) => Found::Listed(whos),
                        other => unreachable!("link neighbors are a list, not {other:?}"),
                    }
                } else {
                    Found::Linked(m.turtle(self.prim, *env)?, *breed, *way)
                }
            }
            At::Offset(dx, dy) => {
                let dx = dx.get(m, env, self.prim)?;
                let dy = dy.get(m, env, self.prim)?;
                match m.patch_at(self.prim, *env, dx, dy)? {
                    Some(p) => Found::One([p]),
                    None => Found::Few([PatchId(0); 8], 0),
                }
            }
        })
    }

    /// Whether one of the turtles is on this patch.
    #[inline]
    fn any_on(&self, m: &Machine<'_>, env: &Env<'_>, patch: PatchId) -> bool {
        let all = self.breed == BreedId::TURTLES;
        let skip = self.other.then_some(env.agent);
        // The last to arrive first: they are mostly those the model is making and moving, on top
        // of others that have stood there all along.
        let turtles = m.world.turtles_on(patch).iter().rev();
        let start = m.world.breed_start(self.breed);
        turtles.copied().filter(|w| *w >= start).any(|w| {
            skip != Some(Agent::Turtle(w)) && (all || m.world.turtle_breed(w) == Some(self.breed))
        })
    }

    /// Whether a variable of one of the turtles is `is`, looked at in their order where it is
    /// kept, up to the first that is; `None` at one that holds neither true nor false there.
    #[inline]
    fn any_whose(
        &self,
        m: &Machine<'_>,
        env: &Env<'_>,
        found: &Found,
        var: AgentVar,
        is: bool,
    ) -> Option<bool> {
        use std::ops::ControlFlow;
        let look = |w: Who| match m.var_ref(var, Agent::Turtle(w)) {
            Some(Value::Boolean(b)) if *b == is => ControlFlow::Break(Some(true)),
            Some(Value::Boolean(_)) => ControlFlow::Continue(()),
            _ => ControlFlow::Break(None),
        };
        let looked = match found {
            Found::Linked(me, breed, way) if !self.other => {
                m.followed(*me, *breed, *way).try_for_each(|(_, w)| look(w))
            }
            found => self.turtles(m, env, found).try_for_each(look),
        };
        match looked {
            ControlFlow::Break(any) => any,
            ControlFlow::Continue(()) => Some(false),
        }
    }

    #[inline(always)]
    fn turtles<'w>(
        &self,
        m: &'w Machine<'_>,
        env: &Env<'_>,
        found: &'w Found,
    ) -> impl Iterator<Item = Who> + 'w {
        let skip = self.other.then_some(env.agent);
        let (linked, listed) = match found {
            Found::Linked(me, breed, way) => (Some(m.followed(*me, *breed, *way)), &[][..]),
            Found::Listed(whos) => (None, &whos[..]),
            Found::Within(whos) => (None, &whos[..]),
            _ => (None, &[][..]),
        };
        let linked = linked.into_iter().flatten().map(|(_, w)| w);
        let ends = linked
            .chain(listed.iter().copied())
            .filter(move |w| skip != Some(Agent::Turtle(*w)));
        on(m.world, found.patches(), self.breed, skip).chain(ends)
    }
}

/// The turtles as an agentset.
pub(super) fn set(cx: &Ctx, node: &Node) -> Option<Val> {
    let near = Near::of(cx, node)?;
    Some(Box::new(move |m, env| {
        let found = near.found(m, env)?;
        let turtles = match found {
            Found::Within(whos) => whos.into(),
            found => {
                let mut turtles = Few::<Who, 24>::new(Who(0));
                near.turtles(m, env, &found).for_each(|w| turtles.push(w));
                turtles.into()
            }
        };
        Ok(Value::AgentSet(AgentSet::TurtleList(turtles)))
    }))
}

/// `any?` of the turtles.
pub(super) fn any(cx: &Ctx, node: &Node) -> Option<Cond> {
    let near = Near::of(cx, node)?;
    Some(match near.at {
        // One patch: nothing but whether it holds a turtle is asked of it.
        At::Here if near.breed == BreedId::TURTLES && !near.other => Box::new(move |m, env| {
            let patch = m.here(near.prim, *env)?;
            Ok(!m.world.turtles_on(patch).is_empty())
        }),
        At::Here => Box::new(move |m, env| {
            let patch = m.here(near.prim, *env)?;
            Ok(near.any_on(m, env, patch))
        }),
        At::On(_) => Box::new(move |m, env| {
            let At::On(target) = &near.at else {
                unreachable!("matched above")
            };
            Ok(match target(m, env)? {
                Value::Patch(p) => near.any_on(m, env, p),
                other => {
                    let on = m.patches_under(near.prim, &other)?;
                    on.into_iter().any(|p| near.any_on(m, env, p))
                }
            })
        }),
        _ => Box::new(move |m, env| {
            let found = near.found(m, env)?;
            Ok(near.turtles(m, env, &found).next().is_some())
        }),
    })
}

/// `count` of the turtles.
pub(super) fn count(cx: &Ctx, node: &Node) -> Option<Num> {
    let near = Near::of(cx, node)?;
    Some(match near.at {
        // One patch, every turtle on it.
        At::Here if near.breed == BreedId::TURTLES && !near.other => Box::new(move |m, env| {
            let patch = m.here(near.prim, *env)?;
            Ok(m.world.turtles_on(patch).len() as f64)
        }),
        _ => Box::new(move |m, env| {
            let found = near.found(m, env)?;
            Ok(near.turtles(m, env, &found).count() as f64)
        }),
    })
}

/// What is wanted of the turtles that pass a condition.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Want {
    Set,
    Any,
    Count,
}

/// The turtles that pass a condition, those of `other` left out with `other`; `None` when the
/// condition may have effects, for which the set is made first.
pub(super) fn with(cx: &Ctx, set: &Node, condition: &Node, other: bool, want: Want) -> Option<Val> {
    /// So many are tested by walking the columns of their variables, where that can be.
    const MANY: usize = 16;
    if !without_effects(condition) {
        return None;
    }
    let mut near = Near::of(cx, set)?;
    near.other |= other;
    let passes = walk_cond(cx, condition);
    let every = ColumnPlans::of(cx, condition);
    // `any?` of those whose variable is true, or with `not` false.
    let truth = match condition {
        _ if want != Want::Any => None,
        Node::Var(var) => Some((*var, true)),
        Node::Prim(Prim::Not, of) => match &of[..] {
            [Node::Var(var)] => Some((*var, false)),
            _ => None,
        },
        _ => None,
    };
    Some(walked(Box::new(move |m, env| {
        let found = near.found(m, env)?;
        if let Some((var, is)) = truth
            && let Some(any) = near.any_whose(m, env, &found, var, is)
        {
            return Ok(Value::Boolean(any));
        }
        let turtles = match found {
            Found::Within(whos) => whos,
            found => {
                let mut turtles = Few::new(Who(0));
                near.turtles(m, env, &found).for_each(|w| turtles.push(w));
                turtles
            }
        };
        if let Some(every) = &every
            && turtles.len() > MANY
        {
            let set = AgentSet::TurtleList(turtles[..].into());
            let want = match want {
                Want::Set => crate::columns::Want::Set,
                Want::Any => crate::columns::Want::Any,
                Want::Count => crate::columns::Want::Count,
            };
            if let Some(v) = every.walk(m, env, &set, None, want) {
                return Ok(v);
            }
        }
        let mut kept = Few::<Who, 24>::new(Who(0));
        let mut count = 0usize;
        for &w in turtles.iter() {
            if !passes(m, &env.with_agent(Agent::Turtle(w)))? {
                continue;
            }
            match want {
                Want::Any => return Ok(Value::Boolean(true)),
                Want::Count => count += 1,
                Want::Set => kept.push(w),
            }
        }
        Ok(match want {
            Want::Any => Value::Boolean(false),
            Want::Count => Value::Number(count as f64),
            Want::Set => Value::AgentSet(AgentSet::TurtleList(kept.into())),
        })
    })))
}

/// `all?` of the turtles, tested in the set's order with no agentset made of them.
pub(super) fn all(cx: &Ctx, set: &Node, condition: &Node) -> Option<Val> {
    if !without_effects(condition) {
        return None;
    }
    let near = Near::of(cx, set)?;
    let passes = cond(cx, condition, Prim::All);
    Some(Box::new(move |m, env| {
        let found = near.found(m, env)?;
        let mut turtles = Few::<Who, 24>::new(Who(0));
        near.turtles(m, env, &found).for_each(|w| turtles.push(w));
        for &w in turtles.iter() {
            if !passes(m, &env.with_agent(Agent::Turtle(w)))? {
                return Ok(Value::Boolean(false));
            }
        }
        Ok(Value::Boolean(true))
    }))
}

/// Whether `count` of a node is [`count`].
pub(super) fn counted(node: &Node) -> bool {
    matches!(node, Node::Prim(Prim::Count, args)
        if matches!(&args[..], [set] if named(set).is_some()))
}

/// `one-of` the turtles: one draw among as many as there are.
fn one_of_near(near: Near) -> Val {
    Box::new(move |m, env| {
        let found = near.found(m, env)?;
        let n = near.turtles(m, env, &found).count();
        let Some(i) = crate::random::one_of(m.world.rng(), n) else {
            return Ok(Value::Nobody);
        };
        let one = near.turtles(m, env, &found).nth(i);
        Ok(one.map_or(Value::Nobody, |w| agent_value(Agent::Turtle(w))))
    })
}

/// `count`, `any?`, `one-of` and `other` of any set (`one-of` also of a list), with the set
/// worked out in compiled code.
pub(super) fn of_set(cx: &Ctx, prim: Prim, node: &Node) -> Val {
    if prim == Prim::OneOf {
        if let Some(near) = Near::of(cx, node) {
            return one_of_near(near);
        }
        if let Some(linked) = agents::one_linked(cx, node) {
            return linked;
        }
        let v = val(cx, node);
        return Box::new(move |m, env| {
            let v = v(m, env)?;
            m.one_of_value(prim, v)
        });
    }
    let set = val(cx, node);
    let given = move |m: &mut Machine<'_>, env: &Env<'_>| match set(m, env)? {
        Value::AgentSet(set) => Ok(set),
        other => Err(m.type_error(prim, "an agentset", &other)),
    };
    match prim {
        Prim::Other => Box::new(move |m, env| {
            let set = given(m, env)?;
            Ok(m.others_in(&set, env.agent))
        }),
        Prim::Any => Box::new(move |m, env| {
            let set = given(m, env)?;
            Ok(Value::Boolean(m.world.count(&set) > 0))
        }),
        _ => Box::new(move |m, env| {
            let set = given(m, env)?;
            Ok(Value::Number(m.world.count(&set) as f64))
        }),
    }
}
