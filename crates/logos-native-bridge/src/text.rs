//! Text for labels, in the system's sans-serif font: Arial on Windows, as NetLogo's labels
//! are there (Java's default font), else Helvetica or Arial on macOS, else DejaVu Sans or
//! Liberation Sans on Linux. `LOGOS_LABEL_FONT` names another font file. Without a font,
//! labels are not drawn.

use ab_glyph::{Font as _, FontVec, PxScale, ScaleFont};
use tiny_skia::Pixmap;

pub struct Font {
    font: FontVec,
}

const CANDIDATES: &[&str] = &[
    "C:\\Windows\\Fonts\\arial.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/Library/Fonts/Arial.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf",
];

impl Font {
    /// The font labels are drawn in, if one is found.
    pub fn system() -> Option<Font> {
        let named = std::env::var_os("LOGOS_LABEL_FONT").map(std::path::PathBuf::from);
        named
            .into_iter()
            .chain(CANDIDATES.iter().map(std::path::PathBuf::from))
            .find_map(|p| std::fs::read(p).ok())
            .and_then(|bytes| FontVec::try_from_vec(bytes).ok())
            .map(|font| Font { font })
    }

    /// A font from a font file's bytes (TrueType or OpenType), if they are one.
    pub fn from_bytes(bytes: Vec<u8>) -> Option<Font> {
        FontVec::try_from_vec(bytes).ok().map(|font| Font { font })
    }

    /// The text's width in pixels at `px` pixels high.
    pub fn width(&self, text: &str, px: f32) -> f32 {
        let font = self.font.as_scaled(PxScale::from(px));
        text.chars().map(|c| font.h_advance(font.glyph_id(c))).sum()
    }

    /// How far the font reaches below its baseline, in pixels at `px` pixels high.
    pub fn descent(&self, px: f32) -> f32 {
        -self.font.as_scaled(PxScale::from(px)).descent()
    }

    /// Draws `text` with its baseline at `bottom` less the font's descent, ending at `x`
    /// when `right_aligned` (else starting there).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        pixmap: &mut Pixmap,
        text: &str,
        px: f32,
        x: f32,
        bottom: f32,
        right_aligned: bool,
        rgba: [u8; 4],
    ) {
        let scale = PxScale::from(px);
        let scaled = self.font.as_scaled(scale);
        let mut pen = if right_aligned {
            x - self.width(text, px)
        } else {
            x
        };
        let baseline = bottom + scaled.descent();
        let (w, h) = (pixmap.width() as i32, pixmap.height() as i32);
        let data = pixmap.data_mut();
        for c in text.chars() {
            let id = scaled.glyph_id(c);
            let glyph = id.with_scale_and_position(scale, ab_glyph::point(pen, baseline));
            pen += scaled.h_advance(id);
            let Some(outline) = self.font.outline_glyph(glyph) else {
                continue;
            };
            let bounds = outline.px_bounds();
            outline.draw(|gx, gy, coverage| {
                let x = bounds.min.x as i32 + gx as i32;
                let y = bounds.min.y as i32 + gy as i32;
                if x < 0 || y < 0 || x >= w || y >= h {
                    return;
                }
                let a = coverage.clamp(0.0, 1.0) * f32::from(rgba[3]) / 255.0;
                let o = (y as usize * w as usize + x as usize) * 4;
                for i in 0..3 {
                    let under = f32::from(data[o + i]);
                    data[o + i] = (under + (f32::from(rgba[i]) - under) * a).round() as u8;
                }
            });
        }
    }
}
