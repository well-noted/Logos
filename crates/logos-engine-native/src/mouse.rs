//! The mouse primitives' input: `mouse-down?`, `mouse-inside?`, `mouse-xcor` and `mouse-ycor`.
//!
//! A host with a view gives the model a [`MouseInput`] ([`crate::Model::set_mouse`]) and writes
//! the pointer into it from its own thread while the code runs, so a loop such as
//! `while [ mouse-down? ] [ ]` sees the button come up. Without one (the command line,
//! experiments, comparisons with headless NetLogo) the primitives report what NetLogo's
//! workspace without a view reports: false, false, 0 and 0.
//!
//! NetLogo's rules (its dictionary): `mouse-down?` is true while the button is down and the
//! pointer is inside the view, and always false outside it; `mouse-xcor` and `mouse-ycor` are
//! turtle coordinates, not rounded, and outside the view they keep the value from the last time
//! the pointer was inside. [`MouseInput::set`] keeps those rules, so a host only says where the
//! pointer is and whether the button is held.
//!
//! **Replaying clicks exactly.** The model counts the reads of the four primitives. Each time a
//! read sees a state that differs from the one the previous read saw, the change goes in a
//! journal as `(read number, state)` ([`MouseFeed::journal`]). Everything a model does before a
//! read is fixed by its inputs, so a run given the same journal ([`crate::Model::replay_mouse`])
//! makes the same reads in the same order and sees the same values at each: however long a
//! busy-wait spun or however quickly the user clicked, neither the clock nor the ticks matter.
//! A change no read saw changed nothing, and is not kept.

use std::sync::{Arc, Mutex};

/// What the four primitives report at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MouseState {
    /// Whether the button is held with the pointer inside the view: `mouse-down?`.
    pub down: bool,
    /// Whether the pointer is inside the view: `mouse-inside?`.
    pub inside: bool,
    /// `mouse-xcor` and `mouse-ycor`: where the pointer is, or was the last time it was inside.
    pub x: f64,
    pub y: f64,
}

impl MouseState {
    /// The same state, compared bit for bit (so `-0.0` and `0.0` differ, as in a replay they must).
    fn same(&self, other: &MouseState) -> bool {
        self.down == other.down
            && self.inside == other.inside
            && self.x.to_bits() == other.x.to_bits()
            && self.y.to_bits() == other.y.to_bits()
    }
}

/// The live mouse, which the host writes from its own thread and the model reads.
#[derive(Debug, Default)]
pub struct MouseInput {
    state: Mutex<MouseState>,
    presses: Mutex<Presses>,
}

/// The places where the button went down, numbered from the first, for drawing a mark
/// where each click was (a video recording does this). Only the latest few are kept.
#[derive(Debug, Default)]
struct Presses {
    count: u64,
    recent: std::collections::VecDeque<(f64, f64)>,
}

/// How many presses [`MouseInput::presses_since`] can still hand back.
const KEPT_PRESSES: usize = 64;

impl MouseInput {
    pub fn new() -> Arc<MouseInput> {
        Arc::new(MouseInput::default())
    }

    /// The pointer as the view sees it: whether the button is held, whether the pointer is in
    /// the view, and where, in world coordinates. Outside the view the coordinates are ignored
    /// and the last ones inside are kept, and the button reads as up.
    pub fn set(&self, held: bool, inside: bool, x: f64, y: f64) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let was_down = s.down;
        s.inside = inside;
        s.down = held && inside;
        if inside && x.is_finite() && y.is_finite() {
            s.x = x;
            s.y = y;
        }
        if s.down && !was_down {
            let mut p = self.presses.lock().unwrap_or_else(|e| e.into_inner());
            p.count += 1;
            p.recent.push_back((s.x, s.y));
            if p.recent.len() > KEPT_PRESSES {
                p.recent.pop_front();
            }
        }
    }

    /// The presses after the first `seen` ones, as world points, and how many there have been
    /// in all (pass that back next time). Presses too old to be kept are skipped.
    pub fn presses_since(&self, seen: u64) -> (Vec<(f64, f64)>, u64) {
        let p = self.presses.lock().unwrap_or_else(|e| e.into_inner());
        let new = (p.count.saturating_sub(seen) as usize).min(p.recent.len());
        let points = p
            .recent
            .iter()
            .skip(p.recent.len() - new)
            .copied()
            .collect();
        (points, p.count)
    }

    /// The pointer has left the view, or the view is gone: not inside, not down, the
    /// coordinates kept.
    pub fn leave(&self) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.inside = false;
        s.down = false;
    }

    pub fn get(&self) -> MouseState {
        *self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// One journal entry: from read `read` on (counted from 0), the primitives report `state`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MouseEntry {
    pub read: u64,
    pub state: MouseState,
}

/// Where the model's mouse reads come from, and the journal of what they saw.
#[derive(Debug, Default)]
pub struct MouseFeed {
    live: Option<Arc<MouseInput>>,
    /// A journal being replayed, and the next entry of it to apply.
    replay: Option<(Vec<MouseEntry>, usize)>,
    /// What the previous read saw.
    seen: MouseState,
    /// Reads since the journal started.
    pub(crate) reads: u64,
    /// Whether every read is counted and gives what a model with no view sees, and the one
    /// before did: there is nothing else to a read. Set by a read ([`MouseFeed::read`]), unset
    /// by whatever may change it.
    pub(crate) still: bool,
    journal: Vec<MouseEntry>,
    /// Whether reads are the run's own (the default): counted, journaled and, in a replay, taken
    /// from the journal. A host's look at the world (a monitor, a reporter run at a `display`)
    /// reads without counting ([`MouseFeed::set_counting`]), because it runs at times a replay
    /// doesn't repeat.
    uncounted: bool,
    /// The replay's entries the reads applied since the host last took them
    /// ([`MouseFeed::take_applied`]), so it can draw where the replayed clicks were.
    applied: Vec<MouseEntry>,
}

impl MouseFeed {
    pub(crate) fn set_live(&mut self, live: Option<Arc<MouseInput>>) {
        self.live = live;
        self.still = false;
    }

    /// Starts a new journal: the read count goes back to 0 and the state to what a model with
    /// no view sees, so a replay of this journal starts where the run did.
    pub(crate) fn restart(&mut self) {
        self.reads = 0;
        self.seen = MouseState::default();
        self.journal.clear();
        self.applied.clear();
        self.replay = None;
        self.still = false;
    }

    /// Starts replaying `entries` (a journal [`MouseFeed::journal`] gave): reads come from it,
    /// not from the live mouse, until [`MouseFeed::restart`] or the end of the replay.
    pub(crate) fn replay(&mut self, mut entries: Vec<MouseEntry>) {
        self.restart();
        entries.sort_by_key(|e| e.read);
        self.replay = Some((entries, 0));
        self.still = false;
    }

    /// Ends a replay: reads come from the live mouse again (or report a model with no view's
    /// values), and the journal goes on from where the replay ended.
    pub(crate) fn end_replay(&mut self) {
        self.replay = None;
        self.still = false;
    }

    pub(crate) fn replaying(&self) -> bool {
        self.replay.is_some()
    }

    /// The changes the reads saw since the journal started.
    pub(crate) fn journal(&self) -> &[MouseEntry] {
        &self.journal
    }

    /// How many reads were made since the journal started.
    pub(crate) fn reads(&self) -> u64 {
        self.reads
    }

    /// One read of a mouse primitive: what it reports. During a replay, also the entry the read
    /// applied, if it applied one (for the host's drawing of clicks).
    #[inline]
    pub(crate) fn read(&mut self) -> (MouseState, Option<MouseEntry>) {
        if self.still {
            self.reads += 1;
            return (MouseState::default(), None);
        }
        self.read_now()
    }

    fn read_now(&mut self) -> (MouseState, Option<MouseEntry>) {
        if self.uncounted {
            // What the run's own reads see now: the replay's state, or the live mouse.
            let now = match (&self.replay, &self.live) {
                (Some(_), _) | (None, None) => self.seen,
                (None, Some(m)) => m.get(),
            };
            return (now, None);
        }
        let read = self.reads;
        self.reads += 1;
        let mut applied = None;
        let now = match &mut self.replay {
            Some((entries, next)) => {
                let mut state = self.seen;
                while let Some(e) = entries.get(*next) {
                    if e.read > read {
                        break;
                    }
                    state = e.state;
                    applied = Some(*e);
                    *next += 1;
                }
                state
            }
            None => self
                .live
                .as_ref()
                .map_or(MouseState::default(), |m| m.get()),
        };
        if !now.same(&self.seen) {
            self.journal.push(MouseEntry { read, state: now });
            self.seen = now;
        }
        self.still = self.live.is_none() && self.replay.is_none();
        if let Some(e) = applied {
            self.applied.push(e);
        }
        (now, applied)
    }

    /// Sets whether reads are counted ([`MouseFeed::uncounted`]); gives the setting it had.
    pub(crate) fn set_counting(&mut self, on: bool) -> bool {
        self.still = false;
        !std::mem::replace(&mut self.uncounted, !on)
    }

    /// The replay's entries applied since this was last called.
    pub(crate) fn take_applied(&mut self) -> Vec<MouseEntry> {
        std::mem::take(&mut self.applied)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outside_the_view_the_button_is_up_and_the_place_is_kept() {
        let m = MouseInput::default();
        m.set(true, true, 1.25, -3.5);
        assert_eq!(
            m.get(),
            MouseState {
                down: true,
                inside: true,
                x: 1.25,
                y: -3.5
            }
        );
        m.set(true, false, 40.0, 40.0);
        assert_eq!(
            m.get(),
            MouseState {
                down: false,
                inside: false,
                x: 1.25,
                y: -3.5
            }
        );
        m.set(true, true, 2.0, 2.0);
        assert!(m.get().down);
        m.leave();
        assert_eq!(
            m.get(),
            MouseState {
                down: false,
                inside: false,
                x: 2.0,
                y: 2.0
            }
        );
    }

    #[test]
    fn each_press_inside_the_view_is_kept_for_drawing() {
        let m = MouseInput::default();
        m.set(true, true, 1.0, 2.0);
        m.set(true, true, 1.5, 2.5); // a drag, not a new press
        m.set(false, true, 1.5, 2.5);
        m.set(true, false, 9.0, 9.0); // held outside the view: no press
        m.set(true, true, -3.0, 4.0); // back in while held: down again
        let (points, seen) = m.presses_since(0);
        assert_eq!(points, vec![(1.0, 2.0), (-3.0, 4.0)]);
        assert_eq!(seen, 2);
        assert_eq!(m.presses_since(seen), (vec![], 2));
        m.set(false, true, -3.0, 4.0);
        for i in 0..100 {
            m.set(true, true, i as f64, 0.0);
            m.set(false, true, i as f64, 0.0);
        }
        let (points, seen) = m.presses_since(2);
        assert_eq!(points.len(), KEPT_PRESSES);
        assert_eq!(points.last(), Some(&(99.0, 0.0)));
        assert_eq!(seen, 102);
    }

    #[test]
    fn a_journal_replays_the_same_values_at_the_same_reads() {
        let live = MouseInput::new();
        let mut feed = MouseFeed::default();
        feed.set_live(Some(live.clone()));
        let mut seen = Vec::new();
        for i in 0..20 {
            if i == 3 {
                live.set(true, true, 0.5, 0.25);
            }
            if i == 4 {
                // A change no read sees is not kept.
                live.set(false, true, 9.0, 9.0);
                live.set(true, true, 0.5, 0.25);
            }
            if i == 11 {
                live.set(false, true, 0.5, 0.25);
            }
            seen.push(feed.read().0);
        }
        let journal = feed.journal().to_vec();
        assert_eq!(journal.len(), 2);
        assert_eq!(journal[0].read, 3);
        assert_eq!(journal[1].read, 11);
        let mut again = MouseFeed::default();
        again.set_live(Some(MouseInput::new()));
        again.replay(journal.clone());
        let replayed: Vec<MouseState> = (0..20).map(|_| again.read().0).collect();
        assert_eq!(seen, replayed);
        assert_eq!(again.journal(), journal.as_slice());
    }
}
