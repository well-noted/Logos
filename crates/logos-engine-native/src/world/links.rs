//! The links: their columns, NetLogo's order of links and each turtle's links, and the
//! world's link operations (making, killing, breeds and directedness, and their variables).

use super::*;

/// Where each link was last found, by a hash of its key: a place to try before the index.
/// Every use checks the place against the columns (the slot is alive and holds this key), so
/// a place that is out of date, or written by another thread, is only a miss.
#[derive(Debug)]
pub(super) struct LinkFound(pub(super) Box<[std::sync::atomic::AtomicU32]>);

impl LinkFound {
    pub(super) const SIZE: usize = 16384;

    #[inline(always)]
    pub(super) fn at(key: LinkKey) -> usize {
        let h = key.end1.0.wrapping_mul(0x9e37_79b1)
            ^ key.end2.0.wrapping_mul(0x85eb_ca6b).rotate_left(11)
            ^ u32::from(key.breed.0).wrapping_mul(0xc2b2_ae35);
        (h >> 7) as usize % Self::SIZE
    }
}

/// What [`LinkKey::again`] a new link takes: a number no earlier link between the same two
/// ends had, as code may still hold that link.
#[derive(Debug, Clone, Default)]
pub(super) struct Remade {
    /// The next number for two ends that have had a link before; other ends take `first`.
    next: Shared<HashMap<(Who, Who), u16, BuildHasherDefault<WhoHasher>>>,
    /// Past every number given before the last `clear-links`, so the links cleared then need
    /// no note of their own.
    first: u16,
    /// The highest number given.
    highest: u16,
    /// How many ends `next` may note before those that can't be linked again are dropped.
    room: usize,
}

impl Remade {
    /// The number for a new link between these ends; `others` is whether they have a living
    /// link of another breed.
    fn number(&mut self, ends: (Who, Who), others: Option<u16>) -> u16 {
        let noted = match others {
            // Most models never make a link twice, and nothing is looked up for them.
            None if self.next.is_empty() => None,
            _ => self.next.get(&ends).copied(),
        };
        let number = noted
            .or(others.map(|n| n.wrapping_add(1)))
            .unwrap_or(self.first);
        if noted.is_some() || others.is_some() {
            self.next.insert(ends, number.wrapping_add(1));
        }
        self.highest = self.highest.max(number);
        number
    }

    /// Notes that a link died while both its ends live on. `alive` says whether a turtle does:
    /// one that died is never linked again.
    fn died(&mut self, key: LinkKey, alive: impl Fn(Who) -> bool) {
        if self.next.len() >= self.room.max(1024) {
            self.next.retain(|(a, b), _| alive(*a) && alive(*b));
            self.room = 2 * self.next.len();
        }
        self.next
            .entry((key.end1, key.end2))
            .or_insert(key.again.wrapping_add(1));
    }

    /// The number every living link has, when they all have the same.
    #[inline]
    fn only(&self) -> Option<u16> {
        self.next.is_empty().then_some(self.first)
    }

    fn clear(&mut self) {
        self.first = self.highest.wrapping_add(1);
        self.highest = self.first;
        self.next = Shared::default();
        self.room = 0;
    }
}

impl Default for LinkFound {
    fn default() -> LinkFound {
        LinkFound((0..Self::SIZE).map(|_| 0.into()).collect())
    }
}

impl Clone for LinkFound {
    fn clone(&self) -> LinkFound {
        LinkFound(
            self.0
                .iter()
                .map(|a| a.load(std::sync::atomic::Ordering::Relaxed).into())
                .collect(),
        )
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct Links {
    pub(super) key: Column<LinkKey>,
    /// Each link's number, as NetLogo numbers links in the order they are made from the
    /// last `clear-links`; HubNet's view names links by it.
    pub(super) id: Column<u64>,
    pub(super) alive: Column<bool>,
    pub(super) color: Vars,
    pub(super) label: Column<Value>,
    pub(super) label_color: Column<Value>,
    pub(super) hidden: Column<bool>,
    pub(super) thickness: Column<f64>,
    pub(super) shape: Column<Arc<str>>,
    pub(super) tie_mode: Column<TieMode>,
    pub(super) own: Vec<Vars>,
    pub(super) breed_own: Vec<Vars>,
    /// The living links in NetLogo's order, with their place in the columns.
    pub(super) index: Shared<BTreeMap<LinkKey, usize>>,
    /// Each turtle's living links, at either end, in the order they were made at it (a link to
    /// itself twice), so a turtle's links are found without looking at every link
    /// ([`World::links_of`]). That is NetLogo 7.0.4's order for `my-links`, `link-neighbors` and
    /// the rest (measured, `tests/link_order.rs`): a link that dies leaves
    /// it, and one whose breed changes goes on the end, as a new link does. Finding a link
    /// between two turtles goes through `index`, not this list.
    pub(super) ends: Shared<HashMap<Who, Vec<LinkKey>, BuildHasherDefault<WhoHasher>>>,
}

/// Hashes who numbers, the one of [`Links::ends`] or the two of [`Remade::next`]: by one
/// multiplication each.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct WhoHasher(pub(super) u64);

impl std::hash::Hasher for WhoHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0.rotate_left(8) ^ u64::from(b)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        }
    }

    fn write_u32(&mut self, n: u32) {
        self.0 = (self.0 ^ u64::from(n)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
}

impl Links {
    /// Notes a new living link (or one whose breed changed) at the end of both its ends' lists.
    pub(super) fn add_ends(&mut self, key: LinkKey) {
        let ends = &mut *self.ends;
        for end in [key.end1, key.end2] {
            ends.entry(end).or_default().push(key);
        }
    }

    /// Takes a link that died or changed breed off both its ends.
    pub(super) fn remove_ends(&mut self, key: LinkKey) {
        let ends = &mut *self.ends;
        for end in [key.end1, key.end2] {
            if let Some(list) = ends.get_mut(&end) {
                if let Some(at) = list.iter().position(|k| *k == key) {
                    list.remove(at);
                }
                if list.is_empty() {
                    ends.remove(&end);
                }
            }
        }
    }
}

impl Links {
    pub(super) fn pack(&mut self) {
        let keep = std::mem::take(&mut self.alive);
        retain(&mut self.key, &keep);
        retain(&mut self.id, &keep);
        self.color.retain(&keep);
        retain(&mut self.label, &keep);
        retain(&mut self.label_color, &keep);
        retain(&mut self.hidden, &keep);
        retain(&mut self.thickness, &keep);
        retain(&mut self.shape, &keep);
        retain(&mut self.tie_mode, &keep);
        for c in self.own.iter_mut().chain(self.breed_own.iter_mut()) {
            c.retain(&keep);
        }
        self.alive = vec![true; self.key.len()].into();
        let index: BTreeMap<LinkKey, usize> =
            self.key.iter().enumerate().map(|(i, k)| (*k, i)).collect();
        self.index = index.into();
    }

    /// Whether `key` is a living link's key now, as `index` says: the place `found` noted for
    /// it is tried first, as [`World::resolve_link`] does. A living slot holding `key` is
    /// `key`'s place in `index`, since `index` changes only with the columns.
    #[inline]
    pub(super) fn holds(&self, found: &LinkFound, key: LinkKey) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        let cell = &found.0[LinkFound::at(key)];
        let tried = cell.load(Relaxed) as usize;
        if self.alive.get(tried) == Some(&true) && self.key[tried] == key {
            return true;
        }
        match self.index.get(&key) {
            Some(&slot) => {
                cell.store(slot as u32, Relaxed);
                true
            }
            None => false,
        }
    }

    pub(super) fn clear(&mut self) {
        let (own, breed_own) = (self.own.len(), self.breed_own.len());
        *self = Links {
            own: Vars::columns(own, 0),
            breed_own: Vars::columns(breed_own, 0),
            ..Links::default()
        };
    }
}

impl World {
    // --- Links --------------------------------------------------------------------------

    /// `create-link-with` (undirected) or `create-link-to` (directed, from `a` to `b`): the new
    /// link, or `None` when it exists already. `links` take the direction of their first link,
    /// and a breed's links must all match its declaration.
    pub fn create_link(
        &mut self,
        a: Who,
        b: Who,
        breed: BreedId,
        directed: bool,
    ) -> Result<Option<LinkKey>, WorldError> {
        self.make_link(a, b, breed, directed, true, false, false)
    }

    /// A link with its ends as given, even an undirected one, as the `nw` extension's
    /// generators make them: NetLogo puts the lower who number first only for `create-link-with`
    /// and its kin (NetLogo 7.0.4 with `nw` 4.1.1, `tests/nw.rs` in the native bridge).
    pub fn create_link_as_given(
        &mut self,
        a: Who,
        b: Who,
        breed: BreedId,
        directed: bool,
    ) -> Result<Option<LinkKey>, WorldError> {
        self.make_link(a, b, breed, directed, false, false, false)
    }

    /// A link as the `nw` extension's generators make one, through NetLogo's link manager,
    /// which lets a turtle link to itself (a small world on a grid that isn't square can, as
    /// NetLogo's recorded small worlds show); otherwise as [`World::create_link_as_given`].
    pub fn create_generated_link(
        &mut self,
        a: Who,
        b: Who,
        breed: BreedId,
        directed: bool,
    ) -> Result<Option<LinkKey>, WorldError> {
        self.make_link(a, b, breed, directed, false, true, false)
    }

    /// A link as the `nw` extension's file loaders make one: as
    /// [`World::create_generated_link`], and an undirected link may join two turtles that an
    /// undirected link of the breed joins the other way round, as NetLogo's link manager lets
    /// it (a VNA file has each undirected tie both ways, and NetLogo's recorded loads of one
    /// make both links).
    pub fn create_loaded_link(
        &mut self,
        a: Who,
        b: Who,
        breed: BreedId,
        directed: bool,
    ) -> Result<Option<LinkKey>, WorldError> {
        self.make_link(a, b, breed, directed, false, true, true)
    }

    /// Whether links of the breed, directed or not, can be made: the breed is a link breed of
    /// that kind, and links with a breed and without one don't mix.
    fn check_new_links(&self, breed: BreedId, directed: bool) -> Result<(), WorldError> {
        let info = self.layout.breed(breed);
        if !info.is_link {
            return Err(WorldError::NotABreed(info.name.clone()));
        }
        let breeded = self.link_count() - self.unbreeded_links;
        if (breed == BreedId::LINKS && breeded > 0)
            || (breed != BreedId::LINKS && self.unbreeded_links > 0)
        {
            return Err(WorldError::Message(
                "You cannot have both breeded and unbreeded links in the same world.".into(),
            ));
        }
        let declared = if breed == BreedId::LINKS {
            self.links_directed
        } else {
            Some(info.directed)
        };
        if let Some(d) = declared
            && d != directed
        {
            return Err(WorldError::Directedness {
                breed: info.name.clone(),
                directed: d,
            });
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn make_link(
        &mut self,
        a: Who,
        b: Who,
        breed: BreedId,
        directed: bool,
        lower_first: bool,
        to_self: bool,
        both_ways: bool,
    ) -> Result<Option<LinkKey>, WorldError> {
        self.check_new_links(breed, directed)?;
        if a == b && !to_self {
            return Err(WorldError::LinkToSelf);
        }
        self.live_turtle(a)?;
        self.live_turtle(b)?;
        let (end1, end2) = if directed || !lower_first || a < b {
            (a, b)
        } else {
            (b, a)
        };
        // An undirected link between the two, either way round, is the same link.
        if !directed && !both_ways && self.link_named(end2, end1, breed).is_some() {
            return Ok(None);
        }
        let mut others = None;
        for k in self.links_between(end1, end2, BreedId(0)) {
            if k.breed == breed {
                return Ok(None);
            }
            others = others.max(Some(k.again));
        }
        let key = LinkKey {
            end1,
            end2,
            breed,
            again: self.remade.number((end1, end2), others),
        };
        if breed == BreedId::LINKS {
            self.links_directed = Some(directed);
            self.unbreeded_links += 1;
        }
        let l = &mut self.links;
        if l.key.len() >= 64 && l.key.len() > 2 * l.index.len() {
            l.pack();
        }
        let shape = self.default_shape_of(breed);
        let id = self.next_link_id;
        self.next_link_id += 1;
        let l = &mut self.links;
        l.index.insert(key, l.key.len());
        l.add_ends(key);
        l.key.push(key);
        l.id.push(id);
        l.alive.push(true);
        l.color.push(Value::Number(GRAY));
        l.label.push(Value::String(self.empty.clone()));
        l.label_color.push(Value::Number(WHITE));
        l.hidden.push(false);
        l.thickness.push(0.0);
        l.shape.push(shape);
        l.tie_mode.push(TieMode::None);
        for c in l.own.iter_mut().chain(l.breed_own.iter_mut()) {
            c.push(Value::ZERO);
        }
        Ok(Some(key))
    }

    /// What `create-links-with`, `-to` and `-from` do before their first link, and with no
    /// turtle to link to at all: refuse links that can't be made in this world, and decide
    /// whether the links of no breed are directed (NetLogo 7.0.4, measured:
    /// `tests/measured.rs` in the native bridge).
    pub fn declare_links(&mut self, breed: BreedId, directed: bool) -> Result<(), WorldError> {
        self.check_new_links(breed, directed)?;
        if breed == BreedId::LINKS {
            self.links_directed = Some(directed);
        }
        Ok(())
    }

    /// Whether `links` are directed: `None` until their first link is made (or a world file
    /// says), and again after `clear-links`.
    pub fn links_directed(&self) -> Option<bool> {
        self.links_directed
    }

    /// Sets whether `links` are directed, as a world file says (`import-world`).
    pub fn set_links_directed(&mut self, directed: Option<bool>) {
        self.links_directed = directed;
    }

    /// Whether a link is directed: its breed's declaration, or for `links`, their first link.
    pub fn link_directed(&self, key: LinkKey) -> bool {
        if key.breed == BreedId::LINKS {
            self.links_directed.unwrap_or(false)
        } else {
            self.layout.breed(key.breed).directed
        }
    }

    /// A living link's key as it is now: `key`, or, for a link whose breed `set breed`
    /// changed, the key it has since then.
    #[inline]
    pub fn current_link(&self, key: LinkKey) -> LinkKey {
        if self.renamed_links.is_empty() {
            return key;
        }
        self.resolve_link(key).map_or(key, |(k, _)| k)
    }

    /// The key a link has now, or had when it died.
    pub(crate) fn last_key(&self, mut key: LinkKey) -> LinkKey {
        while let Some(now) = self.renamed_links.get(&key) {
            key = *now;
        }
        key
    }

    /// The living links from `end1` to `end2`, by breed from `first` on.
    fn links_between(
        &self,
        end1: Who,
        end2: Who,
        first: BreedId,
    ) -> impl Iterator<Item = LinkKey> + '_ {
        let from = LinkKey {
            end1,
            end2,
            breed: first,
            again: 0,
        };
        self.links
            .index
            .range(from..)
            .map(|(k, _)| *k)
            .take_while(move |k| k.end1 == end1 && k.end2 == end2)
    }

    /// The living link of this breed whose ends are these, in this order.
    pub fn link_named(&self, end1: Who, end2: Who, breed: BreedId) -> Option<LinkKey> {
        if let Some(again) = self.remade.only() {
            let key = LinkKey {
                end1,
                end2,
                breed,
                again,
            };
            return self.links.index.contains_key(&key).then_some(key);
        }
        self.links_between(end1, end2, breed)
            .next()
            .filter(|k| k.breed == breed)
    }

    /// `die` for a link. False if it was already dead.
    pub fn kill_link(&mut self, key: LinkKey) -> bool {
        let Some(key) = self.end_link(key) else {
            return false;
        };
        let turtles = &self.turtles;
        self.remade.died(key, |w| turtles.slot(w).is_some());
        true
    }

    /// Takes a living link out of the world, and says which it was; `None` if it was already
    /// dead.
    pub(super) fn end_link(&mut self, key: LinkKey) -> Option<LinkKey> {
        let (key, slot) = self.resolve_link(key)?;
        self.links.index.remove(&key);
        self.links.alive[slot] = false;
        self.links.remove_ends(key);
        if key.breed == BreedId::LINKS {
            self.unbreeded_links -= 1;
            // With the last of them gone, `links` may take either direction again, as after
            // `clear-links` (NetLogo 7.0.4, measured: `tests/links_directedness.rs`).
            if self.unbreeded_links == 0 {
                self.links_directed = None;
            }
        }
        Some(key)
    }

    /// A living link's key and place: `key`'s own, or, for a link whose breed `set breed`
    /// changed, the key it has now.
    #[inline(always)]
    pub(super) fn resolve_link(&self, key: LinkKey) -> Option<(LinkKey, usize)> {
        use std::sync::atomic::Ordering::Relaxed;
        // The place this key was last found, if it is still where the columns say: inlined,
        // as every read of a link comes here, and a key passed in memory in parts is
        // slow to compare whole; the rest out of line.
        let tried = self.link_found.0[LinkFound::at(key)].load(Relaxed) as usize;
        if self.links.alive.get(tried) == Some(&true) && self.links.key[tried] == key {
            return Some((key, tried));
        }
        self.resolve_link_again(key)
    }

    /// [`World::resolve_link`] when the place noted for the key doesn't hold it.
    #[inline(never)]
    pub(super) fn resolve_link_again(&self, key: LinkKey) -> Option<(LinkKey, usize)> {
        use std::sync::atomic::Ordering::Relaxed;
        let cell = &self.link_found.0[LinkFound::at(key)];
        let mut k = key;
        for _ in 0..=self.renamed_links.len() {
            if let Some(&slot) = self.links.index.get(&k) {
                if k == key {
                    cell.store(slot as u32, Relaxed);
                }
                return Some((k, slot));
            }
            k = *self.renamed_links.get(&k)?;
        }
        None
    }

    /// `set breed` for a link (NetLogo 7.0.4, `tests/primitives.rs` in the native bridge):
    /// to `links` or a link breed, never making a world with links of no breed and links of a
    /// breed together; the link keeps its variables but the new breed's own, which start at 0,
    /// and takes the new breed's direction (NetLogo lets a directed link become a link of an
    /// undirected breed) and its default shape, as a turtle does. A
    /// link of the new breed already between the same turtles makes the change refused.
    pub(super) fn change_link_breed(
        &mut self,
        key: LinkKey,
        breed: BreedId,
    ) -> Result<(), WorldError> {
        let was_unbreeded = usize::from(key.breed == BreedId::LINKS);
        let unbreeded = self.unbreeded_links - was_unbreeded + usize::from(breed == BreedId::LINKS);
        // A link never changes between having no breed and having one, even the world's only
        // link: the world would hold both kinds as it changed (NetLogo 7.0.4, measured: the only
        // link of no breed set to a breed, and the only link of a breed set to `links`, both
        // fail and stay as they were).
        if (key.breed == BreedId::LINKS) != (breed == BreedId::LINKS) {
            return Err(WorldError::Message(
                "You cannot have both breeded and unbreeded links in the same world.".into(),
            ));
        }
        let directed = if breed == BreedId::LINKS {
            self.links_directed
                .unwrap_or_else(|| self.link_directed(key))
        } else {
            self.layout.breed(breed).directed
        };
        // The ends stay as they are, even in an undirected breed (NetLogo 7.0.4, measured: an
        // arrow from 4 to 2 set to a bond is the bond 4-2, which `links` sorts after the bonds
        // from 3, not before those from 3 as the bond 2-4 would be).
        let (end1, end2) = (key.end1, key.end2);
        let new = LinkKey { breed, ..key };
        // Its own breed is refused too, as the link itself is the one there (NetLogo 7.0.4,
        // measured).
        if self.link_named(end1, end2, breed).is_some()
            || (!directed && self.link_named(end2, end1, breed).is_some())
        {
            let end = |w| crate::dump::dump(self, &Value::Turtle(w), false);
            let shown = |w| end(w).trim_matches(['(', ')']).to_string();
            return Err(WorldError::Message(format!(
                "there is already a {} with endpoints {} and {}",
                self.layout.breed(breed).singular.to_uppercase(),
                shown(end1),
                shown(end2)
            )));
        }
        let slot = self.links.index.remove(&key).expect("a living link");
        self.links.remove_ends(key);
        self.links.index.insert(new, slot);
        self.links.add_ends(new);
        self.links.key[slot] = new;
        // A variable both breeds declare keeps its value, as a turtle's does
        // (`change_breed` in `turtles.rs`); the new breed's others start at 0.
        let (from, to) = (self.layout.breed(key.breed), self.layout.breed(breed));
        let carried: Vec<(usize, Value)> = to
            .owns
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let value = from
                    .owns
                    .iter()
                    .position(|n| n == name)
                    .map_or(Value::ZERO, |j| {
                        self.links.breed_own[from.own_start + j].get(slot)
                    });
                (to.own_start + i, value)
            })
            .collect();
        for (c, value) in carried {
            self.links.breed_own[c].set(slot, value);
        }
        self.links.shape[slot] = self.default_shape_of(breed);
        if breed == BreedId::LINKS {
            self.links_directed = Some(directed);
        }
        self.unbreeded_links = unbreeded;
        // The key it has now leads nowhere else, so following the changes always ends.
        self.renamed_links.remove(&new);
        self.renamed_links.insert(key, new);
        Ok(())
    }

    /// The living links with this turtle at either end, of every breed, in the order they were
    /// made at it (a link whose breed changed counts as made then).
    pub fn links_of(&self, who: Who) -> Vec<LinkKey> {
        self.links_at(who).to_vec()
    }

    /// Whether the living links have breeds (none have, or there are none, when false): the
    /// unbreeded neighbor primitives then give each turtle once.
    pub(crate) fn links_breeded(&self) -> bool {
        self.unbreeded_links == 0 && !self.links.index.is_empty()
    }

    /// [`World::links_of`] without a copy.
    pub(crate) fn links_at(&self, who: Who) -> &[LinkKey] {
        self.links.ends.get(&who).map_or(&[], Vec::as_slice)
    }

    /// `clear-links`. `links` may then take either direction again.
    pub fn clear_links(&mut self) {
        if self.next_link_id > 0 {
            self.remade.clear();
        }
        self.links.clear();
        self.next_link_id = 0;
        self.links_directed = None;
        self.tied = false;
        self.unbreeded_links = 0;
        self.renamed_links.clear();
    }

    #[inline]
    pub fn link_alive(&self, key: LinkKey) -> bool {
        // As [`World::resolve_link`], for the answer alone: sets of links are counted with it.
        // Not always inlined: it would make [`World::agent_alive`] too large to be, which is
        // asked of agents of every kind.
        use std::sync::atomic::Ordering::Relaxed;
        let tried = self.link_found.0[LinkFound::at(key)].load(Relaxed) as usize;
        (self.links.key.get(tried) == Some(&key) && self.links.alive[tried])
            || self.resolve_link_again(key).is_some()
    }

    /// A living link's first end (`end1`) or second end, with one look for the link.
    #[inline]
    pub(crate) fn link_end(&self, key: LinkKey, first: bool) -> Option<Who> {
        let (key, _) = self.resolve_link(key)?;
        Some(if first { key.end1 } else { key.end2 })
    }

    /// A living link's number: links are numbered from 0 in the order they are made, from
    /// the last `clear-links` (or `clear-turtles`, `clear-all`, `resize-world`).
    pub fn link_id(&self, key: LinkKey) -> Option<u64> {
        self.resolve_link(key).map(|(_, slot)| self.links.id[slot])
    }

    /// The living links in the order they were made, oldest first: the order `layout-radial`
    /// meets a turtle's neighbors in (NetLogo 7.0.4, `tests/primitives.rs` in the native bridge).
    pub fn links_by_age(&self) -> Vec<LinkKey> {
        let l = &self.links;
        (0..l.key.len())
            .filter(|&s| l.alive[s])
            .filter_map(|s| self.resolve_link(l.key[s]).map(|(k, _)| k))
            .collect()
    }

    pub fn link_count(&self) -> usize {
        self.links.index.len()
    }

    pub(super) fn live_link(&self, key: LinkKey) -> Result<usize, WorldError> {
        self.resolve_link(key)
            .map(|(_, slot)| slot)
            .ok_or_else(|| WorldError::NoSuchAgent(format!("link {} {}", key.end1.0, key.end2.0)))
    }

    pub fn link_var(&self, breed: BreedId, name: &str) -> Option<LinkVar> {
        self.layout.link_var(breed, name)
    }

    pub fn link_var_names(&self, breed: BreedId) -> Vec<&str> {
        LINK_BUILTINS
            .into_iter()
            .chain(self.layout.links_own.iter().map(String::as_str))
            .chain(self.layout.breed(breed).owns.iter().map(String::as_str))
            .collect()
    }

    pub fn get_link(&self, key: LinkKey, var: LinkVar) -> Result<Value, WorldError> {
        let s = self.live_link(key)?;
        let key = self.links.key[s];
        let l = &self.links;
        Ok(match var {
            LinkVar::End1 => Value::Turtle(key.end1),
            LinkVar::End2 => Value::Turtle(key.end2),
            LinkVar::Color => l.color.get(s),
            LinkVar::Label => l.label[s].clone(),
            LinkVar::LabelColor => l.label_color[s].clone(),
            LinkVar::Hidden => Value::Boolean(l.hidden[s]),
            LinkVar::Breed => Value::AgentSet(self.breed_set(key.breed)),
            LinkVar::Thickness => Value::Number(l.thickness[s]),
            LinkVar::Shape => Value::String(l.shape[s].clone()),
            LinkVar::TieMode => Value::string(l.tie_mode[s].as_str()),
            LinkVar::Own(v) => l.own[v].get(s),
            LinkVar::BreedOwn(c) => {
                let c = self.breed_column(key.breed, c, true)?;
                l.breed_own[c].get(s)
            }
        })
    }

    /// A living link's own variable (its breed's, or every link's) when it holds a number, read
    /// without making a value: `None` where [`World::get_link`] has more to do or would fail.
    #[inline]
    pub(crate) fn link_number(&self, key: LinkKey, var: LinkVar) -> Option<f64> {
        let (key, s) = self.resolve_link(key)?;
        let l = &self.links;
        match var {
            LinkVar::Own(v) => l.own[v].number(s),
            LinkVar::BreedOwn(c) => l.breed_own[self.own_link_column(key, c)?].number(s),
            _ => None,
        }
    }

    /// [`World::link_number`] for a variable that holds something other than a number, read in
    /// place.
    #[inline]
    pub(crate) fn link_value_ref(&self, key: LinkKey, var: LinkVar) -> Option<&Value> {
        let (key, s) = self.resolve_link(key)?;
        let l = &self.links;
        match var {
            LinkVar::Own(v) => l.own[v].value_ref(s),
            LinkVar::BreedOwn(c) => l.breed_own[self.own_link_column(key, c)?].value_ref(s),
            _ => None,
        }
    }

    /// Sets a living link's own variable to a number, as [`World::set_turtle_number`]: `false`,
    /// changing nothing, where [`World::set_link`] has more to do.
    #[inline]
    pub(crate) fn set_link_number(&mut self, key: LinkKey, var: LinkVar, x: f64) -> bool {
        let Some((key, s)) = self.resolve_link(key) else {
            return false;
        };
        match var {
            LinkVar::Thickness => {
                self.links.thickness[s] = x;
                return true;
            }
            LinkVar::Color => {
                self.links.color.set_number(s, wrapped_color(x));
                return true;
            }
            _ => {}
        }
        let column = match var {
            LinkVar::Own(v) => &mut self.links.own[v],
            LinkVar::BreedOwn(c) => match self.own_link_column(key, c) {
                Some(c) => &mut self.links.breed_own[c],
                None => return false,
            },
            _ => return false,
        };
        column.set_number(s, x);
        true
    }

    /// Whether a living link's label or color already is `value` itself (the same string or
    /// list in memory, as the one a constant gives each time): setting it again changes
    /// nothing, and neither copies nor drops anything.
    #[inline]
    pub(crate) fn link_holds(&self, key: LinkKey, var: LinkVar, value: &Value) -> bool {
        let Some((_, s)) = self.resolve_link(key) else {
            return false;
        };
        let held = match var {
            LinkVar::Label => &self.links.label[s],
            LinkVar::Color => match &self.links.color {
                Vars::Values(c) => &c[s],
                Vars::Numbers(_) => return false,
            },
            _ => return false,
        };
        match (held, value) {
            (Value::String(a), Value::String(b)) => Arc::ptr_eq(a, b),
            (Value::List(a), Value::List(b)) => a.ptr_eq(b),
            _ => false,
        }
    }

    /// A breed's own variable's column for a link of the breed `key` has now: `None` for a breed
    /// that doesn't have it.
    #[inline(always)]
    pub(super) fn own_link_column(&self, key: LinkKey, column: usize) -> Option<usize> {
        self.link_columns.of(key.breed, column)
    }

    /// Sets a link variable. The ends can't be set; the breed can ([`World::change_link_breed`]).
    pub fn set_link(&mut self, key: LinkKey, var: LinkVar, value: Value) -> Result<(), WorldError> {
        self.set_link_value(key, var, value)
            .map_err(|e| self.named_error(Agent::Link(key), e))
    }

    pub(super) fn set_link_value(
        &mut self,
        key: LinkKey,
        var: LinkVar,
        value: Value,
    ) -> Result<(), WorldError> {
        let s = self.live_link(key)?;
        let key = self.links.key[s];
        if var == LinkVar::Breed {
            let breed = match value {
                Value::AgentSet(AgentSet::Links) => BreedId::LINKS,
                Value::AgentSet(AgentSet::LinkBreed(b)) => b,
                Value::AgentSet(_) => {
                    return Err(WorldError::Message(
                        "You can't set BREED to a non-link-breed agentset.".into(),
                    ));
                }
                other => return Err(wrong("BREED", "agentset", &other)),
            };
            return self.change_link_breed(key, breed);
        }
        let l = &mut self.links;
        match var {
            LinkVar::End1 | LinkVar::End2 | LinkVar::Breed => {
                let i = LINK_VARS.iter().position(|v| *v == var).unwrap_or(0);
                return Err(read_only(LINK_BUILTINS, i));
            }
            LinkVar::Color => l.color.set(s, color("COLOR", value)?),
            LinkVar::Label => l.label[s] = value,
            LinkVar::LabelColor => l.label_color[s] = color("LABEL-COLOR", value)?,
            LinkVar::Hidden => l.hidden[s] = boolean("HIDDEN?", &value)?,
            LinkVar::Thickness => l.thickness[s] = number("THICKNESS", &value)?,
            LinkVar::Shape => l.shape[s] = Arc::from(string("SHAPE", &value)?.to_lowercase()),
            LinkVar::TieMode => {
                l.tie_mode[s] = TieMode::parse(string("TIE-MODE", &value)?);
                self.tied |= l.tie_mode[s] != TieMode::None;
            }
            LinkVar::Own(v) => l.own[v].set(s, value),
            LinkVar::BreedOwn(c) => {
                let c = self.breed_column(key.breed, c, true)?;
                self.links.breed_own[c].set(s, value);
            }
        }
        Ok(())
    }

    /// Copies one variable of an agent from another world with the same agents, as it is
    /// there, with no checks or changes: a parallel ask runs agents on copies of the world and
    /// copies back what they set ([`crate::parallel`]). Those are never a turtle's who number,
    /// coordinates or breed, a patch's coordinates, or a link's ends or breed. A breed
    /// variable the agent's breed doesn't have is left alone, as the agent can't have set it.
    pub(crate) fn copy_var(
        &mut self,
        from: &World,
        agent: Agent,
        var: AgentVar,
    ) -> Result<(), WorldError> {
        let owned = |found: Result<usize, WorldError>| match found {
            Ok(column) => Ok(Some(column)),
            Err(WorldError::NotOwned { .. }) => Ok(None),
            Err(e) => Err(e),
        };
        match (agent, var) {
            (Agent::Turtle(w), AgentVar::Turtle(v)) => {
                let (s, f) = (self.live_turtle(w)?, from.live_turtle(w)?);
                let column = match v {
                    TurtleVar::BreedOwn(c) => {
                        match owned(self.breed_column(self.turtles.breed[s], c, false))? {
                            Some(column) => column,
                            None => return Ok(()),
                        }
                    }
                    _ => 0,
                };
                let (t, o) = (&mut self.turtles, &from.turtles);
                match v {
                    TurtleVar::Color => t.color.set(s, o.color.get(f)),
                    TurtleVar::Heading => t.heading[s] = o.heading[f],
                    TurtleVar::Shape => t.shape[s] = o.shape[f].clone(),
                    TurtleVar::Label => t.label[s] = o.label[f].clone(),
                    TurtleVar::LabelColor => t.label_color[s] = o.label_color[f].clone(),
                    TurtleVar::Hidden => t.hidden[s] = o.hidden[f],
                    TurtleVar::Size => t.size[s] = o.size[f],
                    TurtleVar::PenSize => t.pen_size[s] = o.pen_size[f],
                    TurtleVar::PenMode => t.pen_mode[s] = o.pen_mode[f].clone(),
                    TurtleVar::Own(c) => t.own[c].set(s, o.own[c].get(f)),
                    TurtleVar::BreedOwn(_) => {
                        t.breed_own[column].set(s, o.breed_own[column].get(f))
                    }
                    TurtleVar::Who | TurtleVar::Xcor | TurtleVar::Ycor | TurtleVar::Breed => {
                        unreachable!("a parallel ask doesn't copy a turtle's {v:?}")
                    }
                }
            }
            (Agent::Patch(p), AgentVar::Patch(v)) => {
                let i = p.0 as usize;
                let (t, o) = (&mut self.patches, &from.patches);
                match v {
                    PatchVar::Pcolor => t.pcolor.set(i, o.pcolor.get(i)),
                    PatchVar::Plabel => t.plabel[i] = o.plabel[i].clone(),
                    PatchVar::PlabelColor => t.plabel_color[i] = o.plabel_color[i].clone(),
                    PatchVar::Own(c) => t.own[c].set(i, o.own[c].get(i)),
                    PatchVar::Pxcor | PatchVar::Pycor => {
                        unreachable!("a parallel ask doesn't copy a patch's {v:?}")
                    }
                }
            }
            (Agent::Link(k), AgentVar::Link(v)) => {
                let (s, f) = (self.live_link(k)?, from.live_link(k)?);
                let column = match v {
                    LinkVar::BreedOwn(c) => match owned(self.breed_column(k.breed, c, true))? {
                        Some(column) => column,
                        None => return Ok(()),
                    },
                    _ => 0,
                };
                let (t, o) = (&mut self.links, &from.links);
                match v {
                    LinkVar::Color => t.color.set(s, o.color.get(f)),
                    LinkVar::Label => t.label[s] = o.label[f].clone(),
                    LinkVar::LabelColor => t.label_color[s] = o.label_color[f].clone(),
                    LinkVar::Hidden => t.hidden[s] = o.hidden[f],
                    LinkVar::Thickness => t.thickness[s] = o.thickness[f],
                    LinkVar::Shape => t.shape[s] = o.shape[f].clone(),
                    LinkVar::TieMode => t.tie_mode[s] = o.tie_mode[f].clone(),
                    LinkVar::Own(c) => t.own[c].set(s, o.own[c].get(f)),
                    LinkVar::BreedOwn(_) => t.breed_own[column].set(s, o.breed_own[column].get(f)),
                    LinkVar::End1 | LinkVar::End2 | LinkVar::Breed => {
                        unreachable!("a parallel ask doesn't copy a link's {v:?}")
                    }
                }
            }
            (agent, var) => unreachable!("{agent:?} has no variable {var:?}"),
        }
        Ok(())
    }
}
