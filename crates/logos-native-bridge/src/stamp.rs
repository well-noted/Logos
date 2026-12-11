//! A turtle shape stamped into the drawing layer, as NetLogo 7.0.4 draws it with Java2D,
//! pixel for pixel. What is known comes from probes of NetLogo's own drawing (the stamps of
//! shapes at many sizes, positions and headings, compared with Java2D's coverage rules in
//! `java2d.rs`); nothing was read from NetLogo's or the JDK's source.
//!
//! - **Geometry.** A shape is drawn in a box of 300 by 300 units. The transform is the
//!   turtle's center `(X, Y)` in device pixels (`(x - min-pxcor + 0.5) * patch-size`, no
//!   half-pixel shift), a rotation by the heading with its fraction dropped (`int(heading)`, or the nearest multiple of `max(1, floor(30 / d))` degrees for a cached picture,
//!   only for a shape that rotates), a scale of `size * patch-size / 300` and a move of
//!   `(-150, -150)`.
//! - **Rectangles** that stay axis-aligned are covered by exact area (`ceil(256 A) - 1`), as
//!   a pen line is. Polygons, rotated rectangles and circles go through the general
//!   rasterizer, [`java2d::fill`].
//! - **Circles** are four cubic pieces (kappa 0.5522847498), each cut into `k` equal steps of
//!   the parameter: `k` is the least power of two for which the device radius `r` is at most
//!   `(2 + 2 sqrt 2) k^2 / 16` (4 up to a radius of 4.83 pixels, 8 up to 19.31, 16 up to
//!   77.25; found by bisection, the first threshold between diameters 9.656 and 9.657).
//! - **Small shapes** (`size` 1, 1.5 or 2 exactly), except one that is a single circle or
//!   rectangle (`circle`, `square`, `dot`, `cylinder`), are drawn once into a picture whose
//!   top left corner is `round(X - d / 2)` and `round(Y - d / 2)` (`d = size * patch-size`),
//!   the shape centered in it at `d / 2`, then the picture is laid over the drawing. So
//!   its pixels do not depend on the fraction of the turtle's position.
//! - **Lines** (a `line` part) are strokes one unit of the shape's 300-unit box wide, but never
//!   under a pixel, with square caps: up to a pixel wide they are pen lines
//!   ([`java2d::pen_line`]); wider, [`java2d::square_cap_line`]. Both ends move to
//!   `floor(v + 0.001) + 0.499`. The turn about the center is the one of any shape.
//! - **Unfilled circles** (the `ring` shape) are the outline of the circle that fills the
//!   piece's box less one pixel, stroked at the same width and turned about a point half a pixel
//!   up and to the left of the center ([`java2d::stroke_circle`]; the part of a ring outside the
//!   drawing is not exact there).

use tiny_skia::{Pixmap, PremultipliedColorU8};

use crate::java2d::{self, Mask};
use crate::shapes::{Part, Piece, Shape};

/// The sizes, in patches, whose rotating shapes NetLogo draws through a picture.
fn is_sprite_size(size: f64) -> bool {
    size == 1.0 || size == 1.5 || size == 2.0
}

/// `(2 + 2 sqrt 2)`: the device radius up to which a circle's quarter pieces take 4 steps.
const FOUR_STEPS_UP_TO: f64 = 4.828_427_124_746_19;

/// The steps each quarter of a circle of device radius `r` is cut into.
pub fn circle_steps(r: f64) -> usize {
    let mut k = 1usize;
    while r > FOUR_STEPS_UP_TO * (k * k) as f64 / 16.0 && k < 1 << 20 {
        k *= 2;
    }
    k
}

/// The outline of the circle with center `(cx, cy)` and radius `r` as Java2D walks it: four
/// cubic pieces, each in `k` equal steps of the parameter.
pub fn circle_points(cx: f64, cy: f64, r: f64, k: usize) -> Vec<(f64, f64)> {
    const KAPPA: f64 = 0.552_284_749_830_793_6;
    let mut out = Vec::with_capacity(4 * k);
    for q in 0..4 {
        let (a0, a1) = (
            q as f64 * std::f64::consts::FRAC_PI_2,
            (q + 1) as f64 * std::f64::consts::FRAC_PI_2,
        );
        let p0 = (cx + r * a0.cos(), cy + r * a0.sin());
        let p3 = (cx + r * a1.cos(), cy + r * a1.sin());
        let c1 = (p0.0 - KAPPA * r * a0.sin(), p0.1 + KAPPA * r * a0.cos());
        let c2 = (p3.0 + KAPPA * r * a1.sin(), p3.1 - KAPPA * r * a1.cos());
        for i in 0..k {
            let t = i as f64 / k as f64;
            let u = 1.0 - t;
            let (b0, b1, b2, b3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            out.push((
                b0 * p0.0 + b1 * c1.0 + b2 * c2.0 + b3 * p3.0,
                b0 * p0.1 + b1 * c1.1 + b2 * c2.1 + b3 * p3.1,
            ));
        }
    }
    out
}

/// Whether every part is one this module covers exactly: filled polygons, rectangles and
/// circles.
fn covered(part: &Part) -> bool {
    matches!(
        part.piece,
        Piece::Polygon { filled: true, .. }
            | Piece::Rectangle { filled: true, .. }
            | Piece::Circle { .. }
            | Piece::Line { .. }
    )
}

/// What a stamp is placed by.
#[derive(Debug, Clone, Copy)]
pub struct Placement {
    /// The turtle's center, in device pixels.
    pub at: (f64, f64),
    /// Its size in patches, and the patch size in pixels.
    pub size: f64,
    pub patch_size: f64,
    pub heading: f64,
}

/// Rectangle `[x0, x1) x [y0, y1)` covered by exact area.
fn rect_mask(x0: f64, y0: f64, x1: f64, y1: f64) -> Mask {
    let left = x0.floor() as i64;
    let top = y0.floor() as i64;
    let width = (x1.ceil() as i64 - left).max(0) as usize;
    let height = (y1.ceil() as i64 - top).max(0) as usize;
    let mut alpha = vec![0u8; width * height];
    for j in 0..height {
        let py = (top + j as i64) as f64;
        let h = (y1.min(py + 1.0) - y0.max(py)).max(0.0);
        for i in 0..width {
            let px = (left + i as i64) as f64;
            let w = (x1.min(px + 1.0) - x0.max(px)).max(0.0);
            alpha[j * width + i] = java2d::area_alpha(w * h);
        }
    }
    Mask {
        left,
        top,
        width,
        height,
        alpha,
    }
}

/// Stamps `shape` in `rgba` (the turtle's color) at `p` on the drawing. `fallback` draws a
/// part this module does not cover (one stroke, or a line) the way the drawing always did.
pub fn stamp(
    pixmap: &mut Pixmap,
    shape: &Shape,
    rgba: [u8; 4],
    p: &Placement,
    mut fallback: impl FnMut(&mut Pixmap, &Part, (f64, f64)),
) {
    let d = p.size * p.patch_size;
    if d == 0.0 {
        // A turtle of no size leaves nothing, of whatever shape.
        return;
    }
    let scale = d / 300.0;
    let plain = matches!(
        shape.parts.as_slice(),
        [Part {
            piece: Piece::Circle { .. } | Piece::Rectangle { filled: true, .. },
            ..
        }]
    );
    let sprite = is_sprite_size(p.size) && !plain && shape.parts.iter().all(covered);
    // A picture is kept for every `max(1, floor(30 / d))` degrees (halves round to the even
    // step); drawn directly, the heading's fraction is dropped.
    let heading = if sprite {
        let step = (30.0 / d).floor().max(1.0);
        step * (p.heading / step).round_ties_even()
    } else {
        p.heading.trunc()
    };
    let (sin, cos) = if shape.rotatable {
        heading.to_radians().sin_cos()
    } else {
        (0.0, 1.0)
    };
    let center = if sprite {
        (
            (p.at.0 - d / 2.0 + 0.5).floor() + d / 2.0,
            (p.at.1 - d / 2.0 + 0.5).floor() + d / 2.0,
        )
    } else {
        p.at
    };
    let place = |x: f64, y: f64| {
        let (x, y) = ((x - 150.0) * scale, (y - 150.0) * scale);
        (center.0 + x * cos - y * sin, center.1 + x * sin + y * cos)
    };
    let axis_aligned = !shape.rotatable || heading % 360.0 == 0.0;
    let mut masks: Vec<(Mask, [u8; 4])> = Vec::new();
    for part in &shape.parts {
        let color = if part.marked { rgba } else { part.rgba };
        let mask = match &part.piece {
            Piece::Polygon {
                points,
                filled: true,
            } => {
                let pts: Vec<(f64, f64)> = points
                    .iter()
                    .map(|&(x, y)| place(f64::from(x), f64::from(y)))
                    .collect();
                java2d::fill(&pts)
            }
            Piece::Rectangle {
                x0,
                y0,
                x1,
                y1,
                filled: true,
            } => {
                let (x0, y0, x1, y1) = (
                    f64::from(*x0),
                    f64::from(*y0),
                    f64::from(*x1),
                    f64::from(*y1),
                );
                if axis_aligned {
                    let (a, b) = (place(x0.min(x1), y0.min(y1)), place(x0.max(x1), y0.max(y1)));
                    rect_mask(a.0, a.1, b.0, b.1)
                } else {
                    let pts = [place(x0, y0), place(x1, y0), place(x1, y1), place(x0, y1)];
                    java2d::fill(&pts)
                }
            }
            Piece::Circle {
                x,
                y,
                diameter,
                filled: true,
            } => {
                let r = f64::from(*diameter) / 2.0;
                let (cx, cy) = (f64::from(*x) + r, f64::from(*y) + r);
                let k = circle_steps(r * scale);
                let pts: Vec<(f64, f64)> = circle_points(cx, cy, r, k)
                    .into_iter()
                    .map(|(x, y)| place(x, y))
                    .collect();
                java2d::fill(&pts)
            }
            Piece::Circle {
                x,
                y,
                diameter,
                filled: false,
            } => {
                // The outline of the circle, as Java2D strokes it: the square it fills is the
                // piece's box less one pixel, turned about a point half a pixel up and to the
                // left of the center, the stroke a unit of the shape's own box wide, never
                // under a pixel.
                let width = f64::from((scale as f32).max(1.0));
                let degrees = if shape.rotatable { heading } else { 0.0 };
                java2d::stroke_circle(
                    center.0 + (f64::from(*x) - 150.0) * scale,
                    center.1 + (f64::from(*y) - 150.0) * scale,
                    f64::from(*diameter) * scale - 1.0,
                    degrees,
                    (center.0 - 0.5, center.1 - 0.5),
                    width,
                    Some((i64::from(pixmap.width()), i64::from(pixmap.height()))),
                )
            }
            Piece::Line { x0, y0, x1, y1 } => {
                let a = place(f64::from(*x0), f64::from(*y0));
                let b = place(f64::from(*x1), f64::from(*y1));
                let mut found: Vec<(i64, i64, u8)> = Vec::new();
                // The stroke is one unit of the shape's own 300-unit box wide, but never under
                // a pixel; its width is a float.
                let width = f64::from((scale as f32).max(1.0));
                let rows = 0..i64::from(pixmap.height());
                let cols = 0..i64::from(pixmap.width());
                if width > 1.0 {
                    java2d::square_cap_line(a, b, width, rows, cols, |x, y, alpha| {
                        found.push((x, y, alpha));
                    });
                } else {
                    java2d::pen_line(a, b, rows, |x, y, alpha| found.push((x, y, alpha)));
                }
                mask_of(&found)
            }
            _ => {
                fallback(pixmap, part, center);
                continue;
            }
        };
        if sprite {
            masks.push((mask, color));
        } else {
            blend(pixmap, &mask, color);
        }
    }
    if sprite {
        let n = d.ceil() as i64;
        let (ox, oy) = ((center.0 - d / 2.0) as i64, (center.1 - d / 2.0) as i64);
        lay_sprite(pixmap, &masks, (ox, oy, ox + n, oy + n));
    }
}

/// A mask holding exactly these pixels.
fn mask_of(pixels: &[(i64, i64, u8)]) -> Mask {
    let Some(left) = pixels.iter().map(|p| p.0).min() else {
        return Mask {
            left: 0,
            top: 0,
            width: 0,
            height: 0,
            alpha: Vec::new(),
        };
    };
    let top = pixels.iter().map(|p| p.1).min().unwrap_or(0);
    let right = pixels.iter().map(|p| p.0).max().unwrap_or(left);
    let bottom = pixels.iter().map(|p| p.1).max().unwrap_or(top);
    let (width, height) = ((right - left + 1) as usize, (bottom - top + 1) as usize);
    let mut alpha = vec![0u8; width * height];
    for &(x, y, a) in pixels {
        alpha[(y - top) as usize * width + (x - left) as usize] = a;
    }
    Mask {
        left,
        top,
        width,
        height,
        alpha,
    }
}

/// The part's mask over the pixels of the drawing.
pub fn blend(pixmap: &mut Pixmap, mask: &Mask, rgba: [u8; 4]) {
    let (width, height) = (i64::from(pixmap.width()), i64::from(pixmap.height()));
    let pixels = pixmap.pixels_mut();
    for (x, y, coverage) in mask.pixels() {
        if coverage == 0 || x < 0 || y < 0 || x >= width || y >= height {
            continue;
        }
        let p = &mut pixels[(y * width + x) as usize];
        let [r, g, b, a] = over_straight(*p, rgba, coverage);
        if let Some(c) = PremultipliedColorU8::from_rgba(r, g, b, a) {
            *p = c;
        }
    }
}

/// The drawing pixel `p` after `rgba` is laid over it at `coverage`, with the drawing taken as
/// a non-premultiplied ARGB picture, as Java2D blends into it: the source alpha is its alpha
/// times the coverage, the destination's share is `(255 - source) * destination alpha`, and
/// the sum of the colors is divided by the result alpha.
pub fn over_straight(p: PremultipliedColorU8, rgba: [u8; 4], coverage: u8) -> [u8; 4] {
    let mul = |a: u8, b: u8| ((u32::from(a) * u32::from(b) + 127) / 255) as u8;
    let dst = crate::render::demultiplied(p);
    let sa = mul(coverage, rgba[3]);
    let dst_alpha = mul(255 - sa, dst[3]);
    let res_a = sa + dst_alpha;
    let mut out = [0u8; 4];
    for i in 0..3 {
        let c = u32::from(mul(sa, rgba[i])) + u32::from(mul(dst_alpha, dst[i]));
        let v = if res_a == 0 || res_a == 255 {
            c.min(255) as u8
        } else {
            let a = u32::from(res_a);
            ((c * 255 + a / 2) / a).min(255) as u8
        };
        out[i] = mul(res_a, v);
    }
    out[3] = res_a;
    out
}

/// The parts drawn one over another on a clear picture (kept to the picture's own box,
/// `clip`), which is then laid over the drawing.
fn lay_sprite(pixmap: &mut Pixmap, masks: &[(Mask, [u8; 4])], clip: (i64, i64, i64, i64)) {
    let Some(left) = masks.iter().map(|(m, _)| m.left).min() else {
        return;
    };
    let top = masks.iter().map(|(m, _)| m.top).min().unwrap_or(0);
    let right = masks
        .iter()
        .map(|(m, _)| m.left + m.width as i64)
        .max()
        .unwrap_or(left);
    let bottom = masks
        .iter()
        .map(|(m, _)| m.top + m.height as i64)
        .max()
        .unwrap_or(top);
    let (w, h) = ((right - left) as usize, (bottom - top) as usize);
    // The picture keeps its colors apart from their alpha, as Java's non-premultiplied ARGB.
    let mut layer = vec![[0u8; 4]; w * h];
    let mode: u32 = std::env::var("LOGOS_DIV")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mul = |a: u8, b: u8| ((u32::from(a) * u32::from(b) + 127) / 255) as u8;
    for (mask, rgba) in masks {
        for (x, y, coverage) in mask.pixels() {
            if coverage == 0 {
                continue;
            }
            let at = (y - top) as usize * w + (x - left) as usize;
            let d = layer[at];
            let sa = mul(coverage, rgba[3]);
            let dst_alpha = mul(255 - sa, d[3]);
            let res_a = sa + dst_alpha;
            let mut out = [0u8; 4];
            for i in 0..3 {
                let c = u32::from(mul(sa, rgba[i])) + u32::from(mul(dst_alpha, d[i]));
                out[i] = if res_a == 0 || res_a == 255 {
                    c.min(255) as u8
                } else {
                    let a = u32::from(res_a);
                    (match mode {
                        0 => (c * 255 + a / 2) / a,
                        1 => c * 255 / a,
                        _ => (c * 255).div_ceil(a),
                    })
                    .min(255) as u8
                };
            }
            out[3] = res_a;
            layer[at] = out;
        }
    }
    let (width, height) = (i64::from(pixmap.width()), i64::from(pixmap.height()));
    let pixels = pixmap.pixels_mut();
    for j in 0..h {
        for i in 0..w {
            let src = layer[j * w + i];
            if src[3] == 0 {
                continue;
            }
            let (x, y) = (left + i as i64, top + j as i64);
            if x < clip.0 || y < clip.1 || x >= clip.2 || y >= clip.3 {
                continue;
            }
            if x < 0 || y < 0 || x >= width || y >= height {
                continue;
            }
            let p = &mut pixels[(y * width + x) as usize];
            // Over the drawing as over a non-premultiplied ARGB picture.
            let dst = crate::render::demultiplied(*p);
            let sa = src[3];
            let dst_alpha = mul(255 - sa, dst[3]);
            let res_a = sa + dst_alpha;
            let mut out = [0u8; 4];
            for i in 0..3 {
                let c = u32::from(mul(sa, src[i])) + u32::from(mul(dst_alpha, dst[i]));
                let v = if res_a == 0 || res_a == 255 {
                    c.min(255) as u8
                } else {
                    let a = u32::from(res_a);
                    ((c * 255 + a / 2) / a).min(255) as u8
                };
                out[i] = mul(res_a, v);
            }
            out[3] = res_a;
            if let Some(c) = PremultipliedColorU8::from_rgba(out[0], out[1], out[2], out[3]) {
                *p = c;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circle_steps_follow_the_measured_thresholds() {
        assert_eq!(circle_steps(9.656 / 2.0), 4);
        assert_eq!(circle_steps(9.657 / 2.0), 8);
        assert_eq!(circle_steps(38.62 / 2.0), 8);
        assert_eq!(circle_steps(38.63 / 2.0), 16);
        assert_eq!(circle_steps(0.65), 2);
        assert_eq!(circle_steps(1.3), 4);
    }
}
