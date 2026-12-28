//! The color reporters: `base-colors`, `rgb`, `hsb`, `extract-rgb`, `extract-hsb`,
//! `approximate-rgb` and `approximate-hsb`, as the NetLogo Dictionary describes them, with the
//! details NetLogo 7.0.4 answers (`crates/logos-native-bridge/tests/primitives.rs`): `rgb` and
//! `hsb` bring their inputs into range instead of failing; hue, saturation and brightness go
//! between colors the way Java's `Color.HSBtoRGB` and `RGBtoHSB` do (in single precision,
//! each channel rounded to a whole number), and `extract-hsb` rounds to three places;
//! `approximate-rgb` is the nearest of NetLogo's 1400 colors.

use crate::code::Node;
use crate::eval::{Env, Error, Machine, Result};
use crate::value::Value;

use super::Prim;

/// HSB to RGB, as Java's `Color.HSBtoRGB` computes it: `h`, `s` and `b` from 0 to 1.
pub fn hsb_to_rgb(h: f32, s: f32, b: f32) -> [u8; 3] {
    let channel = |v: f32| (v * 255.0 + 0.5) as i32 as u8;
    if s == 0.0 {
        let v = channel(b);
        return [v, v, v];
    }
    let h6 = (h - h.floor()) * 6.0;
    let f = h6 - h6.floor();
    let p = b * (1.0 - s);
    let q = b * (1.0 - s * f);
    let t = b * (1.0 - s * (1.0 - f));
    let (r, g, bl) = match h6 as i32 {
        0 => (b, t, p),
        1 => (q, b, p),
        2 => (p, b, t),
        3 => (p, q, b),
        4 => (t, p, b),
        _ => (b, p, q),
    };
    [channel(r), channel(g), channel(bl)]
}

/// RGB to HSB, as Java's `Color.RGBtoHSB` computes it: each from 0 to 1.
pub fn rgb_to_hsb(r: i32, g: i32, b: i32) -> [f32; 3] {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let brightness = max as f32 / 255.0;
    let saturation = if max != 0 {
        (max - min) as f32 / max as f32
    } else {
        0.0
    };
    let hue = if saturation == 0.0 {
        0.0
    } else {
        let span = (max - min) as f32;
        let rc = (max - r) as f32 / span;
        let gc = (max - g) as f32 / span;
        let bc = (max - b) as f32 / span;
        let h = if r == max {
            bc - gc
        } else if g == max {
            2.0 + rc - bc
        } else {
            4.0 + gc - rc
        } / 6.0;
        if h < 0.0 { h + 1.0 } else { h }
    };
    [hue, saturation, brightness]
}

/// The NetLogo color nearest to an RGB color, found as NetLogo 7.0.4 finds it (research into
/// its source): each channel rounded to a whole number; a color of the palette with
/// exactly that RGB if there is one; else the one at the least distance by the measure from
/// www.compuphase.com/cmetric.htm, in NetLogo's form of it, whose "mean" red is the input's
/// red plus half the candidate's (in whole numbers). The colors are tried in the order of
/// their numbers, so on a tie the lower number wins. All 17 colors tried in
/// `crates/logos-native-bridge/tests/primitives.rs` agree.
///
/// The candidates' RGB are read from a table made once from [`crate::color::rgb`] of `i / 10`,
/// those that can't be the nearest are passed over ([`nearest_color`]), and the last answer is
/// kept per thread: a model that asks for the same color each step (HSB and RGB Example) gets it
/// without the search. All of this only saves work.
pub fn approximate_rgb(rgb: [f64; 3]) -> f64 {
    // Rounded half up, as Java rounds a single-precision number.
    let [r1, g1, b1] = rgb.map(|v| (f64::from(v.clamp(0.0, 255.0) as f32) + 0.5).floor() as i64);
    thread_local! {
        static LAST: std::cell::Cell<Option<([i64; 3], f64)>> = const { std::cell::Cell::new(None) };
    }
    if let Some((key, found)) = LAST.with(std::cell::Cell::get)
        && key == [r1, g1, b1]
    {
        return found;
    }
    let found = nearest_color([r1, g1, b1]);
    LAST.with(|last| last.set(Some(([r1, g1, b1], found))));
    found
}

/// A color of the palette: its RGB as whole numbers, and its color number in tenths.
#[derive(Clone, Copy)]
struct PaletteColor {
    rgb: [i32; 3],
    tenths: i32,
}

/// The palette by how green its colors are, and by number among those as green.
struct ByGreen {
    colors: Vec<PaletteColor>,
    /// Where the colors at least as green as each amount begin.
    from: [usize; 256],
}

fn by_green() -> &'static ByGreen {
    static TABLE: std::sync::OnceLock<ByGreen> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut colors: Vec<PaletteColor> = (0..1400)
            .map(|tenths| PaletteColor {
                rgb: crate::color::rgb(f64::from(tenths) / 10.0).map(i32::from),
                tenths,
            })
            .collect();
        colors.sort_by_key(|c| (c.rgb[1], c.tenths));
        let from = std::array::from_fn(|g| colors.partition_point(|c| c.rgb[1] < g as i32));
        ByGreen { colors, from }
    })
}

/// [`approximate_rgb`]'s search, from the rounded channels.
///
/// The measure is a sum of three parts that are never below 0, and its part for green depends on
/// green alone. So the colors are tried outward from those as green as the input, and the search
/// ends where green alone is further than the best found: a tenth or so of the palette. The
/// distance is 0 for the very same RGB only, so the least distance, by the lowest number, is
/// also the exact match NetLogo looks for first.
fn nearest_color([r1, g1, b1]: [i64; 3]) -> f64 {
    let [r1, g1, b1] = [r1, g1, b1].map(|v| v as i32);
    let table = by_green();
    let mut best = (i32::MAX, 0);
    // Whether green alone doesn't rule out a color, which is then tried.
    let mut near = |c: &PaletteColor| {
        let [r2, g2, b2] = c.rgb;
        let (dr, dg, db) = (r1 - r2, g1 - g2, b1 - b2);
        let green = 4 * dg * dg;
        if green > best.0 {
            return false;
        }
        let mean = r1 + r2 / 2;
        let d = (((512 + mean) * dr * dr) >> 8) + green + (((767 - mean) * db * db) >> 8);
        best = best.min((d, c.tenths));
        true
    };
    let (less, more) = table.colors.split_at(table.from[g1 as usize]);
    let (mut less, mut more) = (less.iter().rev(), more.iter());
    let (mut down, mut up) = (true, true);
    while down || up {
        up = up && more.next().is_some_and(&mut near);
        down = down && less.next().is_some_and(&mut near);
    }
    f64::from(best.1) / 10.0
}

impl Machine<'_> {
    /// A color as red, green and blue: a color number's, or the first three of a list.
    fn color_rgb(&mut self, prim: Prim, value: &Value) -> Result<[f64; 3]> {
        match value {
            Value::Number(n) => {
                let c = crate::color::rgb(*n);
                Ok([f64::from(c[0]), f64::from(c[1]), f64::from(c[2])])
            }
            Value::List(items) if items.len() >= 3 => {
                let mut out = [0.0; 3];
                for (k, slot) in out.iter_mut().enumerate() {
                    *slot = match &items[k] {
                        Value::Number(n) => *n,
                        other => return Err(self.type_error(prim, "a number", other)),
                    };
                }
                Ok(out)
            }
            other => Err(Error::runtime(format!(
                "{} expected this input to be a number or list, but got {} instead",
                prim.name(),
                type_word(other)
            ))),
        }
    }

    pub(crate) fn eval_color(&mut self, prim: Prim, args: &[Node], env: Env) -> Result<Value> {
        let numbers = |v: [f64; 3]| Value::list(v.iter().map(|x| Value::Number(*x)).collect());
        Ok(match prim {
            Prim::BaseColors => Value::list(
                (0..14)
                    .map(|i| Value::Number(5.0 + 10.0 * f64::from(i)))
                    .collect(),
            ),
            Prim::Rgb => {
                let mut c = [0.0; 3];
                for (i, slot) in c.iter_mut().enumerate() {
                    *slot = self.number_arg(prim, args, i, env)?.clamp(0.0, 255.0);
                }
                numbers(c)
            }
            Prim::Hsb | Prim::ApproximateHsb => {
                let h = self.number_arg(prim, args, 0, env)?.clamp(0.0, 360.0);
                let s = self.number_arg(prim, args, 1, env)?.clamp(0.0, 100.0);
                let b = self.number_arg(prim, args, 2, env)?.clamp(0.0, 100.0);
                let c = hsb_to_rgb((h / 360.0) as f32, (s / 100.0) as f32, (b / 100.0) as f32);
                let c = [f64::from(c[0]), f64::from(c[1]), f64::from(c[2])];
                if prim == Prim::Hsb {
                    numbers(c)
                } else {
                    Value::Number(approximate_rgb(c))
                }
            }
            Prim::ExtractRgb => {
                let v = self.arg(args, 0, env)?;
                numbers(self.color_rgb(prim, &v)?)
            }
            Prim::ExtractHsb => {
                let v = self.arg(args, 0, env)?;
                let [r, g, b] = self.color_rgb(prim, &v)?;
                let [h, s, br] = rgb_to_hsb(r as i32, g as i32, b as i32);
                let place = |x: f64| super::math::round_places(x, 3);
                numbers([
                    place(f64::from(h) * 360.0),
                    place(f64::from(s) * 100.0),
                    place(f64::from(br) * 100.0),
                ])
            }
            Prim::ApproximateRgb => {
                let mut c = [0.0; 3];
                for (i, slot) in c.iter_mut().enumerate() {
                    *slot = self.number_arg(prim, args, i, env)?.clamp(0.0, 255.0);
                }
                Value::Number(approximate_rgb(c))
            }
            _ => unreachable!("{prim:?} is not a color reporter"),
        })
    }
}

/// The kind of a value as NetLogo names it in these messages: "a string", "a boolean".
fn type_word(v: &Value) -> &'static str {
    match v {
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Boolean(_) => "a boolean",
        Value::List(_) => "a list",
        Value::Nobody => "nobody",
        Value::AgentSet(_) => "an agentset",
        Value::Anonymous(_) => "an anonymous procedure",
        _ => "an agent",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_conversions() {
        assert_eq!(hsb_to_rgb(0.0, 1.0, 1.0), [255, 0, 0]);
        assert_eq!(hsb_to_rgb(120.0 / 360.0, 0.5, 0.5), [64, 128, 64]);
        assert_eq!(rgb_to_hsb(0, 0, 255), [240.0 / 360.0, 1.0, 1.0]);
    }

    /// The search without the table and the kept answer: every candidate's RGB worked out
    /// from its number.
    fn approximate_rgb_by_numbers(rgb: [f64; 3]) -> f64 {
        let [r1, g1, b1] =
            rgb.map(|v| (f64::from(v.clamp(0.0, 255.0) as f32) + 0.5).floor() as i64);
        let mut best = (100_000_000_i64, 0usize);
        for i in 0..1400 {
            let [r2, g2, b2] = crate::color::rgb(i as f64 / 10.0).map(i64::from);
            if (r1, g1, b1) == (r2, g2, b2) {
                return i as f64 / 10.0;
            }
            let mean = r1 + r2 / 2;
            let (dr, dg, db) = (r1 - r2, g1 - g2, b1 - b2);
            let d = (((512 + mean) * dr * dr) >> 8) + 4 * dg * dg + (((767 - mean) * db * db) >> 8);
            if d < best.0 {
                best = (d, i);
            }
        }
        best.1 as f64 / 10.0
    }

    /// Every color of a fine grid has the answer of a search through the whole palette in the
    /// order of its numbers.
    #[test]
    fn the_nearest_color_is_the_first_nearest_of_all() {
        let palette: Vec<[i64; 3]> = (0..1400)
            .map(|i| crate::color::rgb(f64::from(i) / 10.0).map(i64::from))
            .collect();
        let grid = |step: usize| (0..=255_i64).step_by(step);
        for r1 in grid(5) {
            for g1 in grid(3) {
                for b1 in grid(15) {
                    let distance = |&[r2, g2, b2]: &[i64; 3]| {
                        let mean = r1 + r2 / 2;
                        let (dr, dg, db) = (r1 - r2, g1 - g2, b1 - b2);
                        (((512 + mean) * dr * dr) >> 8)
                            + 4 * dg * dg
                            + (((767 - mean) * db * db) >> 8)
                    };
                    // The first of equals.
                    let nearest = (0..1400).min_by_key(|&i| distance(&palette[i])).unwrap();
                    assert_eq!(
                        nearest_color([r1, g1, b1]),
                        nearest as f64 / 10.0,
                        "{r1} {g1} {b1}"
                    );
                }
            }
        }
    }

    #[test]
    fn approximate_rgb_answers_as_the_search_by_numbers_did() {
        // A grid over the cube, each color asked twice in a row and again after another (the
        // kept answer), plus every palette color itself and inputs that round or clamp.
        let mut asked = Vec::new();
        for r in (0..=255).step_by(17) {
            for g in (0..=255).step_by(15) {
                for b in (0..=255).step_by(51) {
                    let c = [f64::from(r), f64::from(g), f64::from(b)];
                    asked.extend([c, c]);
                }
            }
        }
        for i in 0..1400 {
            let c = crate::color::rgb(f64::from(i) / 10.0).map(f64::from);
            asked.extend([c, [0.0, 0.0, 0.0], c]);
        }
        asked.extend([
            [-3.0, 300.0, 127.5],
            [12.49, 12.5, 254.6],
            [12.49, 12.5, 254.6],
        ]);
        for c in asked {
            assert_eq!(
                approximate_rgb(c).to_bits(),
                approximate_rgb_by_numbers(c).to_bits(),
                "{c:?}"
            );
        }
    }
}
