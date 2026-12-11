//! What the engine asks of the computer it runs on: the clock, the date, a short sleep, the time
//! for seeds. On a desktop these are the standard library's and `chrono`'s. In a web page
//! (`wasm32`, the `logos-web` crate) the standard library has no clock and no threads, so the
//! page lends its own: `performance.now()` for [`Instant`], and `Date.now()` with the time zone's
//! offset for [`local_now`], imported from the module `env` as `logos_now_ms`,
//! `logos_date_ms` and `logos_tz_minutes`. Nothing here draws from a model's generator, so the
//! two builds give the same numbers for the same seed.

/// A moment, to measure time between two of them: the standard library's on a desktop.
#[cfg(not(target_arch = "wasm32"))]
pub use std::time::Instant;

#[cfg(target_arch = "wasm32")]
pub use web::Instant;

/// The local date and time now, with the time zone's offset.
#[cfg(not(target_arch = "wasm32"))]
pub fn local_now() -> chrono::DateTime<chrono::FixedOffset> {
    chrono::Local::now().fixed_offset()
}

/// The local date and time now, with the time zone's offset, from the page's `Date`.
#[cfg(target_arch = "wasm32")]
pub fn local_now() -> chrono::DateTime<chrono::FixedOffset> {
    let (ms, minutes) = web::date();
    let offset = chrono::FixedOffset::east_opt((minutes * 60.0) as i32)
        .unwrap_or_else(|| chrono::FixedOffset::east_opt(0).expect("UTC"));
    chrono::DateTime::from_timestamp_millis(ms as i64)
        .unwrap_or_default()
        .with_timezone(&offset)
}

/// The time since 1970 in milliseconds and nanoseconds, for seeds and tokens.
#[cfg(not(target_arch = "wasm32"))]
pub fn unix_nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos())
}

/// The time since 1970 in nanoseconds (to the page's millisecond), for seeds and tokens.
#[cfg(target_arch = "wasm32")]
pub fn unix_nanos() -> u128 {
    (web::date().0.max(0.0) as u128) * 1_000_000
}

/// Waits a little, at most `d`. A web page's engine has no thread to put to sleep and runs in a
/// worker of its own, so it watches the clock until the time has passed.
pub fn nap(d: std::time::Duration) {
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::sleep(d);
    #[cfg(target_arch = "wasm32")]
    {
        let end = Instant::now() + d;
        while Instant::now() < end {
            std::hint::spin_loop();
        }
    }
}

/// What a primitive that needs the outside world says in a web page, where it can't run.
pub fn not_in_a_web_page(name: &str) -> String {
    format!(
        "{} is not available in a web page; open the model in Logos or NetLogo to use it.",
        name.to_uppercase()
    )
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::time::Duration;

    #[link(wasm_import_module = "env")]
    unsafe extern "C" {
        /// `performance.now()`: milliseconds, never going back.
        fn logos_now_ms() -> f64;
        /// `Date.now()`: milliseconds since 1970.
        fn logos_date_ms() -> f64;
        /// The local time zone's offset east of UTC, in minutes (`-getTimezoneOffset()`).
        fn logos_tz_minutes() -> f64;
    }

    pub(super) fn date() -> (f64, f64) {
        // SAFETY: the page's imports take nothing and return a number.
        unsafe { (logos_date_ms(), logos_tz_minutes()) }
    }

    /// A moment on the page's clock, in milliseconds.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct Instant(f64);

    impl Eq for Instant {}

    impl PartialOrd for Instant {
        fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(other))
        }
    }

    impl Ord for Instant {
        fn cmp(&self, other: &Self) -> std::cmp::Ordering {
            self.0.total_cmp(&other.0)
        }
    }

    impl std::hash::Hash for Instant {
        fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
            self.0.to_bits().hash(state);
        }
    }

    impl Instant {
        pub fn now() -> Instant {
            // SAFETY: the page's import takes nothing and returns a number.
            Instant(unsafe { logos_now_ms() })
        }

        pub fn duration_since(&self, earlier: Instant) -> Duration {
            self.saturating_duration_since(earlier)
        }

        pub fn saturating_duration_since(&self, earlier: Instant) -> Duration {
            Duration::from_secs_f64(((self.0 - earlier.0) / 1000.0).max(0.0))
        }

        pub fn checked_duration_since(&self, earlier: Instant) -> Option<Duration> {
            (self.0 >= earlier.0).then(|| self.saturating_duration_since(earlier))
        }

        pub fn elapsed(&self) -> Duration {
            Instant::now().saturating_duration_since(*self)
        }

        pub fn checked_add(&self, d: Duration) -> Option<Instant> {
            Some(*self + d)
        }

        pub fn checked_sub(&self, d: Duration) -> Option<Instant> {
            Some(*self - d)
        }
    }

    impl std::ops::Add<Duration> for Instant {
        type Output = Instant;
        fn add(self, d: Duration) -> Instant {
            Instant(self.0 + d.as_secs_f64() * 1000.0)
        }
    }

    impl std::ops::AddAssign<Duration> for Instant {
        fn add_assign(&mut self, d: Duration) {
            *self = *self + d;
        }
    }

    impl std::ops::Sub<Duration> for Instant {
        type Output = Instant;
        fn sub(self, d: Duration) -> Instant {
            Instant(self.0 - d.as_secs_f64() * 1000.0)
        }
    }

    impl std::ops::Sub<Instant> for Instant {
        type Output = Duration;
        fn sub(self, earlier: Instant) -> Duration {
            self.saturating_duration_since(earlier)
        }
    }
}
