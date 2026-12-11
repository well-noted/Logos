//! Watch the flow's pause (`workspace.flowPause`, PROTOCOL.md section 5.2): after the model
//! prints a line that starts with the client's marker, the workspace's thread waits the time
//! the client set, so the client can follow the model's steps one at a time. The model's code
//! has no pause of its own.
//!
//! A new setting ends a pause in progress. [`FlowPause::hold`] ends it too and lets no pause
//! start until [`FlowPause::release`]: a stopped run then finishes its iteration at once.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct State {
    pause: Duration,
    mark: String,
    /// Counts the changes that end a pause in progress.
    ends: u64,
    held: bool,
}

/// One workspace's pause, shared by the server (which sets it at once, even while the
/// workspace's thread is the one pausing) and the model's output sink.
#[derive(Default)]
pub struct FlowPause {
    state: Mutex<State>,
    changed: Condvar,
}

impl FlowPause {
    pub fn set(&self, seconds: f64, mark: &str) {
        let mut s = self.state.lock().unwrap();
        s.pause = Duration::try_from_secs_f64(seconds.max(0.0)).unwrap_or(Duration::ZERO);
        s.mark = mark.to_owned();
        s.ends += 1;
        self.changed.notify_all();
    }

    pub fn hold(&self) {
        let mut s = self.state.lock().unwrap();
        s.held = true;
        s.ends += 1;
        self.changed.notify_all();
    }

    pub fn release(&self) {
        self.state.lock().unwrap().held = false;
    }

    /// Called with each text the model prints, on the thread that printed it.
    pub fn after(&self, text: &str) {
        let mut s = self.state.lock().unwrap();
        if s.held || s.pause.is_zero() || s.mark.is_empty() || !text.starts_with(&s.mark) {
            return;
        }
        let seen = s.ends;
        let deadline = Instant::now() + s.pause;
        while s.ends == seen {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            s = self.changed.wait_timeout(s, left).unwrap().0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn only_marker_lines_wait_and_a_hold_ends_the_wait() {
        let p = Arc::new(FlowPause::default());
        p.set(0.2, "@m ");
        let t = Instant::now();
        p.after("@m x\n");
        assert!(t.elapsed() >= Duration::from_millis(190));
        let t = Instant::now();
        p.after("other\n");
        p.after("@mx\n");
        assert!(t.elapsed() < Duration::from_millis(100));
        p.set(30.0, "@m ");
        let waiting = {
            let p = Arc::clone(&p);
            std::thread::spawn(move || {
                let t = Instant::now();
                p.after("@m x\n");
                p.after("@m y\n");
                t.elapsed()
            })
        };
        std::thread::sleep(Duration::from_millis(100));
        p.hold();
        assert!(waiting.join().unwrap() < Duration::from_secs(5));
        p.release();
        p.set(0.0, "@m ");
        let t = Instant::now();
        p.after("@m x\n");
        assert!(t.elapsed() < Duration::from_millis(100));
    }
}
