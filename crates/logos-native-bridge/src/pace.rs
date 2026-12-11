//! How fast a run goes at a position of NetLogo's speed slider (PROTOCOL.md, `workspace.run`,
//! `speed`): -50 is the slowest, 0 the middle, 50 the fastest. Below the middle, a pause after
//! each iteration, from 1 ms just below 0 to 9 s at -50; from the middle up, iterations are
//! spaced so the view is drawn at about the model's frame rate, with more ticks between frames
//! toward the fast end, where the run is unpaced.
//!
//! The numbers are the Java bridge's (`bridge/src/main/java/org/logos/bridge/Speed.java`),
//! which match NetLogo 7.0.4's GUI update policy; this file restates
//! them so both bridges pace a run alike.

use std::time::Duration;

/// The pause after each iteration below the middle of the slider.
pub fn slowdown(speed: f64) -> Duration {
    if speed >= 0.0 {
        return Duration::ZERO;
    }
    let millis = 9000f64.powf(1.0 / 50.0).powf(-speed).floor();
    Duration::from_millis(millis as u64)
}

/// The shortest time between two view frames.
fn frame_gap(speed: f64, frame_rate: f64) -> f64 {
    let per_second = if speed >= 0.0 {
        frame_rate + speed - 1.0 + 1.3f64.powf(speed)
    } else {
        frame_rate * 0.9f64.powf(-speed)
    };
    1.0 / per_second.max(1e-9)
}

/// How many ticks pass between two view frames.
fn ticks_per_frame(speed: f64) -> f64 {
    if speed <= 0.0 {
        0.01f64.powf(1.0 / 50.0).powf(-speed)
    } else if speed <= 25.0 {
        1.0
    } else if speed <= 40.0 {
        speed - 24.0
    } else {
        (speed - 24.0 + 1_000_000f64.powf(1.0 / 10.0).powf(speed - 40.0)).floor()
    }
}

/// The shortest time one iteration may take, for a model that advances one tick an
/// iteration: the frame pacing spread over the ticks between frames. Zero toward the fast end.
pub fn iteration_gap(speed: f64, frame_rate: f64) -> Duration {
    let ticks = ticks_per_frame(speed).max(1.0);
    Duration::from_secs_f64(frame_gap(speed, frame_rate) / ticks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slider_slows_and_speeds() {
        assert_eq!(slowdown(0.0), Duration::ZERO);
        assert_eq!(slowdown(-1.0), Duration::from_millis(1));
        let slowest = slowdown(-50.0).as_millis();
        assert!((8999..=9000).contains(&slowest), "{slowest}");
        // The frame rate in the middle; nearly nothing at the fast end.
        let middle = iteration_gap(0.0, 30.0).as_secs_f64();
        assert!((middle - 1.0 / 30.0).abs() < 1e-9, "{middle}");
        assert!(iteration_gap(50.0, 30.0) < Duration::from_micros(10));
    }
}
