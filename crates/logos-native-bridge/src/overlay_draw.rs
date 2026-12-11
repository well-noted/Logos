//! A model's vector view overlays (`; @view-overlay NAME vector X Y option=value...`,
//! docs/view-overlays.md) drawn into the run recorder's frames, in Rust, as the app's view draws
//! them (`app/src/overlays.ts`: `VectorLayer`, `vectorSettings`, `strokeSegments`).
//!
//! # What is the same as the app
//!
//! The declaration and its options (`max`, `speed`, `particles`, `color`, `show`); a heading
//! overlay's two parts, `speed * sin heading` and `speed * cos heading`; the field read
//! between the four nearest patch centers, and a patch with no value (NaN) taking the nearest
//! one's; particles that live 1 to 3 seconds, move `speed * field / max` patches a second, and
//! start again when they leave the world, die of age or sit in no wind; the streak's width
//! (`max(1, 0.14 * patch size in pixels)`, round ends), its color, and four strengths drawn at
//! alpha `0.3 + 0.7 * (b + 1) / 4`; the overlay drawn only while its `show` reporter reports
//! true. The count of particles is `round(particles * patches)`, at least 1 and at most 4000.
//!
//! # What is different, and why
//!
//! The app moves the particles by the wall clock and lets the canvas fade what was drawn a
//! second ago to a hundredth. A recording has no wall clock (a recording of the same run must
//! be the same bytes), so:
//!
//! * the particles move by the recording's own time: each recorded frame moves them `1 / fps`
//!   seconds on, the time the frame is shown for, whatever the time between the model's
//!   displays was;
//! * the fade is drawn into each frame: a particle's last 0.3 seconds of travel, in three
//!   pieces of 0.1 seconds at the alpha the canvas's fade leaves them (`0.01^t` at the
//!   piece's middle: 0.79, 0.50, 0.32);
//! * the particles' places come from a generator of the painter's own (splitmix64, seeded by
//!   the overlay's name), never the model's, so a frame is a function of the field samples
//!   and the frames before it;
//! * a new sample takes the place of the old at once (the app blends over a third of a second
//!   at most), and an overlay whose `show` turns false is gone from the next frame (the app
//!   fades it out in a third of a second).
//!
//! Scalar overlays (heat maps) are not drawn.

use std::collections::BTreeMap;

use logos_engine_native::Value;
use tiny_skia::{Color, IntSize, LineCap, Paint, PathBuilder, Pixmap, Stroke, Transform};

const TAG: &str = "@view-overlay";
const LEGACY_TAG: &str = "@logos:overlay";

/// The world's patch bounds, as the sample's fields are laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub min_pxcor: i32,
    pub max_pxcor: i32,
    pub min_pycor: i32,
    pub max_pycor: i32,
}

impl Bounds {
    fn width(&self) -> usize {
        (self.max_pxcor - self.min_pxcor + 1).max(0) as usize
    }
    fn height(&self) -> usize {
        (self.max_pycor - self.min_pycor + 1).max(0) as usize
    }
}

/// One declared vector overlay.
#[derive(Debug, Clone, PartialEq)]
pub struct Def {
    pub name: String,
    /// The two patch values (for a heading overlay, the heading and the speed).
    pub values: [String; 2],
    pub heading: bool,
    pub options: BTreeMap<String, String>,
}

/// The vector and heading overlays a model's code declares (the others, and lines that can't
/// be read, are left out: the app notes them in the view's corner).
pub fn parse(code: &str) -> Vec<Def> {
    let mut out: Vec<Def> = Vec::new();
    for line in code.lines() {
        let t = line.trim_start();
        if !t.starts_with(';') {
            continue;
        }
        let after = t.trim_start_matches(';').trim_start();
        let Some(rest) = after
            .strip_prefix(TAG)
            .or_else(|| after.strip_prefix(LEGACY_TAG))
        else {
            continue;
        };
        if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let mut words = rest.split_whitespace();
        let (Some(name), Some(kind)) = (words.next(), words.next()) else {
            continue;
        };
        let heading = match kind.to_ascii_lowercase().as_str() {
            "vector" => false,
            "heading" => true,
            _ => continue,
        };
        let mut values = Vec::new();
        let mut options = BTreeMap::new();
        let mut bad = false;
        for w in words {
            if let Some((k, v)) = w.split_once('=') {
                options.insert(k.to_ascii_lowercase(), v.to_string());
            } else if w.contains(['[', ']', '(', ')', '"']) {
                bad = true;
            } else {
                values.push(w.to_string());
            }
        }
        if bad || values.len() != 2 || out.iter().any(|d| d.name == name) {
            continue;
        }
        let second = values.pop().unwrap();
        let first = values.pop().unwrap();
        out.push(Def {
            name: name.to_string(),
            values: [first, second],
            heading,
            options,
        });
    }
    out
}

impl Def {
    /// The two reporters that give the field's parts, a value per patch row by row from the
    /// top-left patch.
    fn reporters(&self) -> [String; 2] {
        let per_patch = |e: &str| format!("map [ p -> [ {e} ] of p ] sort patches");
        let [a, b] = &self.values;
        if self.heading {
            [
                per_patch(&format!("({b}) * sin ({a})")),
                per_patch(&format!("({b}) * cos ({a})")),
            ]
        } else {
            [per_patch(a), per_patch(b)]
        }
    }
}

/// A number option, or the default when it is missing or not a positive number.
fn number_option(o: &BTreeMap<String, String>, name: &str, default: f64) -> f64 {
    o.get(name)
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(default)
}

/// How many particles a world of `patches` gets.
fn particle_count(o: &BTreeMap<String, String>, patches: usize) -> usize {
    ((number_option(o, "particles", 0.5) * patches as f64).round() as usize).clamp(1, 4000)
}

/// A CSS color: `#rgb`, `#rrggbb` or a common name; white when it isn't one.
fn css_color(s: &str) -> (u8, u8, u8) {
    let s = s.trim().to_ascii_lowercase();
    if let Some(hex) = s.strip_prefix('#') {
        let digit = |c: char| c.to_digit(16).map(|d| d as u8);
        let ds: Option<Vec<u8>> = hex.chars().map(digit).collect();
        if let Some(ds) = ds {
            match ds.len() {
                3 => return (ds[0] * 17, ds[1] * 17, ds[2] * 17),
                6 => {
                    return (ds[0] * 16 + ds[1], ds[2] * 16 + ds[3], ds[4] * 16 + ds[5]);
                }
                _ => {}
            }
        }
        return (255, 255, 255);
    }
    match s.as_str() {
        "black" => (0, 0, 0),
        "red" => (255, 0, 0),
        "green" => (0, 128, 0),
        "lime" => (0, 255, 0),
        "blue" => (0, 0, 255),
        "yellow" => (255, 255, 0),
        "orange" => (255, 165, 0),
        "cyan" | "aqua" => (0, 255, 255),
        "magenta" | "fuchsia" => (255, 0, 255),
        "gray" | "grey" => (128, 128, 128),
        "brown" => (165, 42, 42),
        "purple" => (128, 0, 128),
        "pink" => (255, 192, 203),
        _ => (255, 255, 255),
    }
}

/// A vector field over the world.
#[derive(Debug, Clone, PartialEq)]
struct Field {
    bounds: Bounds,
    u: Vec<f32>,
    v: Vec<f32>,
}

impl Field {
    /// The field at a point in patch coordinates, read between the four nearest patch
    /// centers; `None` outside the world or where there is no value.
    fn at(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let (pw, ph) = (self.bounds.width(), self.bounds.height());
        let cx = x - f64::from(self.bounds.min_pxcor);
        let cy = f64::from(self.bounds.max_pycor) - y;
        if cx < -0.5 || cy < -0.5 || cx > pw as f64 - 0.5 || cy > ph as f64 - 0.5 {
            return None;
        }
        let gx = cx.clamp(0.0, (pw - 1) as f64);
        let gy = cy.clamp(0.0, (ph - 1) as f64);
        let (x0, y0) = (gx.floor() as usize, gy.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(pw - 1), (y0 + 1).min(ph - 1));
        let (tx, ty) = (gx - x0 as f64, gy - y0 as f64);
        let lerp = |a: &[f32]| {
            let g = |x: usize, y: usize| f64::from(a[y * pw + x]);
            (g(x0, y0) * (1.0 - tx) + g(x1, y0) * tx) * (1.0 - ty)
                + (g(x0, y1) * (1.0 - tx) + g(x1, y1) * tx) * ty
        };
        let (mut u, mut v) = (lerp(&self.u), lerp(&self.v));
        if u.is_nan() || v.is_nan() {
            let n = (gy.round() as usize) * pw + gx.round() as usize;
            u = f64::from(self.u[n]);
            v = f64::from(self.v[n]);
            if u.is_nan() || v.is_nan() {
                return None;
            }
        }
        Some((u, v))
    }

    fn max_magnitude(&self) -> f64 {
        self.u
            .iter()
            .zip(&self.v)
            .map(|(u, v)| f64::from(*u).hypot(f64::from(*v)))
            .filter(|m| !m.is_nan())
            .fold(0.0, f64::max)
    }
}

/// A generator that is the painter's own: splitmix64.
struct Rng(u64);

impl Rng {
    fn seeded(name: &str) -> Rng {
        // FNV-1a of the name.
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in name.bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        Rng(h)
    }

    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The particles of one overlay (`VectorLayer` in the app).
struct Layer {
    options: BTreeMap<String, String>,
    xs: Vec<f64>,
    ys: Vec<f64>,
    ages: Vec<f64>,
    lives: Vec<f64>,
    rng: Rng,
    field: Option<Field>,
    max: f64,
}

/// A streak: where it was, where it is, and the field's strength there over `max` (0 to 1).
struct Segment {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    strength: f64,
}

impl Layer {
    fn new(name: &str, options: BTreeMap<String, String>, count: usize) -> Layer {
        Layer {
            options,
            xs: vec![0.0; count],
            ys: vec![0.0; count],
            ages: vec![0.0; count],
            lives: vec![0.0; count],
            rng: Rng::seeded(name),
            field: None,
            max: 0.0,
        }
    }

    fn set_field(&mut self, f: Field) {
        let same = self.field.as_ref().is_some_and(|o| o.bounds == f.bounds);
        let fixed = number_option(&self.options, "max", 0.0);
        self.max = if fixed > 0.0 {
            fixed
        } else {
            f.max_magnitude()
        };
        self.field = Some(f);
        if !same {
            for i in 0..self.xs.len() {
                self.respawn(i, true);
            }
        }
    }

    fn respawn(&mut self, i: usize, any_age: bool) {
        let Some(f) = &self.field else {
            return;
        };
        let (pw, ph) = (f.bounds.width() as f64, f.bounds.height() as f64);
        let (min_px, max_py) = (f64::from(f.bounds.min_pxcor), f64::from(f.bounds.max_pycor));
        self.xs[i] = min_px - 0.5 + self.rng.next() * pw;
        self.ys[i] = max_py + 0.5 - self.rng.next() * ph;
        self.lives[i] = 1.0 + self.rng.next() * 2.0;
        self.ages[i] = if any_age {
            self.rng.next() * self.lives[i]
        } else {
            0.0
        };
    }

    /// Moves the particles `dt` seconds on.
    fn step(&mut self, dt: f64) {
        let speed = number_option(&self.options, "speed", 6.0);
        let max = self.max;
        for i in 0..self.xs.len() {
            self.ages[i] += dt;
            let at = if max > 0.0 {
                self.field
                    .as_ref()
                    .and_then(|f| f.at(self.xs[i], self.ys[i]))
            } else {
                None
            };
            let strength = at.map_or(0.0, |(u, v)| u.hypot(v) / max);
            let Some((u, v)) = at else {
                self.respawn(i, false);
                continue;
            };
            if self.ages[i] > self.lives[i] || strength < 1e-6 {
                self.respawn(i, false);
                continue;
            }
            self.xs[i] += (u / max) * speed * dt;
            self.ys[i] += (v / max) * speed * dt;
        }
    }

    /// Each particle's trail over the last `seconds` to `from` seconds ago, as if it had come
    /// along the field.
    fn trails(&self, from: f64, seconds: f64) -> Vec<Segment> {
        let mut out = Vec::new();
        let speed = number_option(&self.options, "speed", 6.0);
        let Some(f) = &self.field else {
            return out;
        };
        if self.max <= 0.0 {
            return out;
        }
        for i in 0..self.xs.len() {
            let Some((u, v)) = f.at(self.xs[i], self.ys[i]) else {
                continue;
            };
            let strength = u.hypot(v) / self.max;
            if strength < 1e-6 {
                continue;
            }
            let (t0, t1) = (from.min(self.ages[i]), seconds.min(self.ages[i]));
            if t1 <= t0 {
                continue;
            }
            let (dx, dy) = (u / self.max * speed, v / self.max * speed);
            let (x, y) = (self.xs[i], self.ys[i]);
            out.push(Segment {
                x0: x - dx * t1,
                y0: y - dy * t1,
                x1: x - dx * t0,
                y1: y - dy * t0,
                strength: strength.min(1.0),
            });
        }
        out
    }
}

/// What a sample of the overlays says: for each declared overlay, whether it is shown and its
/// field.
struct Sample {
    shown: bool,
    field: Option<Field>,
}

/// The overlays of a model, drawn into the frames of a recording.
pub struct Painter {
    defs: Vec<Def>,
    layers: BTreeMap<String, Layer>,
    samples: Vec<Sample>,
}

/// A reporter's value: `Err` with a message when it can't be had.
pub type Report<'a> = dyn FnMut(&str) -> Result<Value, String> + 'a;

impl Painter {
    /// The painter for the overlays `code` declares, `None` when it declares none.
    pub fn new(code: &str) -> Option<Painter> {
        let defs = parse(code);
        (!defs.is_empty()).then(|| Painter {
            defs,
            layers: BTreeMap::new(),
            samples: Vec::new(),
        })
    }

    pub fn defs(&self) -> &[Def] {
        &self.defs
    }

    /// Samples every overlay with `report`, which must leave the model's random numbers as
    /// they were (`AtDisplay::report` does).
    pub fn sample(&mut self, bounds: Bounds, report: &mut Report) {
        let patches = bounds.width() * bounds.height();
        self.samples = self
            .defs
            .iter()
            .map(|d| {
                let shown = match d.options.get("show") {
                    None => true,
                    Some(r) => matches!(report(r), Ok(Value::Boolean(true))),
                };
                if !shown {
                    return Sample { shown, field: None };
                }
                let [ru, rv] = d.reporters();
                let column = |r: &str, report: &mut Report| -> Option<Vec<f32>> {
                    let Ok(Value::List(list)) = report(r) else {
                        return None;
                    };
                    (list.len() == patches).then(|| {
                        list.iter()
                            .map(|v| match v {
                                Value::Number(n) => *n as f32,
                                _ => f32::NAN,
                            })
                            .collect()
                    })
                };
                let u = column(&ru, report);
                let v = column(&rv, report);
                Sample {
                    shown,
                    field: u.zip(v).map(|(u, v)| Field { bounds, u, v }),
                }
            })
            .collect();
    }

    /// Draws the overlays of the last sample over `rgba` (`width` by `height`, premultiplied,
    /// opaque), moving the particles `dt` seconds on. Nothing is drawn without a sample.
    pub fn paint(&mut self, rgba: Vec<u8>, width: u32, height: u32, dt: f64) -> Vec<u8> {
        let samples = std::mem::take(&mut self.samples);
        if samples.is_empty() {
            return rgba;
        }
        let Some(size) = IntSize::from_wh(width, height) else {
            return rgba;
        };
        if rgba.len() != width as usize * height as usize * 4 {
            return rgba;
        }
        let Some(mut pixmap) = Pixmap::from_vec(rgba, size) else {
            return Vec::new();
        };
        let mut live = Vec::new();
        for (d, s) in self.defs.iter().zip(samples) {
            let Some(field) = s.field.filter(|_| s.shown) else {
                continue;
            };
            let patches = field.bounds.width() * field.bounds.height();
            let count = particle_count(&d.options, patches);
            let stale = self
                .layers
                .get(&d.name)
                .is_none_or(|l| l.xs.len() != count || l.options != d.options);
            if stale {
                self.layers.insert(
                    d.name.clone(),
                    Layer::new(&d.name, d.options.clone(), count),
                );
            }
            let layer = self.layers.get_mut(&d.name).unwrap();
            let bounds = field.bounds;
            layer.set_field(field);
            layer.step(dt);
            live.push(d.name.clone());
            // Three pieces of the last 0.3 seconds, fainter the older.
            let (sx, sy) = (
                f64::from(width) / bounds.width() as f64,
                f64::from(height) / bounds.height() as f64,
            );
            let to_px = |x: f64, y: f64| {
                (
                    ((x - (f64::from(bounds.min_pxcor) - 0.5)) * sx) as f32,
                    ((f64::from(bounds.max_pycor) + 0.5 - y) * sy) as f32,
                )
            };
            let (r, g, b) = css_color(d.options.get("color").map_or("white", String::as_str));
            let stroke = Stroke {
                width: (sx.min(sy) * 0.14).max(1.0) as f32,
                line_cap: LineCap::Round,
                ..Stroke::default()
            };
            for k in 0..3 {
                let (from, to) = (f64::from(k) * 0.1, f64::from(k + 1) * 0.1);
                let fade = 0.01f64.powf((from + to) / 2.0);
                let segments = layer.trails(from, to);
                for bucket in 0..4 {
                    let mut pb = PathBuilder::new();
                    for s in &segments {
                        if ((s.strength * 4.0).floor() as usize).min(3) != bucket {
                            continue;
                        }
                        let (a, b) = (to_px(s.x0, s.y0), to_px(s.x1, s.y1));
                        pb.move_to(a.0, a.1);
                        pb.line_to(b.0, b.1);
                    }
                    let Some(path) = pb.finish() else {
                        continue;
                    };
                    let alpha = fade * (0.3 + 0.7 * ((bucket + 1) as f64 / 4.0));
                    let mut paint = Paint::default();
                    paint.set_color(Color::from_rgba8(r, g, b, (alpha * 255.0).round() as u8));
                    paint.anti_alias = true;
                    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
                }
            }
        }
        // An overlay that isn't shown starts again when it comes back.
        self.layers.retain(|name, _| live.contains(name));
        pixmap.take()
    }
}
