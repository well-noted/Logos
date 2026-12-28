//! Small per-thread caches for the angle functions, which are pure: the same input bits give
//! the same result bits, so a hit returns exactly what working it out would. A model that
//! reads the same link's heading, or the same angle's tangent, many times in a step (as
//! Intersecting Links does for every pair of links) pays for each distinct input once.
//!
//! Direct mapped, 256 entries each; a miss works the function out and keeps the answer in
//! place of whatever was there. Entries start empty.

use std::cell::Cell;

type Entry = (u64, u64, f64, bool);
type Table = [Cell<Entry>; 256];

const EMPTY: Entry = (0, 0, 0.0, false);

macro_rules! table {
    ($name:ident) => {
        thread_local! {
            static $name: Table = const { [const { Cell::new(EMPTY) }; 256] };
        }
    };
}

table!(HEADING);
table!(SIN);
table!(COS);
table!(TAN);

#[inline(always)]
fn slot(a: u64, b: u64) -> usize {
    let h = a.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ b.rotate_left(32).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    (h >> 56) as usize
}

#[inline(always)]
fn cached(
    table: &'static std::thread::LocalKey<Table>,
    a: f64,
    b: f64,
    work: impl FnOnce() -> f64,
) -> f64 {
    let (ka, kb) = (a.to_bits(), b.to_bits());
    let i = slot(ka, kb);
    let hit = table.with(|t| {
        let (ea, eb, v, full) = t[i].get();
        (full && ea == ka && eb == kb).then_some(v)
    });
    if let Some(v) = hit {
        return v;
    }
    let v = work();
    table.with(|t| t[i].set((ka, kb, v, true)));
    v
}

/// [`crate::prims::turtles::towards_heading`]'s arithmetic for offsets off both axes.
#[inline]
pub(crate) fn heading_off_axes(dx: f64, dy: f64) -> f64 {
    cached(&HEADING, dx, dy, || {
        (270.0 + crate::strict::to_degrees(std::f64::consts::PI + crate::strict::atan2(-dy, dx)))
            % 360.0
    })
}

/// [`crate::prims::turtles::step`] for a heading that isn't whole: turtles that keep their
/// heading take the same step again and again.
#[inline]
pub(crate) fn step(heading: f64) -> (f64, f64) {
    thread_local! {
        static STEPS: [Cell<(u64, f64, f64, bool)>; 512] =
            const { [const { Cell::new((0, 0.0, 0.0, false)) }; 512] };
    }
    let key = heading.to_bits();
    let i = (key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 55) as usize;
    STEPS.with(|t| {
        let (k, sin, cos, full) = t[i].get();
        if full && k == key {
            return (sin, cos);
        }
        let (sin, cos) = crate::prims::turtles::step_exact(heading);
        t[i].set((key, sin, cos, true));
        (sin, cos)
    })
}

/// `sin` of degrees.
#[inline]
pub(crate) fn sin_degrees(x: f64) -> f64 {
    cached(&SIN, x, 0.0, || {
        crate::strict::sin(crate::strict::to_radians(x))
    })
}

/// `cos` of degrees.
#[inline]
pub(crate) fn cos_degrees(x: f64) -> f64 {
    cached(&COS, x, 0.0, || {
        crate::strict::cos(crate::strict::to_radians(x))
    })
}

/// `tan` of degrees away from the multiples of 90.
#[inline]
pub(crate) fn tan_degrees(x: f64) -> f64 {
    cached(&TAN, x, 0.0, || {
        crate::strict::tan(crate::strict::to_radians(x))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(a: f64, b: f64) -> bool {
        a.to_bits() == b.to_bits()
    }

    /// Every cached answer is the answer worked out, on first sight, on a hit and after a
    /// collision evicted the entry; for ordinary, tiny, huge, signed-zero and NaN inputs.
    #[test]
    fn cached_angles_equal_worked_out() {
        let mut inputs = vec![
            0.0,
            -0.0,
            1.0,
            -1.0,
            45.0,
            89.999,
            90.0,
            180.0,
            1e-300,
            1e300,
            f64::MAX,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::from_bits(u64::MAX),
        ];
        let mut x = 0.37_f64;
        for _ in 0..3000 {
            x = (x * 7919.0 + 0.123).fract() * 720.0 - 360.0;
            inputs.push(x);
        }
        for _round in 0..3 {
            for &a in &inputs {
                let rad = crate::strict::to_radians(a);
                assert!(same(sin_degrees(a), crate::strict::sin(rad)), "sin {a}");
                assert!(same(cos_degrees(a), crate::strict::cos(rad)), "cos {a}");
                assert!(same(tan_degrees(a), crate::strict::tan(rad)), "tan {a}");
                let (got, want) = (step(a), crate::prims::turtles::step_exact(a));
                assert!(same(got.0, want.0) && same(got.1, want.1), "step {a}");
                for &b in inputs.iter().take(40) {
                    let want = (270.0
                        + crate::strict::to_degrees(
                            std::f64::consts::PI + crate::strict::atan2(-b, a),
                        ))
                        % 360.0;
                    assert!(same(heading_off_axes(a, b), want), "heading {a} {b}");
                }
            }
        }
    }
}
