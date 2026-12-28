//! Links: making them, what a turtle finds along them, and the layouts that move turtles by
//! their links.
//!
//! The primitives without a breed in their name (`link-neighbors`, `my-links`, `link-with`)
//! look at links of every breed; a breed's own forms look at that breed's. An undirected link
//! can be travelled either way, so it counts for the `in-` and `out-` forms as well (NetLogo's
//! dictionary). A turtle's links are visited in the order they were made at it, as NetLogo
//! 7.0.4 keeps them (measured as a black box, `tests/link_order.rs`): a link
//! that dies leaves that order and one whose breed changes goes to its end. The neighbor
//! agentsets have one entry per link followed, so a turtle with a directed link each way to
//! another has it twice, except the forms with no breed in a world whose links have breeds,
//! which give each turtle once, where it first comes. The CAP theorem model's
//! `one-of netlink-neighbors` tells this order apart from one sorted by `end1`, `end2`.

use std::collections::{HashMap, HashSet};

use crate::code::Node;
use crate::eval::{Env, Error, Exec, Flow, Machine, Result};
use crate::random;
use crate::rng::Draws;
use crate::strict;
use crate::value::{Agent, AgentKind, AgentSet, BreedId, LinkKey, Value, Who};
use crate::world::{LinkVar, WorldError};

use super::Prim;
use super::agents::fixed_set;
use super::turtles::towards_heading;

/// Which of a turtle's links a primitive follows: all of them, those it can travel out along
/// (its directed links out and its undirected links), or those it can travel in along. For
/// `create-link-*`, the link made: undirected (`-with`), to the other turtle (`-to`), or from
/// it (`-from`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Any,
    In,
    Out,
}

impl Machine<'_> {
    pub(crate) fn exec_links(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        use Prim::*;
        match prim {
            CreateLink(breed, way) | CreateLinks(breed, way) => {
                let me = self.turtle(prim, env)?;
                let target = self.arg(args, 0, env)?;
                let others: AgentSet = match (prim, &target) {
                    (CreateLink(..), Value::Turtle(w)) if self.world.turtle_alive(*w) => {
                        AgentSet::TurtleList(std::sync::Arc::from([*w]))
                    }
                    (CreateLinks(..), Value::AgentSet(set)) if set.kind() == AgentKind::Turtles => {
                        set.clone()
                    }
                    (CreateLink(..), Value::Turtle(w)) => {
                        return Err(crate::eval::dead(&self.world.dead_turtle_word(*w)));
                    }
                    (CreateLink(..), other) => {
                        return Err(self.type_error(prim, "a turtle", other));
                    }
                    (_, Value::AgentSet(_)) => {
                        return Err(self.type_error(prim, "a turtle agentset", &target));
                    }
                    (_, other) => return Err(self.type_error(prim, "an agentset", other)),
                };
                // The links are made with the turtles in a shuffled order, then run the
                // commands one at a time in another shuffled order ("in random order",
                // NetLogo's dictionary). Team Assembly's `create-links-with` matches its
                // recording only with both shuffles; without the first, or the second, it
                // differs from iteration 1. NetLogo's compiler drops an empty block here, as it
                // does after `create-turtles`, and the second shuffle with it (below).
                self.world.declare_links(breed, way != Way::Any)?;
                let mut walk = self.world.walk(&others);
                let mut made = Vec::with_capacity(walk.len());
                // Each turtle is drawn as the one before it is linked, so a turtle that can't
                // link to itself leaves the rest undrawn.
                while let Some(other) = self.world.walk_next(&mut walk).and_then(turtle) {
                    let (from, to) = if way == Way::In {
                        (other, me)
                    } else {
                        (me, other)
                    };
                    match self.world.create_link(from, to, breed, way != Way::Any) {
                        Ok(Some(k)) => made.push(Agent::Link(k)),
                        Ok(None) => {}
                        Err(WorldError::LinkToSelf) => {
                            return Err(Error::runtime("A turtle cannot link to itself."));
                        }
                        Err(e) => return Err(e.into()),
                    }
                }
                // NetLogo drops an empty block (`[ ]`), and with it the shuffle (probed: the
                // random numbers after `create-links-with s [ ]` are those after no block).
                if let Some(Node::Commands(block)) = args.get(1)
                    && !block.is_empty()
                {
                    self.ask_members(made, block, env)?;
                }
            }
            HideLink | ShowLink => {
                let Agent::Link(k) = env.agent else {
                    return Err(crate::eval::context_error(prim, env.agent, "link"));
                };
                self.world
                    .set_link(k, LinkVar::Hidden, Value::Boolean(prim == HideLink))?;
            }
            LayoutCircle => self.layout_circle(prim, args, env)?,
            LayoutSpring => self.layout_spring(prim, args, env)?,
            LayoutRadial => self.layout_radial(prim, args, env)?,
            LayoutTutte => self.layout_tutte(prim, args, env)?,
            Tie | Untie => {
                let k = self.link(prim, env)?;
                let mode = if prim == Tie { "fixed" } else { "none" };
                self.world
                    .set_link(k, LinkVar::TieMode, Value::string(mode))?;
            }
            _ => unreachable!("{prim:?} is not a link command"),
        }
        Ok(Flow::Next)
    }

    /// `link-neighbors` and its kin.
    pub(crate) fn link_neighbors_of(
        &mut self,
        prim: Prim,
        breed: BreedId,
        way: Way,
        env: Env,
    ) -> Result<Value> {
        let me = self.turtle(prim, env)?;
        // One entry per link, unless the form has no breed and the links have breeds:
        // then each turtle once, where it first comes (a set of those seen once there
        // are many).
        if breed != BreedId::LINKS || !self.world.links_breeded() {
            // A few are kept on the stack and made into the set at once.
            let mut few = [Who(0); 24];
            let mut count = 0;
            let mut ends = self.followed(me, breed, way).map(|(_, w)| w);
            for (slot, w) in few.iter_mut().zip(&mut ends) {
                *slot = w;
                count += 1;
            }
            let few = &few[..count];
            let found: std::sync::Arc<[Who]> = match ends.next() {
                None => few.into(),
                Some(w) => {
                    let mut found = few.to_vec();
                    found.push(w);
                    found.extend(ends);
                    found.into()
                }
            };
            return Ok(Value::AgentSet(AgentSet::TurtleList(found)));
        }
        let mut found: Vec<Who> = Vec::new();
        let mut seen: HashSet<Who> = HashSet::new();
        for (_, other) in self.followed(me, breed, way) {
            let new = if found.len() < 32 {
                !found.contains(&other)
            } else {
                if seen.is_empty() {
                    seen.extend(found.iter().copied());
                }
                seen.insert(other)
            };
            if new {
                found.push(other);
            }
        }
        Ok(Value::AgentSet(AgentSet::TurtleList(found.into())))
    }

    /// `one-of` what [`Machine::link_neighbors_of`] gives a living turtle, with the same draw and
    /// no set made; `None` for a dead one, and where a turtle may be linked more than once.
    pub(crate) fn one_link_neighbor(&mut self, me: Who, breed: BreedId, way: Way) -> Option<Value> {
        if (breed == BreedId::LINKS && self.world.links_breeded()) || !self.world.turtle_alive(me) {
            return None;
        }
        let mut few = [Who(0); 24];
        let mut count = 0;
        let mut ends = self.followed(me, breed, way).map(|(_, w)| w);
        for (slot, w) in few.iter_mut().zip(&mut ends) {
            *slot = w;
            count += 1;
        }
        let n = count + ends.count();
        let Some(i) = crate::random::one_of(self.world.rng(), n) else {
            return Some(Value::Nobody);
        };
        let one = if i < count {
            few[i]
        } else {
            self.followed(me, breed, way).nth(i)?.1
        };
        Some(Value::Turtle(one))
    }

    /// `my-links` and its kin.
    pub(crate) fn my_links_of(
        &mut self,
        prim: Prim,
        breed: BreedId,
        way: Way,
        env: Env,
    ) -> Result<Value> {
        let found = self.my_link_keys(prim, breed, way, env)?;
        Ok(Value::AgentSet(AgentSet::LinkList(found.into())))
    }

    /// The links of [`Machine::my_links_of`]'s set, in its order, with its errors.
    pub(crate) fn my_link_keys(
        &mut self,
        prim: Prim,
        breed: BreedId,
        way: Way,
        env: Env,
    ) -> Result<Vec<LinkKey>> {
        let me = self.turtle(prim, env)?;
        Ok(self.followed(me, breed, way).map(|(k, _)| k).collect())
    }

    pub(crate) fn eval_links(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        use Prim::*;
        Ok(match prim {
            LinkNeighbors(breed, way) => self.link_neighbors_of(prim, breed, way, env)?,
            IsLinkNeighbor(breed, way) => {
                let me = self.turtle(prim, env)?;
                let other = self.turtle_arg(prim, args, env)?;
                // A link in from `other` is one `other` can travel out along to here.
                Value::Boolean(self.followed(me, breed, way).any(|(_, end)| end == other))
            }
            MyLinks(breed, way) => self.my_links_of(prim, breed, way, env)?,
            LinkWith(breed, way) => {
                let me = self.turtle(prim, env)?;
                let other = self.turtle_arg(prim, args, env)?;
                let found: Vec<LinkKey> = self
                    .followed(me, breed, way)
                    .filter(|(_, end)| *end == other)
                    .map(|(k, _)| k)
                    .collect();
                // More than one (links of two breeds, or both ways): a random one, in the
                // order they were made, with one draw; a single link draws nothing (NetLogo
                // 7.0.4, measured).
                match found.len() {
                    0 => Value::Nobody,
                    1 => Value::Link(found[0]),
                    n => match random::one_of(self.world.rng(), n) {
                        Some(i) => Value::Link(found[i]),
                        None => Value::Nobody,
                    },
                }
            }
            BreedLink(breed) => {
                let a = self.who_arg(prim, args, 0, env)?;
                let b = self.who_arg(prim, args, 1, env)?;
                let (Some(a), Some(b)) = (a, b) else {
                    return Ok(Value::Nobody);
                };
                let world = &self.world;
                world
                    .link_named(a, b, breed)
                    .or_else(|| {
                        world
                            .link_named(b, a, breed)
                            .filter(|k| !world.link_directed(*k))
                    })
                    .map_or(Value::Nobody, Value::Link)
            }
            BothEnds => {
                let k = self.link(prim, env)?;
                Value::AgentSet(AgentSet::TurtleList(std::sync::Arc::from([k.end1, k.end2])))
            }
            OtherEnd => {
                // The end that is neither the agent running the code nor the one that asked.
                let (k, from) = match (env.agent, env.myself) {
                    (Agent::Turtle(w), Some(Agent::Link(k)))
                    | (Agent::Link(k), Some(Agent::Turtle(w))) => (k, w),
                    _ => {
                        return Err(Error::runtime(
                            "OTHER-END needs a turtle and a link, one asking the other.",
                        ));
                    }
                };
                let end = if k.end1 == from { k.end2 } else { k.end1 };
                Value::Turtle(end)
            }
            LinkSet => {
                let mut found = super::agents::Distinct::default();
                for i in 0..args.len() {
                    let v = self.arg(args, i, env)?;
                    self.collect_agents(prim, AgentKind::Links, &v, &mut found)?;
                }
                Value::AgentSet(fixed_set(AgentKind::Links, found.agents))
            }
            LinkLength => Value::Number(self.link_length(prim, env)?),
            LinkHeading => Value::Number(self.link_heading(prim, env)?),
            IsDirectedLink | IsUndirectedLink => {
                let v = self.arg(args, 0, env)?;
                Value::Boolean(match v {
                    // A dead link is still of one kind or the other (NetLogo 7.0.4, measured).
                    Value::Link(k) => {
                        let k = self.world.last_key(k);
                        self.world.link_directed(k) == (prim == IsDirectedLink)
                    }
                    _ => false,
                })
            }
            _ => unreachable!("{prim:?} is not a link reporter"),
        })
    }

    /// The links of a turtle's that a primitive follows, of the breed (every breed for
    /// [`BreedId::LINKS`]) and the way, in the order they were made at the turtle, each with
    /// the turtle at its other end.
    pub(crate) fn followed(
        &self,
        me: Who,
        breed: BreedId,
        way: Way,
    ) -> impl Iterator<Item = (LinkKey, Who)> + '_ {
        self.world
            .links_at(me)
            .iter()
            .copied()
            .filter(move |k| breed == BreedId::LINKS || k.breed == breed)
            .filter(move |k| match way {
                Way::Any => true,
                _ if !self.world.link_directed(*k) => true,
                Way::Out => k.end1 == me,
                Way::In => k.end2 == me,
            })
            .map(move |k| (k, if k.end1 == me { k.end2 } else { k.end1 }))
    }

    /// `link-length`: the distance between the link's ends.
    pub(crate) fn link_length(&self, prim: Prim, env: Env) -> Result<f64> {
        let k = self.link(prim, env)?;
        let ends = |w: Who| {
            self.world
                .turtle_xy(w)
                .ok_or_else(|| crate::eval::dead("turtle"))
        };
        let (from, to) = (ends(k.end1)?, ends(k.end2)?);
        Ok(self.world.topology().distance(from, to))
    }

    /// `link-heading`: the heading from the link's first end to its second, or the error for
    /// ends in the same position.
    pub(crate) fn link_heading(&self, prim: Prim, env: Env) -> Result<f64> {
        let k = self.link(prim, env)?;
        let ends = |w: Who| {
            self.world
                .turtle_xy(w)
                .ok_or_else(|| crate::eval::dead("turtle"))
        };
        let (from, to) = (ends(k.end1)?, ends(k.end2)?);
        let (dx, dy) = self.world.topology().towards_offsets(from, to);
        match towards_heading(dx, dy) {
            Some(h) => Ok(h),
            None => Err(Error::runtime(
                "there is no heading of a link whose endpoints are in the same position",
            )),
        }
    }

    /// The link running the code, for link primitives.
    fn link(&self, prim: Prim, env: Env) -> Result<LinkKey> {
        match env.agent {
            Agent::Link(k) => Ok(k),
            other => Err(crate::eval::context_error(prim, other, "link")),
        }
    }

    fn turtle_arg(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Who> {
        match self.arg(args, 0, env)? {
            Value::Turtle(w) if self.world.turtle_alive(w) => Ok(w),
            Value::Turtle(_) => Err(crate::eval::dead("turtle")),
            other => Err(self.type_error(prim, "a turtle", &other)),
        }
    }

    /// A who number given as a number, or `None` for a number no turtle has: NetLogo's
    /// `link 0 1.5` and `link -1 0` report nobody (recorded).
    fn who_arg(&mut self, prim: Prim, args: &[Node], i: usize, env: Env) -> Result<Option<Who>> {
        let n = self.number_arg(prim, args, i, env)?;
        Ok((n.fract() == 0.0 && n >= 0.0).then_some(Who(n as u32)))
    }

    /// `layout-circle turtles radius`: each turtle in turn goes to the patch at the center of
    /// the world (rounded down where the world's size is even), faces `i * 360 / n` and jumps
    /// `radius` (NetLogo's dictionary). An agentset's turtles go in a shuffled order, a list's
    /// in its order, skipping what isn't a turtle.
    fn layout_circle(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<()> {
        let first = self.arg(args, 0, env)?;
        let radius = self.number_arg(prim, args, 1, env)?;
        match &first {
            // Each turtle is drawn as the one before it is placed, so a place past an edge
            // leaves the rest undrawn.
            Value::AgentSet(set) if set.kind() == AgentKind::Turtles => {
                let n = self.world.count(set);
                let mut walk = self.world.walk(set);
                self.place_on_circle(n, radius, |m| m.world.walk_next(&mut walk).and_then(turtle))
            }
            Value::List(items) => {
                let turtles: Vec<Who> = items
                    .iter()
                    .filter_map(|v| match v {
                        Value::Turtle(w) if self.world.turtle_alive(*w) => Some(*w),
                        _ => None,
                    })
                    .collect();
                let mut order = turtles.iter().copied();
                self.place_on_circle(turtles.len(), radius, |_| order.next())
            }
            other => Err(self.type_error(prim, "a turtle agentset or list", other)),
        }
    }

    /// The `n` turtles that `next` gives, spread around a circle about the center patch: each
    /// goes to the center, turns and jumps `radius`, taking the turtles tied to it along each
    /// time. A place past an edge that doesn't wrap is an error before its turtle moves; the
    /// turtles before it stay where they were put (NetLogo 7.0.4, measured: `tests/measured.rs`
    /// in the native bridge).
    fn place_on_circle(
        &mut self,
        n: usize,
        radius: f64,
        mut next: impl FnMut(&mut Self) -> Option<Who>,
    ) -> Result<()> {
        let t = *self.world.topology();
        let center = (
            f64::from(t.min_pxcor + t.width() / 2),
            f64::from(t.min_pycor + t.height() / 2),
        );
        let mut i = 0;
        while let Some(w) = next(self) {
            let heading = f64::from(i) * 360.0 / n as f64;
            i += 1;
            let (dx, dy) = super::turtles::step(heading);
            let (x, y) = (center.0 + radius * dx, center.1 + radius * dy);
            if t.wrap_x(x).is_none() || t.wrap_y(y).is_none() {
                return Err(Error::runtime(
                    "Cannot access patches beyond the limits of current world.",
                ));
            }
            self.world.move_turtle(w, center.0, center.1)?;
            self.set_heading(w, heading)?;
            self.jump(w, radius)?;
        }
        Ok(())
    }

    /// `layout-spring turtles links spring length repulsion`: one step of a spring layout,
    /// which moves each turtle of the set by the forces on it (NetLogo's dictionary).
    ///
    /// The arithmetic is NetLogo's, from research into its source. The turtles are taken
    /// in a shuffled order. Each link pulls (or pushes) its two ends towards each other by
    /// `spring * (distance - length)`, and every pair of turtles pushes apart by `repulsion /
    /// distance^2`, each force divided by the mean of the two turtles' counts of links in the
    /// set (at least 1); a pair on the same point is pushed in a random direction. The first
    /// turtle is nudged by a random amount far too small to see, then each turtle moves by its
    /// force, at most `(width + height) / 50` along each axis and not past the outermost patch
    /// centers. A link end not in the turtle set is not moved.
    ///
    /// The directions are the coordinates' plain differences, not the shorter way around a
    /// wrapping world. The repulsion's distance is the plain one too: Team Assembly, whose
    /// world wraps, matches its recording at iteration 100 (when its turtles are more than half
    /// the world apart) only this way. A link's length is `distance`'s, which may go around the
    /// edge; the recordings can't tell that from the plain distance.
    fn layout_spring(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<()> {
        let nodes = self.agentset_arg(prim, args, 0, env)?;
        let links = self.agentset_arg(prim, args, 1, env)?;
        let spring = self.number_arg(prim, args, 2, env)?;
        let length = self.number_arg(prim, args, 3, env)?;
        let repulsion = self.number_arg(prim, args, 4, env)?;
        if nodes.kind() != AgentKind::Turtles {
            return Err(self.type_error(prim, "a turtle agentset", &Value::AgentSet(nodes)));
        }
        if links.kind() != AgentKind::Links {
            return Err(self.type_error(prim, "a link agentset", &Value::AgentSet(links)));
        }
        if self.world.count(&nodes) == 0 {
            return Ok(());
        }
        let order: Vec<Who> = self
            .world
            .shuffled_members(&nodes)
            .into_iter()
            .filter_map(turtle)
            .collect();
        let n = order.len();
        let place: HashMap<Who, usize> = order.iter().enumerate().map(|(i, w)| (*w, i)).collect();
        let xy = |w: Who| {
            self.world
                .turtle_xy(w)
                .ok_or_else(|| crate::eval::dead("turtle"))
        };
        let at: Vec<(f64, f64)> = order.iter().map(|w| xy(*w)).collect::<Result<_>>()?;
        let edges: Vec<LinkKey> = self
            .world
            .members(&links)
            .into_iter()
            .filter_map(|a| match a {
                Agent::Link(k) => Some(k),
                _ => None,
            })
            .collect();
        let mut degree = vec![0u32; n];
        for k in &edges {
            for end in [k.end1, k.end2] {
                if let Some(&i) = place.get(&end) {
                    degree[i] += 1;
                }
            }
        }
        let t = *self.world.topology();
        let (mut ax, mut ay) = (vec![0.0f64; n], vec![0.0f64; n]);
        for k in &edges {
            let (i, j) = (place.get(&k.end1).copied(), place.get(&k.end2).copied());
            if i.is_none() && j.is_none() {
                continue;
            }
            let (p, q) = (xy(k.end1)?, xy(k.end2)?);
            let links_of = |i: Option<usize>| i.map_or(0, |i| degree[i]);
            let div = (f64::from(links_of(i) + links_of(j)) / 2.0).max(1.0);
            // The straight distance between the ends, as for the repulsion below, not the
            // shorter way round a world that wraps: Team Assembly (101 by 101, wrapping)
            // parted from NetLogo 7.0.4 at step 143 of seed 4 over a link 56.5 long in y,
            // which the wrapped distance made 44.9 (measured, `tests/layout_spring.rs`).
            let (dx, dy) = (q.0 - p.0, q.1 - p.1);
            let dist = (dx * dx + dy * dy).sqrt();
            let (fx, fy) = if dist == 0.0 {
                (spring * length / div, 0.0)
            } else {
                let f = spring * (dist - length) / div;
                (f * dx / dist, f * dy / dist)
            };
            if let Some(i) = i {
                ax[i] += fx;
                ay[i] += fy;
            }
            if let Some(j) = j {
                ax[j] -= fx;
                ay[j] -= fy;
            }
        }
        // Every two turtles push each other apart. For each turtle, the pushes of those after it
        // are worked out side by side, then added in their order.
        let degree: Vec<f64> = degree.into_iter().map(f64::from).collect();
        let (xs, ys): (Vec<f64>, Vec<f64>) = at.into_iter().unzip();
        let (mut fx, mut fy) = (vec![0.0f64; n], vec![0.0f64; n]);
        for i in 0..n {
            let (x, y, d) = (xs[i], ys[i], degree[i]);
            let rest = i + 1..n;
            let share = |other: f64| {
                let div = (d + other) / 2.0;
                if div > 1.0 { div } else { 1.0 }
            };
            let others = xs[rest.clone()].iter().zip(&ys[rest.clone()]);
            let pushes = fx[rest.clone()].iter_mut().zip(&mut fy[rest.clone()]);
            let each = others.zip(&degree[rest.clone()]).zip(pushes);
            let mut same_place = false;
            for (((xj, yj), dj), (fx, fy)) in each {
                same_place |= (*xj == x) & (*yj == y);
                let (dx, dy) = (xj - x, yj - y);
                let dist = (dx * dx + dy * dy).sqrt();
                let f = repulsion / (dist * dist) / share(*dj);
                *fx = -(f * dx / dist);
                *fy = -(f * dy / dist);
            }
            if same_place {
                // Two in the same place part in a direction drawn at random.
                for j in rest.clone().filter(|&j| xs[j] == x && ys[j] == y) {
                    let angle = strict::to_radians(360.0 * self.world.rng().next_double());
                    let push = repulsion / share(degree[j]);
                    fx[j] = -(push * strict::sin(angle));
                    fy[j] = -(push * strict::cos(angle));
                }
            }
            let (mut sum_x, mut sum_y) = (ax[i], ay[i]);
            for (fx, fy) in fx[rest.clone()].iter().zip(&fy[rest.clone()]) {
                sum_x += fx;
                sum_y += fy;
            }
            (ax[i], ay[i]) = (sum_x, sum_y);
            for (a, f) in ax[rest.clone()].iter_mut().zip(&fx[rest.clone()]) {
                *a -= f;
            }
            for (a, f) in ay[rest.clone()].iter_mut().zip(&fy[rest]) {
                *a -= f;
            }
        }
        let (width, height) = (f64::from(t.width()), f64::from(t.height()));
        if n > 1 {
            let nudge = (width + height) / 1.0e10;
            ax[0] += self.world.rng().next_double() * nudge - nudge / 2.0;
            ay[0] += self.world.rng().next_double() * nudge - nudge / 2.0;
        }
        let limit = (width + height) / 50.0;
        let bound = |v: f64, low: f64, high: f64| {
            if v > high {
                high
            } else if v < low {
                low
            } else {
                v
            }
        };
        for (i, w) in order.into_iter().enumerate() {
            let fx = bound(ax[i], -limit, limit);
            let fy = bound(ay[i], -limit, limit);
            // From where the turtle is now: one tied to a turtle moved before it has come along
            // (NetLogo 7.0.4, measured: `tests/measured.rs` in the native bridge).
            let (x, y) = self
                .world
                .turtle_xy(w)
                .ok_or_else(|| crate::eval::dead("turtle"))?;
            let x = bound(x + fx, f64::from(t.min_pxcor), f64::from(t.max_pxcor));
            let y = bound(y + fy, f64::from(t.min_pycor), f64::from(t.max_pycor));
            self.world.move_turtle(w, x, y)?;
        }
        Ok(())
    }

    /// `layout-radial turtles links root`: a radial tree around the root, which goes to the
    /// world's center (NetLogo's dictionary). How is NetLogo's, from research into its source
    /// and NetLogo 7.0.4's recorded layouts (`tests/primitives.rs` in the native
    /// bridge): a breadth-first walk from the root takes each turtle's neighbors through the
    /// links of the set in the order the links were made, and keeps those in the turtle set
    /// (the root always) that it hasn't met. A turtle's weight is the larger of its number of
    /// children plus one and 0.8 times its heaviest child's. The root has the whole circle; each
    /// turtle shares its arc among its children by weight, in order, and faces the middle of its
    /// own. Each turtle then goes to the center (the middle of the world, not rounded) and
    /// jumps along that heading by its depth times the rings' gap: the distance from the center
    /// to the nearest edge's patch centers over the last depth reached plus 0.2 (at least 1).
    /// Turtles not met don't move.
    fn layout_radial(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<()> {
        let nodes = self.agentset_arg(prim, args, 0, env)?;
        let links = self.agentset_arg(prim, args, 1, env)?;
        let root = match self.arg(args, 2, env)? {
            Value::Turtle(w) if self.world.turtle_alive(w) => w,
            other => return Err(self.type_error(prim, "a turtle", &other)),
        };
        let in_set: HashSet<Who> = self
            .world
            .members(&nodes)
            .into_iter()
            .filter_map(turtle)
            .collect();
        let in_links: HashSet<LinkKey> = self
            .world
            .members(&links)
            .into_iter()
            .filter_map(|a| match a {
                Agent::Link(k) => Some(k),
                _ => None,
            })
            .collect();
        let by_age: Vec<LinkKey> = self
            .world
            .links_by_age()
            .into_iter()
            .filter(|k| in_links.contains(k))
            .collect();
        // The walk: each turtle met, with its depth and its children.
        let mut order = vec![root];
        let mut depth: HashMap<Who, usize> = HashMap::from([(root, 0)]);
        let mut children: HashMap<Who, Vec<Who>> = HashMap::new();
        let mut at = 0;
        while at < order.len() {
            let node = order[at];
            at += 1;
            for k in &by_age {
                let other = match (k.end1 == node, k.end2 == node) {
                    (true, _) => k.end2,
                    (_, true) => k.end1,
                    _ => continue,
                };
                if in_set.contains(&other) && !depth.contains_key(&other) {
                    depth.insert(other, depth[&node] + 1);
                    children.entry(node).or_default().push(other);
                    order.push(other);
                }
            }
        }
        let mut weight: HashMap<Who, f64> = HashMap::new();
        for &node in order.iter().rev() {
            let kids = children.get(&node).map_or(&[][..], Vec::as_slice);
            let heaviest = kids.iter().map(|k| weight[k]).fold(0.0, f64::max);
            weight.insert(node, (kids.len() as f64 + 1.0).max(0.8 * heaviest));
        }
        let mut arc: HashMap<Who, (f64, f64)> = HashMap::from([(root, (0.0, 360.0))]);
        for &node in &order {
            let (start, end) = arc[&node];
            let kids = children.get(&node).map_or(&[][..], Vec::as_slice);
            let total: f64 = kids.iter().map(|k| weight[k]).sum();
            let mut from = start;
            for k in kids {
                let to = from + (end - start) * weight[k] / total;
                arc.insert(*k, (from, to));
                from = to;
            }
        }
        let t = *self.world.topology();
        let center = (
            f64::from(t.min_pxcor + t.max_pxcor) / 2.0,
            f64::from(t.min_pycor + t.max_pycor) / 2.0,
        );
        let to_edge = (f64::from(t.max_pxcor) - center.0)
            .min(center.0 - f64::from(t.min_pxcor))
            .min((f64::from(t.max_pycor) - center.1).min(center.1 - f64::from(t.min_pycor)));
        let last = order.last().map_or(0, |w| depth[w]);
        let gap = to_edge / (last as f64 + 0.2).max(1.0);
        for node in order {
            let (start, end) = arc[&node];
            self.world.move_turtle(node, center.0, center.1)?;
            self.set_heading(node, (start + end) / 2.0)?;
            self.jump(node, depth[&node] as f64 * gap)?;
        }
        Ok(())
    }

    /// `layout-tutte turtles links radius`: the ends of the links that aren't in the turtle set
    /// go round a circle of the radius, as `layout-circle` places a list, and each turtle of the
    /// set goes to the centroid of its neighbors through the links (NetLogo's dictionary). How
    /// is NetLogo's, from research into its source, and NetLogo 7.0.4's recorded layouts
    /// (`tests/primitives.rs` in the native bridge): the circle's turtles in the order the links
    /// name them, the links in the set's order, each end once; then the turtles of the set in a
    /// shuffled order, and for each, all the world's links in a shuffled order of their own,
    /// adding up the other ends of those in the set. Each new place is the old one plus the way
    /// to the centroid, at most 100 along each axis and not past the outermost patch centers,
    /// and all the turtles move after all the places are worked out. A turtle of the set with
    /// no link in the set stays where it is (NetLogo's would divide by zero).
    fn layout_tutte(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<()> {
        let nodes = self.agentset_arg(prim, args, 0, env)?;
        let links = self.agentset_arg(prim, args, 1, env)?;
        let radius = self.number_arg(prim, args, 2, env)?;
        let members = self.world.members(&nodes);
        let in_set: HashSet<Who> = members.iter().copied().filter_map(turtle).collect();
        let link_list: Vec<LinkKey> = self
            .world
            .members(&links)
            .into_iter()
            .filter_map(|a| match a {
                Agent::Link(k) => Some(k),
                _ => None,
            })
            .collect();
        let in_links: HashSet<LinkKey> = link_list.iter().copied().collect();
        let mut anchors: Vec<Who> = Vec::new();
        for k in &link_list {
            for end in [k.end1, k.end2] {
                if !in_set.contains(&end) && !anchors.contains(&end) {
                    anchors.push(end);
                }
            }
        }
        let t = *self.world.topology();
        let mut order = anchors.iter().copied();
        self.place_on_circle(anchors.len(), radius, |_| order.next())?;
        let order = self.world.shuffled_members(&nodes);
        let mut places = Vec::with_capacity(order.len());
        for a in order {
            let Some(node) = turtle(a) else { continue };
            let (mut sx, mut sy, mut degree) = (0.0, 0.0, 0usize);
            for l in self.world.shuffled_members(&AgentSet::Links) {
                let Agent::Link(k) = l else { continue };
                if !in_links.contains(&k) {
                    continue;
                }
                let other = match (k.end1 == node, k.end2 == node) {
                    (true, _) => k.end2,
                    (_, true) => k.end1,
                    _ => continue,
                };
                if let Some((x, y)) = self.world.turtle_xy(other) {
                    sx += x;
                    sy += y;
                    degree += 1;
                }
            }
            let Some((x, y)) = self.world.turtle_xy(node) else {
                continue;
            };
            if degree == 0 {
                continue;
            }
            let d = degree as f64;
            let dx = (sx / d - x).clamp(-100.0, 100.0);
            let dy = (sy / d - y).clamp(-100.0, 100.0);
            places.push((
                node,
                (x + dx).clamp(f64::from(t.min_pxcor), f64::from(t.max_pxcor)),
                (y + dy).clamp(f64::from(t.min_pycor), f64::from(t.max_pycor)),
            ));
        }
        for (w, x, y) in places {
            self.world.move_turtle(w, x, y)?;
        }
        Ok(())
    }
}

fn turtle(a: Agent) -> Option<Who> {
    match a {
        Agent::Turtle(w) => Some(w),
        _ => None,
    }
}
