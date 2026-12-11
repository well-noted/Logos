//! `import-pcolors`, `import-pcolors-rgb` and `import-drawing`: an image
//! file (BMP, GIF, JPEG or PNG) onto the patches or into the drawing. A JPEG is decoded as Java
//! decodes it ([`super::jpeg`]); the other formats by the image crate. What they do is NetLogo's
//! dictionary; how is NetLogo's, from research into its source (the facts, no code), and
//! NetLogo 7.0.4's recorded imports (`crates/logos-native-bridge/tests/images.rs`):
//!
//! - The image is fitted to the patch grid (or to the drawing's pixels, the patch size times
//!   the world's size, rounded) by the smaller of the two ratios of size, in single precision,
//!   so its proportions stay, and is centered (the offsets rounded down).
//! - When that scale isn't exactly 1, the image is scaled as Java's affine transform scales it
//!   with bilinear interpolation: `ceil(width * scale)` by `ceil(height * scale)` pixels; each
//!   takes the place of its center in the image, less half a pixel, and blends the four pixels
//!   around it, the image's edge pixels standing in past its edge; a pixel whose center falls
//!   past the image's edge stays transparent. The arithmetic is fitted to the recorded imports,
//!   to the last unit: places are fixed point with 16 bits of fraction, the center's
//!   coordinate times the scale times 2^16 over the scale squared, cut to a whole number, less
//!   half a pixel; a row's place is found so, and across the row the first pixel's of its run
//!   (the pixels whose four neighbors are all in the image, or all of them), the rest by whole
//!   steps (the scale times 2^16 over its square, cut). A pixel whose four neighbors are all
//!   in the image is blended in fixed point, down its two columns and then across, each step
//!   rounded half up; the others in double precision, cut down to a whole number.
//! - A gray image's values are linear light to Java, which reads them as sRGB onto the patches
//!   (85 reads as 156) but draws them as they are; its other images' values are sRGB.
//! - A patch takes its pixel's color, the nearest NetLogo color (`import-pcolors`) or a list
//!   of red, green and blue (`import-pcolors-rgb`); a fully transparent pixel leaves its patch
//!   as it was, and other transparency is ignored. The drawing's pixels go over the drawing as
//!   they are, blending with it.

use crate::eval::{Error, Machine, Result};
use crate::value::Value;
use crate::world::DrawEvent;

use super::colors::approximate_rgb;
use super::jpeg::JpegError;

/// An image: its width, height, and RGBA pixels row by row from the top; and whether it is a
/// gray image, whose values Java takes as linear light.
#[derive(Debug, Clone)]
pub(super) struct Image {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) rgba: Vec<u8>,
    pub(super) gray: bool,
}

/// Places in an image as Java's bilinear scaling keeps them: fixed point, 16 bits of fraction.
const SHIFT: u32 = 16;
const ONE: i64 = 1 << SHIFT;

impl Image {
    pub(super) fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = 4 * (y as usize * self.width as usize + x as usize);
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }

    /// A pixel's color as Java reads it: a gray image's values as sRGB.
    pub(super) fn color(&self, x: u32, y: u32) -> [u8; 4] {
        let [r, g, b, a] = self.pixel(x, y);
        if self.gray {
            [srgb(r), srgb(g), srgb(b), a]
        } else {
            [r, g, b, a]
        }
    }

    /// The image scaled as Java's affine transform with bilinear interpolation scales it (the
    /// module's notes).
    fn scaled(&self, scale: f64) -> Image {
        self.scaled_xy(scale, scale)
    }

    /// The image scaled by `sx` across and `sy` down, as Java's affine transform with bilinear
    /// interpolation scales it: as [`Image::scaled`], each axis's places through the inverse
    /// of the scaling, the other axis's scale over the two scales' product (the inverse of a
    /// matrix, by its determinant).
    pub(super) fn scaled_xy(&self, sx: f64, sy: f64) -> Image {
        // The image's corners go through the scaling in single precision, then out to whole
        // pixels: 11 times 5/11 makes 5, not 6.
        let width = ((f64::from(self.width) * sx) as f32 as f64).ceil() as u32;
        let height = ((f64::from(self.height) * sy) as f32 as f64).ceil() as u32;
        let mut rgba = vec![0u8; 4 * width as usize * height as usize];
        let (w, h) = (f64::from(self.width), f64::from(self.height));
        // Where a pixel of the scaled image falls in this one, less half a pixel, in fixed
        // point: its center through the inverse of the scaling.
        let per = ONE as f64 / (sx * sy);
        let place_x = |d: u32| (sy * (f64::from(d) + 0.5) * per) as i64 - ONE / 2;
        let place_y = |d: u32| (sx * (f64::from(d) + 0.5) * per) as i64 - ONE / 2;
        let step = (sy * per) as i64;
        // A place with both its neighbors in the image.
        let inner = |at: i64, len: u32| at >= 0 && (at >> SHIFT) < i64::from(len) - 1;
        let first_inner = (0..width).find(|&d| inner(place_x(d), self.width));
        for dy in 0..height {
            if (f64::from(dy) + 0.5) / sy >= h {
                continue;
            }
            let (y0, y1, fy) = neighbors(place_y(dy), self.height);
            let inner_row = inner(place_y(dy), self.height);
            for dx in 0..width {
                if (f64::from(dx) + 0.5) / sx >= w {
                    continue;
                }
                // A row's inner pixels step from its first inner pixel, the others from its
                // first pixel.
                let first = match first_inner {
                    Some(first) if inner_row && inner(place_x(dx), self.width) => Some(first),
                    _ => None,
                };
                let from = first.unwrap_or(0);
                let (x0, x1, fx) =
                    neighbors(place_x(from) + i64::from(dx - from) * step, self.width);
                let corners = [
                    self.pixel(x0, y0),
                    self.pixel(x1, y0),
                    self.pixel(x0, y1),
                    self.pixel(x1, y1),
                ];
                let i = 4 * (dy as usize * width as usize + dx as usize);
                for c in 0..4 {
                    let [a00, a01, a10, a11] = corners.map(|p| i64::from(p[c]));
                    let value = if first.is_some() {
                        blend(blend(a00, a10, fy), blend(a01, a11, fy), fx)
                    } else {
                        let (t, u) = (fx as f64 / ONE as f64, fy as f64 / ONE as f64);
                        let top = a00 as f64 * (1.0 - t) + a01 as f64 * t;
                        let bottom = a10 as f64 * (1.0 - t) + a11 as f64 * t;
                        (top * (1.0 - u) + bottom * u).floor() as i64
                    };
                    rgba[i + c] = value.clamp(0, 255) as u8;
                }
            }
        }
        Image {
            width,
            height,
            rgba,
            gray: self.gray,
        }
    }
}

/// The two pixels around a fixed-point place in an image along one axis, the edge's pixel past
/// the edge, and the place's fraction.
fn neighbors(at: i64, len: u32) -> (u32, u32, i64) {
    let last = i64::from(len) - 1;
    let base = at >> SHIFT;
    let clamp = |i: i64| i.clamp(0, last) as u32;
    (clamp(base), clamp(base + 1), at & (ONE - 1))
}

/// `a` toward `b` by a fixed-point fraction, rounded half up: how Java blends a pixel whose
/// four neighbors are all in the image.
fn blend(a: i64, b: i64, fraction: i64) -> i64 {
    a + ((fraction * (b - a) + ONE / 2) >> SHIFT)
}

/// A linear gray value as sRGB (IEC 61966-2-1), in single precision as Java converts it.
pub(super) fn srgb(value: u8) -> u8 {
    let x = f32::from(value) / 255.0;
    let y = if x <= 0.003_130_8 {
        x * 12.92
    } else {
        1.055 * f64::from(x).powf(1.0 / 2.4) as f32 - 0.055
    };
    (y * 255.0 + 0.5).floor() as u8
}

/// A file's image, or what NetLogo says when it can't read one: the file named as the system
/// names it and the system's reason, that it isn't an image, or a JPEG Java refuses.
fn read(path: &std::path::Path) -> std::result::Result<Image, ReadError> {
    let bytes = logos_platform_fs::read(path).map_err(ReadError::File)?;
    decode(&bytes)
}

/// An image file's bytes: a JPEG as Java decodes it, the other formats by the image crate.
pub(super) fn decode(bytes: &[u8]) -> std::result::Result<Image, ReadError> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        let jpeg = super::jpeg::decode(bytes).map_err(|e| match e {
            JpegError::Unsupported => ReadError::Unsupported,
            JpegError::Corrupt => ReadError::NotAnImage,
        })?;
        let rgba = if jpeg.gray {
            jpeg.samples.iter().flat_map(|&g| [g, g, g, 255]).collect()
        } else {
            jpeg.samples
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|&[r, g, b]| [r, g, b, 255])
                .collect()
        };
        return Ok(Image {
            width: jpeg.width,
            height: jpeg.height,
            rgba,
            gray: jpeg.gray,
        });
    }
    let decoded = image::load_from_memory(bytes).map_err(|_| ReadError::NotAnImage)?;
    let gray = !decoded.color().has_color();
    let rgba = decoded.to_rgba8();
    Ok(Image {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
        gray,
    })
}

pub(super) enum ReadError {
    File(std::io::Error),
    NotAnImage,
    /// A JPEG of a kind Java's reader refuses: four components (CMYK), arithmetic coding,
    /// 12-bit samples or lossless.
    Unsupported,
}

/// Java's product of two 8-bit values, a fraction of 255 each, rounded (its compositing's
/// table).
pub(super) fn mul8(a: u8, b: u8) -> u8 {
    if b == 0 {
        return 0;
    }
    let step = 0x10101 * u64::from(a);
    ((step * u64::from(b) + (1 << 23)) >> 24) as u8
}

/// Java's quotient of a premultiplied 8-bit value by its alpha (its compositing's table).
fn div8(v: u8, a: u8) -> u8 {
    if v >= a {
        return 255;
    }
    let step = ((255u64 << 24) + u64::from(a) / 2) / u64::from(a);
    (((1 << 23) + u64::from(v) * step) >> 24) as u8
}

/// The path as NetLogo's messages show it: with the system's separators.
pub(super) fn shown(path: &std::path::Path) -> String {
    path.display()
        .to_string()
        .replace('/', std::path::MAIN_SEPARATOR_STR)
}

/// The system's reason, as Java gives it: without Rust's "(os error 2)" and the full stop.
pub(super) fn reason(e: &std::io::Error) -> String {
    let text = e.to_string();
    let text = text
        .rfind(" (os error")
        .map_or(text.as_str(), |i| &text[..i]);
    text.trim_end_matches('.').to_string()
}

impl Machine<'_> {
    /// `import-pcolors` (`rgb` false) and `import-pcolors-rgb`.
    pub(crate) fn import_pcolors(&mut self, name: &str, rgb: bool) -> Result<()> {
        let prim = if rgb {
            "import-pcolors-rgb"
        } else {
            "import-pcolors"
        };
        let path = self.path(name);
        let image = read(&path).map_err(|e| match e {
            ReadError::File(e) => {
                Error::runtime(format!("{prim}: {} ({})", shown(&path), reason(&e)))
            }
            ReadError::NotAnImage => Error::runtime(format!(
                "{prim}: The following file is not in a supported image format: {}",
                shown(&path)
            )),
            ReadError::Unsupported => Error::runtime(format!("{prim}: Unsupported Image Type")),
        })?;
        self.pcolors_from(image, rgb)
    }

    /// An image onto the patches, as `import-pcolors` puts a file's: fitted to the patch grid
    /// and centered; `rgb` for colors as lists of red, green and blue.
    pub(super) fn pcolors_from(&mut self, image: Image, rgb: bool) -> Result<()> {
        if image.width == 0 || image.height == 0 {
            return Ok(());
        }
        let scale = self.pcolors_scale(&image);
        let image = if scale == 1.0 {
            image
        } else {
            image.scaled(f64::from(scale))
        };
        self.paint_pcolors(image, rgb)
    }

    /// The scale that fits an image to the patch grid, in single precision as NetLogo works it
    /// out.
    pub(super) fn pcolors_scale(&self, image: &Image) -> f32 {
        let t = *self.world.topology();
        (t.width() as f32 / image.width as f32).min(t.height() as f32 / image.height as f32)
    }

    /// An image already fitted to the patch grid onto the patches, centered: each patch under
    /// a pixel that isn't fully transparent takes its color.
    pub(super) fn paint_pcolors(&mut self, image: Image, rgb: bool) -> Result<()> {
        let t = *self.world.topology();
        let (ww, wh) = (t.width(), t.height());
        let woff = (ww - image.width as i32) / 2;
        let hoff = (wh - image.height as i32) / 2;
        let cols = image.width.min(ww as u32);
        let rows = image.height.min(wh as u32);
        for j in 0..rows {
            for i in 0..cols {
                let [r, g, b, a] = image.color(i, j);
                if a == 0 {
                    continue;
                }
                let x = t.min_pxcor + woff + i as i32;
                let y = t.max_pycor - hoff - j as i32;
                let Some(patch) = self.world.patch(x, y) else {
                    continue;
                };
                let color = if rgb {
                    Value::list(vec![
                        Value::Number(f64::from(r)),
                        Value::Number(f64::from(g)),
                        Value::Number(f64::from(b)),
                    ])
                } else {
                    Value::Number(approximate_rgb([f64::from(r), f64::from(g), f64::from(b)]))
                };
                self.world
                    .set_patch(patch, crate::world::PatchVar::Pcolor, color)?;
            }
        }
        Ok(())
    }

    /// `import-drawing`: the image over the drawing, fitted to its pixels.
    pub(crate) fn import_drawing(&mut self, name: &str) -> Result<()> {
        let path = self.path(name);
        let image = read(&path).map_err(|e| match e {
            ReadError::File(e) => {
                Error::runtime(format!("import-drawing: {} ({})", shown(&path), reason(&e)))
            }
            ReadError::NotAnImage => Error::runtime(format!(
                "import-drawing: Unsupported image format: {}",
                shown(&path)
            )),
            ReadError::Unsupported => Error::runtime("import-drawing: Unsupported Image Type"),
        })?;
        self.drawing_from(image);
        Ok(())
    }

    /// An image over the drawing, as `import-drawing` puts a file's: fitted to its pixels and
    /// centered.
    pub(super) fn drawing_from(&mut self, image: Image) {
        if image.width == 0 || image.height == 0 {
            return;
        }
        let t = *self.world.topology();
        let ps = self.world.patch_size();
        let canvas_w = (f64::from(t.width()) * ps).round();
        let canvas_h = (f64::from(t.height()) * ps).round();
        // Single precision, as for the patches.
        let scale =
            (canvas_w as f32 / image.width as f32).min(canvas_h as f32 / image.height as f32);
        let image = if scale == 1.0 {
            image
        } else {
            image.scaled(f64::from(scale))
        };
        let xoff = ((canvas_w as i64 - i64::from(image.width)) / 2) as f64;
        let yoff = ((canvas_h as i64 - i64::from(image.height)) / 2) as f64;
        let left = f64::from(t.min_pxcor) - 0.5 + xoff / ps;
        let top = f64::from(t.max_pycor) + 0.5 - yoff / ps;
        self.world.draw(DrawEvent::Image {
            min: (left, top - f64::from(image.height) / ps),
            max: (left + f64::from(image.width) / ps, top),
            width: image.width,
            height: image.height,
            rgba: image.rgba.into(),
        });
    }

    /// A picture's bytes into the drawing at its top left corner, unscaled, as
    /// `gis:import-wms-drawing` draws what it fetched; `Err` when they aren't a picture. With
    /// `transparency` above 0, Java first draws the picture into a picture of its own, where a
    /// partly transparent pixel's color goes through its premultiplied arithmetic (a gray
    /// picture's values read as sRGB) and a fully transparent one turns black, then gives every
    /// pixel the opacity 255 less the transparency.
    pub(crate) fn draw_picture(
        &mut self,
        bytes: &[u8],
        transparency: u8,
    ) -> std::result::Result<(), ()> {
        let mut image = decode(bytes).map_err(|_| ())?;
        if image.width == 0 || image.height == 0 {
            return Ok(());
        }
        if transparency > 0 {
            let opacity = 255 - transparency;
            for y in 0..image.height {
                for x in 0..image.width {
                    let [r, g, b, a] = image.color(x, y);
                    let over = |c: u8| div8(mul8(a, c), a);
                    let [r, g, b] = match a {
                        0 => [0; 3],
                        255 => [r, g, b],
                        _ => [over(r), over(g), over(b)],
                    };
                    let i = 4 * (y as usize * image.width as usize + x as usize);
                    image.rgba[i..i + 4].copy_from_slice(&[r, g, b, opacity]);
                }
            }
        }
        self.draw_image_at(image, 0, 0);
        Ok(())
    }

    /// An image into the drawing unscaled, its top left corner `x` pixels across and `y` down
    /// from the drawing's, its values as they are (a gray image's too).
    pub(super) fn draw_image_at(&mut self, image: Image, x: i64, y: i64) {
        let t = *self.world.topology();
        let ps = self.world.patch_size();
        let left = f64::from(t.min_pxcor) - 0.5 + x as f64 / ps;
        let top = f64::from(t.max_pycor) + 0.5 - y as f64 / ps;
        self.world.draw(DrawEvent::Image {
            min: (left, top - f64::from(image.height) / ps),
            max: (left + f64::from(image.width) / ps, top),
            width: image.width,
            height: image.height,
            rgba: image.rgba.into(),
        });
    }
}
