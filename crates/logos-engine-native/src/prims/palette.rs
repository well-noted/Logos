//! The `palette` extension NetLogo bundles: a color's red, green, blue, alpha, transparency,
//! hue, saturation and brightness, read and changed one at a time, color gradients, and
//! ColorBrewer's color schemes. What each primitive does is the
//! extension's documentation in NetLogo's manual; the arithmetic and the messages are from
//! research into the extension's source (the extension is under the MIT licence) and
//! NetLogo 7.0.4's answers, recorded in `crates/logos-native-bridge/tests/palette.rs`. The
//! schemes' colors (`schemes.txt`) are ColorBrewer's, by Cynthia Brewer, as NetLogo reports
//! them (`THIRD-PARTY-NOTICES.md`).

use std::sync::OnceLock;

use crate::code::Node;
use crate::eval::{Env, Error, Exec, Flow, Machine, Result};
use crate::value::{Agent, List, Value};

use super::Prim;
use super::colors::{hsb_to_rgb, rgb_to_hsb};

/// A part of a color the extension reads and changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Alpha,
    Transparency,
    Hue,
    Saturation,
    Brightness,
    Red,
    Green,
    Blue,
}

/// A primitive of the extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteOp {
    /// `palette:<part>-of color`.
    Of(Part),
    /// `color palette:with-<part> number`.
    With(Part),
    /// `palette:<part>`: the part of the agent's color.
    Get(Part),
    /// `palette:set-<part> number`: the agent's color with the part changed.
    Set(Part),
    ScaleGradient,
    ScaleGradientHsb,
    SchemeColors,
    ScaleScheme,
    /// `palette:scheme-dialog`: a window to pick a scheme in.
    SchemeDialog,
}

const PARTS: &[(&str, Part)] = &[
    ("alpha", Part::Alpha),
    ("transparency", Part::Transparency),
    ("hue", Part::Hue),
    ("saturation", Part::Saturation),
    ("brightness", Part::Brightness),
    ("r", Part::Red),
    ("g", Part::Green),
    ("b", Part::Blue),
];

impl PaletteOp {
    pub fn from_name(name: &str) -> Option<PaletteOp> {
        let rest = name.strip_prefix("palette:")?;
        let part = |p: &str| PARTS.iter().find(|(n, _)| *n == p).map(|(_, part)| *part);
        Some(match rest {
            "scale-gradient" => PaletteOp::ScaleGradient,
            "scale-gradient-hsb" => PaletteOp::ScaleGradientHsb,
            "scheme-colors" => PaletteOp::SchemeColors,
            "scale-scheme" => PaletteOp::ScaleScheme,
            "scheme-dialog" => PaletteOp::SchemeDialog,
            _ => {
                if let Some(p) = rest.strip_suffix("-of") {
                    PaletteOp::Of(part(p)?)
                } else if let Some(p) = rest.strip_prefix("with-") {
                    PaletteOp::With(part(p)?)
                } else if let Some(p) = rest.strip_prefix("set-") {
                    PaletteOp::Set(part(p)?)
                } else {
                    PaletteOp::Get(part(rest)?)
                }
            }
        })
    }

    /// The name, upper case as NetLogo writes it in messages.
    pub fn name(self) -> String {
        let part = |p: Part| {
            PARTS
                .iter()
                .find(|(_, q)| *q == p)
                .map(|(n, _)| *n)
                .unwrap_or_default()
        };
        let name = match self {
            PaletteOp::Of(p) => format!("{}-of", part(p)),
            PaletteOp::With(p) => format!("with-{}", part(p)),
            PaletteOp::Get(p) => part(p).to_owned(),
            PaletteOp::Set(p) => format!("set-{}", part(p)),
            PaletteOp::ScaleGradient => "scale-gradient".into(),
            PaletteOp::ScaleGradientHsb => "scale-gradient-hsb".into(),
            PaletteOp::SchemeColors => "scheme-colors".into(),
            PaletteOp::ScaleScheme => "scale-scheme".into(),
            PaletteOp::SchemeDialog => "scheme-dialog".into(),
        };
        format!("PALETTE:{}", name.to_ascii_uppercase())
    }
}

/// An error of the extension, which NetLogo shows with this prefix.
fn failed(message: impl Into<String>) -> Error {
    Error::runtime(format!("Extension exception: {}", message.into()))
}

/// A color as the extension holds it: red, green and blue, and alpha when the color has one.
#[derive(Debug, Clone, PartialEq)]
struct Rgba {
    rgb: [f64; 3],
    alpha: Option<f64>,
}

impl Rgba {
    fn alpha(&self) -> f64 {
        self.alpha.unwrap_or(255.0)
    }

    /// The color as a list: an alpha of 255 is left out, unless `keep` (a change of red, green
    /// or blue keeps the list as long as it was, and so does an agent's new alpha).
    fn value(&self, keep: bool) -> Value {
        let mut items: Vec<Value> = self.rgb.iter().map(|c| Value::Number(*c)).collect();
        if let Some(a) = self.alpha
            && (a != 255.0 || keep)
        {
            items.push(Value::Number(a));
        }
        Value::list(items)
    }

    /// Hue (0 to 360), saturation and brightness (0 to 100), as NetLogo's `extract-hsb`
    /// gives them: Java's conversion of the whole channels, to 3 places.
    fn hsb(&self) -> [f64; 3] {
        let [r, g, b] = self.rgb;
        let [h, s, br] = rgb_to_hsb(r as i32, g as i32, b as i32);
        let place = |x: f64| super::math::round_places(x, 3);
        [
            place(f64::from(h) * 360.0),
            place(f64::from(s) * 100.0),
            place(f64::from(br) * 100.0),
        ]
    }
}

/// The color of a NetLogo color number: its red, green and blue, with no alpha.
fn color_number(n: f64) -> Rgba {
    let c = crate::color::rgb(n);
    Rgba {
        rgb: [f64::from(c[0]), f64::from(c[1]), f64::from(c[2])],
        alpha: None,
    }
}

/// Red, green and blue from hue (0 to 360), saturation and brightness (0 to 100), by Java's
/// conversion.
fn from_hsb(h: f64, s: f64, b: f64) -> [f64; 3] {
    let c = hsb_to_rgb((h / 360.0) as f32, (s / 100.0) as f32, (b / 100.0) as f32);
    [f64::from(c[0]), f64::from(c[1]), f64::from(c[2])]
}

impl Machine<'_> {
    /// A color argument: a color number, or a list of red, green, blue and maybe alpha.
    fn palette_color(&self, v: &Value) -> Result<Rgba> {
        match v {
            Value::Number(n) => Ok(color_number(*n)),
            Value::List(items) => {
                rgba_list(items).ok_or_else(|| failed("Color must have a valid RGB List."))
            }
            other => Err(Error::runtime(format!(
                "expected a number or list, not {}",
                crate::dump::dump(self.world, other, true)
            ))),
        }
    }

    /// The color of the agent running the code: a turtle's or link's `color`, a patch's
    /// `pcolor`.
    fn agent_color(&self, op: PaletteOp, env: Env) -> Result<Value> {
        let var = self.color_var(op, env.agent)?;
        self.get_var(var, env.agent)
    }

    fn color_var(&self, op: PaletteOp, agent: Agent) -> Result<crate::code::AgentVar> {
        use crate::code::AgentVar;
        use crate::world::{LinkVar, PatchVar, TurtleVar};
        Ok(match agent {
            Agent::Turtle(_) => AgentVar::Turtle(TurtleVar::Color),
            Agent::Patch(_) => AgentVar::Patch(PatchVar::Pcolor),
            Agent::Link(_) => AgentVar::Link(LinkVar::Color),
            Agent::Observer => {
                return Err(Error::runtime(format!(
                    "You can't use {} in an observer context.",
                    PaletteOp::name(op)
                )));
            }
        })
    }

    /// `part` of a color.
    fn part_of(&self, c: &Rgba, part: Part) -> f64 {
        match part {
            Part::Alpha => c.alpha(),
            Part::Transparency => (1.0 - c.alpha() / 255.0) * 100.0,
            Part::Hue => c.hsb()[0],
            Part::Saturation => c.hsb()[1],
            Part::Brightness => c.hsb()[2],
            Part::Red => c.rgb[0],
            Part::Green => c.rgb[1],
            Part::Blue => c.rgb[2],
        }
    }

    /// A color with `part` changed to `v`.
    fn with_part(&self, c: &Rgba, part: Part, v: f64) -> Result<Rgba> {
        let mut out = c.clone();
        match part {
            Part::Alpha => {
                if !(0.0..=255.0).contains(&v) {
                    return Err(failed("Alpha must be in the range from 0 to 255."));
                }
                out.alpha = Some(v);
            }
            Part::Transparency => {
                let a = (1.0 - v / 100.0) * 255.0;
                if !(0.0..=255.0).contains(&a) {
                    return Err(failed("Transparency must be in the range from 0 to 100."));
                }
                out.alpha = Some(a);
            }
            Part::Hue | Part::Saturation | Part::Brightness => {
                let mut hsb = c.hsb();
                match part {
                    Part::Hue => {
                        let mut h = v;
                        while h < 0.0 {
                            h += 360.0;
                        }
                        while h >= 360.0 {
                            h -= 360.0;
                        }
                        hsb[0] = h;
                    }
                    Part::Saturation => hsb[1] = v.clamp(0.0, 100.0),
                    _ => hsb[2] = v.clamp(0.0, 100.0),
                }
                out.rgb = from_hsb(hsb[0], hsb[1], hsb[2]);
            }
            Part::Red | Part::Green | Part::Blue => {
                if !(0.0..=255.0).contains(&v) {
                    return Err(failed("Value must be in the range from 0 to 255."));
                }
                let i = match part {
                    Part::Red => 0,
                    Part::Green => 1,
                    _ => 2,
                };
                out.rgb[i] = v;
            }
        }
        Ok(out)
    }

    pub(crate) fn exec_palette(&mut self, op: PaletteOp, args: &[Node], env: Env) -> Exec {
        if op == PaletteOp::SchemeDialog {
            // The dialog is NetLogo's window; code running with no window to show it in cannot
            // ask (NetLogo's own headless run fails with a Java class cast).
            return Err(failed("palette:scheme-dialog needs the NetLogo window"));
        }
        let PaletteOp::Set(part) = op else {
            return Err(Error::runtime(format!(
                "{} is a reporter, not a command",
                op.name()
            )));
        };
        let prim = Prim::Palette(op);
        let v = self.number_arg(prim, args, 0, env)?;
        if matches!(env.agent, Agent::Patch(_)) {
            match part {
                Part::Alpha => return Err(failed("Alpha for 2D patches cannot be changed.")),
                Part::Transparency => {
                    return Err(failed("Transparency for 2D patches cannot be changed."));
                }
                _ => {}
            }
        }
        let var = self.color_var(op, env.agent)?;
        let current = self.get_var(var, env.agent)?;
        let c = self.palette_color(&current)?;
        let changed = self.with_part(&c, part, v)?;
        // An agent's new alpha stays in its color even at 255 (recorded).
        let keep = is_rgb(part) || matches!(part, Part::Alpha | Part::Transparency);
        self.set_var(var, env.agent, changed.value(keep))?;
        Ok(Flow::Next)
    }

    pub(crate) fn eval_palette(&mut self, op: PaletteOp, args: &[Node], env: Env) -> Result<Value> {
        let prim = Prim::Palette(op);
        Ok(match op {
            PaletteOp::Of(part) => {
                let v = self.arg(args, 0, env)?;
                let c = self.palette_color(&v)?;
                Value::Number(self.part_of(&c, part))
            }
            PaletteOp::With(part) => {
                let v = self.arg(args, 0, env)?;
                let c = self.palette_color(&v)?;
                let n = self.number_arg(prim, args, 1, env)?;
                self.with_part(&c, part, n)?.value(is_rgb(part))
            }
            PaletteOp::Get(part) => {
                let v = self.agent_color(op, env)?;
                let mut c = self.palette_color(&v)?;
                // An agent's alpha is read as a whole number, its other parts as they are
                // (recorded).
                c.alpha = c.alpha.map(f64::trunc);
                Value::Number(self.part_of(&c, part))
            }
            PaletteOp::Set(_) | PaletteOp::SchemeDialog => {
                return Err(Error::runtime(format!(
                    "{} is a command, not a reporter",
                    op.name()
                )));
            }
            PaletteOp::ScaleGradient | PaletteOp::ScaleGradientHsb => {
                let list = self.list_arg(prim, args, 0, env)?;
                let v = self.number_arg(prim, args, 1, env)?;
                let lo = self.number_arg(prim, args, 2, env)?;
                let hi = self.number_arg(prim, args, 3, env)?;
                let rgb = if op == PaletteOp::ScaleGradient {
                    scale_gradient(&list, v, lo, hi)?
                } else {
                    scale_gradient_hsb(&list, v, lo, hi)?
                };
                Value::list(rgb.iter().map(|c| Value::Number(*c)).collect())
            }
            PaletteOp::SchemeColors => {
                let kind = self.string_arg(prim, args, 0, env)?;
                let name = self.string_arg(prim, args, 1, env)?;
                let n = self.number_arg(prim, args, 2, env)?;
                let colors = scheme(&kind, &name, n)?;
                Value::list(colors.iter().map(|c| rgb_value(*c)).collect())
            }
            PaletteOp::ScaleScheme => {
                let kind = self.string_arg(prim, args, 0, env)?;
                let name = self.string_arg(prim, args, 1, env)?;
                let n = self.number_arg(prim, args, 2, env)?;
                let v = self.number_arg(prim, args, 3, env)?;
                let lo = self.number_arg(prim, args, 4, env)?;
                let hi = self.number_arg(prim, args, 5, env)?;
                let colors = scheme(&kind, &name, n)?;
                let i = scheme_index(colors.len(), v, lo, hi);
                rgb_value(colors[i])
            }
        })
    }
}

fn is_rgb(part: Part) -> bool {
    matches!(part, Part::Red | Part::Green | Part::Blue)
}

fn rgb_value(c: [u8; 3]) -> Value {
    Value::list(c.iter().map(|x| Value::Number(f64::from(*x))).collect())
}

/// A list color: three or four numbers from 0 to 255.
fn rgba_list(items: &List) -> Option<Rgba> {
    if !(3..=4).contains(&items.len()) {
        return None;
    }
    let mut n = [0.0; 4];
    for (slot, item) in n.iter_mut().zip(items.iter()) {
        match item {
            Value::Number(x) if (0.0..=255.0).contains(x) => *slot = *x,
            _ => return None,
        }
    }
    Some(Rgba {
        rgb: [n[0], n[1], n[2]],
        alpha: (items.len() == 4).then_some(n[3]),
    })
}

/// Where `v` falls between `lo` and `hi`, from 0 to 1; reversed when `hi` is below `lo`
/// (research).
fn fraction(v: f64, lo: f64, hi: f64) -> f64 {
    if lo > hi {
        if v < hi {
            1.0
        } else if v > lo {
            0.0
        } else {
            (lo - v) / (lo - hi)
        }
    } else if v > hi {
        1.0
    } else if v < lo {
        0.0
    } else {
        (v - lo) / (hi - lo)
    }
}

/// Java's `Math.round` of a double, as an `int`: NaN is 0.
fn java_round(x: f64) -> i64 {
    if x.is_nan() {
        0
    } else {
        (x + 0.5).floor() as i64
    }
}

/// The place in a gradient table of `n` colors, 256 steps from each color to the next, that
/// a fraction falls on (research).
fn table_index(n: usize, f: f64) -> i64 {
    let last = if n < 3 {
        255.0
    } else {
        255.0 + 256.0 * (n as f64 - 2.0)
    };
    java_round(f * last)
}

fn scale_gradient(list: &List, v: f64, lo: f64, hi: f64) -> Result<[f64; 3]> {
    let mut colors = Vec::with_capacity(list.len());
    for item in list.iter() {
        colors.push(match item {
            Value::Number(n) => color_number(*n).rgb,
            Value::List(items) => gradient_rgb(items)?,
            _ => return Err(failed("Color must have a valid RGB List.")),
        });
    }
    let i = table_index(colors.len(), fraction(v, lo, hi));
    let (pair, step) = table_place(colors.len(), i)?;
    Ok(gradient_step(colors[pair], colors[pair + 1], step))
}

/// Where place `i` of a table of 256 steps between each two of `n` colors is: the pair, and
/// the step from the first of them. With fewer than two colors the extension's table is
/// empty, and its message says so.
fn table_place(n: usize, i: i64) -> Result<(usize, usize)> {
    if n < 2 {
        return Err(failed(format!(
            "Please e-mail send this error to bugs@ccl.northwestern.eduIndex {i} out of bounds for length 0"
        )));
    }
    Ok(((i / 256) as usize, (i % 256) as usize))
}

/// A gradient's list color: red, green and blue, any alpha left out, each from 0 to 255.
fn gradient_rgb(items: &List) -> Result<[f64; 3]> {
    if !matches!(items.len(), 3 | 4) {
        return Err(failed(format!(
            "An rgb list must contain 3 numbers 0-255one of your rgb lists contains {}numbers",
            items.len()
        )));
    }
    let mut out = [0.0; 3];
    for (slot, item) in out.iter_mut().zip(items.iter()) {
        if let Value::Number(x) = item {
            if !(0.0..=255.0).contains(x) {
                return Err(failed("RGB values must be 0-255"));
            }
            *slot = *x;
        }
    }
    Ok(out)
}

/// Step `x` of 256 from `a` to `b`, as NetLogo's recorded gradients have it: each channel
/// `a + (b - a) * x / 256` in single precision, cut to a whole number (the channels are whole
/// numbers first).
fn gradient_step(a: [f64; 3], b: [f64; 3], x: usize) -> [f64; 3] {
    let rel = x as f32 / 256.0;
    let mut out = [0.0; 3];
    for k in 0..3 {
        let (a, b) = (a[k] as i32, b[k] as i32);
        out[k] = f64::from((a as f32 + (b - a) as f32 * rel) as i32);
    }
    out
}

fn scale_gradient_hsb(list: &List, v: f64, lo: f64, hi: f64) -> Result<[f64; 3]> {
    let mut colors: Vec<[f64; 3]> = Vec::with_capacity(list.len());
    for item in list.iter() {
        let Value::List(items) = item else {
            return Err(failed(
                "Detected double as input, must input HSB lists for scale-gradient-hsb",
            ));
        };
        if items.len() != 3 {
            return Err(failed("HSB must have three elements"));
        }
        let mut hsb = [0.0; 3];
        for (k, (slot, item)) in hsb.iter_mut().zip(items.iter()).enumerate() {
            let Value::Number(x) = item else {
                return Err(failed("HSB must have three elements"));
            };
            let (top, what) = match k {
                0 => (360.0, "Hue must be in the range from 0 to 360"),
                1 => (100.0, "Saturation must be in the range from 0 to 100"),
                _ => (100.0, "Brightness must be in the range from 0 to 100"),
            };
            if !(0.0..=top).contains(x) {
                return Err(failed(what));
            }
            *slot = *x;
        }
        colors.push(hsb);
    }
    let i = table_index(colors.len(), fraction(v, lo, hi));
    let (pair, step) = table_place(colors.len(), i)?;
    let hsb = hsb_step(colors[pair], colors[pair + 1], step);
    Ok(from_hsb(hsb[0], hsb[1], hsb[2]))
}

/// Step `x` of 256 from `a` to `b` in HSB, as the extension makes its table (research): the hue the shorter way around the circle (the direct way when the two are equally
/// long), each step adding a 255th of the way to the last step's values, the hue brought back
/// into 0 to 360 and saturation and brightness into 0 to 100 after each step.
fn hsb_step(a: [f64; 3], b: [f64; 3], x: usize) -> [f64; 3] {
    let direct = b[0] - a[0];
    let dh = if b[0] > a[0] {
        if 360.0 - direct < direct {
            direct - 360.0
        } else {
            direct
        }
    } else if 360.0 + direct < -direct {
        direct + 360.0
    } else {
        direct
    };
    let steps = 255.0;
    let d = [dh / steps, (b[1] - a[1]) / steps, (b[2] - a[2]) / steps];
    let mut c = a;
    for _ in 0..x {
        c[0] += d[0];
        if c[0] >= 360.0 {
            c[0] -= 360.0;
        } else if c[0] < 0.0 {
            c[0] += 360.0;
        }
        c[1] = (c[1] + d[1]).clamp(0.0, 100.0);
        c[2] = (c[2] + d[2]).clamp(0.0, 100.0);
    }
    c
}

/// ColorBrewer's schemes as NetLogo reports them: kind, name and colors (`schemes.txt`).
type Scheme = (&'static str, &'static str, Vec<[u8; 3]>);

fn schemes() -> &'static [Scheme] {
    static SCHEMES: OnceLock<Vec<Scheme>> = OnceLock::new();
    SCHEMES.get_or_init(|| {
        include_str!("schemes.txt")
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| {
                let mut words = l.split(' ');
                let kind = words.next().expect("a kind");
                let name = words.next().expect("a name");
                let numbers: Vec<u8> = words.map(|w| w.parse().expect("a channel")).collect();
                let colors = numbers.chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
                (kind, name, colors)
            })
            .collect()
    })
}

/// A scheme of `n` colors, with the extension's messages (fewer than 3 colors first, then an
/// unknown kind or name), more colors than the scheme has (its count of tables, as the extension says it).
fn scheme(kind: &str, name: &str, n: f64) -> Result<&'static [[u8; 3]]> {
    let n = n as i32;
    let tables: Vec<&Scheme> = schemes()
        .iter()
        .filter(|(k, nm, _)| *k == kind && *nm == name)
        .collect();
    if n < 3 {
        return Err(failed(format!(
            "The minimum size of a color classes is 3 but your thrid argument is {n}"
        )));
    }
    if tables.is_empty() {
        return Err(failed(
            "Scheme Type must be Sequential, Divergent, or Qualitative",
        ));
    }
    tables
        .iter()
        .find(|(_, _, colors)| colors.len() as i32 == n)
        .map(|(_, _, colors)| colors.as_slice())
        .ok_or_else(|| {
            failed(format!(
                "{name} has a maximum of {} colors, but you have requested {n}",
                tables.len()
            ))
        })
}

/// The colors of a scheme as list colors, for `palette:scale-scheme` with the scheme written in
/// the code; `None` where [`scheme`] has an error.
pub(crate) fn scheme_values(kind: &str, name: &str, n: f64) -> Option<Box<[Value]>> {
    let colors = scheme(kind, name, n).ok()?;
    Some(colors.iter().map(|c| rgb_value(*c)).collect())
}

/// The color of a scheme of `n` colors that `v` falls on: the range from `lo` to `hi` cut
/// into `n` classes of one width, `v` at or below `lo` in the first and past `hi` in the last;
/// the other way round when `hi` is below `lo` (research).
pub(crate) fn scheme_index(n: usize, v: f64, lo: f64, hi: f64) -> usize {
    let last = n - 1;
    let width = (hi - lo).abs() / n as f64;
    let distance = if hi >= lo {
        if v <= lo {
            return 0;
        }
        if v > hi {
            return last;
        }
        v - lo
    } else {
        if v > lo {
            return 0;
        }
        if v < hi {
            return last;
        }
        lo - v
    };
    ((distance / width).floor() as usize).min(last)
}
