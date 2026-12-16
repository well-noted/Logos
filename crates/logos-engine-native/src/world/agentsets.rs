//! Agentsets: their members, walking them in order or shuffled, membership and counts.

use super::*;

impl World {
    // --- Agentsets ----------------------------------------------------------------------

    /// The living members of an agentset, in the set's order: turtles by who number, patches
    /// in patch order, links in link order, and a fixed set in the order it was made.
    pub fn members(&self, set: &AgentSet) -> Vec<Agent> {
        match set {
            AgentSet::Patches | AgentSet::PatchList(_) => self
                .patch_members(set)
                .into_iter()
                .map(Agent::Patch)
                .collect(),
            AgentSet::Links | AgentSet::LinkBreed(_) | AgentSet::LinkList(_) => self
                .link_members(set)
                .into_iter()
                .map(Agent::Link)
                .collect(),
            _ => self
                .turtle_members(set)
                .into_iter()
                .map(Agent::Turtle)
                .collect(),
        }
    }

    /// [`World::members`] into `out`, which is cleared first: the same members in the same
    /// order. All the patches, all the turtles and a breed listed from the columns go straight
    /// in, with no list made between, so code that lists a set often can keep one `out`.
    pub(crate) fn members_into(&self, set: &AgentSet, out: &mut Vec<Agent>) {
        out.clear();
        let t = &self.turtles;
        match set {
            AgentSet::Patches => {
                out.extend((0..self.patch_count() as u32).map(|p| Agent::Patch(PatchId(p))));
            }
            AgentSet::Turtles => out.extend(
                (0..t.slots())
                    .filter(|&s| t.alive[s])
                    .map(|s| Agent::Turtle(t.who[s])),
            ),
            // As `turtle_slots` lists a breed with many of the turtles.
            AgentSet::TurtleBreed(b)
                if !matches!(t.breed_whos.get(usize::from(b.0)),
                    Some(list) if list.len() * 4 < t.slots()) =>
            {
                out.extend(
                    (0..t.slots())
                        .filter(|&s| t.alive[s] && t.breed[s] == *b)
                        .map(|s| Agent::Turtle(t.who[s])),
                );
            }
            _ => out.extend(self.members(set)),
        }
    }

    /// [`World::members`] of a set of patches, as patch numbers.
    pub(super) fn patch_members(&self, set: &AgentSet) -> Vec<PatchId> {
        match set {
            AgentSet::PatchList(ids) => ids.to_vec(),
            _ => (0..self.patch_count() as u32).map(PatchId).collect(),
        }
    }

    /// [`World::members`] of a set of turtles, as who numbers.
    pub(crate) fn turtle_members(&self, set: &AgentSet) -> Vec<Who> {
        self.turtle_slots(set).into_iter().map(|(w, _)| w).collect()
    }

    /// [`World::turtle_members`] with each member's slot.
    /// [`World::turtle_slots`] for a walk: a set made for the occasion (`turtles with [...]`)
    /// still has the members that died since, NetLogo shuffles them with the others, and they
    /// are passed over when fetched (noted in the slot [`DEAD_SLOT`]).
    pub(super) fn turtle_slots_walk(&self, set: &AgentSet) -> Vec<(Who, u32)> {
        match set {
            AgentSet::TurtleList(whos) => whos
                .iter()
                .map(|w| (*w, self.turtles.slot(*w).map_or(DEAD_SLOT, |s| s as u32)))
                .collect(),
            _ => self.turtle_slots(set),
        }
    }

    pub(super) fn turtle_slots(&self, set: &AgentSet) -> Vec<(Who, u32)> {
        let t = &self.turtles;
        let turtles = |breed: Option<BreedId>| -> Vec<(Who, u32)> {
            (0..t.slots())
                .filter(|&s| t.alive[s] && breed.is_none_or(|b| t.breed[s] == b))
                .map(|s| (t.who[s], s as u32))
                .collect()
        };
        match set {
            // A breed with few of the turtles is listed from its own list, in the same order.
            AgentSet::TurtleBreed(b) => match t.breed_whos.get(usize::from(b.0)) {
                Some(list) if list.len() * 4 < t.slots() => list
                    .iter()
                    .filter_map(|w| {
                        t.slot(*w)
                            .filter(|s| t.breed[*s] == *b)
                            .map(|s| (*w, s as u32))
                    })
                    .collect(),
                _ => turtles(Some(*b)),
            },
            AgentSet::TurtleList(whos) => whos
                .iter()
                .filter_map(|w| t.slot(*w).map(|s| (*w, s as u32)))
                .collect(),
            _ => turtles(None),
        }
    }

    /// The member at place `n` of [`World::turtle_members`] of all the turtles or of a breed,
    /// found without listing the others (`one-of turtles`, `one-of wolves`): the same places
    /// in the same order as [`World::turtle_slots`] gives them. `None` past the end, and for any
    /// other set.
    pub(crate) fn nth_turtle(&self, set: &AgentSet, n: usize) -> Option<Who> {
        let t = &self.turtles;
        let in_slots = |breed: Option<BreedId>| {
            (0..t.slots())
                .filter(|&s| t.alive[s] && breed.is_none_or(|b| t.breed[s] == b))
                .nth(n)
                .map(|s| t.who[s])
        };
        match set {
            // With no dead turtle in the columns, place `n` is slot `n`.
            AgentSet::Turtles if t.live == t.slots() => t.who.get(n).copied(),
            AgentSet::Turtles => in_slots(None),
            AgentSet::TurtleBreed(b) => match t.breed_whos.get(usize::from(b.0)) {
                Some(list) if list.len() * 4 < t.slots() => list
                    .iter()
                    .copied()
                    .filter(|w| t.slot(*w).is_some_and(|s| t.breed[s] == *b))
                    .nth(n),
                _ => in_slots(Some(*b)),
            },
            _ => None,
        }
    }

    /// [`World::members`] of a set of links, as their keys.
    pub(super) fn link_members(&self, set: &AgentSet) -> Vec<LinkKey> {
        match set {
            AgentSet::LinkList(keys) => keys
                .iter()
                .filter(|k| self.link_alive(**k))
                .copied()
                .collect(),
            AgentSet::LinkBreed(b) => self
                .links
                .index
                .keys()
                .filter(|k| k.breed == *b)
                .copied()
                .collect(),
            _ => self.links.index.keys().copied().collect(),
        }
    }

    /// Starts the shuffled order in which `ask` and `of` visit a set's members, as
    /// [`World::shuffle_start`] does with [`World::members`]: the same members, the same draws
    /// and the same order, but the set's own numbers are shuffled, which moves a quarter of the
    /// memory a list of agents does, and patches, which never die, are never looked up.
    pub fn walk(&mut self, set: &AgentSet) -> Walk {
        let live = Liveness {
            turtles: &self.turtles,
            links: &self.links,
            found: &self.link_found,
        };
        // All turtles, all links or a breed pass a member killed before its turn over when
        // its turn comes; a set made for the occasion when it is fetched
        // ([`random::ShuffledOrder`]).
        let whole = matches!(
            set,
            AgentSet::Turtles | AgentSet::TurtleBreed(_) | AgentSet::Links | AgentSet::LinkBreed(_)
        );
        match set.kind() {
            AgentKind::Patches => Walk::Patches(ShuffledOrder::new(
                self.patch_members(set),
                &mut self.rng,
                |_| true,
            )),
            AgentKind::Links => {
                let members = self.link_members(set);
                Walk::Links(if whole {
                    ShuffledOrder::live(members, &mut self.rng)
                } else {
                    ShuffledOrder::new(members, &mut self.rng, |k| live.alive(Agent::Link(k)))
                })
            }
            _ => {
                let members = self.turtle_slots_walk(set);
                let (t, packs) = (&self.turtles, self.turtles.packs);
                let order = if whole {
                    ShuffledOrder::live(members, &mut self.rng)
                } else {
                    ShuffledOrder::new(members, &mut self.rng, |m| t.walked_alive(m, packs))
                };
                Walk::Turtles(order, packs)
            }
        }
    }

    /// [`World::walk`] of `AgentSet::LinkList(keys)`, made from the keys without the set: the
    /// same members, draws and order.
    pub(crate) fn walk_link_list(&mut self, mut keys: Vec<LinkKey>) -> Walk {
        keys.retain(|k| self.link_alive(*k));
        let (links, found) = (&self.links, &self.link_found);
        Walk::Links(ShuffledOrder::new(keys, &mut self.rng, |k| {
            links.holds(found, k)
        }))
    }

    /// The shuffled order of a turtle set's members, each with its slot, for a walk that only
    /// reads them: the same members, draws and order as [`World::walk`], but none is looked up
    /// again, since a read kills and makes no turtle, so each stays alive in its slot.
    pub(crate) fn turtle_reads(&mut self, set: &AgentSet) -> ShuffledOrder<(Who, u32)> {
        let members = self.turtle_slots_walk(set);
        ShuffledOrder::new(members, &mut self.rng, |m| m.1 != DEAD_SLOT)
    }

    /// `[ v ] of` a patch set for a variable held in a column (a patch's own, or `pcolor`): `v`
    /// of each member in the order `of` visits them, with the same draws, the column found
    /// once; `None` for another variable. A read changes nothing, so no member is looked up.
    pub(crate) fn patch_column_of(&mut self, set: &AgentSet, var: PatchVar) -> Option<Vec<Value>> {
        if !matches!(var, PatchVar::Own(_) | PatchVar::Pcolor) {
            return None;
        }
        let members = self.patch_members(set);
        let column = match var {
            PatchVar::Own(v) => &self.patches.own[v],
            _ => &self.patches.pcolor,
        };
        let rng = &mut self.rng;
        let mut order = ShuffledOrder::new(members, rng, |_| true);
        let mut out = Vec::with_capacity(order.len());
        match column {
            Vars::Numbers(c) => {
                while let Some(p) = order.next(rng, |_| true) {
                    out.push(Value::Number(c[p.0 as usize]));
                }
            }
            Vars::Values(c) => {
                while let Some(p) = order.next(rng, |_| true) {
                    out.push(c[p.0 as usize].clone());
                }
            }
        }
        Some(out)
    }

    /// [`World::patch_column_of`] of a turtle set for a turtle's own variable, each turtle read
    /// in its slot; `None` for another variable.
    pub(crate) fn turtle_column_of(
        &mut self,
        set: &AgentSet,
        var: TurtleVar,
    ) -> Option<Vec<Value>> {
        let TurtleVar::Own(v) = var else {
            return None;
        };
        let members = self.turtle_slots_walk(set);
        let column = &self.turtles.own[v];
        let rng = &mut self.rng;
        let mut order = ShuffledOrder::new(members, rng, |m| m.1 != DEAD_SLOT);
        let mut out = Vec::with_capacity(order.len());
        match column {
            Vars::Numbers(c) => {
                while let Some((_, s)) = order.next(rng, |m| m.1 != DEAD_SLOT) {
                    out.push(Value::Number(c[s as usize]));
                }
            }
            Vars::Values(c) => {
                while let Some((_, s)) = order.next(rng, |m| m.1 != DEAD_SLOT) {
                    out.push(c[s as usize].clone());
                }
            }
        }
        Some(out)
    }

    /// The next member of a [`World::turtle_reads`].
    #[inline(always)]
    pub(crate) fn next_read(
        &mut self,
        order: &mut ShuffledOrder<(Who, u32)>,
    ) -> Option<(Who, u32)> {
        order.next(&mut self.rng, |m| m.1 != DEAD_SLOT)
    }

    /// The next patch of a [`Walk::Patches`], for a loop that has matched the walk's kind once.
    #[inline(always)]
    pub fn next_patch(&mut self, order: &mut ShuffledOrder<PatchId>) -> Option<PatchId> {
        order.next(&mut self.rng, |_| true)
    }

    /// The next turtle of a [`Walk::Turtles`], as [`World::next_patch`]. While the slots the
    /// walk noted hold, the turtle's is kept as the one last found, so its commands find it
    /// without a search once dead turtles' slots have been packed away.
    #[inline(always)]
    pub fn next_turtle(
        &mut self,
        order: &mut ShuffledOrder<(Who, u32)>,
        packs: u32,
    ) -> Option<Who> {
        let t = &self.turtles;
        let (who, s) = order.next(&mut self.rng, |m| t.walked_alive(m, packs))?;
        if t.packs == packs {
            t.found.0.store(
                u64::from(who.0) << 32 | u64::from(s),
                std::sync::atomic::Ordering::Relaxed,
            );
        }
        Some(who)
    }

    /// The next link of a [`Walk::Links`], as [`World::next_patch`].
    #[inline(always)]
    pub fn next_link(&mut self, order: &mut ShuffledOrder<LinkKey>) -> Option<LinkKey> {
        let (links, found) = (&self.links, &self.link_found);
        order.next(&mut self.rng, |k| links.holds(found, k))
    }

    /// The next member of a [`World::walk`], after which the one after it is fetched.
    #[inline]
    pub fn walk_next(&mut self, walk: &mut Walk) -> Option<Agent> {
        let live = Liveness {
            turtles: &self.turtles,
            links: &self.links,
            found: &self.link_found,
        };
        match walk {
            Walk::Patches(order) => order.next(&mut self.rng, |_| true).map(Agent::Patch),
            Walk::Turtles(order, packs) => self.next_turtle(order, *packs).map(Agent::Turtle),
            Walk::Links(order) => order
                .next(&mut self.rng, |k| live.alive(Agent::Link(k)))
                .map(Agent::Link),
        }
    }

    /// Whether `agent` is one of the set's living members, as [`World::members`] would list it,
    /// found without listing them.
    pub fn is_member(&self, set: &AgentSet, agent: Agent) -> bool {
        match (set, agent) {
            (AgentSet::Patches, Agent::Patch(_)) => true,
            (AgentSet::PatchList(ids), Agent::Patch(p)) => ids.contains(&p),
            (AgentSet::Turtles, Agent::Turtle(w)) => self.turtle_alive(w),
            (AgentSet::TurtleBreed(b), Agent::Turtle(w)) => {
                self.turtle_alive(w) && self.turtle_breed(w) == Some(*b)
            }
            (AgentSet::TurtleList(whos), Agent::Turtle(w)) => {
                self.turtle_alive(w) && whos.contains(&w)
            }
            (AgentSet::Links, Agent::Link(k)) => self.link_alive(k),
            (AgentSet::LinkBreed(b), Agent::Link(k)) => k.breed == *b && self.link_alive(k),
            (AgentSet::LinkList(keys), Agent::Link(k)) => self.link_alive(k) && keys.contains(&k),
            _ => false,
        }
    }

    /// How many members [`World::members`] would list, without listing them.
    /// At least as many as the set has, found without looking at its members: room for a
    /// list of some of them.
    pub fn count_at_most(&self, set: &AgentSet) -> usize {
        match set {
            AgentSet::TurtleList(whos) => whos.len(),
            AgentSet::LinkList(keys) => keys.len(),
            AgentSet::LinkBreed(_) => self.links.index.len(),
            other => self.count(other),
        }
    }

    pub fn count(&self, set: &AgentSet) -> usize {
        match set {
            AgentSet::Turtles => self.turtles.live,
            AgentSet::Patches => self.patch_count(),
            AgentSet::Links => self.links.index.len(),
            AgentSet::PatchList(ids) => ids.len(),
            AgentSet::TurtleBreed(b) => self
                .turtles
                .breed_live
                .get(usize::from(b.0))
                .copied()
                .unwrap_or(0),
            AgentSet::LinkBreed(b) => self.links.index.keys().filter(|k| k.breed == *b).count(),
            AgentSet::TurtleList(whos) => whos.iter().filter(|w| self.turtle_alive(**w)).count(),
            AgentSet::LinkList(keys) => keys.iter().filter(|k| self.link_alive(**k)).count(),
        }
    }

    pub fn agent_alive(&self, agent: Agent) -> bool {
        match agent {
            Agent::Observer | Agent::Patch(_) => true,
            Agent::Turtle(w) => self.turtle_alive(w),
            Agent::Link(k) => self.link_alive(k),
        }
    }

}
