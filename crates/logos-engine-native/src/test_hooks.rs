//! A change to the engine that only tests make: with the `test-hooks` feature,
//! which only the workspace's tests turn on (as a dev-dependency), a test changes one
//! primitive on purpose to show that comparing the engines finds it. No program is built with
//! the feature, so no user can turn it on.
//!
//! The change: `random-float n` reports nine tenths of its value, so `random-float 100 < 57`
//! holds for 63% of draws (Fire's forest grows denser). A test turns it on with
//! [`skew_random_float`], or a test's child process (the `logos` program its tests run) with
//! the environment variable `LOGOS_TEST_SKEW_RANDOM_FLOAT`.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

static SKEWED: AtomicBool = AtomicBool::new(false);

/// Turns the change to `random-float` on or off for every model in this process.
pub fn skew_random_float(on: bool) {
    SKEWED.store(on, Ordering::SeqCst);
}

fn from_environment() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LOGOS_TEST_SKEW_RANDOM_FLOAT").is_some())
}

/// `random-float`'s value, changed when the hook is on.
pub(crate) fn random_float(x: f64) -> f64 {
    if SKEWED.load(Ordering::Relaxed) || from_environment() {
        x * 0.9
    } else {
        x
    }
}
