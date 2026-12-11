//! The turtles: their columns, the slot each who number is kept in, and the world's
//! turtle operations (making, killing, moving, ties and breeds, and their variables).

use super::*;

#[derive(Debug, Clone, Default)]
pub(super) struct Turtles {
    pub(super) who: Column<Who>,
    pub(super) alive: Column<bool>,
    /// The patch each turtle is on.
    pub(super) patch: Column<PatchId>,
    pub(super) breed: Column<BreedId>,
    pub(super) color: Vars,
    pub(super) heading: Column<f64>,
    pub(super) xcor: Column<f64>,
    pub(super) ycor: Column<f64>,
    pub(super) shape: Column<Arc<str>>,
    pub(super) label: Column<Value>,
    pub(super) label_color: Column<Value>,
    pub(super) hidden: Column<bool>,
    pub(super) size: Column<f64>,
    pub(super) pen_size: Column<f64>,
    pub(super) pen_mode: Column<PenMode>,
    pub(super) own: Vec<Vars>,
    pub(super) breed_own: Vec<Vars>,
    pub(super) live: usize,
    /// How many living turtles each breed has, by breed number, as NetLogo keeps each breed's
    /// agentset: `count wolves` doesn't look at every turtle.
    pub(super) breed_live: Vec<usize>,
    /// Each breed's turtles by who number, by breed number, kept as turtles are made and change
    /// breed, so a breed few turtles have is listed without looking at every turtle. Turtles
    /// that died or left the breed stay until the list is tidied ([`World::tidy_breed`]), and
    /// listing passes over them.
    pub(super) breed_whos: Vec<Vec<Who>>,
    /// The slot [`Turtles::slot`] last had to search for, and its who number.
    pub(super) found: Found,
    /// The one it found before that: code that reads its own turtle (`myself`) between the
    /// turtles it walks finds both without a search.
    pub(super) found_before: Found,
    /// How many times the columns have been packed, so a walk that noted each member's slot
    /// knows whether the slots still hold.
    pub(super) packs: u32,
    /// Once the columns have been packed: the slot of each who number from `index_base` up to
    /// the newest turtle's (`u32::MAX` for one no longer in the columns), so
    /// [`Turtles::slot_moved`] finds a turtle without a search. Empty before the first pack.
    pub(super) index: Column<u32>,
    pub(super) index_base: u32,
    /// Below `index_base`, runs of older turtles whose who numbers are close together, each
    /// indexed the same way from its base up to its newest turtle, the highest run first (a
    /// model that keeps a group of turtles while it makes and kills many has such runs).
    pub(super) lower: Vec<(u32, Column<u32>)>,
    /// How many slots, the oldest, hold turtles below every index, which a lookup searches
    /// for: those too few or too spread out for an index ([`Turtles::build_index`]).
    pub(super) index_from: usize,
}

/// A who number and the slot it was found in, as one word (`who << 32 | slot`), which any
/// thread may read and replace: a lookup checks it against the who column, so one that is out
/// of date, or written by another thread, is only a miss.
#[derive(Debug, Default)]
pub(super) struct Found(pub(super) std::sync::atomic::AtomicU64);

impl Clone for Found {
    fn clone(&self) -> Found {
        Found(self.0.load(std::sync::atomic::Ordering::Relaxed).into())
    }
}

impl Turtles {
    pub(super) fn breed_list(&mut self, breed: BreedId) -> &mut Vec<Who> {
        let i = usize::from(breed.0);
        if self.breed_whos.len() <= i {
            self.breed_whos.resize(i + 1, Vec::new());
        }
        &mut self.breed_whos[i]
    }

    pub(super) fn breed_count(&mut self, breed: BreedId) -> &mut usize {
        let i = usize::from(breed.0);
        if self.breed_live.len() <= i {
            self.breed_live.resize(i + 1, 0);
        }
        &mut self.breed_live[i]
    }

    pub(super) fn slots(&self) -> usize {
        self.who.len()
    }

    /// The place of a living turtle in the columns. Who numbers are in increasing order and
    /// none repeats, so a turtle is never after the place its who number names, and is at
    /// that place while no turtle before it has died since the columns were last packed.
    #[inline(always)]
    pub(super) fn slot(&self, who: Who) -> Option<usize> {
        let w = usize::try_from(who.0).unwrap_or(usize::MAX);
        match self.who.get(w) {
            Some(found) if *found == who => self.alive[w].then_some(w),
            _ => self.slot_packed(who, w),
        }
    }

    /// [`Turtles::slot`] for a turtle that isn't at the place its who number names: the newest
    /// run's index read first ([`Turtles::slot_moved`] for the rest). Kept out of the inlined
    /// `slot`, whose direct hit is what walks of many turtles (`ask turtles with ...`) run for
    /// each member: inlined, this made those loops a call-heavy 2 to 3 times slower.
    #[inline(never)]
    pub(super) fn slot_packed(&self, who: Who, w: usize) -> Option<usize> {
        // Once the columns have been packed, the newest run's index, in place.
        let i = who.0.wrapping_sub(self.index_base) as usize;
        if let Some(&s) = self.index.get(i)
            && s != u32::MAX
        {
            let s = s as usize;
            return self.alive[s].then_some(s);
        }
        self.slot_moved(who, w)
    }

    /// [`Turtles::slot`] once dead turtles' slots have been packed away.
    #[inline(never)]
    pub(super) fn slot_moved(&self, who: Who, w: usize) -> Option<usize> {
        use std::sync::atomic::Ordering::Relaxed;
        let mut end = w.saturating_add(1).min(self.who.len());
        if !self.index.is_empty() {
            // The index covers every who number from its base to the newest turtle's: one it
            // has no slot for was packed away, or never was. The turtles below its base are
            // the oldest few, found below as before, among themselves.
            let runs = std::iter::once((self.index_base, &self.index))
                .chain(self.lower.iter().map(|(base, run)| (*base, run)));
            for (base, run) in runs {
                // A run covers every who number from its base to its newest turtle's, and the
                // run above it starts higher: one this run has no slot for isn't in the columns.
                if let Some(i) = who.0.checked_sub(base) {
                    let s = match run.get(i as usize) {
                        Some(&s) if s != u32::MAX => s as usize,
                        _ => return None,
                    };
                    debug_assert_eq!(self.who.get(s), Some(&who));
                    return self.alive[s].then_some(s);
                }
            }
            end = end.min(self.index_from);
        }
        let slot = {
            // Once dead turtles' slots have been packed away, a who number is past its
            // slot: each of the last two turtles searched for, or the one in the slot after
            // it, as code that reads one turtle several times or walks them in order asks,
            // before a search.
            let word = |s: usize| u64::from(who.0) << 32 | s as u64;
            let near = |found: &Found| {
                let last = found.0.load(Relaxed);
                let at = last as u32 as usize;
                if (last >> 32) as u32 == who.0 && self.who.get(at) == Some(&who) {
                    Some((at, false))
                } else if self.who.get(at + 1) == Some(&who) {
                    Some((at + 1, true))
                } else {
                    None
                }
            };
            if let Some((s, moved)) = near(&self.found) {
                if moved {
                    self.found.0.store(word(s), Relaxed);
                }
                s
            } else if let Some((s, moved)) = near(&self.found_before) {
                if moved {
                    self.found_before.0.store(word(s), Relaxed);
                }
                s
            } else {
                let s = self.who[..end].binary_search(&who).ok()?;
                let last = self.found.0.load(Relaxed);
                self.found_before.0.store(last, Relaxed);
                self.found.0.store(word(s), Relaxed);
                s
            }
        };
        self.alive[slot].then_some(slot)
    }

    /// Drops the columns' gaps, keeping who order.
    pub(super) fn pack(&mut self) {
        let keep = std::mem::take(&mut self.alive);
        retain(&mut self.who, &keep);
        retain(&mut self.patch, &keep);
        retain(&mut self.breed, &keep);
        self.color.retain(&keep);
        retain(&mut self.heading, &keep);
        retain(&mut self.xcor, &keep);
        retain(&mut self.ycor, &keep);
        retain(&mut self.shape, &keep);
        retain(&mut self.label, &keep);
        retain(&mut self.label_color, &keep);
        retain(&mut self.hidden, &keep);
        retain(&mut self.size, &keep);
        retain(&mut self.pen_size, &keep);
        retain(&mut self.pen_mode, &keep);
        for c in self.own.iter_mut().chain(self.breed_own.iter_mut()) {
            c.retain(&keep);
        }
        self.alive = vec![true; self.who.len()].into();
        self.packs = self.packs.wrapping_add(1);
        self.build_index();
    }

    /// Makes `index` and `lower` for the packed columns, from the newest turtles down. Each
    /// run starts at the first turtle from which the who numbers up to the run's newest span at
    /// most four times as many numbers as there are turtles (and 1024); below the first run,
    /// runs of fewer than 32 turtles, and whatever is left after 8 runs, are searched for.
    pub(super) fn build_index(&mut self) {
        self.index = Vec::new().into();
        self.lower = Vec::new();
        let mut end = self.who.len();
        let mut runs: Vec<(u32, Column<u32>)> = Vec::new();
        while end > 0 && runs.len() < 8 {
            let last = self.who[end - 1].0;
            let from = (0..end)
                .find(|&k| ((last - self.who[k].0) as usize) < 4 * (end - k) + 1024)
                .unwrap_or(end - 1);
            if !runs.is_empty() && end - from < 32 {
                break;
            }
            let base = self.who[from].0;
            let mut run = vec![u32::MAX; (last - base) as usize + 1];
            for (s, w) in self.who[from..end].iter().enumerate() {
                run[(w.0 - base) as usize] = (from + s) as u32;
            }
            runs.push((base, run.into()));
            end = from;
        }
        self.index_from = end;
        let mut runs = runs.into_iter();
        if let Some((base, run)) = runs.next() {
            self.index_base = base;
            self.index = run;
        }
        self.lower = runs.collect();
    }

    /// Notes a new turtle's slot in `index`, when there is one. The new who number
    /// is above every other, so the index grows to it.
    pub(super) fn index_new(&mut self, who: Who, slot: usize) {
        if self.index.is_empty() {
            return;
        }
        let i = (who.0 - self.index_base) as usize;
        let index: &mut Vec<u32> = &mut self.index;
        if index.len() <= i {
            index.resize(i + 1, u32::MAX);
        }
        index[i] = slot as u32;
    }

    pub(super) fn clear(&mut self) {
        let (own, breed_own) = (self.own.len(), self.breed_own.len());
        *self = Turtles {
            own: Vars::columns(own, 0),
            breed_own: Vars::columns(breed_own, 0),
            packs: self.packs.wrapping_add(1),
            ..Turtles::default()
        };
    }

    /// Whether the turtle a walk noted in slot `s`, when the columns had been packed `packs`
    /// times, is alive: its slot is read while the slots hold, its who number looked up after.
    #[inline(always)]
    pub(super) fn walked_alive(&self, (who, s): (Who, u32), packs: u32) -> bool {
        if s == DEAD_SLOT {
            false
        } else if self.packs == packs {
            self.alive[s as usize]
        } else {
            self.slot(who).is_some()
        }
    }
}

impl World {
    // --- Turtles ------------------------------------------------------------------------

    /// Makes one turtle with the next who number. `(x, y)` must be inside the world.
    pub fn create_turtle(
        &mut self,
        breed: BreedId,
        color: Value,
        heading: f64,
        (x, y): (f64, f64),
    ) -> Who {
        debug_assert!(!self.layout.breed(breed).is_link);
        if self.turtles.slots() >= 64 && self.turtles.slots() > 2 * self.turtles.live {
            self.turtles.pack();
        }
        let who = Who(u32::try_from(self.next_who)
            .expect("fewer than 2^32 turtles made since the last clear"));
        self.next_who += 1;
        let shape = self.default_shape_of(breed);
        let patch = self
            .topology
            .patch_at_point(x, y)
            .expect("a new turtle is inside the world");
        self.patch_turtles[patch.0 as usize].push(who);
        let t = &mut self.turtles;
        t.index_new(who, t.who.len());
        t.who.push(who);
        t.alive.push(true);
        t.patch.push(patch);
        t.breed.push(breed);
        t.color.push(color);
        t.heading.push(heading);
        t.xcor.push(x);
        t.ycor.push(y);
        t.shape.push(shape);
        t.label.push(Value::String(self.empty.clone()));
        t.label_color.push(Value::Number(WHITE));
        t.hidden.push(false);
        t.size.push(1.0);
        t.pen_size.push(1.0);
        t.pen_mode.push(PenMode::Up);
        for c in t.own.iter_mut().chain(t.breed_own.iter_mut()) {
            c.push(Value::ZERO);
        }
        t.live += 1;
        *t.breed_count(breed) += 1;
        // The newest who number is the largest, so the list stays in order.
        t.breed_list(breed).push(who);
        who
    }

    /// `create-turtles n` (`crt`): `n` turtles of the breed at the origin, each given a random
    /// base color and whole-number heading ([`random::new_turtle_color_and_heading`]) as it
    /// is made.
    pub fn create_turtles(&mut self, n: usize, breed: BreedId) -> Vec<Who> {
        (0..n)
            .map(|_| {
                let (color, heading) = random::new_turtle_color_and_heading(&mut self.rng);
                self.create_turtle(breed, Value::Number(color), heading, (0.0, 0.0))
            })
            .collect()
    }

    /// The who number the next new turtle gets, above every turtle's so far (the turtles'
    /// columns are kept in who order). `import-world` makes each turtle with the number its
    /// file gives, in rising order, then goes on from the file's next number.
    pub fn set_next_who(&mut self, who: u64) {
        debug_assert!(self.turtles.who.last().is_none_or(|w| u64::from(w.0) < who));
        self.next_who = who;
    }

    /// The who number the next new turtle gets.
    pub fn next_who(&self) -> u64 {
        self.next_who
    }

    /// `die`: the turtle and its links. False if it was already dead.
    pub fn kill_turtle(&mut self, who: Who) -> bool {
        let Some(slot) = self.turtle_slot(who) else {
            return false;
        };
        self.turtles.alive[slot] = false;
        self.turtles.live -= 1;
        let breed = self.turtles.breed[slot];
        if breed != BreedId::TURTLES {
            let i = who.0 as usize;
            if self.dead_breed.len() <= i {
                self.dead_breed.resize(i + 1, BreedId::TURTLES);
            }
            self.dead_breed[i] = breed;
        }
        *self.turtles.breed_count(breed) -= 1;
        self.tidy_breed(breed);
        let here = &mut self.patch_turtles[self.turtles.patch[slot].0 as usize];
        if let Some(i) = here.iter().position(|w| *w == who) {
            here.remove(i);
        }
        for k in self.links_of(who) {
            self.kill_link(k);
        }
        true
    }

    /// `clear-turtles`: every turtle and link; who numbers start again from 0.
    pub fn clear_turtles(&mut self) {
        self.turtles.clear();
        for here in self.patch_turtles.iter_mut() {
            here.clear();
        }
        self.next_who = 0;
        self.dead_breed.clear();
        self.clear_links();
    }

    /// Drops from a breed's list the turtles no longer in it, once they are most of it.
    pub(super) fn tidy_breed(&mut self, breed: BreedId) {
        let t = &self.turtles;
        let i = usize::from(breed.0);
        let live = t.breed_live.get(i).copied().unwrap_or(0);
        let Some(list) = t.breed_whos.get(i) else {
            return;
        };
        if list.len() <= 2 * live + 64 {
            return;
        }
        let kept: Vec<Who> = list
            .iter()
            .copied()
            .filter(|w| t.slot(*w).is_some_and(|s| t.breed[s] == breed))
            .collect();
        self.turtles.breed_whos[i] = kept;
    }

    /// The word for a dead turtle in "That bee is dead.": its breed's singular, in lower case,
    /// or "turtle".
    pub fn dead_turtle_word(&self, who: Who) -> String {
        match self.dead_breed.get(who.0 as usize) {
            Some(b) if *b != BreedId::TURTLES => self.layout.breed(*b).singular.to_lowercase(),
            _ => "turtle".to_string(),
        }
    }

    pub fn turtle_alive(&self, who: Who) -> bool {
        self.turtle_slot(who).is_some()
    }

    pub fn turtle_count(&self) -> usize {
        self.turtles.live
    }

    pub(super) fn turtle_slot(&self, who: Who) -> Option<usize> {
        self.turtles.slot(who)
    }

    /// The patch a living turtle is on.
    pub fn turtle_patch(&self, who: Who) -> Option<PatchId> {
        self.turtle_slot(who).map(|s| self.turtles.patch[s])
    }

    /// The turtles on a patch, in the order they arrived there.
    pub fn turtles_on(&self, patch: PatchId) -> &[Who] {
        &self.patch_turtles[patch.0 as usize]
    }

    /// Puts a turtle at a point, wrapping it into a world that wraps; off the edge of one that
    /// doesn't, the turtle stays where it is and the answer is [`WorldError::BeyondEdge`]. The
    /// turtles tied to it move with it ([`World::drag_tied`]).
    pub fn move_turtle(&mut self, who: Who, x: f64, y: f64) -> Result<(), WorldError> {
        self.move_with_ties(who, x, y, &[who])
    }

    /// [`World::move_turtle`], leaving out of the tied turtles that move with it those in
    /// `moved`.
    pub(super) fn move_with_ties(
        &mut self,
        who: Who,
        x: f64,
        y: f64,
        moved: &[Who],
    ) -> Result<(), WorldError> {
        let s = self.live_turtle(who)?;
        self.move_slot(who, s, x, y, moved)
    }

    /// [`World::move_with_ties`] for the living turtle `who` in slot `s`.
    pub(super) fn move_slot(
        &mut self,
        who: Who,
        s: usize,
        x: f64,
        y: f64,
        moved: &[Who],
    ) -> Result<(), WorldError> {
        let wx = self.topology.wrap_x(x).ok_or(WorldError::BeyondEdge)?;
        let wy = self.topology.wrap_y(y).ok_or(WorldError::BeyondEdge)?;
        let (old_x, old_y) = (self.turtles.xcor[s], self.turtles.ycor[s]);
        self.pen_line(s, x, y);
        self.place_turtle(s, wx, wy);
        if self.tied {
            self.drag_tied(who, x - old_x, y - old_y, moved);
        }
        Ok(())
    }

    /// `jump` for a turtle: `distance` along its heading all at once, the heading, the place
    /// and the move found from one look at its slot. `None` when the turtle isn't alive.
    pub fn jump_turtle(&mut self, who: Who, distance: f64) -> Option<Result<(), WorldError>> {
        let s = self.turtle_slot(who)?;
        let (dx, dy) = crate::prims::turtles::step(self.turtles.heading[s]);
        let (x, y) = (self.turtles.xcor[s], self.turtles.ycor[s]);
        Some(self.move_slot(who, s, x + distance * dx, y + distance * dy, &[who]))
    }

    /// `forward` for a turtle: [`World::jump_turtle`] by one at a time, then the rest unless it
    /// is at most [`INFINITESIMAL`], stopping
    /// at the first step that would leave a world that doesn't wrap (`forward` in
    /// `prims/turtles.rs`). Moving doesn't turn the turtle or change its slot, so its heading's
    /// step and its slot are found once. `None` when the turtle isn't alive.
    pub fn forward_turtle(&mut self, who: Who, distance: f64) -> Option<Result<(), WorldError>> {
        let s = self.turtle_slot(who)?;
        let (dx, dy) = crate::prims::turtles::step(self.turtles.heading[s]);
        let jump = |w: &mut World, d: f64| {
            let (x, y) = (w.turtles.xcor[s], w.turtles.ycor[s]);
            match w.move_slot(who, s, x + d * dx, y + d * dy, &[who]) {
                Ok(()) => Ok(true),
                Err(WorldError::BeyondEdge) => Ok(false),
                Err(e) => Err(e),
            }
        };
        let sign = if distance < 0.0 { -1.0 } else { 1.0 };
        let mut left = distance.abs();
        while left >= 1.0 {
            match jump(self, sign) {
                Ok(true) => left -= 1.0,
                Ok(false) => return Some(Ok(())),
                Err(e) => return Some(Err(e)),
            }
        }
        if left > INFINITESIMAL
            && let Err(e) = jump(self, sign * left)
        {
            return Some(Err(e));
        }
        Some(Ok(()))
    }

    /// `right` (or `left`, with `right` false) for a turtle: its heading turned by `by`, from
    /// one look at its slot. `None` when the turtle isn't alive.
    pub fn turn_turtle(
        &mut self,
        who: Who,
        by: f64,
        right: bool,
    ) -> Option<Result<(), WorldError>> {
        let s = self.turtle_slot(who)?;
        let h = self.turtles.heading[s];
        Some(self.turn_slot(who, s, if right { h + by } else { h - by }, &[who]))
    }

    /// Sets a turtle's heading, and turns the turtles tied to it with it
    /// ([`World::swing_tied`]), leaving out those in `moved`.
    pub(super) fn turn_with_ties(&mut self, who: Who, h: f64, moved: &[Who]) -> Result<(), WorldError> {
        let s = self.live_turtle(who)?;
        self.turn_slot(who, s, h, moved)
    }

    /// [`World::turn_with_ties`] for the living turtle `who` in slot `s`.
    pub(super) fn turn_slot(&mut self, who: Who, s: usize, h: f64, moved: &[Who]) -> Result<(), WorldError> {
        let old = self.turtles.heading[s];
        self.turtles.heading[s] = heading(h);
        if self.tied {
            self.swing_tied(who, h, old, moved);
        }
        Ok(())
    }

    /// Whether any link has been tied since the links were last cleared.
    pub fn has_ties(&self) -> bool {
        self.tied
    }

    /// The turtles tied to `root` that move when it does, with whether one of the links that
    /// tie it is "fixed" (the NetLogo Dictionary, `tie` and `tie-mode`): the other ends of
    /// its tied links that it leads, which are either end of an undirected link and the first
    /// end of a directed one. Each comes once, in the order its first such link was made, and
    /// those in `moved` are left out (as NetLogo 7.0.4 does).
    pub(super) fn tied_to(&self, root: Who, moved: &[Who]) -> Vec<(Who, bool)> {
        let mut leads: Vec<(usize, LinkKey)> = self
            .links_of(root)
            .into_iter()
            .filter(|k| k.end1 == root || !self.link_directed(*k))
            .map(|k| (self.links.index[&k], k))
            .collect();
        leads.sort_unstable_by_key(|(slot, _)| *slot);
        let mut out: Vec<(Who, bool)> = Vec::new();
        for (slot, k) in leads {
            let mode = &self.links.tie_mode[slot];
            if *mode == TieMode::None {
                continue;
            }
            let other = if k.end1 == root { k.end2 } else { k.end1 };
            if moved.contains(&other) {
                continue;
            }
            match out.iter_mut().find(|(w, _)| *w == other) {
                Some(found) => found.1 |= *mode == TieMode::Fixed,
                None => out.push((other, *mode == TieMode::Fixed)),
            }
        }
        out
    }

    /// Moves the turtles tied to `root` by the offset it moved: each that isn't in `moved`, and
    /// with each the turtles tied to it that aren't in `moved` or tied to `root`. One that would
    /// leave a world that doesn't wrap stays where it is (as NetLogo 7.0.4 does: 
    /// the turtles left out are those of this call, so a turtle tied to two turtles that are
    /// tied to `root` moves twice).
    pub(super) fn drag_tied(&mut self, root: Who, dx: f64, dy: f64, moved: &[Who]) {
        let tied = self.tied_to(root, moved);
        if tied.is_empty() {
            return;
        }
        let moved: Vec<Who> = moved
            .iter()
            .copied()
            .chain(tied.iter().map(|t| t.0))
            .collect();
        for (t, _) in tied {
            if let Some((x, y)) = self.turtle_xy(t) {
                let _ = self.move_with_ties(t, x + dx, y + dy, &moved);
            }
        }
    }

    /// Swings the turtles tied to `root` around it by the angle it turned, from `old` to `new`
    /// (the NetLogo Dictionary, `tie`): each keeps its distance from `root`, and one tied by a
    /// "fixed" link turns by the same angle unless it couldn't move. The arithmetic is NetLogo's
    /// (research into its source): the new place is `root`'s plus the distance along the
    /// heading from `root` to the turtle plus the turn, with sines and cosines under 3.2e-15
    /// taken as 0; a turtle at `root`'s point only turns.
    pub(super) fn swing_tied(&mut self, root: Who, new: f64, old: f64, moved: &[Who]) {
        let tied = self.tied_to(root, moved);
        if tied.is_empty() {
            return;
        }
        let Some(center) = self.turtle_xy(root) else {
            return;
        };
        let moved: Vec<Who> = moved
            .iter()
            .copied()
            .chain(tied.iter().map(|t| t.0))
            .collect();
        let turn = crate::prims::math::subtract_headings(new, old);
        let snap = |v: f64| if v.abs() < 3.2e-15 { 0.0 } else { v };
        for (t, fixed) in tied {
            let Some(at) = self.turtle_xy(t) else {
                continue;
            };
            let r = self.topology.distance(center, at);
            let mut stayed = false;
            if r != 0.0 {
                let (dx, dy) = self.topology.towards_offsets(center, at);
                let towards = crate::prims::turtles::towards_heading(dx, dy).unwrap_or(0.0);
                let a = crate::strict::to_radians(towards + turn);
                let (sin, cos) = crate::strict::sin_cos(a);
                let (sin, cos) = (snap(sin), snap(cos));
                stayed = self
                    .move_with_ties(t, center.0 + r * sin, center.1 + r * cos, &moved)
                    .is_err();
            }
            if fixed
                && !stayed
                && let Some(s) = self.turtle_slot(t)
            {
                let h = self.turtles.heading[s] + turn;
                let _ = self.turn_with_ties(t, h, &moved);
            }
        }
    }

    /// Sets a turtle's coordinates, already inside the world, and moves it to the end of its
    /// new patch's turtles when it changes patch.
    pub(super) fn place_turtle(&mut self, slot: usize, x: f64, y: f64) {
        self.turtles.xcor[slot] = x;
        self.turtles.ycor[slot] = y;
        let patch = self
            .topology
            .patch_inside(x, y)
            .expect("the point is inside the world");
        let old = self.turtles.patch[slot];
        if patch != old {
            let who = self.turtles.who[slot];
            let here = &mut self.patch_turtles[old.0 as usize];
            if let Some(i) = here.iter().position(|w| *w == who) {
                here.remove(i);
            }
            self.patch_turtles[patch.0 as usize].push(who);
            self.turtles.patch[slot] = patch;
        }
    }

    /// `hatch`: a new turtle with every variable of its parent but its who number, of the
    /// given breed. A new breed's own variables start at 0 and it takes the breed's shape.
    pub fn hatch_turtle(&mut self, parent: Who, breed: BreedId) -> Result<Who, WorldError> {
        let p = self.live_turtle(parent)?;
        let t = &self.turtles;
        let (color, heading, x, y) = (t.color.get(p), t.heading[p], t.xcor[p], t.ycor[p]);
        let parent_breed = t.breed[p];
        let who = self.create_turtle(parent_breed, color, heading, (x, y));
        // The parent's slot may have moved if creating the turtle packed the columns.
        let p = self.live_turtle(parent)?;
        let c = self.live_turtle(who)?;
        let t = &mut self.turtles;
        t.shape[c] = t.shape[p].clone();
        t.label[c] = t.label[p].clone();
        t.label_color[c] = t.label_color[p].clone();
        t.hidden[c] = t.hidden[p];
        t.size[c] = t.size[p];
        t.pen_size[c] = t.pen_size[p];
        t.pen_mode[c] = t.pen_mode[p].clone();
        for column in t.own.iter_mut().chain(t.breed_own.iter_mut()) {
            let v = column.get(p);
            column.set(c, v);
        }
        if breed != parent_breed {
            self.change_breed(c, breed);
        }
        Ok(who)
    }

    pub(super) fn live_turtle(&self, who: Who) -> Result<usize, WorldError> {
        self.turtle_slot(who)
            .ok_or_else(|| WorldError::NoSuchAgent(format!("turtle {}", who.0)))
    }

    pub fn turtle_breed(&self, who: Who) -> Option<BreedId> {
        self.turtle_slot(who).map(|s| self.turtles.breed[s])
    }

    /// A living turtle's breed and position, from one look at its slot.
    #[inline]
    pub fn turtle_breed_xy(&self, who: Who) -> Option<(BreedId, (f64, f64))> {
        self.turtle_slot(who).map(|s| {
            (
                self.turtles.breed[s],
                (self.turtles.xcor[s], self.turtles.ycor[s]),
            )
        })
    }

    pub fn turtle_xy(&self, who: Who) -> Option<(f64, f64)> {
        self.turtle_slot(who)
            .map(|s| (self.turtles.xcor[s], self.turtles.ycor[s]))
    }

    /// A turtle variable by name, for a turtle of this breed: built-in, `turtles-own`, or the
    /// breed's own.
    pub fn turtle_var(&self, breed: BreedId, name: &str) -> Option<TurtleVar> {
        self.layout.turtle_var(breed, name)
    }

    /// The variables a turtle of this breed has, in NetLogo's order.
    pub fn turtle_var_names(&self, breed: BreedId) -> Vec<&str> {
        TURTLE_BUILTINS
            .into_iter()
            .chain(self.layout.turtles_own.iter().map(String::as_str))
            .chain(self.layout.breed(breed).owns.iter().map(String::as_str))
            .collect()
    }

    /// A living turtle's variable when it is a number, read without making a value; `None`
    /// for a dead turtle, or a variable that isn't a number or the turtle's breed lacks
    /// ([`World::get_turtle`] then says what it is).
    #[inline(always)]
    pub fn turtle_number(&self, who: Who, var: TurtleVar) -> Option<f64> {
        let s = self.turtle_slot(who)?;
        self.turtle_number_in(who, s, var)
    }

    /// [`World::turtle_number`] of the living turtle `who` in slot `s`.
    #[inline(always)]
    pub(crate) fn turtle_number_in(&self, who: Who, s: usize, var: TurtleVar) -> Option<f64> {
        let t = &self.turtles;
        match var {
            TurtleVar::Who => Some(f64::from(who.0)),
            TurtleVar::Color => t.color.number(s),
            TurtleVar::Heading => Some(t.heading[s]),
            TurtleVar::Xcor => Some(t.xcor[s]),
            TurtleVar::Ycor => Some(t.ycor[s]),
            TurtleVar::Size => Some(t.size[s]),
            TurtleVar::PenSize => Some(t.pen_size[s]),
            TurtleVar::Own(v) => t.own[v].number(s),
            TurtleVar::BreedOwn(c) => t.breed_own[self.own_breed_column(s, c)?].number(s),
            _ => None,
        }
    }

    /// A breed's own variable's column for the turtle in slot `s`, when the variable is its
    /// breed's: `None` where [`World::breed_column`] has more to do (the same name in another
    /// breed, or a breed that doesn't own it).
    #[inline(always)]
    pub(super) fn own_breed_column(&self, s: usize, column: usize) -> Option<usize> {
        self.layout
            .own_range(self.turtles.breed[s])
            .contains(&column)
            .then_some(column)
    }

    /// Sets a living turtle's own variable to a number, as [`World::set_patch_number`]:
    /// `false`, changing nothing, for the built-in variables, a breed's own and a turtle that
    /// has died ([`World::set_turtle`] sets those, or says why it can't).
    #[inline(always)]
    pub fn set_turtle_number(&mut self, who: Who, var: TurtleVar, x: f64) -> bool {
        match (var, self.turtle_slot(who)) {
            (TurtleVar::Own(v), Some(s)) => {
                self.turtles.own[v].set_number(s, x);
                true
            }
            (TurtleVar::BreedOwn(c), Some(s)) => match self.own_breed_column(s, c) {
                Some(c) => {
                    self.turtles.breed_own[c].set_number(s, x);
                    true
                }
                None => false,
            },
            _ => false,
        }
    }

    pub fn get_turtle(&self, who: Who, var: TurtleVar) -> Result<Value, WorldError> {
        let s = self.live_turtle(who)?;
        let t = &self.turtles;
        Ok(match var {
            TurtleVar::Who => Value::Number(who.0 as f64),
            TurtleVar::Color => t.color.get(s),
            TurtleVar::Heading => Value::Number(t.heading[s]),
            TurtleVar::Xcor => Value::Number(t.xcor[s]),
            TurtleVar::Ycor => Value::Number(t.ycor[s]),
            TurtleVar::Shape => Value::String(t.shape[s].clone()),
            TurtleVar::Label => t.label[s].clone(),
            TurtleVar::LabelColor => t.label_color[s].clone(),
            TurtleVar::Breed => Value::AgentSet(self.breed_set(t.breed[s])),
            TurtleVar::Hidden => Value::Boolean(t.hidden[s]),
            TurtleVar::Size => Value::Number(t.size[s]),
            TurtleVar::PenSize => Value::Number(t.pen_size[s]),
            TurtleVar::PenMode => Value::string(t.pen_mode[s].as_str()),
            TurtleVar::Own(v) => t.own[v].get(s),
            TurtleVar::BreedOwn(c) => {
                let c = self.breed_column(t.breed[s], c, false)?;
                t.breed_own[c].get(s)
            }
        })
    }

    /// Sets a turtle variable, as `set` does: numbers where NetLogo wants numbers, colors
    /// brought into 0 to 140, headings into 0 to 360, coordinates wrapped (or refused off the
    /// edge of a world that doesn't wrap), shapes in lower case.
    pub fn set_turtle(&mut self, who: Who, var: TurtleVar, value: Value) -> Result<(), WorldError> {
        self.set_turtle_value(who, var, value)
            .map_err(|e| self.named_error(Agent::Turtle(who), e))
    }

    /// NetLogo's message for a value of the wrong type, which names the kind of agent: "can't
    /// set wolf variable SIZE to non-number big" (NetLogo 7.0.4, `tests/primitives.rs` in the
    /// native bridge). Other errors are as they are.
    pub(super) fn named_error(&self, agent: Agent, e: WorldError) -> WorldError {
        let WorldError::WrongType {
            variable,
            expected,
            found,
        } = e
        else {
            return e;
        };
        let kind = match agent {
            Agent::Turtle(w) => self.turtle_breed(w).map_or("turtle".into(), |b| {
                self.layout.breed(b).singular.to_lowercase()
            }),
            Agent::Link(k) => self.layout.breed(k.breed).singular.to_lowercase(),
            Agent::Patch(_) => "patch".into(),
            Agent::Observer => "observer".into(),
        };
        WorldError::Message(format!(
            "can't set {kind} variable {variable} to non-{expected} {}",
            crate::dump::dump(self, &found, false)
        ))
    }

    /// The word for a link's breed in "That bond is dead.": the breed's singular, in lower case.
    pub fn link_word(&self, k: LinkKey) -> String {
        self.layout.breed(k.breed).singular.to_lowercase()
    }

    pub(super) fn set_turtle_value(
        &mut self,
        who: Who,
        var: TurtleVar,
        value: Value,
    ) -> Result<(), WorldError> {
        let s = self.live_turtle(who)?;
        match var {
            TurtleVar::Who => return Err(read_only(TURTLE_BUILTINS, 0)),
            TurtleVar::Color => self.turtles.color.set(s, color("COLOR", value)?),
            TurtleVar::Heading => self.turn_with_ties(who, number("HEADING", &value)?, &[who])?,
            TurtleVar::Xcor => {
                let x = number("XCOR", &value)?;
                let wx = self.topology.wrap_x(x).ok_or(WorldError::BeyondEdge)?;
                let old = self.turtles.xcor[s];
                self.pen_line(s, x, self.turtles.ycor[s]);
                self.place_turtle(s, wx, self.turtles.ycor[s]);
                if self.tied {
                    self.drag_tied(who, x - old, 0.0, &[who]);
                }
            }
            TurtleVar::Ycor => {
                let y = number("YCOR", &value)?;
                let wy = self.topology.wrap_y(y).ok_or(WorldError::BeyondEdge)?;
                let old = self.turtles.ycor[s];
                self.pen_line(s, self.turtles.xcor[s], y);
                self.place_turtle(s, self.turtles.xcor[s], wy);
                if self.tied {
                    self.drag_tied(who, 0.0, y - old, &[who]);
                }
            }
            TurtleVar::Shape => {
                self.turtles.shape[s] = Arc::from(string("SHAPE", &value)?.to_lowercase())
            }
            TurtleVar::Label => self.turtles.label[s] = value,
            TurtleVar::LabelColor => self.turtles.label_color[s] = color("LABEL-COLOR", value)?,
            TurtleVar::Breed => {
                let breed = match value {
                    Value::AgentSet(AgentSet::Turtles) => BreedId::TURTLES,
                    Value::AgentSet(AgentSet::TurtleBreed(b)) => b,
                    Value::AgentSet(_) => {
                        return Err(WorldError::Message(
                            "You can't set BREED to a non-breed agentset.".into(),
                        ));
                    }
                    other => return Err(wrong("BREED", "agentset", &other)),
                };
                self.change_breed(s, breed);
            }
            TurtleVar::Hidden => self.turtles.hidden[s] = boolean("HIDDEN?", &value)?,
            TurtleVar::Size => self.turtles.size[s] = number("SIZE", &value)?,
            TurtleVar::PenSize => self.turtles.pen_size[s] = number("PEN-SIZE", &value)?,
            TurtleVar::PenMode => {
                self.turtles.pen_mode[s] = PenMode::parse(string("PEN-MODE", &value)?);
            }
            TurtleVar::Own(v) => self.turtles.own[v].set(s, value),
            TurtleVar::BreedOwn(c) => {
                let c = self.breed_column(self.turtles.breed[s], c, false)?;
                self.turtles.breed_own[c].set(s, value);
            }
        }
        Ok(())
    }

    /// `set breed` (and `hatch-<breeds>` of another breed): each of the new breed's own
    /// variables takes the value of the old breed's variable of the same name, and the others
    /// start at 0 (as NetLogo 7.0.4 does; Sex Ratio Equilibrium's females hatch
    /// males that keep `adult?`); the turtle takes the new breed's default shape (NetLogo's
    /// dictionary, `set-default-shape`).
    pub(super) fn change_breed(&mut self, slot: usize, breed: BreedId) {
        let old = self.turtles.breed[slot];
        if old == breed {
            return;
        }
        self.turtles.breed[slot] = breed;
        *self.turtles.breed_count(old) -= 1;
        *self.turtles.breed_count(breed) += 1;
        let who = self.turtles.who[slot];
        let list = self.turtles.breed_list(breed);
        if let Err(i) = list.binary_search(&who) {
            list.insert(i, who);
        }
        self.tidy_breed(old);
        let (from, to) = (self.layout.breed(old), self.layout.breed(breed));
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
                        self.turtles.breed_own[from.own_start + j].get(slot)
                    });
                (to.own_start + i, value)
            })
            .collect();
        for (c, value) in carried {
            self.turtles.breed_own[c].set(slot, value);
        }
        self.turtles.shape[slot] = self.default_shape_of(breed);
    }

    /// The column holding a breed variable for an agent of `breed`. Code names a variable
    /// by the column of the first breed that declares it; breeds may declare the same name
    /// (AA4-Combined's settlements and water points both own `sarg`), and an agent of
    /// another breed that declares it too uses its own column.
    pub(super) fn breed_column(&self, breed: BreedId, column: usize, link: bool) -> Result<usize, WorldError> {
        if self.layout.own_range(breed).contains(&column) {
            return Ok(column);
        }
        let owner = self
            .layout
            .breeds
            .iter()
            .find(|b| {
                b.is_link == link && (b.own_start..b.own_start + b.owns.len()).contains(&column)
            })
            .expect("a breed variable column belongs to a breed");
        let variable = &owner.owns[column - owner.own_start];
        let own = self.layout.breed(breed);
        match own.owns.iter().position(|v| v == variable) {
            Some(i) => Ok(own.own_start + i),
            None => Err(WorldError::NotOwned {
                breed: own.name.clone(),
                variable: variable.clone(),
            }),
        }
    }

    /// A breed's agentset: `turtles`, `links`, or the breed's own.
    pub fn breed_set(&self, breed: BreedId) -> AgentSet {
        match (breed, self.layout.breed(breed).is_link) {
            (BreedId::TURTLES, _) => AgentSet::Turtles,
            (BreedId::LINKS, _) => AgentSet::Links,
            (_, false) => AgentSet::TurtleBreed(breed),
            (_, true) => AgentSet::LinkBreed(breed),
        }
    }

    /// `set-default-shape`: the shape new turtles or links of the breed get.
    pub fn set_default_shape(&mut self, breed: BreedId, shape: &str) {
        self.default_shapes[breed.0 as usize] = Some(Arc::from(shape.to_lowercase()));
    }

    /// A breed's shape, or the shape of `turtles` (or `links`) when the breed has none.
    pub(super) fn default_shape_of(&self, breed: BreedId) -> Arc<str> {
        let base = if self.layout.breed(breed).is_link {
            BreedId::LINKS
        } else {
            BreedId::TURTLES
        };
        self.default_shapes[breed.0 as usize]
            .clone()
            .or_else(|| self.default_shapes[base.0 as usize].clone())
            .unwrap_or_else(|| self.default_shape.clone())
    }

}
