//! The `import-a` extension's primitives: `import-drawing`, `import-pcolors`,
//! `import-pcolors-rgb` and `import-world` from data instead of a file, as a model reads its
//! bundled files with `resource:get` (Mammoths, Bug Hunt Camouflage) or a file the user picks
//! with `fetch:user-file-async` (Calorimetry). An image comes as Base64 text, a world file as
//! its text. What each primitive does is the extension's documentation (its README; the
//! extension is in the public domain) and the answers NetLogo 7.0.4 gives with import-a 1.1.0
//! (`crates/logos-native-bridge/tests/import_a.rs`); no code taken. As observed there:
//! the Base64 may follow a `data:` prefix and may lack its `=` padding, but not have spaces or
//! line breaks in it; text that isn't Base64, or isn't an image, fails with one message (for
//! the drawing NetLogo's job thread fails instead, which ends its workspace); a world file
//! that isn't one clears the world without an error, as `import-world` does.
//!
//! The patches take an image scaled differently from `import-pcolors`'s file: each patch
//! takes one pixel's color, unblended ([`axis_fit`]). Images whose every pixel has its own
//! color, imported in NetLogo 7.0.4 into worlds of 97 by 97, 41 by 26, 11 by 7 patches and
//! the Mammoths map (640 by 626 pixels), gave the rule, one axis at a time. An axis of `n`
//! pixels is `w = n * scale` patches long, `scale` the single-precision fit of the image to the
//! world; it starts `off = (world - w) / 2` patches in, and the patches `floor(off)` up to (not
//! including) `floor(off + w)`, `d` of them, are painted (those outside the world are not).
//! Patch `q` of them (from the top left) takes pixel `floor(q * n / d + m / 2)` when `m`, the
//! whole part of `n / d`, is even, and `(q + 1) * n / d - (m + 1) / 2` (whole division) when
//! it is odd. That matched every axis recorded in `tests/data/import_a.json` (the bridge test's
//! 14 axes, which include the 40 by 20 image shrunk into 11 by 7)
//! and 295 of the 314 images in `import_a_axes.txt` (worlds of 97 by 97, 41 by 26 and 11 by 7
//! patches, the Mammoths map among them). The pixel rule is the closest closed form found, not
//! NetLogo's own: it reproduces every probe, but why `m`'s parity matters is not known.
//!
//! The 19 images it does not reproduce (marked `!` in the data, and `KNOWN` in the tests of this
//! module) all have an axis whose scaled size `w` comes out as a whole number of patches in
//! single precision, mostly the whole axis of the world (the axis that limits the scale): for
//! some sizes NetLogo paints one patch fewer (9, 29 and 57 pixels into 97 patches; also 18, 36,
//! 58, 72 ...) and for most others it paints all (1, 2, 3, 5, 7, 10 ...), and no function of the
//! sizes, the single-precision product or the scale found separates the two (and a 38 by 38
//! image on 11 by 7 patches gets one patch more than the rule gives). This module paints by
//! the rule.

use base64::Engine as _;

use crate::code::Node;
use crate::eval::{Env, Exec, Flow, Machine};

use super::Prim;
use super::exchange::failed;
use super::images::{Image, decode};

/// An `import-a:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportAOp {
    Drawing,
    Pcolors,
    PcolorsRgb,
    World,
}

const NAMES: &[(&str, ImportAOp)] = &[
    ("import-a:drawing", ImportAOp::Drawing),
    ("import-a:pcolors", ImportAOp::Pcolors),
    ("import-a:pcolors-rgb", ImportAOp::PcolorsRgb),
    ("import-a:world", ImportAOp::World),
];

impl ImportAOp {
    /// The `import-a:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<ImportAOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| *n)
            .expect("every op has a name")
    }
}

/// The bytes Base64 text stands for, after a `data:...;base64,` prefix if it has one; `=`
/// padding at the end is optional.
fn base64_bytes(text: &str) -> Option<Vec<u8>> {
    use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
    let data = match text.strip_prefix("data:").and_then(|t| t.split_once(',')) {
        Some((kind, data)) if kind.ends_with(";base64") => data,
        _ => text,
    };
    let engine = GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    engine.decode(data.as_bytes()).ok()
}

/// One axis of an image of `n` pixels on a world of `world` patches, scaled by `scale` (see the
/// module's notes): the first patch painted and the pixel each painted patch takes.
fn axis_fit(n: u32, scale: f32, world: u32) -> (u32, Vec<u32>) {
    let w = n as f32 * scale;
    let off = (world as f32 - w) / 2.0;
    let first = (off.floor().max(0.0) as i64).min(i64::from(world));
    let end = ((off + w).floor() as i64).clamp(first, i64::from(world));
    let count = (end - first) as u64;
    if count == 0 {
        return (first as u32, Vec::new());
    }
    let n = u64::from(n);
    let m = n / count;
    let pixels = (0..count)
        .map(|q| {
            let at = if m.is_multiple_of(2) {
                (q as f64 * (n as f64 / count as f64) + (m / 2) as f64).floor() as u64
            } else {
                (q + 1) * n / count - m.div_ceil(2)
            };
            at.min(n - 1) as u32
        })
        .collect();
    (first as u32, pixels)
}

/// The image as the patches take it: an image of the world's size whose pixel at a patch is the
/// pixel of `image` that patch takes, and fully transparent where no pixel is.
fn fitted(image: &Image, world_width: u32, world_height: u32, scale: f32) -> Image {
    let (x0, xs) = axis_fit(image.width, scale, world_width);
    let (y0, ys) = axis_fit(image.height, scale, world_height);
    let mut rgba = vec![0u8; 4 * world_width as usize * world_height as usize];
    for (j, &sy) in ys.iter().enumerate() {
        for (i, &sx) in xs.iter().enumerate() {
            let at = 4 * ((y0 as usize + j) * world_width as usize + x0 as usize + i);
            rgba[at..at + 4].copy_from_slice(&image.pixel(sx, sy));
        }
    }
    Image {
        width: world_width,
        height: world_height,
        rgba,
        gray: image.gray,
    }
}

impl Machine<'_> {
    pub(super) fn exec_import_a(&mut self, op: ImportAOp, args: &[Node], env: Env) -> Exec {
        let prim = Prim::ImportA(op);
        let data = self.string_arg(prim, args, 0, env)?;
        if op == ImportAOp::World {
            self.import_world_text(&data)?;
            return Ok(Flow::Next);
        }
        let image = base64_bytes(&data)
            .and_then(|bytes| decode(&bytes).ok())
            .ok_or_else(|| failed("This primitive only accepts input that is base64-encoded."))?;
        if op == ImportAOp::Drawing {
            self.drawing_from(image);
            return Ok(Flow::Next);
        }
        if image.width == 0 || image.height == 0 {
            return Ok(Flow::Next);
        }
        let topology = *self.world.topology();
        let (width, height) = (topology.width() as u32, topology.height() as u32);
        let scale = self.pcolors_scale(&image);
        self.paint_pcolors(
            fitted(&image, width, height, scale),
            op == ImportAOp::PcolorsRgb,
        )?;
        Ok(Flow::Next)
    }
}

#[cfg(test)]
mod tests {
    use super::axis_fit;

    const AXES: &str = include_str!("import_a_axes.txt");

    type Fit = (u32, Vec<u32>);

    fn axis(text: &str) -> Fit {
        match text.split_once(':') {
            None => (0, Vec::new()),
            Some((first, pixels)) => (
                first.parse().unwrap(),
                pixels.split(',').map(|p| p.parse().unwrap()).collect(),
            ),
        }
    }

    /// What the rule gives for an image of `w` by `h` pixels on a world of `ww` by `wh` patches:
    /// both axes, or neither when one axis has no patch.
    fn rule(ww: u32, wh: u32, w: u32, h: u32) -> (Fit, Fit) {
        let scale = (ww as f32 / w as f32).min(wh as f32 / h as f32);
        let (x, y) = (axis_fit(w, scale, ww), axis_fit(h, scale, wh));
        if x.1.is_empty() || y.1.is_empty() {
            ((0, Vec::new()), (0, Vec::new()))
        } else {
            (x, y)
        }
    }

    /// Each recorded image: its world and size, and the axes NetLogo painted.
    fn recorded() -> Vec<(bool, [u32; 4], Fit, Fit)> {
        AXES.lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .map(|line| {
                let known = line.starts_with('!');
                let f: Vec<&str> = line.trim_start_matches('!').split_whitespace().collect();
                let n = |i: usize| f[i].parse().unwrap();
                (known, [n(0), n(1), n(2), n(3)], axis(f[4]), axis(f[5]))
            })
            .collect()
    }

    #[test]
    fn the_rule_reproduces_what_netlogo_painted() {
        let mut wrong = Vec::new();
        let mut known_now_right = Vec::new();
        for (known, [ww, wh, w, h], x, y) in recorded() {
            let same = rule(ww, wh, w, h) == (x, y);
            if known && same {
                known_now_right.push(format!("{ww}x{wh} world, {w}x{h} image"));
            } else if !known && !same {
                wrong.push(format!("{ww}x{wh} world, {w}x{h} image"));
            }
        }
        assert!(wrong.is_empty(), "differs from NetLogo: {wrong:?}");
        assert!(
            known_now_right.is_empty(),
            "now matches NetLogo; take the ! off: {known_now_right:?}"
        );
    }

    #[test]
    fn the_mammoths_map_lands_where_netlogo_put_it() {
        // 640 by 626 pixels on 97 by 97 patches: all 97 columns, 94 rows from the second.
        let scale = (97f32 / 640.0).min(97.0 / 626.0);
        let (x0, xs) = axis_fit(640, scale, 97);
        let (y0, ys) = axis_fit(626, scale, 97);
        assert_eq!((x0, xs.len(), y0, ys.len()), (0, 97, 1, 94));
        assert_eq!(xs[..8], [3, 9, 16, 22, 29, 35, 42, 49]);
        assert_eq!(xs[93..], [616, 623, 629, 636]);
        assert_eq!(ys[..8], [3, 9, 16, 22, 29, 36, 42, 49]);
        assert_eq!(ys[89..], [595, 602, 609, 615, 622]);
    }

    #[test]
    fn the_image_that_shrinks_to_a_quarter_takes_netlogos_columns_and_rows() {
        // 40 by 20 pixels on 11 by 7 patches (an image of the bridge test): columns 1, 5, 8,
        // 12 ... 38, six rows.
        let scale = (11f32 / 40.0).min(7.0 / 20.0);
        let (x0, xs) = axis_fit(40, scale, 11);
        let (y0, ys) = axis_fit(20, scale, 7);
        assert_eq!((x0, &xs[..4], xs.len()), (0, &[1, 5, 8, 12][..], 11));
        assert_eq!(xs[10], 38);
        assert_eq!((y0, ys.len()), (0, 6));
    }
}
