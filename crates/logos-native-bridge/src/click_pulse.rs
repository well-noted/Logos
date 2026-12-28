//! A mark where each click in the view was, drawn into a recording's frames: a ring that
//! grows from the click point and fades out (docs/mouse-input.md).
//!
//! The ring is drawn only into the recorded frames. It reads the presses the host gave the
//! view's mouse ([`MouseInput::presses_since`]) and nothing of the model, so a recording with
//! rings runs the same numbers as one without.

use std::sync::Arc;

use logos_engine_native::MouseInput;
use tiny_skia::{Color, IntSize, Paint, PathBuilder, Pixmap, Stroke, Transform};

use crate::overlay_draw::Bounds;

/// How long a ring lasts, in seconds of the recording.
const LIFE: f64 = 0.8;

/// A ring lasts at least this many frames, so a slow recording still shows it.
const MIN_FRAMES: u32 = 3;

/// Rings for the clicks since the recording started.
pub struct ClickPulses {
    mouse: Arc<MouseInput>,
    /// Presses already turned into rings.
    seen: u64,
    /// Each ring's click point, in world coordinates, and how many frames it has been drawn in.
    live: Vec<(f64, f64, u32)>,
}

impl ClickPulses {
    /// Rings for presses from now on; the ones before are not drawn.
    pub fn new(mouse: Arc<MouseInput>) -> ClickPulses {
        let (_, seen) = mouse.presses_since(u64::MAX);
        ClickPulses {
            mouse,
            seen,
            live: Vec::new(),
        }
    }

    /// Draws the rings into a frame of the view `bounds` covers, then ages them a frame; `dt`
    /// is the seconds one frame lasts in the recording. A press since the last frame starts a
    /// ring.
    pub fn paint(
        &mut self,
        rgba: Vec<u8>,
        width: u32,
        height: u32,
        bounds: Bounds,
        dt: f64,
    ) -> Vec<u8> {
        let (points, seen) = self.mouse.presses_since(self.seen);
        self.seen = seen;
        self.live.extend(points.into_iter().map(|(x, y)| (x, y, 0)));
        if self.live.is_empty() || rgba.len() != width as usize * height as usize * 4 {
            return rgba;
        }
        let Some(mut pixmap) =
            IntSize::from_wh(width, height).and_then(|s| Pixmap::from_vec(rgba, s))
        else {
            return Vec::new();
        };
        let life = ((LIFE / dt).round() as u32).max(MIN_FRAMES);
        let (bw, bh) = (
            f64::from(bounds.max_pxcor - bounds.min_pxcor + 1),
            f64::from(bounds.max_pycor - bounds.min_pycor + 1),
        );
        let (sx, sy) = (f64::from(width) / bw, f64::from(height) / bh);
        let reach = (f64::from(width.min(height)) * 0.08).max(10.0);
        for &(x, y, age) in &self.live {
            let t = f64::from(age) / f64::from(life);
            // Fast at first, slowing as it fades.
            let grown = 1.0 - (1.0 - t) * (1.0 - t);
            let radius = reach * (0.15 + 0.85 * grown);
            let alpha = 1.0 - t;
            let cx = (x - (f64::from(bounds.min_pxcor) - 0.5)) * sx;
            let cy = (f64::from(bounds.max_pycor) + 0.5 - y) * sy;
            let Some(path) = PathBuilder::from_circle(cx as f32, cy as f32, radius as f32) else {
                continue;
            };
            let line = (reach * 0.1).max(1.5);
            // A dark edge under a light ring, so it shows on light and dark patches alike.
            for (gray, width, strength) in [(0u8, line + 2.0, 0.55), (255u8, line, 1.0)] {
                let mut paint = Paint::default();
                paint.set_color(Color::from_rgba8(
                    gray,
                    gray,
                    gray,
                    (alpha * strength * 255.0).round() as u8,
                ));
                paint.anti_alias = true;
                let stroke = Stroke {
                    width: width as f32,
                    ..Stroke::default()
                };
                pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
        for p in &mut self.live {
            p.2 += 1;
        }
        self.live.retain(|p| p.2 < life);
        pixmap.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUNDS: Bounds = Bounds {
        min_pxcor: -5,
        max_pxcor: 5,
        min_pycor: -5,
        max_pycor: 5,
    };

    fn black(side: u32) -> Vec<u8> {
        [0, 0, 0, 255].repeat((side * side) as usize)
    }

    /// The brightest red in the square of `half` pixels around (`cx`, `cy`).
    fn light_near(rgba: &[u8], side: u32, cx: u32, cy: u32, half: u32) -> u8 {
        let mut most = 0;
        for y in cy.saturating_sub(half)..(cy + half).min(side) {
            for x in cx.saturating_sub(half)..(cx + half).min(side) {
                most = most.max(rgba[((y * side + x) * 4) as usize]);
            }
        }
        most
    }

    #[test]
    fn a_click_rings_out_where_it_was_and_fades() {
        let mouse = MouseInput::new();
        mouse.set(true, true, 3.0, 3.0); // before the recording: not drawn
        mouse.set(false, true, 3.0, 3.0);
        let mut pulses = ClickPulses::new(mouse.clone());
        let side = 110;
        let dt = 0.1;
        assert_eq!(
            pulses.paint(black(side), side, side, BOUNDS, dt),
            black(side)
        );
        // Patch (-3, 2) is centered at pixel (25, 35) in a 110-pixel view of 11 patches.
        mouse.set(true, true, -3.0, 2.0);
        mouse.set(false, true, -3.0, 2.0);
        let mut near = Vec::new();
        let mut far = Vec::new();
        for _ in 0..10 {
            let frame = pulses.paint(black(side), side, side, BOUNDS, dt);
            near.push(light_near(&frame, side, 25, 35, 20));
            far.push(light_near(&frame, side, 85, 85, 20));
        }
        assert!(
            near[0] > 0,
            "the ring shows in the first frame after the click"
        );
        assert!(far.iter().all(|&f| f == 0), "nothing away from the click");
        let shown = &near[..8];
        assert!(shown.windows(2).all(|w| w[1] <= w[0]), "it fades: {near:?}");
        assert!(shown[7] < shown[0] / 2, "it fades: {near:?}");
        assert_eq!(near[8], 0, "gone after its life");
        assert_eq!(near[9], 0);
    }

    #[test]
    fn a_slow_recording_still_shows_a_ring_for_a_few_frames() {
        let mouse = MouseInput::new();
        let mut pulses = ClickPulses::new(mouse.clone());
        mouse.set(true, true, 0.0, 0.0);
        let side = 110;
        let shown = (0..5)
            .map(|_| pulses.paint(black(side), side, side, BOUNDS, 1.0))
            .filter(|f| light_near(f, side, 55, 55, 30) > 0)
            .count();
        assert_eq!(shown, 3);
    }
}
