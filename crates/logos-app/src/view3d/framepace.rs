//! Paced delivery of view, agent and overlay frames to the page.
//!
//! A run sends view frames at up to 30 a second and agent frames at up to 10, each up to a few
//! megabytes. Tauri keeps a channel message's bytes in the app's own memory until the page
//! fetches them, so a page that falls behind (a busy plot, a hidden window, a long step) would
//! leave every frame queued, and a long run could grow the app to many gigabytes.
//!
//! The pacer lets at most `limit` frames be on their way at once. The page acknowledges each
//! frame once it has taken it (`model_frame_ack`). While `limit` frames are unacknowledged, a new
//! frame waits in its kind's slot (view, agents, overlays), replacing the one waiting there: the
//! page only ever shows the latest of each kind, so nothing it would show is lost. The frames
//! held are bounded by `limit` plus one per kind, whatever the page does.

use std::sync::Mutex;

/// Sends one frame's bytes on to the page.
pub type SendFrame = Box<dyn Fn(Vec<u8>) + std::marker::Send + Sync>;

pub struct FramePacer {
    /// The channel the frames go on; acknowledgements for another channel (a page that has
    /// since attached again) are ignored.
    channel: u32,
    limit: usize,
    send: SendFrame,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    in_flight: usize,
    /// The latest frame of each kind waiting to go, in the order the kinds began waiting.
    waiting: Vec<(u8, Vec<u8>)>,
}

impl FramePacer {
    pub fn new(channel: u32, limit: usize, send: SendFrame) -> FramePacer {
        FramePacer {
            channel,
            limit: limit.max(1),
            send,
            state: Mutex::default(),
        }
    }

    /// A frame from the engine: sent now if fewer than `limit` are on their way, else kept as
    /// its kind's latest.
    pub fn offer(&self, bytes: Vec<u8>) {
        let kind = bytes.first().copied().unwrap_or(0);
        let mut st = self.state.lock().unwrap();
        if st.in_flight < self.limit && st.waiting.is_empty() {
            st.in_flight += 1;
            // Sent under the lock so frames reach the page in the order they were made (the
            // send only queues the message; it never waits on the page).
            (self.send)(bytes);
            return;
        }
        match st.waiting.iter_mut().find(|(k, _)| *k == kind) {
            Some(slot) => slot.1 = bytes,
            None => st.waiting.push((kind, bytes)),
        }
        self.drain(&mut st);
    }

    /// The page has taken a frame sent on `channel`.
    pub fn ack(&self, channel: u32) {
        if channel != self.channel {
            return;
        }
        let mut st = self.state.lock().unwrap();
        st.in_flight = st.in_flight.saturating_sub(1);
        self.drain(&mut st);
    }

    fn drain(&self, st: &mut State) {
        while st.in_flight < self.limit && !st.waiting.is_empty() {
            let (_, bytes) = st.waiting.remove(0);
            st.in_flight += 1;
            (self.send)(bytes);
        }
    }

    /// Frames sent and not yet acknowledged, and frames waiting (tests).
    #[cfg(test)]
    pub(crate) fn counts(&self) -> (usize, usize) {
        let st = self.state.lock().unwrap();
        (st.in_flight, st.waiting.len())
    }

    /// The bytes of the frames waiting (tests).
    #[cfg(test)]
    pub(crate) fn waiting_bytes(&self) -> usize {
        self.state
            .lock()
            .unwrap()
            .waiting
            .iter()
            .map(|(_, b)| b.len())
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    type Sent = Arc<Mutex<Vec<Vec<u8>>>>;

    fn pacer(limit: usize) -> (FramePacer, Sent) {
        let sent: Sent = Arc::default();
        let kept = sent.clone();
        let p = FramePacer::new(7, limit, Box::new(move |b| kept.lock().unwrap().push(b)));
        (p, sent)
    }

    /// A frame of `kind` numbered `n`, `size` bytes long.
    fn frame(kind: u8, n: u32, size: usize) -> Vec<u8> {
        let mut b = vec![0u8; size.max(8)];
        b[0] = kind;
        b[4..8].copy_from_slice(&n.to_le_bytes());
        b
    }

    fn number(b: &[u8]) -> u32 {
        u32::from_le_bytes(b[4..8].try_into().unwrap())
    }

    #[test]
    fn a_page_that_never_answers_holds_a_bounded_number_of_frames() {
        // A long run's worth of 1 MB view frames, agent frames and overlays, none acknowledged.
        let (p, sent) = pacer(3);
        for n in 0..10_000 {
            p.offer(frame(1, n, 1 << 20));
            if n % 3 == 0 {
                p.offer(frame(2, n, 64));
            }
            if n % 7 == 0 {
                p.offer(frame(3, n, 64));
            }
        }
        assert_eq!(sent.lock().unwrap().len(), 3);
        assert_eq!(p.counts(), (3, 3));
        // The memory held: three sent (now the channel's) and one waiting per kind.
    }

    #[test]
    fn the_latest_frame_of_each_kind_goes_once_the_page_catches_up() {
        let (p, sent) = pacer(2);
        for n in 0..100 {
            p.offer(frame(1, n, 16));
            p.offer(frame(2, n, 16));
        }
        let first: Vec<(u8, u32)> = sent
            .lock()
            .unwrap()
            .iter()
            .map(|b| (b[0], number(b)))
            .collect();
        assert_eq!(first, vec![(1, 0), (2, 0)]);
        p.ack(7);
        p.ack(7);
        let all: Vec<(u8, u32)> = sent
            .lock()
            .unwrap()
            .iter()
            .map(|b| (b[0], number(b)))
            .collect();
        // The view began waiting first, so it goes first; both are the last made.
        assert_eq!(all[2..], [(1, 99), (2, 99)]);
        assert_eq!(p.counts(), (2, 0));
    }

    #[test]
    fn a_keeping_up_page_gets_every_frame_in_order() {
        let (p, sent) = pacer(3);
        for n in 0..1000 {
            p.offer(frame(1, n, 16));
            p.ack(7);
        }
        let got: Vec<u32> = sent.lock().unwrap().iter().map(|b| number(b)).collect();
        assert_eq!(got, (0..1000).collect::<Vec<_>>());
        assert_eq!(p.counts(), (0, 0));
    }

    #[test]
    fn acknowledgements_for_another_channel_free_nothing() {
        let (p, sent) = pacer(1);
        p.offer(frame(1, 0, 16));
        p.offer(frame(1, 1, 16));
        p.ack(8);
        p.ack(8);
        assert_eq!(sent.lock().unwrap().len(), 1);
        p.ack(7);
        assert_eq!(sent.lock().unwrap().len(), 2);
        assert_eq!(number(&sent.lock().unwrap()[1]), 1);
    }

    #[test]
    fn extra_acknowledgements_never_let_more_through() {
        let (p, sent) = pacer(2);
        for _ in 0..10 {
            p.ack(7);
        }
        for n in 0..10 {
            p.offer(frame(1, n, 16));
        }
        assert_eq!(sent.lock().unwrap().len(), 2);
    }
}
