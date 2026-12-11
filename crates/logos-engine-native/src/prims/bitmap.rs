//! The `bitmap` extension's primitives: pictures as values, read from
//! files, from Base64 and from the view, scaled, made gray, split into channels, differenced,
//! drawn and written. What each primitive does is the extension's documentation and the
//! answers NetLogo 7.0.4 gives (`crates/logos-native-bridge/tests/bitmap.rs`); how is from
//! research into its source and into Java's imaging (the facts, no code).
//!
//! A bitmap is a picture as Java holds it: its kind (opaque RGB, RGB with alpha, linear gray,
//! gray with alpha, or colors from a palette) decides how its pixels read as colors (Java's
//! `getRGB`: a gray value as sRGB) and how a color is written into it (`setRGB`), which the
//! extension's new pictures go through, made as their sources are made. Pictures are read as
//! the engine reads `import-pcolors`'s ([`super::images`]), JPEGs as Java decodes them; they
//! are written as PNG by the engine's own encoder, so `bitmap:to-base64` and `bitmap:export`
//! hold NetLogo's pixels in other bytes.

use std::sync::Arc;

use crate::code::Node;
use crate::eval::{Env, Error, Exec, Flow, Machine, Result};
use crate::value::Value;

use super::Prim;
use super::data::ExtValue;
use super::exchange::failed;
use super::images::{self, Image, ReadError, mul8, srgb};

/// A `bitmap:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitmapOp {
    Import,
    Export,
    FromBase64,
    ToBase64,
    FromView,
    Scaled,
    DifferenceRgb,
    Channel,
    ToGrayscale,
    CopyToDrawing,
    CopyToPcolors,
    Width,
    Height,
    AverageColor,
}

const NAMES: &[(&str, BitmapOp)] = &[
    ("bitmap:import", BitmapOp::Import),
    ("bitmap:export", BitmapOp::Export),
    ("bitmap:from-base64", BitmapOp::FromBase64),
    ("bitmap:to-base64", BitmapOp::ToBase64),
    ("bitmap:from-view", BitmapOp::FromView),
    ("bitmap:scaled", BitmapOp::Scaled),
    ("bitmap:difference-rgb", BitmapOp::DifferenceRgb),
    ("bitmap:channel", BitmapOp::Channel),
    ("bitmap:to-grayscale", BitmapOp::ToGrayscale),
    ("bitmap:copy-to-drawing", BitmapOp::CopyToDrawing),
    ("bitmap:copy-to-pcolors", BitmapOp::CopyToPcolors),
    ("bitmap:width", BitmapOp::Width),
    ("bitmap:height", BitmapOp::Height),
    ("bitmap:average-color", BitmapOp::AverageColor),
];

impl BitmapOp {
    /// The `bitmap:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<BitmapOp> {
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

/// The kind of a picture, as Java's image types go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Rgb,
    Argb,
    /// Linear gray, which reads as sRGB.
    Gray,
    GrayAlpha,
    /// Colors from a palette (GIF, a PNG with one); read as their colors.
    Indexed,
}

/// A bitmap: a picture and its kind.
#[derive(Debug)]
pub struct Bitmap {
    image: Image,
    kind: Kind,
}

impl Bitmap {
    pub fn width(&self) -> u32 {
        self.image.width
    }

    pub fn height(&self) -> u32 {
        self.image.height
    }

    /// A pixel's color as Java's `getRGB` reads it: red, green, blue, alpha.
    fn argb(&self, x: u32, y: u32) -> [u8; 4] {
        let [r, g, b, a] = self.image.pixel(x, y);
        match self.kind {
            Kind::Rgb => [r, g, b, 255],
            Kind::Gray => [srgb(r), srgb(r), srgb(r), 255],
            Kind::GrayAlpha => [srgb(r), srgb(r), srgb(r), a],
            Kind::Argb | Kind::Indexed => [r, g, b, a],
        }
    }

    /// A color written into a pixel as Java's `setRGB` writes it: a gray picture keeps the
    /// color's luminance in linear light (Java's color model), an opaque one drops alpha.
    fn set_argb(&mut self, x: u32, y: u32, [r, g, b, a]: [u8; 4]) {
        let i = 4 * (y as usize * self.image.width as usize + x as usize);
        let px = match self.kind {
            Kind::Rgb => [r, g, b, 255],
            Kind::Argb | Kind::Indexed => [r, g, b, a],
            Kind::Gray => {
                let v = linear_gray(r, g, b);
                [v, v, v, 255]
            }
            Kind::GrayAlpha => {
                let v = linear_gray(r, g, b);
                [v, v, v, a]
            }
        };
        self.image.rgba[i..i + 4].copy_from_slice(&px);
    }

    /// The picture as the engine draws it and puts it onto the patches: an opaque picture's
    /// pixels opaque (those a scaling left empty black), a gray one's values as they are.
    fn picture(&self) -> Image {
        let mut image = self.image.clone();
        if self.kind == Kind::Rgb {
            for px in image.rgba.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
        }
        image
    }

    /// The picture's colors as they read, in a picture with alpha.
    fn colors(&self) -> Image {
        let mut image = self.image.clone();
        image.gray = false;
        for y in 0..self.height() {
            for x in 0..self.width() {
                let i = 4 * (y as usize * self.width() as usize + x as usize);
                image.rgba[i..i + 4].copy_from_slice(&self.argb(x, y));
            }
        }
        image
    }

    /// A new picture made as this one is made, its pixels each `f` of this one's color.
    fn mapped(&self, f: impl Fn([u8; 4]) -> [u8; 4]) -> Bitmap {
        let mut out = Bitmap {
            image: self.image.clone(),
            kind: self.kind,
        };
        for y in 0..self.height() {
            for x in 0..self.width() {
                out.set_argb(x, y, f(self.argb(x, y)));
            }
        }
        out
    }

    /// The picture as PNG: its kind's channels, 8 bits each.
    fn png(&self) -> Vec<u8> {
        let (color, channels): (png::ColorType, &[usize]) = match self.kind {
            Kind::Rgb => (png::ColorType::Rgb, &[0, 1, 2]),
            Kind::Argb | Kind::Indexed => (png::ColorType::Rgba, &[0, 1, 2, 3]),
            Kind::Gray => (png::ColorType::Grayscale, &[0]),
            Kind::GrayAlpha => (png::ColorType::GrayscaleAlpha, &[0, 3]),
        };
        let data: Vec<u8> = self
            .image
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|px| channels.iter().map(move |&c| px[c]))
            .collect();
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, self.width().max(1), self.height().max(1));
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        if let Ok(mut writer) = encoder.write_header() {
            let _ = writer.write_image_data(&data);
        }
        bytes
    }
}

/// A color's gray as Java's linear gray color model keeps it: red, green and blue in linear
/// light, weighted by their luminance, as a byte.
fn linear_gray(r: u8, g: u8, b: u8) -> u8 {
    let linear = |c: u8| {
        let x = f32::from(c) / 255.0;
        let l = if x <= 0.040_45 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        };
        (l * 65535.0 + 0.5).floor()
    };
    let gray = (0.2125 * linear(r) + 0.7154 * linear(g) + 0.0721 * linear(b)) / 65535.0;
    (gray * 255.0 + 0.5).floor().clamp(0.0, 255.0) as u8
}

/// The kind Java's image reader gives a file, from its bytes.
fn kind_of(bytes: &[u8], image: &Image) -> Kind {
    if bytes.starts_with(b"\x89PNG") && bytes.len() > 25 {
        return match bytes[25] {
            0 => Kind::Gray,
            2 => Kind::Rgb,
            3 => Kind::Indexed,
            4 => Kind::GrayAlpha,
            _ => Kind::Argb,
        };
    }
    if bytes.starts_with(b"GIF") {
        return Kind::Indexed;
    }
    if bytes.starts_with(b"BM") && bytes.len() > 29 {
        return match u16::from_le_bytes([bytes[28], bytes[29]]) {
            24 => Kind::Rgb,
            32 => Kind::Argb,
            _ => Kind::Indexed,
        };
    }
    if image.gray { Kind::Gray } else { Kind::Rgb }
}

/// A picture from a file's bytes.
fn bitmap_of(bytes: &[u8]) -> std::result::Result<Bitmap, ReadError> {
    let image = images::decode(bytes)?;
    let kind = kind_of(bytes, &image);
    Ok(Bitmap { image, kind })
}

fn value(bitmap: Bitmap) -> Value {
    Value::Ext(Arc::new(ExtValue::Bitmap(Arc::new(bitmap))))
}

/// A number as Java's `intValue` takes it: toward zero.
fn int_value(n: f64) -> i32 {
    n as i32
}

impl Machine<'_> {
    /// A bitmap input, or the extension's error naming what came instead.
    fn bitmap_arg(&mut self, args: &[Node], i: usize, env: Env) -> Result<Arc<Bitmap>> {
        match self.arg(args, i, env)? {
            Value::Ext(e) => match &*e {
                ExtValue::Bitmap(b) => Ok(b.clone()),
                _ => Err(self.not_a_bitmap(&Value::Ext(e.clone()))),
            },
            other => Err(self.not_a_bitmap(&other)),
        }
    }

    fn not_a_bitmap(&self, v: &Value) -> Error {
        failed(format!(
            "not a bitmap: {}",
            crate::dump::dump(self.world, v, false)
        ))
    }

    pub(super) fn exec_bitmap(&mut self, op: BitmapOp, args: &[Node], env: Env) -> Exec {
        let prim = Prim::Bitmap(op);
        match op {
            BitmapOp::Export => {
                let bitmap = self.bitmap_arg(args, 0, env)?;
                let name = self.string_arg(prim, args, 1, env)?;
                let path = self.path(&name);
                std::fs::write(&path, bitmap.png()).map_err(|e| {
                    failed(format!("{} ({})", images::shown(&path), images::reason(&e)))
                })?;
            }
            // Unscaled, at a place in the drawing's pixels, as Java draws an image.
            BitmapOp::CopyToDrawing => {
                let bitmap = self.bitmap_arg(args, 0, env)?;
                let x = int_value(self.number_arg(prim, args, 1, env)?);
                let y = int_value(self.number_arg(prim, args, 2, env)?);
                self.draw_image_at(bitmap.picture(), i64::from(x), i64::from(y));
            }
            BitmapOp::CopyToPcolors => {
                let bitmap = self.bitmap_arg(args, 0, env)?;
                let netlogo = self.bool_arg(prim, args, 1, env)?;
                self.pcolors_from(bitmap.picture(), !netlogo)?;
            }
            _ => unreachable!("{op:?} is a reporter"),
        }
        Ok(Flow::Next)
    }

    pub(super) fn eval_bitmap(&mut self, op: BitmapOp, args: &[Node], env: Env) -> Result<Value> {
        let prim = Prim::Bitmap(op);
        Ok(match op {
            BitmapOp::Import => {
                let name = self.string_arg(prim, args, 0, env)?;
                let path = self.path(&name);
                let bytes = logos_platform_fs::read(&path).map_err(|e| {
                    failed(format!("{} ({})", images::shown(&path), images::reason(&e)))
                })?;
                value(bitmap_of(&bytes).map_err(|e| read_error_of(&bytes, &e))?)
            }
            BitmapOp::FromBase64 => {
                let text = self.string_arg(prim, args, 0, env)?;
                // As Java splits it: at each comma, empty parts at the end dropped.
                let mut parts: Vec<&str> = text.split(',').collect();
                while parts.len() > 1 && parts.last() == Some(&"") {
                    parts.pop();
                }
                let encoded = match parts.as_slice() {
                    [one] => *one,
                    [_, two] => *two,
                    _ => {
                        return Err(failed(
                            "This primitive only accepts input that is base64-encoded.",
                        ));
                    }
                };
                let bytes = base64_decode(encoded)?;
                value(bitmap_of(&bytes).map_err(|e| read_error_of(&bytes, &e))?)
            }
            BitmapOp::ToBase64 => {
                use base64::Engine;
                let bitmap = self.bitmap_arg(args, 0, env)?;
                Value::string(&format!(
                    "data:image/png;base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(bitmap.png())
                ))
            }
            BitmapOp::FromView => value(self.view_bitmap(prim)?),
            BitmapOp::Width => Value::Number(f64::from(self.bitmap_arg(args, 0, env)?.width())),
            BitmapOp::Height => Value::Number(f64::from(self.bitmap_arg(args, 0, env)?.height())),
            // Each component summed over the pixels, then divided by the width and by the
            // height, in double precision.
            BitmapOp::AverageColor => {
                let b = self.bitmap_arg(args, 0, env)?;
                let mut sums = [0u64; 3];
                for y in 0..b.height() {
                    for x in 0..b.width() {
                        let px = b.argb(x, y);
                        for c in 0..3 {
                            sums[c] += u64::from(px[c]);
                        }
                    }
                }
                let (w, h) = (f64::from(b.width()), f64::from(b.height()));
                Value::list(
                    sums.iter()
                        .map(|&s| Value::Number(s as f64 / w / h))
                        .collect(),
                )
            }
            // Bilinear, to the size given, the scales in single precision as the extension
            // works them out. The picture comes with alpha, past its edge transparent: Java
            // makes it so for an opaque or palette picture, whose colors it scales as they read
            // (a gray one's as sRGB).
            BitmapOp::Scaled => {
                let b = self.bitmap_arg(args, 0, env)?;
                let w = self.number_arg(prim, args, 1, env)?;
                let h = self.number_arg(prim, args, 2, env)?;
                let sx = w as f32 / b.width() as f32;
                let sy = h as f32 / b.height() as f32;
                let source = if b.kind == Kind::Argb {
                    b.image.clone()
                } else {
                    b.colors()
                };
                let image = source.scaled_xy(f64::from(sx), f64::from(sy));
                value(Bitmap {
                    image,
                    kind: Kind::Argb,
                })
            }
            // Each component's bits exclusive-or'd, which is their difference's size only when
            // a bit is set in one of them; opaque.
            BitmapOp::DifferenceRgb => {
                let a = self.bitmap_arg(args, 0, env)?;
                let b = self.bitmap_arg(args, 1, env)?;
                if a.width() != b.width() || a.height() != b.height() {
                    return Err(failed(
                        "The two images you are 'differencing' must be the same dimensions!",
                    ));
                }
                let mut out = Bitmap {
                    image: a.image.clone(),
                    kind: a.kind,
                };
                for y in 0..a.height() {
                    for x in 0..a.width() {
                        let (p, q) = (a.argb(x, y), b.argb(x, y));
                        out.set_argb(x, y, [p[0] ^ q[0], p[1] ^ q[1], p[2] ^ q[2], 255]);
                    }
                }
                value(out)
            }
            BitmapOp::Channel => {
                let b = self.bitmap_arg(args, 0, env)?;
                let channel = int_value(self.number_arg(prim, args, 1, env)?);
                if !(0..=3).contains(&channel) {
                    return Err(failed(
                        "The channel # must be between 0 and 3 (0=alpha,1=red,2=green,3=blue).",
                    ));
                }
                // The channel's byte shifted down as Java's arithmetic shift does: alpha from
                // 128 up comes out negative, filling red and green (and alpha) with ones.
                let shift = 8 * (3 - channel);
                value(b.mapped(|[r, g, bl, a]| {
                    let argb = i32::from_be_bytes([a, r, g, bl]);
                    let v = (argb & (0xFF_i32.wrapping_shl(shift as u32))) >> shift;
                    let [_, r, g, bl] =
                        (v | (v << 8) | (v << 16) | 0xFF00_0000_u32 as i32).to_be_bytes();
                    [r, g, bl, 255]
                }))
            }
            // Drawn into a new gray picture as Java's loops draw: the color's gray by its
            // fixed weights, over black by its alpha; a gray picture's values as they are.
            BitmapOp::ToGrayscale => {
                let b = self.bitmap_arg(args, 0, env)?;
                let mut image = b.image.clone();
                image.gray = true;
                for y in 0..b.height() {
                    for x in 0..b.width() {
                        let [r, g, bl, a] = b.image.pixel(x, y);
                        let v = match b.kind {
                            Kind::Gray => r,
                            Kind::GrayAlpha => mul8(a, r),
                            Kind::Rgb => gray_of(r, g, bl),
                            Kind::Argb | Kind::Indexed => mul8(a, gray_of(r, g, bl)),
                        };
                        let i = 4 * (y as usize * b.width() as usize + x as usize);
                        image.rgba[i..i + 4].copy_from_slice(&[v, v, v, 255]);
                    }
                }
                value(Bitmap {
                    image,
                    kind: Kind::Gray,
                })
            }
            _ => unreachable!("{op:?} is a command"),
        })
    }

    /// The view as the host draws it, as a picture with alpha (`bitmap:from-view`, as
    /// `export-view` writes it).
    fn view_bitmap(&mut self, prim: Prim) -> Result<Bitmap> {
        Ok(Bitmap {
            image: self.view_picture(prim)?,
            kind: Kind::Argb,
        })
    }

    /// The view as the host draws it (the picture `export-view` writes).
    pub(super) fn view_picture(&mut self, prim: Prim) -> Result<Image> {
        let perspective = self.io.perspective;
        let Some(exporter) = self.io.view_exporter.as_mut() else {
            return Err(Error::runtime(format!(
                "{} needs a view, and the native engine draws one only in the Logos app, logos serve and logos mcp.",
                prim.name()
            )));
        };
        let file = std::env::temp_dir().join(format!(
            "logos-view-{}-{:?}.png",
            std::process::id(),
            std::thread::current().id()
        ));
        (exporter.0)(self.world, perspective, &file).map_err(Error::runtime)?;
        // The picture the exporter just wrote to a temporary file: not one of the model's files, so
        // it is read from the computer (a page has no such exporter, and says so above).
        let bytes = std::fs::read(&file).map_err(|e| Error::runtime(e.to_string()));
        let _ = std::fs::remove_file(&file);
        images::decode(&bytes?).map_err(|e| read_error(&e))
    }
}

/// A picture as a bitmap: opaque (as a camera's frames are) or with alpha.
pub(super) fn picture_value(image: Image, opaque: bool) -> Value {
    value(Bitmap {
        image,
        kind: if opaque { Kind::Rgb } else { Kind::Argb },
    })
}

/// A color's gray as Java's blits to a gray picture weigh it, rounded.
fn gray_of(r: u8, g: u8, b: u8) -> u8 {
    ((77 * u32::from(r) + 150 * u32::from(g) + 29 * u32::from(b) + 128) >> 8) as u8
}

/// [`read_error`] for the bytes that were read: a JPEG with no picture data in it says so, and
/// bytes that start as a bitmap file and go no further say nothing (Java's `null`).
fn read_error_of(bytes: &[u8], e: &ReadError) -> Error {
    if matches!(e, ReadError::NotAnImage) {
        if bytes.starts_with(&[0xFF, 0xD8]) {
            return failed("No image data present to read");
        }
        if bytes.starts_with(b"BM") {
            return failed("null");
        }
    }
    read_error(e)
}

/// Why a picture couldn't be read, as the extension says it.
fn read_error(e: &ReadError) -> Error {
    match e {
        ReadError::File(e) => failed(images::reason(e)),
        ReadError::NotAnImage => failed("The data isn't a picture Java can read."),
        ReadError::Unsupported => failed("Unsupported Image Type"),
    }
}

/// Base64 as Java's basic decoder reads it: padding optional, any other character an error
/// that names it in hexadecimal.
fn base64_decode(text: &str) -> Result<Vec<u8>> {
    use base64::Engine;
    use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
    let engine = GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    engine
        .decode(text.trim_end_matches('='))
        .map_err(|e| match e {
            base64::DecodeError::InvalidByte(_, byte) => {
                Error::runtime(format!("Illegal base64 character {byte:x}"))
            }
            other => Error::runtime(other.to_string()),
        })
}
