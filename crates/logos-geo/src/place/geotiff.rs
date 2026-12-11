//! Reading GeoTIFFs: the pixels of the first band as f64 and the georeference from the
//! ModelPixelScale, ModelTiepoint (or ModelTransformation) and GeoKeyDirectory tags.
//!
//! Handles what the providers' files use: tiled or stripped, uncompressed, LZW or DEFLATE,
//! with the horizontal or floating-point predictor (the `tiff` crate decodes these), and the
//! sample types the supported data sets use (`u8` for WorldCover, `f32` for the Copernicus DEM;
//! the rest are converted). Rotated or sheared rasters are refused.

use std::io::Cursor;
use std::path::Path;

use tiff::decoder::{Decoder, DecodingResult, Limits};
use tiff::tags::Tag;

use crate::place::region::utm_crs;
use crate::{Crs, Envelope, Error, Raster, Result};

const MODEL_PIXEL_SCALE: u16 = 33550;
const MODEL_TIEPOINT: u16 = 33922;
const MODEL_TRANSFORMATION: u16 = 34264;
const GEO_KEY_DIRECTORY: u16 = 34735;
const GDAL_NODATA: u16 = 42113;

/// A GeoTIFF read into a raster over its own coordinates.
#[derive(Clone, Debug)]
pub struct GeoTiff {
    /// The first band, no-data cells as NaN, `envelope` in the file's coordinates, and `crs`
    /// set when the file's EPSG code is WGS 84 geographic, or a WGS 84 UTM zone.
    pub raster: Raster,
    /// The EPSG code from the GeoKey directory (geographic type or projected type), if any.
    pub epsg: Option<u32>,
    /// The no-data value the file declared (`GDAL_NODATA`), before conversion to NaN.
    pub nodata: Option<f64>,
}

pub fn read_geotiff(path: &Path) -> Result<GeoTiff> {
    let bytes = logos_platform_fs::read(path).map_err(|source| Error::Io {
        path: path.display().to_string(),
        source,
    })?;
    parse_geotiff(&bytes).map_err(|message| Error::Format {
        path: path.display().to_string(),
        message,
    })
}

/// The byte offset and value of the first directory's PhotometricInterpretation tag. A palette
/// image (3) is read as gray (1), so its indexes come out as the values.
/// ESA WorldCover's tiles are 8-bit palette images whose indexes are the class codes; the
/// `tiff` crate won't decode a palette as data. Handles classic TIFF and BigTIFF.
fn photometric_at(b: &[u8]) -> Option<(usize, u64)> {
    let le = match b.get(0..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let u16at = |o: usize| -> Option<u64> {
        let v: [u8; 2] = b.get(o..o + 2)?.try_into().ok()?;
        Some(if le {
            u16::from_le_bytes(v)
        } else {
            u16::from_be_bytes(v)
        } as u64)
    };
    let uat = |o: usize, n: usize| -> Option<u64> {
        let s = b.get(o..o + n)?;
        let mut v = 0u64;
        for i in 0..n {
            let byte = if le { s[n - 1 - i] } else { s[i] } as u64;
            v = (v << 8) | byte;
        }
        Some(v)
    };
    let big = match u16at(2)? {
        42 => false,
        43 => true,
        _ => return None,
    };
    let (ifd, count_len, entry_len, value_at) = if big {
        (uat(8, 8)? as usize, 8, 20, 12)
    } else {
        (uat(4, 4)? as usize, 2, 12, 8)
    };
    let n = uat(ifd, count_len)? as usize;
    for i in 0..n {
        let e = ifd + count_len + i * entry_len;
        if u16at(e)? == 262 {
            let at = e + value_at;
            // A single SHORT sits at the start of the value field.
            return Some((at, u16at(at)?));
        }
    }
    None
}

pub fn parse_geotiff(bytes: &[u8]) -> std::result::Result<GeoTiff, String> {
    parse_geotiff_window(bytes, None)
}

/// Like [`read_geotiff`], but only the cells that overlap `window` (in the file's
/// coordinates) are decoded and returned: a 3-degree WorldCover tile is 36,000 by 36,000
/// cells, far too many to hold for one 30 km area. The returned raster's envelope is the
/// whole cells that cover the window.
pub fn read_geotiff_window(path: &Path, window: Envelope) -> Result<GeoTiff> {
    let bytes = logos_platform_fs::read(path).map_err(|source| Error::Io {
        path: path.display().to_string(),
        source,
    })?;
    parse_geotiff_window(&bytes, Some(window)).map_err(|message| Error::Format {
        path: path.display().to_string(),
        message,
    })
}

pub fn parse_geotiff_window(
    bytes: &[u8],
    window: Option<Envelope>,
) -> std::result::Result<GeoTiff, String> {
    let patched;
    let bytes = match photometric_at(bytes) {
        Some((at, 3)) => {
            let mut copy = bytes.to_vec();
            let le = &copy[0..2] == b"II";
            let one = if le {
                1u16.to_le_bytes()
            } else {
                1u16.to_be_bytes()
            };
            copy[at..at + 2].copy_from_slice(&one);
            patched = copy;
            &patched[..]
        }
        _ => bytes,
    };
    let e = |e: tiff::TiffError| e.to_string();
    let mut dec = Decoder::new(Cursor::new(bytes))
        .map_err(e)?
        .with_limits(Limits::unlimited());
    let (w, h) = dec.dimensions().map_err(e)?;
    let (w, h) = (w as usize, h as usize);

    let nodata: Option<f64> = dec
        .get_tag_ascii_string(Tag::Unknown(GDAL_NODATA))
        .ok()
        .and_then(|s| {
            s.trim_matches(|c: char| c == '\0' || c.is_whitespace())
                .parse()
                .ok()
        });

    // The affine part of the georeference: x = x0 + col * dx, y = y0 - row * dy.
    let (x0, y0, dx, dy);
    if let Ok(t) = dec.get_tag_f64_vec(Tag::Unknown(MODEL_TRANSFORMATION)) {
        if t.len() != 16 || t[1] != 0.0 || t[4] != 0.0 {
            return Err("a rotated or sheared GeoTIFF isn't supported".into());
        }
        (x0, y0, dx, dy) = (t[3], t[7], t[0], -t[5]);
    } else {
        let scale = dec
            .get_tag_f64_vec(Tag::Unknown(MODEL_PIXEL_SCALE))
            .map_err(|_| "no georeference (ModelPixelScale is missing)".to_string())?;
        let tie = dec
            .get_tag_f64_vec(Tag::Unknown(MODEL_TIEPOINT))
            .map_err(|_| "no georeference (ModelTiepoint is missing)".to_string())?;
        if scale.len() < 2 || tie.len() < 6 {
            return Err("the georeference tags are too short".into());
        }
        (dx, dy) = (scale[0], scale[1]);
        x0 = tie[3] - tie[0] * dx;
        y0 = tie[4] + tie[1] * dy;
    }
    if dx.is_nan() || dy.is_nan() || dx <= 0.0 || dy <= 0.0 {
        return Err("the pixel size must be above zero (a south-up raster isn't supported)".into());
    }

    // GeoKeys: [version, revision, minor, count], then entries of four shorts.
    let mut epsg = None;
    let mut pixel_is_point = false;
    if let Ok(keys) = dec.get_tag_u16_vec(Tag::Unknown(GEO_KEY_DIRECTORY)) {
        let count = keys.get(3).copied().unwrap_or(0) as usize;
        for k in keys.as_chunks::<4>().0.iter().skip(1).take(count) {
            let (id, location, value) = (k[0], k[1], k[3]);
            if location != 0 {
                continue;
            }
            match id {
                // GeographicType, ProjectedCSType; 32767 is "user defined".
                2048 | 3072 if value != 32767 && value != 0 => epsg = Some(value as u32),
                // GTRasterType: 1 is PixelIsArea, 2 is PixelIsPoint.
                1025 => pixel_is_point = value == 2,
                _ => {}
            }
        }
    }
    // A point raster's tiepoint is a cell's center: the area starts half a cell earlier.
    let (x0, y0) = if pixel_is_point {
        (x0 - dx / 2.0, y0 + dy / 2.0)
    } else {
        (x0, y0)
    };

    // The whole image, or only the cells a window needs.
    let (c0, c1, r0, r1) = match window {
        None => (0, w, 0, h),
        Some(win) => {
            let c0 = (((win.min_x - x0) / dx).floor().max(0.0) as usize).min(w);
            let c1 = (((win.max_x - x0) / dx).ceil().max(0.0) as usize).min(w);
            let r0 = (((y0 - win.max_y) / dy).floor().max(0.0) as usize).min(h);
            let r1 = (((y0 - win.min_y) / dy).ceil().max(0.0) as usize).min(h);
            if c0 >= c1 || r0 >= r1 {
                return Err("the window is outside the file".into());
            }
            (c0, c1, r0, r1)
        }
    };
    let (ww, wh) = (c1 - c0, r1 - r0);
    let bands = dec
        .get_tag_u32(Tag::SamplesPerPixel)
        .map_or(1, |n| n.max(1) as usize);
    let mut values: Vec<f64> = Vec::new();
    if (ww, wh) == (w, h) {
        let all = to_f64(dec.read_image().map_err(e)?)?;
        if all.len() != w * h * bands {
            return Err(format!("{} values for a {w} by {h} image", all.len()));
        }
        values = if bands == 1 {
            all
        } else {
            all.into_iter().step_by(bands).collect()
        };
    } else {
        // Decode only the tiles or strips that overlap the window.
        values.resize(ww * wh, f64::NAN);
        let (cw, ch) = dec.chunk_dimensions();
        let (cw, ch) = (cw as usize, ch as usize);
        let across = w.div_ceil(cw);
        for ty in r0 / ch..=(r1 - 1) / ch {
            for tx in c0 / cw..=(c1 - 1) / cw {
                let index = (ty * across + tx) as u32;
                let (dw, dh) = dec.chunk_data_dimensions(index);
                let (dw, dh) = (dw as usize, dh as usize);
                let data = to_f64(dec.read_chunk(index).map_err(e)?)?;
                if data.len() != dw * dh * bands {
                    return Err(format!("a chunk of {} values for {dw} by {dh}", data.len()));
                }
                for row in (ty * ch).max(r0)..(ty * ch + dh).min(r1) {
                    for col in (tx * cw).max(c0)..(tx * cw + dw).min(c1) {
                        values[(row - r0) * ww + (col - c0)] =
                            data[((row - ty * ch) * dw + (col - tx * cw)) * bands];
                    }
                }
            }
        }
    }
    if let Some(nd) = nodata {
        for v in &mut values {
            if *v == nd || (nd.is_nan() && v.is_nan()) {
                *v = f64::NAN;
            }
        }
    }
    let envelope = Envelope::new(
        x0 + dx * c0 as f64,
        x0 + dx * c1 as f64,
        y0 - dy * r1 as f64,
        y0 - dy * r0 as f64,
    );
    let mut raster = Raster::from_values(ww, wh, envelope, values).map_err(|e| e.to_string())?;
    raster.crs = epsg.and_then(crs_from_epsg);
    Ok(GeoTiff {
        raster,
        epsg,
        nodata,
    })
}

fn to_f64(d: DecodingResult) -> std::result::Result<Vec<f64>, String> {
    Ok(match d {
        DecodingResult::U8(v) => v.into_iter().map(f64::from).collect(),
        DecodingResult::U16(v) => v.into_iter().map(f64::from).collect(),
        DecodingResult::U32(v) => v.into_iter().map(f64::from).collect(),
        DecodingResult::I8(v) => v.into_iter().map(f64::from).collect(),
        DecodingResult::I16(v) => v.into_iter().map(f64::from).collect(),
        DecodingResult::I32(v) => v.into_iter().map(f64::from).collect(),
        DecodingResult::F32(v) => v.into_iter().map(f64::from).collect(),
        DecodingResult::F64(v) => v,
        _ => return Err("this sample type isn't supported".into()),
    })
}

/// The coordinate systems the data sets here come in: WGS 84 geographic (4326) and WGS 84 UTM
/// (326xx north, 327xx south).
pub fn crs_from_epsg(code: u32) -> Option<Crs> {
    match code {
        4326 => Some(Crs::wgs84()),
        32601..=32660 => utm_crs((code - 32600) as u8, false).ok(),
        32701..=32760 => utm_crs((code - 32700) as u8, true).ok(),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    //! Small GeoTIFFs made with the `tiff` encoder, for tests here and in the fetchers.

    use super::*;
    use tiff::encoder::{TiffEncoder, colortype};

    /// A 4326 f32 GeoTIFF of `w` x `h` cells over `[west, east] x [south, north]` with the
    /// given values (row by row from the top), deflate-compressed, with `nodata` declared.
    #[allow(clippy::too_many_arguments)]
    pub fn f32_tiff(
        w: u32,
        h: u32,
        west: f64,
        north: f64,
        cell: f64,
        values: &[f32],
        nodata: Option<&str>,
        compress: bool,
    ) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let mut enc = TiffEncoder::new(&mut out).unwrap();
        if compress {
            enc = enc.with_compression(tiff::encoder::Compression::Deflate(Default::default()));
        }
        let mut img = enc.new_image::<colortype::Gray32Float>(w, h).unwrap();
        geo_tags(img.encoder(), west, north, cell, 4326, false);
        if let Some(nd) = nodata {
            img.encoder()
                .write_tag(Tag::Unknown(GDAL_NODATA), nd)
                .unwrap();
        }
        img.write_data(values).unwrap();
        out.into_inner()
    }

    /// A 4326 u8 GeoTIFF, the shape of a WorldCover tile.
    pub fn u8_tiff(w: u32, h: u32, west: f64, north: f64, cell: f64, values: &[u8]) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let mut enc = TiffEncoder::new(&mut out).unwrap();
        let mut img = enc.new_image::<colortype::Gray8>(w, h).unwrap();
        geo_tags(img.encoder(), west, north, cell, 4326, false);
        img.write_data(values).unwrap();
        out.into_inner()
    }

    pub fn geo_tags<W: std::io::Write + std::io::Seek, K: tiff::encoder::TiffKind>(
        d: &mut tiff::encoder::DirectoryEncoder<'_, W, K>,
        west: f64,
        north: f64,
        cell: f64,
        epsg: u16,
        point: bool,
    ) {
        d.write_tag(Tag::Unknown(MODEL_PIXEL_SCALE), &[cell, cell, 0.0][..])
            .unwrap();
        d.write_tag(
            Tag::Unknown(MODEL_TIEPOINT),
            &[0.0, 0.0, 0.0, west, north, 0.0][..],
        )
        .unwrap();
        let (model, key) = (
            if epsg == 4326 { 2u16 } else { 1 },
            if epsg == 4326 { 2048u16 } else { 3072 },
        );
        let keys: Vec<u16> = vec![
            1,
            1,
            0,
            3,
            1024,
            0,
            1,
            model,
            1025,
            0,
            1,
            if point { 2 } else { 1 },
            key,
            0,
            1,
            epsg,
        ];
        d.write_tag(Tag::Unknown(GEO_KEY_DIRECTORY), &keys[..])
            .unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;

    #[test]
    fn reads_values_envelope_and_crs() {
        let vals: Vec<f32> = (0..12).map(|i| i as f32).collect();
        for compress in [false, true] {
            let bytes = f32_tiff(4, 3, 10.0, 41.0, 0.5, &vals, None, compress);
            let g = parse_geotiff(&bytes).unwrap();
            assert_eq!((g.raster.width, g.raster.height), (4, 3));
            assert_eq!(g.raster.envelope.to_list(), [10.0, 12.0, 39.5, 41.0]);
            assert_eq!(g.epsg, Some(4326));
            assert_eq!(g.raster.value(0, 0), Some(0.0));
            assert_eq!(g.raster.value(3, 2), Some(11.0));
            assert!(g.raster.crs.as_ref().unwrap().is_geographic());
        }
    }

    #[test]
    fn palette_images_read_as_their_indexes() {
        // WorldCover's tiles are 8-bit palette images; the indexes are the class codes.
        let mut bytes = u8_tiff(3, 1, 5.0, 1.0, 0.25, &[10, 40, 80]);
        let (at, value) = photometric_at(&bytes).unwrap();
        assert_eq!(value, 1);
        bytes[at..at + 2].copy_from_slice(&3u16.to_le_bytes());
        assert!(
            Decoder::new(Cursor::new(&bytes[..]))
                .unwrap()
                .read_image()
                .is_err()
        );
        let g = parse_geotiff(&bytes).unwrap();
        assert_eq!(g.raster.values, vec![10.0, 40.0, 80.0]);
    }

    #[test]
    fn declared_no_data_becomes_nan() {
        let vals = [1.0f32, -32768.0, 3.0, 4.0];
        let g =
            parse_geotiff(&f32_tiff(2, 2, 0.0, 2.0, 1.0, &vals, Some("-32768"), false)).unwrap();
        assert_eq!(g.nodata, Some(-32768.0));
        assert!(g.raster.value(1, 0).unwrap().is_nan());
        assert_eq!(g.raster.value(0, 1), Some(3.0));
    }

    #[test]
    fn bytes_read_as_numbers() {
        let g = parse_geotiff(&u8_tiff(3, 1, 5.0, 1.0, 0.25, &[10, 40, 80])).unwrap();
        assert_eq!(g.raster.values, vec![10.0, 40.0, 80.0]);
        assert_eq!(g.raster.envelope.to_list(), [5.0, 5.75, 0.75, 1.0]);
    }

    #[test]
    fn a_file_without_a_georeference_is_refused() {
        let mut out = Cursor::new(Vec::new());
        let mut enc = tiff::encoder::TiffEncoder::new(&mut out).unwrap();
        enc.write_image::<tiff::encoder::colortype::Gray8>(2, 2, &[1, 2, 3, 4])
            .unwrap();
        let err = parse_geotiff(&out.into_inner()).unwrap_err();
        assert!(err.contains("georeference"), "{err}");
        assert!(parse_geotiff(b"not a tiff").is_err());
    }

    #[test]
    fn utm_codes_give_a_crs() {
        assert!(crs_from_epsg(32630).is_some());
        assert!(crs_from_epsg(32719).is_some());
        assert!(crs_from_epsg(3857).is_none());
    }
}
