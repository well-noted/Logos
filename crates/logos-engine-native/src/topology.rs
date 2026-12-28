//! The world's size and edges: patch coordinates, wrapping, the patch at a point, and distances
//! that take the shorter way around a wrapping world.
//!
//! Patch `(x, y)` covers points from `x - 0.5` up to but not including `x + 0.5`, and the same
//! for `y`, so turtle coordinates range from `min-pxcor - 0.5` up to but not including
//! `max-pxcor + 0.5` (NetLogo's dictionary, `random-xcor`).

use crate::value::PatchId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Topology {
    pub min_pxcor: i32,
    pub max_pxcor: i32,
    pub min_pycor: i32,
    pub max_pycor: i32,
    pub wrap_x: bool,
    pub wrap_y: bool,
}

/// The neighbors of a patch off the edges, one row or column away in the patches' numbering
/// (rows run from the top), in [`Topology::neighbors_into`]'s order.
#[inline]
fn interior_neighbors(p: PatchId, w: u32) -> [PatchId; 8] {
    let id = p.0;
    [
        id - w,
        id + 1,
        id + w,
        id - 1,
        id - w + 1,
        id + w + 1,
        id + w - 1,
        id - w - 1,
    ]
    .map(PatchId)
}

/// Each patch's neighbors, found once, so a model that asks for them on every step reads them
/// instead of working them out each time.
#[derive(Clone)]
pub struct NeighborTable {
    entries: Box<[Neighbors]>,
}

#[derive(Clone, Copy)]
struct Neighbors {
    ids: [PatchId; 8],
    eight: u8,
    four: u8,
}

impl NeighborTable {
    /// The largest world given a table, about 9 MB for its 262,144 patches; a larger one
    /// works its neighbors out each time.
    pub const MOST: usize = 1 << 18;

    /// [`Topology::neighbors_into`], read from the table.
    #[inline]
    pub fn neighbors_into(&self, p: PatchId, eight: bool, out: &mut [PatchId; 8]) -> usize {
        let e = &self.entries[p.0 as usize];
        *out = e.ids;
        usize::from(if eight { e.eight } else { e.four })
    }
}

impl std::fmt::Debug for NeighborTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "NeighborTable({} patches)", self.entries.len())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "the world from ({min_pxcor}, {min_pycor}) to ({max_pxcor}, {max_pycor}) must include the origin"
)]
pub struct OriginOutside {
    pub min_pxcor: i32,
    pub max_pxcor: i32,
    pub min_pycor: i32,
    pub max_pycor: i32,
}

impl Topology {
    /// A world must include patch (0, 0), as `resize-world` requires.
    pub fn new(
        (min_pxcor, max_pxcor): (i32, i32),
        (min_pycor, max_pycor): (i32, i32),
        wrap_x: bool,
        wrap_y: bool,
    ) -> Result<Topology, OriginOutside> {
        if min_pxcor > 0 || max_pxcor < 0 || min_pycor > 0 || max_pycor < 0 {
            return Err(OriginOutside {
                min_pxcor,
                max_pxcor,
                min_pycor,
                max_pycor,
            });
        }
        Ok(Topology {
            min_pxcor,
            max_pxcor,
            min_pycor,
            max_pycor,
            wrap_x,
            wrap_y,
        })
    }

    pub fn width(&self) -> i32 {
        self.max_pxcor - self.min_pxcor + 1
    }

    pub fn height(&self) -> i32 {
        self.max_pycor - self.min_pycor + 1
    }

    pub fn patch_count(&self) -> usize {
        self.width() as usize * self.height() as usize
    }

    /// The patch at whole coordinates, without wrapping.
    pub fn patch_id(&self, pxcor: i32, pycor: i32) -> Option<PatchId> {
        if !(self.min_pxcor..=self.max_pxcor).contains(&pxcor)
            || !(self.min_pycor..=self.max_pycor).contains(&pycor)
        {
            return None;
        }
        let row = (self.max_pycor - pycor) as u32;
        let column = (pxcor - self.min_pxcor) as u32;
        Some(PatchId(row * self.width() as u32 + column))
    }

    pub fn patch_coords(&self, id: PatchId) -> (i32, i32) {
        let width = self.width() as u32;
        let (row, column) = (id.0 / width, id.0 % width);
        (self.min_pxcor + column as i32, self.max_pycor - row as i32)
    }

    /// An x coordinate brought into the world: wrapped around in a world that wraps in x;
    /// `None` when it is off the edge of one that doesn't.
    pub fn wrap_x(&self, x: f64) -> Option<f64> {
        wrap(
            x,
            f64::from(self.min_pxcor) - 0.5,
            f64::from(self.max_pxcor) + 0.5,
            self.wrap_x,
        )
    }

    pub fn wrap_y(&self, y: f64) -> Option<f64> {
        wrap(
            y,
            f64::from(self.min_pycor) - 0.5,
            f64::from(self.max_pycor) + 0.5,
            self.wrap_y,
        )
    }

    /// The patch a point is on, after wrapping; `None` (nobody) off the edge of a world that
    /// doesn't wrap.
    pub fn patch_at_point(&self, x: f64, y: f64) -> Option<PatchId> {
        let x = self.wrap_x(x)?;
        let y = self.wrap_y(y)?;
        self.patch_id(patch_coordinate(x), patch_coordinate(y))
    }

    /// [`Topology::patch_at_point`] for a point already brought into the world: the same patch
    /// without wrapping it again. A point outside is wrapped as there.
    #[inline]
    pub fn patch_inside(&self, x: f64, y: f64) -> Option<PatchId> {
        // A coordinate outside the world's span rounds to a patch coordinate outside it.
        self.patch_id(patch_coordinate(x), patch_coordinate(y))
            .or_else(|| self.patch_at_point(x, y))
    }

    /// The patch `dx` and `dy` patches away from a patch, wrapping where the world wraps
    /// (`patch-at` with whole offsets, and the neighbors).
    pub fn patch_at_offset(&self, from: PatchId, dx: i32, dy: i32) -> Option<PatchId> {
        let (x, y) = self.patch_coords(from);
        let x = wrap_whole(x + dx, self.min_pxcor, self.width(), self.wrap_x)?;
        let y = wrap_whole(y + dy, self.min_pycor, self.height(), self.wrap_y)?;
        self.patch_id(x, y)
    }

    /// A patch's neighbors in the order [`crate::eval::Machine::neighbors_into`] gives, written
    /// into `out`: how many there are.
    pub fn neighbors_into(&self, p: PatchId, eight: bool, out: &mut [PatchId; 8]) -> usize {
        let count = if eight { 8 } else { 4 };
        // A patch off the edges has all its neighbors, one row or column away in the patches'
        // numbering (rows run from the top), so they are found without wrapping.
        let (x, y) = self.patch_coords(p);
        if x > self.min_pxcor && x < self.max_pxcor && y > self.min_pycor && y < self.max_pycor {
            let around = interior_neighbors(p, self.width() as u32);
            out[..count].copy_from_slice(&around[..count]);
            return count;
        }
        self.neighbors_around(p, count, out)
    }

    /// How many neighbors [`Topology::neighbors_into`] finds, without finding them: all of
    /// them wherever the world wraps both ways and is at least three patches across each way,
    /// where no neighbor is past an edge or the same patch as another.
    #[inline]
    pub fn neighbor_count(&self, p: PatchId, eight: bool) -> usize {
        if self.wrap_x && self.wrap_y && self.width() >= 3 && self.height() >= 3 {
            return if eight { 8 } else { 4 };
        }
        let mut out = [PatchId(0); 8];
        self.neighbors_into(p, eight, &mut out)
    }

    /// The neighbors found by their offsets, wrapping where the world wraps: none past the
    /// edge of one that doesn't, and each patch once where a small world wraps onto itself.
    fn neighbors_around(&self, p: PatchId, count: usize, out: &mut [PatchId; 8]) -> usize {
        const OFFSETS: [(i32, i32); 8] = [
            (0, 1),
            (1, 0),
            (0, -1),
            (-1, 0),
            (1, 1),
            (1, -1),
            (-1, -1),
            (-1, 1),
        ];
        let mut len = 0;
        for (dx, dy) in &OFFSETS[..count] {
            if let Some(n) = self.patch_at_offset(p, *dx, *dy)
                && n != p
                && !out[..len].contains(&n)
            {
                out[len] = n;
                len += 1;
            }
        }
        len
    }

    /// Every patch's neighbors as [`Topology::neighbors_into`] finds them, for a world of up to
    /// [`NeighborTable::MOST`] patches.
    pub fn neighbor_table(&self) -> Option<NeighborTable> {
        let n = self.patch_count();
        if n > NeighborTable::MOST {
            return None;
        }
        let (w, h) = (self.width() as u32, self.height() as u32);
        let mut entries = Vec::with_capacity(n);
        // Row by row, so a patch off the edges is known by its place, with no division.
        for row in 0..h {
            for column in 0..w {
                let p = PatchId(row * w + column);
                if row > 0 && row + 1 < h && column > 0 && column + 1 < w {
                    entries.push(Neighbors {
                        ids: interior_neighbors(p, w),
                        eight: 8,
                        four: 4,
                    });
                    continue;
                }
                let mut ids = [PatchId(0); 8];
                let eight = self.neighbors_around(p, 8, &mut ids);
                let mut four_ids = [PatchId(0); 8];
                let four = self.neighbors_around(p, 4, &mut four_ids);
                // The four are the first of the eight, found the same way in the same order.
                debug_assert_eq!(ids[..four], four_ids[..four]);
                entries.push(Neighbors {
                    ids,
                    eight: eight as u8,
                    four: four as u8,
                });
            }
        }
        Some(NeighborTable {
            entries: entries.into(),
        })
    }

    /// `x2 - x1` the shorter way: in a world that wraps in x, around the edge when that is
    /// shorter. At exactly half the width the direct way is kept.
    pub fn shortest_dx(&self, x1: f64, x2: f64) -> f64 {
        shortest(x1, x2, f64::from(self.width()), self.wrap_x)
    }

    pub fn shortest_dy(&self, y1: f64, y2: f64) -> f64 {
        shortest(y1, y2, f64::from(self.height()), self.wrap_y)
    }

    /// The copy of the point `to`, inside the world or one world over, that is nearest to
    /// `from` along each axis; `to` itself on a tie.
    pub fn nearest_copy(&self, from: (f64, f64), to: (f64, f64)) -> (f64, f64) {
        let nearest = |a: f64, b: f64, size: i32, wraps: bool| match wraps {
            true => nearest_copy(a, b, f64::from(size)),
            false => b,
        };
        (
            nearest(from.0, to.0, self.width(), self.wrap_x),
            nearest(from.1, to.1, self.height(), self.wrap_y),
        )
    }

    /// The distance between two points as NetLogo measures it: in a world that wraps, each
    /// axis takes the way around the edge when that is strictly shorter, measured as the
    /// world's size less the direct offset's size; the result is the shorter of that distance
    /// and the direct one. The arithmetic follows NetLogo 7.0.4; the
    /// recordings don't tell it apart from taking the shorter offsets directly.
    pub fn distance(&self, (x1, y1): (f64, f64), (x2, y2): (f64, f64)) -> f64 {
        let (dx, dy) = (x1 - x2, y1 - y2);
        let direct = (dx * dx + dy * dy).sqrt();
        if !self.wrap_x && !self.wrap_y {
            return direct;
        }
        // Each offset, taken around the world when that is shorter; whether it was.
        let around = |d: f64, size: i32, wraps: bool| {
            let other = f64::from(size) - d.abs();
            if wraps && other.abs() < d.abs() {
                (other, true)
            } else {
                (d, false)
            }
        };
        let (wx, x_around) = around(dx, self.width(), self.wrap_x);
        let (wy, y_around) = around(dy, self.height(), self.wrap_y);
        // Neither offset taken around: the wrapped distance is the direct one, worked out from
        // the same numbers, so its square root is not taken again.
        if !x_around && !y_around {
            return direct;
        }
        let wrapped = (wx * wx + wy * wy).sqrt();
        if wrapped < direct { wrapped } else { direct }
    }

    /// `self.distance(a, b) <= r`, with the same answer for every input, found without the
    /// wrapped distance when it can't matter: the result is the shorter of the direct and the
    /// wrapped distances, so a direct distance within `r` settles it, and an offset no longer
    /// than half the world's size in each direction that wraps is never taken around.
    #[inline]
    pub fn within(&self, (x1, y1): (f64, f64), (x2, y2): (f64, f64), r: f64) -> bool {
        let (dx, dy) = (x1 - x2, y1 - y2);
        // The squares settle all but a distance within a hair of `r`, with no square root: each
        // is off by a few units in the last place at most, far less than the margin.
        let (square, limit) = (dx * dx + dy * dy, r * r);
        let settled = r > 0.0 && limit > 1e-200;
        if settled && square < limit * (1.0 - 1e-12) {
            return true;
        }
        let farther = settled && square > limit * (1.0 + 1e-12);
        if !farther {
            let direct = square.sqrt();
            if direct <= r {
                return true;
            }
            if direct.is_nan() {
                return false;
            }
        }
        if !self.wrap_x && !self.wrap_y {
            return false;
        }
        let (half_w, half_h) = (
            f64::from(self.width()) / 2.0,
            f64::from(self.height()) / 2.0,
        );
        if (!self.wrap_x || dx.abs() <= half_w) && (!self.wrap_y || dy.abs() <= half_h) {
            return false;
        }
        self.distance((x1, y1), (x2, y2)) <= r
    }

    /// The offsets `to - from` that `towards` uses: in a direction that wraps, brought into
    /// half the world's size either side of 0.
    pub fn towards_offsets(&self, (x1, y1): (f64, f64), (x2, y2): (f64, f64)) -> (f64, f64) {
        let (mut dx, mut dy) = (x2 - x1, y2 - y1);
        if self.wrap_x {
            let half = f64::from(self.width()) / 2.0;
            dx = wrap(dx, -half, half, true).expect("wrapping always gives a value");
        }
        if self.wrap_y {
            let half = f64::from(self.height()) / 2.0;
            dy = wrap(dy, -half, half, true).expect("wrapping always gives a value");
        }
        (dx, dy)
    }
}

/// Wraps from the edge that was crossed: past the top, by the distance beyond it from the
/// bottom; below the bottom, by the distance below it from the top. `min` is inclusive and
/// `max` exclusive, so a result that rounds to `max` becomes `min`.
#[inline(always)]
fn wrap(pos: f64, min: f64, max: f64, wraps: bool) -> Option<f64> {
    if (min..max).contains(&pos) {
        return Some(pos);
    }
    if !wraps {
        return None;
    }
    let size = max - min;
    if pos >= max {
        Some(min + (pos - max) % size)
    } else {
        let r = max - (min - pos) % size;
        Some(if r < max { r } else { min })
    }
}

fn wrap_whole(c: i32, min: i32, size: i32, wraps: bool) -> Option<i32> {
    let offset = c - min;
    if (0..size).contains(&offset) {
        Some(c)
    } else if wraps {
        Some(min + offset.rem_euclid(size))
    } else {
        None
    }
}

/// The patch coordinate of a coordinate inside the world: the nearest whole number, with a
/// half going up (patch 0 covers -0.5 up to 0.5).
#[inline(always)]
fn patch_coordinate(c: f64) -> i32 {
    if c.abs() < 1e9 {
        // SAFETY: neither is NaN, and both are within an `i32` with their fractions dropped.
        let (above, whole) = unsafe {
            (
                (c + 0.5).to_int_unchecked::<i32>(),
                c.to_int_unchecked::<i32>(),
            )
        };
        let below = whole - i32::from(f64::from(whole) - c > 0.5);
        // Both are worked out and one is taken: which side of 0 the turtles are on changes from
        // one to the next, which a branch would guess wrong.
        return std::hint::select_unpredictable(c > 0.0, above, below);
    }
    far_coordinate(c)
}

/// [`patch_coordinate`] of a number too large to be a coordinate, or NaN.
#[cold]
fn far_coordinate(c: f64) -> i32 {
    if c > 0.0 {
        (c + 0.5) as i32
    } else {
        let whole = c as i32;
        whole.saturating_sub(i32::from(f64::from(whole) - c > 0.5))
    }
}

fn shortest(a: f64, b: f64, size: f64, wraps: bool) -> f64 {
    if wraps {
        nearest_copy(a, b, size) - a
    } else {
        b - a
    }
}

/// `b`, or the copy of it one `size` over on the other side of `a` when that is strictly
/// nearer to `a`.
fn nearest_copy(a: f64, b: f64, size: f64) -> f64 {
    let around = if a > b { b + size } else { b - size };
    if (b - a).abs() > (around - a).abs() {
        around
    } else {
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(wrap: bool) -> Topology {
        Topology::new((-16, 16), (-10, 12), wrap, wrap).unwrap()
    }

    /// The nearest whole number, a half going up, on both sides of 0.
    #[test]
    fn patch_coordinates() {
        for whole in -300..300 {
            let c = f64::from(whole);
            let nearly = |x: f64, by: i64| f64::from_bits((x.to_bits() as i64 + by) as u64);
            assert_eq!(patch_coordinate(c), whole);
            assert_eq!(patch_coordinate(c + 0.25), whole);
            assert_eq!(patch_coordinate(c - 0.5), whole);
            assert_eq!(patch_coordinate(c - 0.5000001), whole - 1);
            if whole < 0 {
                // One step farther from 0 than the half, and one nearer.
                assert_eq!(patch_coordinate(nearly(c - 0.5, 1)), whole - 1);
                assert_eq!(patch_coordinate(nearly(c - 0.5, -1)), whole);
            }
        }
        assert_eq!(patch_coordinate(-0.0), 0);
        assert_eq!(patch_coordinate(-0.5), 0);
        assert_eq!(patch_coordinate(-1e300), i32::MIN);
        assert_eq!(patch_coordinate(1e300), i32::MAX);
        assert_eq!(patch_coordinate(f64::NAN), 0);
    }

    /// `within` gives `distance(..) <= r` for every input: random points and radii, and
    /// radii set to the distance itself and its neighbors in the last place.
    #[test]
    fn within_is_distance_at_most_r() {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1_u64 << 53) as f64
        };
        for (wx, wy) in [(false, false), (true, false), (false, true), (true, true)] {
            for size in [(-3, 3, -2, 2), (-16, 16, -10, 12), (0, 40, 0, 7)] {
                let t = Topology::new((size.0, size.1), (size.2, size.3), wx, wy).unwrap();
                for _ in 0..20_000 {
                    let a = (
                        f64::from(size.0) - 0.5 + next() * f64::from(t.width()),
                        f64::from(size.2) - 0.5 + next() * f64::from(t.height()),
                    );
                    let b = (
                        f64::from(size.0) - 0.5 + next() * f64::from(t.width()),
                        f64::from(size.2) - 0.5 + next() * f64::from(t.height()),
                    );
                    let d = t.distance(a, b);
                    for r in [
                        next() * 30.0,
                        d,
                        f64::from_bits(d.to_bits() + 1),
                        f64::from_bits(d.to_bits().saturating_sub(1)),
                        0.0,
                    ] {
                        assert_eq!(t.within(a, b, r), d <= r, "{a:?} {b:?} {r} {wx} {wy}");
                    }
                }
            }
        }
    }

    #[test]
    fn patches_are_numbered_by_rows_from_the_top_left() {
        let t = world(true);
        assert_eq!((t.width(), t.height(), t.patch_count()), (33, 23, 759));
        assert_eq!(t.patch_id(-16, 12), Some(PatchId(0)));
        assert_eq!(t.patch_id(16, 12), Some(PatchId(32)));
        assert_eq!(t.patch_id(-16, 11), Some(PatchId(33)));
        assert_eq!(t.patch_id(16, -10), Some(PatchId(758)));
        assert_eq!(t.patch_id(17, 0), None);
        for i in 0..759 {
            let (x, y) = t.patch_coords(PatchId(i));
            assert_eq!(t.patch_id(x, y), Some(PatchId(i)));
        }
        assert!(Topology::new((1, 5), (0, 5), true, true).is_err());
        assert!(Topology::new((0, 5), (-5, -1), true, true).is_err());
    }

    #[test]
    fn coordinates_wrap_from_the_edge_crossed() {
        let t = world(true);
        assert_eq!(t.wrap_x(16.4), Some(16.4));
        assert_eq!(t.wrap_x(16.5), Some(-16.5));
        assert_eq!(t.wrap_x(17.0), Some(-16.0));
        assert_eq!(t.wrap_x(-16.5), Some(-16.5));
        assert_eq!(t.wrap_x(-17.0), Some(16.0));
        assert_eq!(t.wrap_x(16.5 + 33.0 * 3.0 + 1.0), Some(-15.5));
        assert_eq!(t.wrap_y(13.0), Some(-10.0));
        // A point one step of the number format below the bottom wraps to just under the top.
        let below = f64::from_bits((-16.5f64).to_bits() + 1);
        let wrapped = t.wrap_x(below).unwrap();
        assert!(wrapped < 16.5 && wrapped > 16.49, "{wrapped}");
        // Where the top edge is farther from 0 than the bottom edge, such a point would round
        // onto the top edge itself, which is outside, so it goes to the bottom edge instead.
        let positive = Topology::new((0, 100), (0, 100), true, true).unwrap();
        let below = -0.5 - f64::EPSILON / 2.0;
        assert!(below < -0.5);
        assert_eq!(positive.wrap_x(below), Some(-0.5));
        let bounded = world(false);
        assert_eq!(bounded.wrap_x(16.4), Some(16.4));
        assert_eq!(bounded.wrap_x(16.5), None);
        assert_eq!(bounded.wrap_x(-16.6), None);
    }

    #[test]
    fn a_point_is_on_the_patch_whose_half_steps_contain_it() {
        let t = world(true);
        assert_eq!(t.patch_at_point(0.0, 0.0), t.patch_id(0, 0));
        assert_eq!(t.patch_at_point(0.49, -0.5), t.patch_id(0, 0));
        assert_eq!(t.patch_at_point(0.5, 0.5), t.patch_id(1, 1));
        assert_eq!(t.patch_at_point(-0.51, -1.5), t.patch_id(-1, -1));
        assert_eq!(t.patch_at_point(-2.5, 2.5), t.patch_id(-2, 3));
        assert_eq!(t.patch_at_point(16.5, 0.0), t.patch_id(-16, 0));
        assert_eq!(world(false).patch_at_point(16.5, 0.0), None);
    }

    /// Off the edges, the neighbors found by their place in the numbering are those found by
    /// their offsets, in the same order.
    #[test]
    fn neighbors_off_the_edges_are_found_by_numbering_as_by_offsets() {
        for (xs, ys) in [
            ((-3, 3), (-2, 2)),
            ((0, 4), (0, 2)),
            ((-16, 16), (-12, 12)),
            ((0, 2), (-5, 5)),
            ((0, 1), (0, 1)),
            ((0, 0), (-1, 1)),
            ((0, 0), (0, 0)),
        ] {
            for (wx, wy) in [(true, true), (false, false), (true, false), (false, true)] {
                let t = Topology::new(xs, ys, wx, wy).unwrap();
                let patches = (t.width() * t.height()) as u32;
                let table = t.neighbor_table().unwrap();
                for id in 0..patches {
                    for (eight, count) in [(true, 8), (false, 4)] {
                        let (mut fast, mut slow) = ([PatchId(0); 8], [PatchId(0); 8]);
                        let n = t.neighbors_into(PatchId(id), eight, &mut fast);
                        let m = t.neighbors_around(PatchId(id), count, &mut slow);
                        assert_eq!(t.neighbor_count(PatchId(id), eight), m);
                        assert_eq!(
                            fast[..n],
                            slow[..m],
                            "patch {id} of {xs:?} {ys:?}, {wx} {wy}"
                        );
                        let mut read = [PatchId(0); 8];
                        let k = table.neighbors_into(PatchId(id), eight, &mut read);
                        assert_eq!(read[..k], slow[..m], "table, patch {id} of {xs:?} {ys:?}");
                    }
                }
            }
        }
    }

    /// `patch-at` with whole offsets finds by whole numbers the patch the point is on.
    #[test]
    fn a_whole_offset_is_the_point_that_far_away() {
        for t in [world(true), world(false)] {
            let offsets = [-1000, -67, -33, -23, -2, -1, 0, 1, 2, 11, 12, 23, 33, 999];
            for id in 0..t.patch_count() as u32 {
                let (x, y) = t.patch_coords(PatchId(id));
                for dx in offsets {
                    for dy in offsets {
                        let point = t.patch_at_point(f64::from(x + dx), f64::from(y + dy));
                        assert_eq!(t.patch_at_offset(PatchId(id), dx, dy), point);
                    }
                }
            }
        }
    }

    #[test]
    fn offsets_and_distances_take_the_shorter_way_around() {
        let t = world(true);
        let corner = t.patch_id(16, 12).unwrap();
        assert_eq!(t.patch_at_offset(corner, 1, 1), t.patch_id(-16, -10));
        assert_eq!(t.patch_at_offset(corner, -33, 0), Some(corner));
        assert_eq!(world(false).patch_at_offset(corner, 1, 0), None);
        assert_eq!(t.shortest_dx(15.0, -15.0), 3.0);
        assert_eq!(t.shortest_dx(-15.0, 15.0), -3.0);
        assert_eq!(t.shortest_dx(0.0, 16.5), 16.5);
        assert_eq!(world(false).shortest_dx(15.0, -15.0), -30.0);
        assert_eq!(t.distance((15.0, 0.0), (-15.0, 4.0)), 5.0);
        assert_eq!(world(false).distance((0.0, 0.0), (3.0, 4.0)), 5.0);
    }
}
