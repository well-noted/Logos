//! Images: PNG, JPEG, GIF and WebP. An image within the limits goes as it is; a larger one is
//! scaled down and re-encoded (PNG when it has transparency, JPEG otherwise) until it fits.

use std::io::Cursor;

use image::{DynamicImage, ImageFormat, ImageReader, imageops::FilterType};

use crate::{Content, ErrorKind, ImageData, Kind, Limits, ReadError};

/// Most pixels a decoded image may have, and memory the decoder may use.
const MAX_PIXELS: u64 = 100_000_000;
const MAX_ALLOC: u64 = 1 << 30;

fn mime(f: ImageFormat) -> Option<&'static str> {
    Some(match f {
        ImageFormat::Png => "image/png",
        ImageFormat::Jpeg => "image/jpeg",
        ImageFormat::Gif => "image/gif",
        ImageFormat::WebP => "image/webp",
        _ => return None,
    })
}

fn encode(img: &DynamicImage, format: ImageFormat, quality: u8) -> Result<Vec<u8>, String> {
    let mut out = Cursor::new(Vec::new());
    match format {
        ImageFormat::Jpeg => {
            let rgb = img.to_rgb8();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
                .encode_image(&rgb)
                .map_err(|e| e.to_string())?;
        }
        _ => img.write_to(&mut out, format).map_err(|e| e.to_string())?,
    }
    Ok(out.into_inner())
}

pub(crate) fn read(name: &str, bytes: &[u8], limits: &Limits) -> Result<Content, ReadError> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| ReadError::malformed(name, e))?;
    let format = reader
        .format()
        .ok_or_else(|| ReadError::malformed(name, "its image format is not recognized"))?;
    let Some(original_mime) = mime(format) else {
        return Err(ReadError::new(
            ErrorKind::Unsupported,
            format!(
                "{name} is a {format:?} image; Logos sends PNG, JPEG, GIF and WebP; export it as PNG"
            ),
        ));
    };
    let mut lim = image::Limits::default();
    lim.max_alloc = Some(MAX_ALLOC);
    reader.limits(lim);
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| ReadError::malformed(name, e))?;
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(ReadError::new(
            ErrorKind::TooLarge,
            format!("{name} is {w} x {h} pixels, more than Logos decodes"),
        ));
    }
    let detail = |w2: u32, h2: u32, m: &str| {
        let kind = m.trim_start_matches("image/").to_uppercase();
        if (w2, h2) == (w, h) {
            format!("{kind} {w} x {h}")
        } else {
            format!("{kind} {w2} x {h2}, scaled down from {w} x {h}")
        }
    };
    // Within the limits: the file as it is, after checking that it decodes.
    let fits = w.max(h) <= limits.image_edge && bytes.len() <= limits.image_bytes;
    let mut reader = ImageReader::new(Cursor::new(bytes));
    reader.set_format(format);
    let mut lim = image::Limits::default();
    lim.max_alloc = Some(MAX_ALLOC);
    reader.limits(lim);
    let img = reader.decode().map_err(|e| ReadError::malformed(name, e))?;
    if fits {
        return Ok(Content {
            kind: Kind::Image,
            name: name.to_owned(),
            bytes: bytes.len() as u64,
            detail: detail(w, h, original_mime),
            text: String::new(),
            image: Some(ImageData {
                mime: original_mime,
                data: bytes.to_vec(),
                width: w,
                height: h,
                original_width: w,
                original_height: h,
            }),
            pdf: None,
            notes: Vec::new(),
        });
    }
    let alpha = img.color().has_alpha();
    let mut edge = limits.image_edge.min(w.max(h));
    for _ in 0..8 {
        let scaled = if w.max(h) > edge {
            img.resize(edge, edge, FilterType::Lanczos3)
        } else {
            img.clone()
        };
        let (format, m) = if alpha {
            (ImageFormat::Png, "image/png")
        } else {
            (ImageFormat::Jpeg, "image/jpeg")
        };
        for q in [85u8, 70, 55] {
            let data = encode(&scaled, format, q).map_err(|e| ReadError::malformed(name, e))?;
            if data.len() <= limits.image_bytes {
                return Ok(Content {
                    kind: Kind::Image,
                    name: name.to_owned(),
                    bytes: bytes.len() as u64,
                    detail: detail(scaled.width(), scaled.height(), m),
                    text: String::new(),
                    image: Some(ImageData {
                        mime: m,
                        data,
                        width: scaled.width(),
                        height: scaled.height(),
                        original_width: w,
                        original_height: h,
                    }),
                    pdf: None,
                    notes: vec![format!(
                        "scaled to {} x {} to fit the provider's image limits",
                        scaled.width(),
                        scaled.height()
                    )],
                });
            }
            if format == ImageFormat::Png {
                break;
            }
        }
        edge = edge * 3 / 4;
    }
    Err(ReadError::new(
        ErrorKind::TooLarge,
        format!("{name} could not be made small enough to send"),
    ))
}
