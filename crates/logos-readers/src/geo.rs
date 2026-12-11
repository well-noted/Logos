//! Geospatial files, described through `logos-geo` and never sent whole: the extent, the
//! coordinate system, the attribute columns and the feature count, or a raster's size, cell
//! size and value range.

use std::path::Path;

use logos_geo::io::{Dataset, load_dataset, parse_ascii_grid, parse_geojson};
use logos_geo::vector::{Value, VectorDataset};
use logos_geo::{Envelope, Raster};

use crate::{Content, ErrorKind, Kind, Limits, ReadError, cut};

fn extent(e: &Envelope) -> String {
    format!(
        "x from {} to {}, y from {} to {}",
        e.min_x, e.max_x, e.min_y, e.max_y
    )
}

fn crs_text(c: Option<&logos_geo::Crs>, geojson: bool) -> String {
    match c {
        Some(c) => c
            .wkt()
            .map_or_else(|| c.proj_string().to_owned(), str::to_owned),
        None if geojson => "WGS 84 (GeoJSON's coordinate system)".into(),
        None => "none given (no .prj file)".into(),
    }
}

fn vector_text(v: &VectorDataset, geojson: bool) -> String {
    let mut out = format!(
        "Vector dataset: {} feature{} of type {}\nExtent: {}\nCoordinate system: {}\nAttributes:\n",
        v.features.len(),
        if v.features.len() == 1 { "" } else { "s" },
        v.shape_type.name(),
        extent(&v.envelope()),
        crs_text(v.crs.as_ref(), geojson),
    );
    for (i, p) in v.property_names.iter().enumerate() {
        let vals: Vec<Value> = v.features.iter().filter_map(|f| f.property(i)).collect();
        let nums: Vec<f64> = vals.iter().filter_map(|x| x.as_number()).collect();
        let texts = vals.iter().filter(|x| x.as_text().is_some()).count();
        let kind = if !nums.is_empty() && texts == 0 {
            let min = nums.iter().copied().fold(f64::INFINITY, f64::min);
            let max = nums.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            format!("number, {min} to {max}")
        } else if texts > 0 {
            let examples: Vec<&str> = vals.iter().filter_map(|x| x.as_text()).take(3).collect();
            format!("text, for example {}", examples.join(", "))
        } else {
            "empty".into()
        };
        out.push_str(&format!("- {p} ({kind})\n"));
    }
    out
}

fn raster_text(r: &Raster) -> String {
    format!(
        "Raster dataset: {} x {} cells, cell size {} x {}\nExtent: {}\nCoordinate system: {}\nValues: {} to {}\n",
        r.width,
        r.height,
        r.cell_width(),
        r.cell_height(),
        extent(&r.envelope),
        crs_text(r.crs.as_ref(), false),
        r.minimum().map_or("none".into(), |v| v.to_string()),
        r.maximum().map_or("none".into(), |v| v.to_string()),
    )
}

fn content(name: &str, size: u64, text: String, detail: &str, limits: &Limits) -> Content {
    let mut notes = vec!["described, not sent whole".to_owned()];
    let mut text = text;
    cut(&mut text, limits.text_bytes, &mut notes);
    Content {
        kind: Kind::Geo,
        name: name.to_owned(),
        bytes: size,
        detail: detail.into(),
        text,
        image: None,
        pdf: None,
        notes,
    }
}

pub(crate) fn describe(name: &str, path: &Path, limits: &Limits) -> Result<Content, ReadError> {
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let ext = crate::extension(name);
    let d = load_dataset(path, None).map_err(|e| ReadError::malformed(name, e))?;
    let (text, detail) = match &d {
        Dataset::Vector(v) => (vector_text(v, ext != "shp"), "vector dataset"),
        Dataset::Raster(r) => (raster_text(r), "raster dataset"),
    };
    Ok(content(name, size, text, detail, limits))
}

/// A dataset from its bytes and the files read with it (`dbf`, `prj`), by extension.
pub(crate) fn describe_parts(
    name: &str,
    bytes: &[u8],
    parts: &[(String, Vec<u8>)],
    limits: &Limits,
) -> Result<Content, ReadError> {
    let part = |ext: &str| {
        parts
            .iter()
            .find(|(e, _)| e.eq_ignore_ascii_case(ext))
            .map(|(_, b)| b.as_slice())
    };
    let crs = part("prj")
        .map(|b| logos_geo::Crs::from_wkt(&crate::text::decode(b).0))
        .transpose()
        .map_err(|e| ReadError::malformed(name, e))?;
    let size = bytes.len() as u64;
    match crate::extension(name).as_str() {
        "shp" => {
            let dbf = part("dbf").ok_or_else(|| {
                ReadError::malformed(name, format!("{name} has no .dbf file beside it"))
            })?;
            let v = logos_geo::io::read_shapefile_from(bytes, dbf, crs)
                .map_err(|e| ReadError::malformed(name, e))?;
            Ok(content(
                name,
                size,
                vector_text(&v, false),
                "vector dataset",
                limits,
            ))
        }
        "asc" | "grd" => {
            let (text, _) = crate::text::decode(bytes);
            let mut r = parse_ascii_grid(&text).map_err(|e| ReadError::malformed(name, e))?;
            r.crs = crs;
            Ok(content(
                name,
                size,
                raster_text(&r),
                "raster dataset",
                limits,
            ))
        }
        _ => describe_bytes(name, bytes, limits),
    }
}

/// GeoJSON and ASCII grids from bytes; a shapefile needs its `.dbf` and `.prj`, so a path.
pub(crate) fn describe_bytes(
    name: &str,
    bytes: &[u8],
    limits: &Limits,
) -> Result<Content, ReadError> {
    let (text, _) = crate::text::decode(bytes);
    let size = bytes.len() as u64;
    match crate::extension(name).as_str() {
        "geojson" => {
            let v = parse_geojson(&text).map_err(|e| ReadError::malformed(name, e))?;
            Ok(content(
                name,
                size,
                vector_text(&v, true),
                "vector dataset",
                limits,
            ))
        }
        "asc" | "grd" => {
            let r = parse_ascii_grid(&text).map_err(|e| ReadError::malformed(name, e))?;
            Ok(content(
                name,
                size,
                raster_text(&r),
                "raster dataset",
                limits,
            ))
        }
        _ => Err(ReadError::new(
            ErrorKind::Unsupported,
            format!(
                "{name} needs the .dbf and .prj files beside it; attach it from its folder with the paperclip"
            ),
        )),
    }
}
