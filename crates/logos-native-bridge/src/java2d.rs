//! The drawing layer's rasterizer, as NetLogo 7.0.4 draws with Java2D, bit for bit.
//!
//! Everything here was measured as a black box: a small Java program draws through Java2D's
//! public API on NetLogo's bundled JRE 17.0.2, and its pixels are compared with these rules.
//! The rules come from black-box observation of the JRE's output alone. The module knows nothing about worlds or
//! turtles: it takes device coordinates (pixel `k` spans `[k, k + 1)`) and gives alpha masks,
//! and `render.rs` places them in the drawing.
//!
//! - **Pen lines of width 1 or less** (what NetLogo draws with `BasicStroke(1, CAP_SQUARE)`
//!   under the default stroke control):
//!   - Each end moves to `floor(v + 0.001) + 0.499`, per coordinate, in double. Bisection
//!     puts the threshold between 0.001 and 0.00101 below a whole pixel, and `floor(v +
//!     0.001)` gives Java's pixel at all 7,985 values tried around it (`k - 0.001` and its
//!     neighbors for k up to 1,600). The 0.499 is the only offset that makes every stencil
//!     exact (-1/1024 or -0.00098 instead of -0.001 leave some wrong).
//!   - The line is the rectangle reaching half a pixel to each side and past each end (a
//!     zero-length line is the square around its point), and a pixel's alpha comes from the
//!     exact area `A` of the rectangle inside it: `ceil(256 A) - 1`, or 0. This is not the
//!     coverage Java gives a general path (see [`fill`]).
//!   - So a line's pixels depend only on its whole-pixel run `(dx, dy)` between the snapped
//!     ends, not on where it is or which way it goes: checked at offsets up to 3,000 pixels,
//!     both ways, for every run up to 40 pixels.
//!   - Where Java's area falls just short of a whole step of 1/256 and the double here doesn't
//!     (44 pixels in the 8,321 runs up to 64), [`LINE_EXCEPTIONS`] holds Java's value,
//!     measured; with it every run up to 64 is exact. Past 64 (no pen step is that long below
//!     a patch size of 64), about one run in 450 has one pixel one level off.
//! - **Blending** onto the drawing (premultiplied ARGB, as NetLogo's drawing keeps it): the
//!   color is premultiplied by its alpha, scaled by the coverage, then laid over the pixel,
//!   each product rounded as `(a b + 127) / 255` (20,000 random cases, all exact).
//! - **General polygons** ([`fill`]): a pixel holds 8 rows of 256 subpixel columns. Row k of
//!   pixel row Y samples `y = Y + (k + 0.5) / 8`. An edge from `(x0, y0)` to `(x1, y1)`
//!   counts on a row when `min(y0, y1) <= y < max(y0, y1)`, crossing it at
//!   `x0 + (y - y0) * (x1 - x0) / (y1 - y0)` in double. Spans between crossings, by the
//!   nonzero winding rule, cover the subpixel columns `[ceil(256 xl - 0.5), ceil(256 xr -
//!   0.5))`. A pixel with `c` covered subpixels (0 to 2048) has alpha `(255 c + 512) >> 11`
//!   (1,500 random polygons, 0 wrong pixels of 96,000).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// An alpha mask over a rectangle of pixels: `alpha[(y - top) * width + (x - left)]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mask {
    pub left: i64,
    pub top: i64,
    pub width: usize,
    pub height: usize,
    pub alpha: Vec<u8>,
}

impl Mask {
    fn empty() -> Mask {
        Mask {
            left: 0,
            top: 0,
            width: 0,
            height: 0,
            alpha: Vec::new(),
        }
    }

    /// The alpha at pixel `(x, y)`, 0 outside the mask.
    pub fn at(&self, x: i64, y: i64) -> u8 {
        let (dx, dy) = (x - self.left, y - self.top);
        if dx < 0 || dy < 0 || dx as usize >= self.width || dy as usize >= self.height {
            return 0;
        }
        self.alpha[dy as usize * self.width + dx as usize]
    }

    /// Each pixel with nonzero alpha, as `(x, y, alpha)`.
    pub fn pixels(&self) -> impl Iterator<Item = (i64, i64, u8)> + '_ {
        self.alpha
            .iter()
            .enumerate()
            .filter(|(_, a)| **a > 0)
            .map(|(i, &a)| {
                (
                    self.left + (i % self.width) as i64,
                    self.top + (i / self.width) as i64,
                    a,
                )
            })
    }

    /// The pixel bounds of `points`, with a pixel to spare on each side, and an empty mask
    /// over them (None for no points, or a point that isn't finite).
    fn around(points: &[(f64, f64)], clip: Option<(i64, i64)>) -> Option<Mask> {
        if points.is_empty() || points.iter().any(|(x, y)| !x.is_finite() || !y.is_finite()) {
            return None;
        }
        let (mut x_lo, mut x_hi, mut y_lo, mut y_hi) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for &(x, y) in points {
            x_lo = x_lo.min(x);
            x_hi = x_hi.max(x);
            y_lo = y_lo.min(y);
            y_hi = y_hi.max(y);
        }
        let mut left = x_lo.floor() as i64 - 1;
        let mut top = y_lo.floor() as i64 - 1;
        let mut right = x_hi.ceil() as i64 + 1;
        let mut bottom = y_hi.ceil() as i64 + 1;
        if let Some((w, h)) = clip {
            // Only the drawing's own pixels (and one around them) are made.
            left = left.max(-1);
            top = top.max(-1);
            right = right.min(w + 1);
            bottom = bottom.min(h + 1);
            if right <= left || bottom <= top {
                return None;
            }
        }
        let width = (right - left + 1) as usize;
        let height = (bottom - top + 1) as usize;
        Some(Mask {
            left,
            top,
            width,
            height,
            alpha: vec![0; width * height],
        })
    }
}

/// Subpixel rows and columns in a pixel, for [`fill`].
const ROWS: i64 = 8;
const COLUMNS: i64 = 256;

/// Java2D's antialiased coverage of the polygon `points` (closed, nonzero winding), as alpha.
pub fn fill(points: &[(f64, f64)]) -> Mask {
    fill_polygons(&[points])
}

/// [`fill`] for several closed polygons taken as one path: where they overlap, the nonzero
/// winding rule decides.
pub fn fill_polygons(polygons: &[&[(f64, f64)]]) -> Mask {
    fill_polygons_in(polygons, None)
}

/// [`fill_polygons`] making only the pixels of a drawing `clip = (width, height)` wide and
/// high, and one around them.
pub fn fill_polygons_in(polygons: &[&[(f64, f64)]], clip: Option<(i64, i64)>) -> Mask {
    let all: Vec<(f64, f64)> = polygons.iter().flat_map(|p| p.iter().copied()).collect();
    let polygons: Vec<&[(f64, f64)]> = polygons.iter().copied().filter(|p| p.len() >= 3).collect();
    let Some(mut mask) = Mask::around(&all, clip).filter(|_| !polygons.is_empty()) else {
        return Mask::empty();
    };
    let (left, top, width, height) = (mask.left, mask.top, mask.width, mask.height);
    let mut count = vec![0u32; width * height];
    let mut crossings: Vec<(f64, i32)> = Vec::new();
    for py in 0..height as i64 {
        for k in 0..ROWS {
            let ys = (top + py) as f64 + (k as f64 + 0.5) / ROWS as f64;
            crossings.clear();
            for points in &polygons {
                let n = points.len();
                for i in 0..n {
                    let (x0, y0) = points[i];
                    let (x1, y1) = points[(i + 1) % n];
                    if y0 == y1 {
                        continue;
                    }
                    let (lo, hi) = if y0 < y1 { (y0, y1) } else { (y1, y0) };
                    if !(lo <= ys && ys < hi) {
                        continue;
                    }
                    let x = x0 + (ys - y0) * (x1 - x0) / (y1 - y0);
                    crossings.push((x, if y1 > y0 { 1 } else { -1 }));
                }
            }
            if crossings.is_empty() {
                continue;
            }
            crossings.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let row = &mut count[py as usize * width..(py as usize + 1) * width];
            let (mut wind, mut start) = (0, 0.0);
            for &(x, d) in &crossings {
                let before = wind;
                wind += d;
                if before == 0 && wind != 0 {
                    start = x;
                } else if before != 0 && wind == 0 {
                    let a = (start * COLUMNS as f64 - 0.5).ceil() as i64 - left * COLUMNS;
                    let b = (x * COLUMNS as f64 - 0.5).ceil() as i64 - left * COLUMNS;
                    cover(row, a.max(0), b.min(width as i64 * COLUMNS));
                }
            }
        }
    }
    for (a, c) in mask.alpha.iter_mut().zip(&count) {
        *a = ((c * 255 + 512) >> 11) as u8;
    }
    mask
}

/// Adds the subpixel columns `[a, b)` of one subpixel row to the row's pixel counts.
fn cover(row: &mut [u32], a: i64, b: i64) {
    if a >= b {
        return;
    }
    let (pa, pb) = (a / COLUMNS, (b - 1) / COLUMNS);
    if pa == pb {
        row[pa as usize] += (b - a) as u32;
        return;
    }
    row[pa as usize] += (COLUMNS - a % COLUMNS) as u32;
    for p in pa + 1..pb {
        row[p as usize] += COLUMNS as u32;
    }
    row[pb as usize] += (b - pb * COLUMNS) as u32;
}

/// The rectangle Java2D strokes for a segment with square caps of half width `hw`: it reaches
/// `hw` to each side and past each end. A zero-length segment is the square around its point.
pub fn square_cap_outline(a: (f64, f64), b: (f64, f64), hw: f64) -> [(f64, f64); 4] {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy);
    let (ux, uy) = if len > 0.0 {
        (dx / len, dy / len)
    } else {
        (1.0, 0.0)
    };
    let s = (a.0 - ux * hw, a.1 - uy * hw);
    let e = (b.0 + ux * hw, b.1 + uy * hw);
    let n = (-uy * hw, ux * hw);
    [
        (s.0 + n.0, s.1 + n.1),
        (e.0 + n.0, e.1 + n.1),
        (e.0 - n.0, e.1 - n.1),
        (s.0 - n.0, s.1 - n.1),
    ]
}

/// The area of the convex polygon `poly` inside the pixel `[x, x + 1) x [y, y + 1)`.
fn area_in_pixel(poly: &[(f64, f64)], x: f64, y: f64) -> f64 {
    let mut p: Vec<(f64, f64)> = poly.to_vec();
    let mut q: Vec<(f64, f64)> = Vec::with_capacity(8);
    // Each side of the pixel in turn: keep what is inside, add the crossings.
    let sides: [(usize, f64, bool); 4] = [
        (0, x, true),
        (0, x + 1.0, false),
        (1, y, true),
        (1, y + 1.0, false),
    ];
    for (axis, at, keep_above) in sides {
        q.clear();
        let coord = |pt: (f64, f64)| if axis == 0 { pt.0 } else { pt.1 };
        let inside = |pt: (f64, f64)| {
            if keep_above {
                coord(pt) >= at
            } else {
                coord(pt) <= at
            }
        };
        for i in 0..p.len() {
            let a = p[(i + p.len() - 1) % p.len()];
            let b = p[i];
            let (ia, ib) = (inside(a), inside(b));
            let cross = || {
                let t = (at - coord(a)) / (coord(b) - coord(a));
                if axis == 0 {
                    (at, a.1 + t * (b.1 - a.1))
                } else {
                    (a.0 + t * (b.0 - a.0), at)
                }
            };
            if ib {
                if !ia {
                    q.push(cross());
                }
                q.push(b);
            } else if ia {
                q.push(cross());
            }
        }
        std::mem::swap(&mut p, &mut q);
        if p.is_empty() {
            return 0.0;
        }
    }
    let n = p.len();
    let twice: f64 = (0..n)
        .map(|i| {
            let (a, b) = (p[(i + n - 1) % n], p[i]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum();
    twice.abs() / 2.0
}

/// How far below a step of 1/256 Java's area may come out where the exact area is on it.
const AREA_SLACK: f64 = 1e-6;

/// The alpha Java2D gives a pixel a rectangle covers by the exact area `area`.
pub(crate) fn area_alpha(area: f64) -> u8 {
    ((area * 256.0 - AREA_SLACK).ceil() as i64 - 1).clamp(0, 255) as u8
}

/// Java's pixels where its area falls just short of a step of 1/256 and this module's
/// double doesn't, for the runs `(dx, dy)` with `dx > 0`, or `dx == 0` and `dy > 0`, up
/// to [`EXCEPTIONS_UP_TO`]: `(dx, dy, x, y, alpha)`, with `(x, y)` from the line's first
/// pixel. Measured against Java2D.
const LINE_EXCEPTIONS: &[(i16, i16, i16, i16, u8)] = &[
    (1, -37, 1, -22, 151),   // rule gives 152
    (3, -29, 0, -2, 203),    // rule gives 204
    (6, -58, 3, -31, 203),   // rule gives 204
    (6, -58, 0, -2, 203),    // rule gives 204
    (7, -24, 3, -10, 235),   // rule gives 236
    (7, 45, 1, 7, 234),      // rule gives 235
    (11, -58, 9, -50, 134),  // rule gives 135
    (14, -48, 10, -34, 235), // rule gives 236
    (14, -48, 3, -10, 235),  // rule gives 236
    (15, 49, 3, 11, 167),    // rule gives 168
    (17, 6, 3, 0, 7),        // rule gives 8
    (19, -34, 14, -25, 235), // rule gives 236
    (24, -7, 14, -4, 235),   // rule gives 236
    (29, -3, 27, -3, 203),   // rule gives 204
    (29, 48, 27, 46, 74),    // rule gives 75
    (34, -19, 9, -5, 235),   // rule gives 236
    (34, 12, 3, 0, 7),       // rule gives 8
    (37, -51, 19, -26, 227), // rule gives 228
    (37, -1, 15, 0, 151),    // rule gives 152
    (41, 61, 30, 44, 172),   // rule gives 173
    (43, 46, 30, 32, 231),   // rule gives 232
    (45, 7, 7, 1, 234),      // rule gives 235
    (46, 43, 32, 30, 231),   // rule gives 232
    (46, 55, 37, 45, 131),   // rule gives 132
    (48, -14, 38, -11, 235), // rule gives 236
    (48, -14, 14, -4, 235),  // rule gives 236
    (48, 29, 46, 27, 74),    // rule gives 75
    (49, 15, 11, 3, 167),    // rule gives 168
    (49, 61, 18, 21, 26),    // rule gives 27
    (49, 62, 2, 3, 191),     // rule gives 192
    (51, -37, 25, -18, 227), // rule gives 228
    (51, 18, 3, 0, 7),       // rule gives 8
    (53, -59, 4, -4, 188),   // rule gives 189
    (55, 46, 45, 37, 131),   // rule gives 132
    (55, 61, 52, 57, 144),   // rule gives 145
    (58, -11, 8, -2, 134),   // rule gives 135
    (58, -6, 56, -6, 203),   // rule gives 204
    (58, -6, 27, -3, 203),   // rule gives 204
    (58, 3, 10, 0, 123),     // rule gives 124
    (59, -53, 55, -49, 188), // rule gives 189
    (61, 41, 44, 30, 172),   // rule gives 173
    (61, 49, 21, 18, 26),    // rule gives 27
    (61, 55, 57, 52, 144),   // rule gives 145
    (62, 49, 3, 2, 191),     // rule gives 192
];
/// How far [`LINE_EXCEPTIONS`] was measured: every run with `|dx|` and `|dy|` up to this.
pub const EXCEPTIONS_UP_TO: i64 = 64;

/// The pixels a width-1 line along the whole-pixel run `(dx, dy)` (`dx > 0`, or `dx == 0` and
/// `dy >= 0`) from pixel `(0, 0)` covers, as `(x, y, alpha)` with alpha above 0, on the rows
/// `rows` only (relative to the first pixel). Each row is walked only where the rectangle is.
fn line_pixels(dx: i64, dy: i64, rows: std::ops::Range<i64>) -> Vec<(i64, i64, u8)> {
    let start = (0.499, 0.499);
    let end = (start.0 + dx as f64, start.1 + dy as f64);
    let mut out = rect_pixels(
        &square_cap_outline(start, end, 0.5),
        rows,
        i64::MIN..i64::MAX,
    );
    for &(edx, edy, x, y, a) in LINE_EXCEPTIONS {
        if (i64::from(edx), i64::from(edy)) == (dx, dy)
            && let Some(p) = out
                .iter_mut()
                .find(|p| (p.0, p.1) == (i64::from(x), i64::from(y)))
        {
            p.2 = a;
        }
    }
    out
}

/// The pixels a convex quadrilateral covers by exact area (`ceil(256 A) - 1`), as `(x, y,
/// alpha)` with alpha above 0, on the rows `rows` and columns `cols` only. Each row is walked only where the
/// quadrilateral is.
fn rect_pixels(
    poly: &[(f64, f64); 4],
    rows: std::ops::Range<i64>,
    cols: std::ops::Range<i64>,
) -> Vec<(i64, i64, u8)> {
    let y_lo = poly.iter().map(|p| p.1).fold(f64::MAX, f64::min).floor() as i64;
    let y_hi = poly.iter().map(|p| p.1).fold(f64::MIN, f64::max).ceil() as i64;
    let mut out = Vec::new();
    for y in y_lo.max(rows.start)..y_hi.min(rows.end) {
        // Where the rectangle is between y and y + 1: its corners there and its edges' crossings.
        let (top, bottom) = (y as f64, y as f64 + 1.0);
        let (mut x_lo, mut x_hi) = (f64::MAX, f64::MIN);
        for i in 0..4 {
            let (a, b) = (poly[i], poly[(i + 1) % 4]);
            if (top..=bottom).contains(&a.1) {
                x_lo = x_lo.min(a.0);
                x_hi = x_hi.max(a.0);
            }
            for edge_y in [top, bottom] {
                if (a.1 - edge_y) * (b.1 - edge_y) < 0.0 {
                    let x = a.0 + (edge_y - a.1) * (b.0 - a.0) / (b.1 - a.1);
                    x_lo = x_lo.min(x);
                    x_hi = x_hi.max(x);
                }
            }
        }
        if x_lo > x_hi {
            continue;
        }
        for x in (x_lo.floor() as i64 - 1).max(cols.start)..=(x_hi.ceil() as i64).min(cols.end - 1)
        {
            let alpha = area_alpha(area_in_pixel(poly, x as f64, y as f64));
            if alpha > 0 {
                out.push((x, y, alpha));
            }
        }
    }
    out
}

/// Stencils by run.
type Stencils = Mutex<HashMap<(i64, i64), Arc<Vec<(i64, i64, u8)>>>>;

/// The pixels of a run up to [`EXCEPTIONS_UP_TO`], made once: lines repeat the same runs (a
/// turtle's steps), and there are at most 8,321 of them.
fn cached_stencil(dx: i64, dy: i64) -> Arc<Vec<(i64, i64, u8)>> {
    static CACHE: OnceLock<Stencils> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(m) = cache.lock().ok().and_then(|c| c.get(&(dx, dy)).cloned()) {
        return m;
    }
    let m = Arc::new(line_pixels(dx, dy, i64::MIN..i64::MAX));
    if let Ok(mut c) = cache.lock() {
        c.insert((dx, dy), m.clone());
    }
    m
}

/// The whole pixel Java2D's default stroke control moves a line's end into, per coordinate
/// (the end then sits at that pixel plus 0.499).
pub fn normalized_pixel(v: f64) -> i64 {
    (v + 0.001).floor() as i64
}

/// Ends farther out than this are left undrawn (no drawing is that big).
const FAR: f64 = 1e12;

/// A pen line of width 1 or less from `a` to `b` (device coordinates as NetLogo passes them
/// to Java2D), as Java2D covers its pixels: `f(x, y, alpha)` for each pixel it touches with
/// `y` in `rows` (the drawing's rows; pixels outside them aren't made).
pub fn pen_line(
    a: (f64, f64),
    b: (f64, f64),
    rows: std::ops::Range<i64>,
    mut f: impl FnMut(i64, i64, u8),
) {
    if ![a.0, a.1, b.0, b.1]
        .iter()
        .all(|v| v.is_finite() && v.abs() < FAR)
    {
        return;
    }
    let (mut x0, mut y0) = (normalized_pixel(a.0), normalized_pixel(a.1));
    let (mut x1, mut y1) = (normalized_pixel(b.0), normalized_pixel(b.1));
    // The same pixels either way: start from the end that makes the run point right (or down).
    if x1 < x0 || (x1 == x0 && y1 < y0) {
        std::mem::swap(&mut x0, &mut x1);
        std::mem::swap(&mut y0, &mut y1);
    }
    let (dx, dy) = (x1 - x0, y1 - y0);
    if dx.abs() <= EXCEPTIONS_UP_TO && dy.abs() <= EXCEPTIONS_UP_TO {
        for &(x, y, alpha) in cached_stencil(dx, dy).iter() {
            if rows.contains(&(y0 + y)) {
                f(x0 + x, y0 + y, alpha);
            }
        }
    } else {
        let local = rows.start.saturating_sub(y0)..rows.end.saturating_sub(y0);
        for (x, y, alpha) in line_pixels(dx, dy, local) {
            f(x0 + x, y0 + y, alpha);
        }
    }
}

/// A line of width `width` (more than 1) with square caps, as Java2D strokes it under the
/// default stroke control: each end moves to `floor(v + 0.001) + 0.499` per coordinate, as for
/// a pen line, and the rectangle reaching `width / 2` to each side and past each end is
/// covered by exact area. `f(x, y, alpha)` is called for each pixel it touches with `y` in
/// `rows` and `x` in `cols`. NetLogo draws the line parts of turtle shapes this way, at the width of the shape's
/// scale (size times patch size over 300), at least 1. Measured against NetLogo's own stamps of
/// the `line` shape at scales 1.2 to 2 and headings of every kind.
pub fn square_cap_line(
    a: (f64, f64),
    b: (f64, f64),
    width: f64,
    rows: std::ops::Range<i64>,
    cols: std::ops::Range<i64>,
    mut f: impl FnMut(i64, i64, u8),
) {
    if !width.is_finite() {
        return;
    }
    if ![a.0, a.1, b.0, b.1]
        .iter()
        .all(|v| v.is_finite() && v.abs() < FAR)
    {
        return;
    }
    let snap = |v: f64| normalized_pixel(v) as f64 + 0.499;
    let (s, e) = ((snap(a.0), snap(a.1)), (snap(b.0), snap(b.1)));
    for (x, y, alpha) in rect_pixels(&square_cap_outline(s, e, width / 2.0), rows, cols) {
        f(x, y, alpha);
    }
}

/// A cubic Bezier piece: start, two control points, end.
pub type Cubic = [(f64, f64); 4];

/// How Java2D's default stroke control moves a closed path of cubics before it is stroked:
/// each end goes to `floor(v + 0.001) + 0.5` per coordinate, a first control point moves with
/// its start and a second one with its end, so the tangents stay what they were. `path[i]`
/// ends where `path[i + 1]` starts, and the last ends where the first starts. (Checked on 40
/// random circles, stroked at widths from 1 to 2.5 and turned by whole degrees: 0 pixels differ
/// from the default stroke control's own drawing.)
pub fn normalize_cubics(path: &mut [Cubic]) {
    let adjust = |v: f64| (v + 0.001).floor() + 0.5 - v;
    for c in path.iter_mut() {
        let (d0, d3) = (
            (adjust(c[0].0), adjust(c[0].1)),
            (adjust(c[3].0), adjust(c[3].1)),
        );
        c[0] = (c[0].0 + d0.0, c[0].1 + d0.1);
        c[1] = (c[1].0 + d0.0, c[1].1 + d0.1);
        c[2] = (c[2].0 + d3.0, c[2].1 + d3.1);
        c[3] = (c[3].0 + d3.0, c[3].1 + d3.1);
    }
}

/// The cubic that runs `h` to the right of `c` (to its left for a negative `h`), as Java2D's
/// stroker makes it: the ends move along the normals at the ends, the control points stay on
/// the tangent lines, and their distances are those that bring the middle of the new cubic to
/// where the old one's middle goes (`h` along its normal). For a circle's quarter this is a
/// circle's quarter of radius `r + h` (checked to 7 digits).
fn offset_cubic(c: &Cubic, h: f64) -> Cubic {
    let sub = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0, a.1 - b.1);
    let unit = |v: (f64, f64)| {
        let l = v.0.hypot(v.1);
        (v.0 / l, v.1 / l)
    };
    let normal = |t: (f64, f64)| (t.1, -t.0);
    let t0 = unit(sub(c[1], c[0]));
    let t3 = unit(sub(c[3], c[2]));
    let (n0, n3) = (normal(t0), normal(t3));
    let q0 = (c[0].0 + h * n0.0, c[0].1 + h * n0.1);
    let q3 = (c[3].0 + h * n3.0, c[3].1 + h * n3.1);
    // The middle, and the direction of the curve there.
    let mid = (
        (c[0].0 + 3.0 * c[1].0 + 3.0 * c[2].0 + c[3].0) / 8.0,
        (c[0].1 + 3.0 * c[1].1 + 3.0 * c[2].1 + c[3].1) / 8.0,
    );
    let dir = unit((
        (c[3].0 + c[2].0 - c[1].0 - c[0].0),
        (c[3].1 + c[2].1 - c[1].1 - c[0].1),
    ));
    let nm = normal(dir);
    let target = (mid.0 + h * nm.0, mid.1 + h * nm.1);
    // target = (q0 + q3) / 2 + 3/8 (l t0 - r t3), solved for l and r.
    let rhs = (
        (target.0 - (q0.0 + q3.0) / 2.0) * 8.0 / 3.0,
        (target.1 - (q0.1 + q3.1) / 2.0) * 8.0 / 3.0,
    );
    let det = -t0.0 * t3.1 + t0.1 * t3.0;
    let (l, r) = if det.abs() > 1e-12 {
        (
            (-rhs.0 * t3.1 + rhs.1 * t3.0) / det,
            (t0.0 * rhs.1 - t0.1 * rhs.0) / det,
        )
    } else {
        let a = (c[1].0 - c[0].0).hypot(c[1].1 - c[0].1);
        let b = (c[3].0 - c[2].0).hypot(c[3].1 - c[2].1);
        (a, b)
    };
    [
        q0,
        (q0.0 + l * t0.0, q0.1 + l * t0.1),
        (q3.0 - r * t3.0, q3.1 - r * t3.1),
        q3,
    ]
}

/// Where the renderer cuts a cubic into lines: it steps along the curve by forward differences
/// and looks at the second difference `|ddx| + |ddy|` of the step it is on. Over `DEC` (1
/// pixel) it halves the step; at or under `INC` and with an even number of steps left, it
/// doubles it. It starts at one step for the whole curve. For a circle's quarter, whose second
/// difference does not change along it, this is `k` equal steps, `k` the least power of two
/// with `6 dd <= k^2` (see [`crate::stamp::circle_steps`]); along a curve that is not a circle's
/// it makes steps of different sizes. Pushes the start of each step. (Measured against
/// Java2D on 600 random rings: 596 exact; a ring that leaves the drawing is the exception, see
/// [`stroke_circle`].)
fn flatten_cubic(c: &Cubic, out: &mut Vec<(f64, f64)>) {
    const DEC: f64 = 1.0;
    const INC: f64 = 0.2;
    // x(t) = a t^3 + b t^2 + c t + d, per axis.
    let coef = |p: [f64; 4]| {
        (
            -p[0] + 3.0 * p[1] - 3.0 * p[2] + p[3],
            3.0 * p[0] - 6.0 * p[1] + 3.0 * p[2],
            -3.0 * p[0] + 3.0 * p[1],
            p[0],
        )
    };
    let (ax, bx, cx, dx0) = coef([c[0].0, c[1].0, c[2].0, c[3].0]);
    let (ay, by, cy, dy0) = coef([c[0].1, c[1].1, c[2].1, c[3].1]);
    let at = |t: f64| {
        (
            ((ax * t + bx) * t + cx) * t + dx0,
            ((ay * t + by) * t + cy) * t + dy0,
        )
    };
    let second = |t: f64, h: f64| {
        let (p0, p1, p2) = (at(t), at(t + h), at(t + 2.0 * h));
        (p2.0 - 2.0 * p1.0 + p0.0).abs() + (p2.1 - 2.0 * p1.1 + p0.1).abs()
    };
    let mut count: u64 = 1;
    let mut h = 1.0f64;
    let mut t = 0.0f64;
    while count > 0 {
        while second(t, h) > DEC && count < 1 << 10 {
            h /= 2.0;
            count *= 2;
        }
        while count.is_multiple_of(2) && second(t, h) <= INC {
            h *= 2.0;
            count /= 2;
        }
        out.push(at(t));
        t += h;
        count -= 1;
    }
}

/// The coverage of a closed path of cubics, smooth where they meet, stroked at `width` with
/// the default caps and joins: the region between the path's offsets to the two sides, each
/// offset cubic cut into steps by [`flatten_cubic`] and filled by [`fill_polygons`].
pub fn stroke_closed_cubics(path: &[Cubic], width: f64, clip: Option<(i64, i64)>) -> Mask {
    let hw = width / 2.0;
    let mut left: Vec<(f64, f64)> = Vec::new();
    let mut right: Vec<(f64, f64)> = Vec::new();
    // A cubic whose four points are one point (a circle too small for the normalization to
    // tell its sides apart) has no direction, and is not stroked.
    let path: Vec<Cubic> = path
        .iter()
        .copied()
        .filter(|c| c.iter().any(|p| *p != c[0]))
        .collect();
    for c in &path {
        flatten_cubic(&offset_cubic(c, hw), &mut left);
    }
    for c in path.iter().rev() {
        let q = offset_cubic(c, -hw);
        flatten_cubic(&[q[3], q[2], q[1], q[0]], &mut right);
    }
    fill_polygons_in(&[&left, &right], clip)
}

/// The coverage of the outline of the circle that fills the square with corner `(left, top)`
/// and side `size` (Java's `Ellipse2D`: four cubics from the right, going down), turned by
/// `degrees` about `pivot` and stroked at `width` under the default stroke control. The
/// turn is Java's `rotate(theta, x, y)`: a quarter turn is exact, not nearly.
///
/// Exact (against Java2D's own drawing, 600 random circles, 596 of them to the pixel) for a
/// circle inside the drawing. Where the circle leaves the drawing, Java cuts the curves that
/// cross its sides and steps along the pieces; that is not reproduced, and a stamp that
/// does so is off by up to about 22 levels of alpha at the pixels near the side.
pub fn stroke_circle(
    left: f64,
    top: f64,
    size: f64,
    degrees: f64,
    pivot: (f64, f64),
    width: f64,
    clip: Option<(i64, i64)>,
) -> Mask {
    const HALF_KAPPA: f64 = 0.276_142_374_915_396_7;
    // Java's ellipse has no path for a negative side; nothing is drawn, and nothing is for a
    // circle or turn that is not a number or is out of any drawing's reach.
    let finite = [left, top, size, degrees, pivot.0, pivot.1, width]
        .iter()
        .all(|v| v.is_finite() && v.abs() < 1e12);
    if !finite || size < 0.0 {
        return Mask::empty();
    }
    let pt = |a: f64, b: f64| (left + size * a, top + size * b);
    let (hi, lo) = (0.5 + HALF_KAPPA, 0.5 - HALF_KAPPA);
    let mut path: Vec<Cubic> = vec![
        [pt(1.0, 0.5), pt(1.0, hi), pt(hi, 1.0), pt(0.5, 1.0)],
        [pt(0.5, 1.0), pt(lo, 1.0), pt(0.0, hi), pt(0.0, 0.5)],
        [pt(0.0, 0.5), pt(0.0, lo), pt(lo, 0.0), pt(0.5, 0.0)],
        [pt(0.5, 0.0), pt(hi, 0.0), pt(1.0, lo), pt(1.0, 0.5)],
    ];
    if degrees != 0.0 {
        let theta = degrees * (std::f64::consts::PI / 180.0);
        let (mut sin, mut cos) = theta.sin_cos();
        if sin == 1.0 || sin == -1.0 {
            cos = 0.0;
        } else if cos == -1.0 || cos == 1.0 {
            sin = 0.0;
        }
        let m02 = -pivot.0 * cos + -pivot.1 * -sin + pivot.0;
        let m12 = -pivot.0 * sin + -pivot.1 * cos + pivot.1;
        for c in path.iter_mut() {
            for p in c.iter_mut() {
                *p = (p.0 * cos + p.1 * -sin + m02, p.0 * sin + p.1 * cos + m12);
            }
        }
    }
    normalize_cubics(&mut path);
    stroke_closed_cubics(&path, width, clip)
}

/// The outline Java2D strokes for a pen line wider than 1 with round caps (NetLogo draws it
/// twice for each direction the world wraps in): each end moves to `floor(v) + 0.5` per coordinate, the sides are the
/// segment's offsets by half the width, and each cap is two quarter-circle cubics cut into
/// the steps [`crate::stamp::circle_steps`] gives for the radius. Measured against NetLogo's
/// own drawing of lines of width 1.5, 3, 4, 5 and 6 (exact; widths from about 1.9 to 2.5,
/// width 2 among them, differ in the cap's tip).
pub fn round_cap_outline(a: (f64, f64), b: (f64, f64), width: f64) -> Vec<(f64, f64)> {
    let snap = |v: f64| v.floor() + 0.5;
    let (a, b) = ((snap(a.0), snap(a.1)), (snap(b.0), snap(b.1)));
    let r = width / 2.0;
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let n = dx.hypot(dy);
    let (ux, uy) = if n == 0.0 {
        (1.0, 0.0)
    } else {
        (dx / n, dy / n)
    };
    let (nx, ny) = (-uy, ux);
    let angle = uy.atan2(ux);
    let k = crate::stamp::circle_steps(r);
    // Half a circle around `c`, from the angle `from` turning back, as the cubics' points
    // without its two ends.
    let cap = |c: (f64, f64), from: f64| {
        const KAPPA: f64 = 0.552_284_749_830_793_6;
        let mut out = Vec::new();
        for q in 0..2 {
            let t0 = from - q as f64 * std::f64::consts::FRAC_PI_2;
            let t1 = t0 - std::f64::consts::FRAC_PI_2;
            let p0 = (c.0 + r * t0.cos(), c.1 + r * t0.sin());
            let p3 = (c.0 + r * t1.cos(), c.1 + r * t1.sin());
            let c1 = (p0.0 + KAPPA * r * t0.sin(), p0.1 - KAPPA * r * t0.cos());
            let c2 = (p3.0 - KAPPA * r * t1.sin(), p3.1 + KAPPA * r * t1.cos());
            for i in 0..k {
                if q == 0 && i == 0 {
                    continue;
                }
                let t = i as f64 / k as f64;
                let u = 1.0 - t;
                let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                out.push((
                    w0 * p0.0 + w1 * c1.0 + w2 * c2.0 + w3 * p3.0,
                    w0 * p0.1 + w1 * c1.1 + w2 * c2.1 + w3 * p3.1,
                ));
            }
        }
        out
    };
    let mut outline = vec![(a.0 + r * nx, a.1 + r * ny), (b.0 + r * nx, b.1 + r * ny)];
    outline.extend(cap(b, angle + std::f64::consts::FRAC_PI_2));
    outline.push((b.0 - r * nx, b.1 - r * ny));
    outline.push((a.0 - r * nx, a.1 - r * ny));
    outline.extend(cap(a, angle - std::f64::consts::FRAC_PI_2));
    outline
}

/// The coverage of a polyline stroked with butt caps and bevel joins (`BasicStroke(width,
/// CAP_BUTT, JOIN_BEVEL)` on a path of straight segments), as the union of one rectangle per
/// segment and one triangle per bevel, filled by [`fill_polygons`]. `closed` joins the last
/// point to the first.
pub fn stroke_bevel(points: &[(f64, f64)], closed: bool, width: f64) -> Mask {
    stroke_bevel_rings(&[points.to_vec()], closed, width)
}

/// [`stroke_bevel`] for several rings drawn as one path: where they overlap they count once.
pub fn stroke_bevel_rings(rings: &[Vec<(f64, f64)>], closed: bool, width: f64) -> Mask {
    let mut pieces: Vec<Vec<(f64, f64)>> = Vec::new();
    for ring in rings {
        if closed {
            stroke_pieces(ring, closed, width, &mut pieces);
        } else if let Some(outline) = stroke_outline(ring, width) {
            pieces.push(outline);
        }
    }
    let refs: Vec<&[(f64, f64)]> = pieces.iter().map(|p| p.as_slice()).collect();
    fill_polygons(&refs)
}

/// The outline an open polyline's stroke is: down the left side (a bevel across an outer
/// join, a detour through the vertex across an inner one), the end cap, back up the right
/// side, the start cap.
fn stroke_outline(points: &[(f64, f64)], width: f64) -> Option<Vec<(f64, f64)>> {
    let h = width / 2.0;
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for &p in points {
        if pts.last() != Some(&p) {
            pts.push(p);
        }
    }
    if pts.len() < 2 {
        return None;
    }
    let m = pts.len() - 1;
    let dirs: Vec<(f64, f64)> = (0..m)
        .map(|i| {
            let (dx, dy) = (pts[i + 1].0 - pts[i].0, pts[i + 1].1 - pts[i].1);
            let l = dx.hypot(dy);
            (dx / l, dy / l)
        })
        .collect();
    let side = |v: (f64, f64), i: usize, s: f64| (v.0 - s * dirs[i].1 * h, v.1 + s * dirs[i].0 * h);
    let mut out = vec![side(pts[0], 0, 1.0)];
    for i in 1..m {
        let cross = dirs[i - 1].0 * dirs[i].1 - dirs[i - 1].1 * dirs[i].0;
        out.push(side(pts[i], i - 1, 1.0));
        if cross >= 0.0 {
            out.push(pts[i]);
        }
        out.push(side(pts[i], i, 1.0));
    }
    out.push(side(pts[m], m - 1, 1.0));
    out.push(side(pts[m], m - 1, -1.0));
    for i in (1..m).rev() {
        let cross = dirs[i - 1].0 * dirs[i].1 - dirs[i - 1].1 * dirs[i].0;
        out.push(side(pts[i], i, -1.0));
        if cross < 0.0 {
            out.push(pts[i]);
        }
        out.push(side(pts[i], i - 1, -1.0));
    }
    out.push(side(pts[0], 0, -1.0));
    Some(out)
}

fn stroke_pieces(points: &[(f64, f64)], closed: bool, width: f64, out: &mut Vec<Vec<(f64, f64)>>) {
    let h = width / 2.0;
    let mut pts: Vec<(f64, f64)> = Vec::new();
    for &p in points {
        if pts.last() != Some(&p) {
            pts.push(p);
        }
    }
    if closed && pts.len() > 1 && pts.first() == pts.last() {
        pts.pop();
    }
    let n = pts.len();
    if n < 2 {
        return;
    }
    let segments = if closed { n } else { n - 1 };
    let dir = |i: usize| {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = dx.hypot(dy);
        (dx / l, dy / l)
    };
    let positive = |mut poly: Vec<(f64, f64)>| {
        let area: f64 = (0..poly.len())
            .map(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                a.0 * b.1 - b.0 * a.1
            })
            .sum();
        if area < 0.0 {
            poly.reverse();
        }
        poly
    };
    let pieces = out;
    for i in 0..segments {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        let (ux, uy) = dir(i);
        let (nx, ny) = (-uy * h, ux * h);
        pieces.push(positive(vec![
            (a.0 + nx, a.1 + ny),
            (b.0 + nx, b.1 + ny),
            (b.0 - nx, b.1 - ny),
            (a.0 - nx, a.1 - ny),
        ]));
    }
    let joins = if closed { 0..n } else { 1..n - 1 };
    for i in joins {
        let before = (i + n - 1) % n;
        let (u1, u2) = (dir(before), dir(i));
        let cross = u1.0 * u2.1 - u1.1 * u2.0;
        if cross == 0.0 {
            continue;
        }
        let s = if cross < 0.0 { 1.0 } else { -1.0 };
        let v = pts[i];
        pieces.push(positive(vec![
            v,
            (v.0 - s * u1.1 * h, v.1 + s * u1.0 * h),
            (v.0 - s * u2.1 * h, v.1 + s * u2.0 * h),
        ]));
    }
}

/// `a b / 255`, rounded, as Java2D's blending multiplies 8-bit values.
fn mul8(a: u8, b: u8) -> u8 {
    ((u32::from(a) * u32::from(b) + 127) / 255) as u8
}

/// The premultiplied pixel `dst` (`[r, g, b, a]`) after Java2D lays the color `rgba` (not
/// premultiplied) over it at coverage `coverage`, as on NetLogo's drawing.
pub fn src_over(dst: [u8; 4], rgba: [u8; 4], coverage: u8) -> [u8; 4] {
    let sa = mul8(coverage, rgba[3]);
    let keep = 255 - sa;
    let channel = |i: usize| mul8(coverage, mul8(rgba[3], rgba[i])) + mul8(keep, dst[i]);
    [channel(0), channel(1), channel(2), sa + mul8(keep, dst[3])]
}

/// The premultiplied pixel `dst` after a premultiplied picture pixel `src` is laid over it.
pub fn src_over_premultiplied(dst: [u8; 4], src: [u8; 4]) -> [u8; 4] {
    let keep = 255 - src[3];
    [
        src[0] + mul8(keep, dst[0]),
        src[1] + mul8(keep, dst[1]),
        src[2] + mul8(keep, dst[2]),
        src[3] + mul8(keep, dst[3]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every measured exception lies on a pixel of its run, where the rule gives one more.
    #[test]
    fn line_exceptions_are_on_their_runs() {
        for &(dx, dy, x, y, alpha) in LINE_EXCEPTIONS {
            let (dx, dy, x, y) = (i64::from(dx), i64::from(dy), i64::from(x), i64::from(y));
            assert!(dx.abs() <= EXCEPTIONS_UP_TO && dy.abs() <= EXCEPTIONS_UP_TO);
            assert!(dx > 0 || (dx == 0 && dy > 0));
            let start = (0.499, 0.499);
            let poly = square_cap_outline(start, (start.0 + dx as f64, start.1 + dy as f64), 0.5);
            let rule = area_alpha(area_in_pixel(&poly, x as f64, y as f64));
            assert_eq!(rule, alpha + 1, "({dx}, {dy}) at ({x}, {y})");
            let pixels = line_pixels(dx, dy, i64::MIN..i64::MAX);
            assert!(
                pixels.contains(&(x, y, alpha)),
                "({dx}, {dy}) at ({x}, {y})"
            );
        }
    }

    /// A long line is walked row by row, and only on the rows asked for.
    #[test]
    fn long_lines_stay_on_the_rows_asked_for() {
        let mut n = 0;
        pen_line((0.0, 0.0), (1e9, 3e9), 10..20, |_, y, _| {
            assert!((10..20).contains(&y));
            n += 1;
        });
        assert!(n > 0 && n < 100, "{n}");
        let mut none = 0;
        pen_line((0.0, 0.0), (1e13, 0.0), 0..10, |_, _, _| none += 1);
        pen_line((f64::NAN, 0.0), (1.0, 0.0), 0..10, |_, _, _| none += 1);
        assert_eq!(none, 0);
    }
}
