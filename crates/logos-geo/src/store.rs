//! Storing datasets (`gis:store-dataset`) as the gis extension stores them, to the byte, from
//! research into its source (the facts, no code) and NetLogo 7.0.4's recorded files
//! (`crates/logos-native-bridge/tests/gis.rs`):
//!
//! - A raster is an ESRI ASCII grid: its corner and one cell size (the smaller of the cells'
//!   width and height) with at most 6 decimals, then the values with at most 10, each followed
//!   by a space, `NaN` for no value. The lines end as the system ends them (CR LF on Windows),
//!   the last row without an end.
//! - A vector dataset whose file name ends in `.geojson` or `.json` is GeoJSON as the
//!   json-simple library writes it: no spaces, an object's keys in `java.util.HashMap`'s order,
//!   numbers as `Double.toString` writes them (`null` for one that isn't finite), `/` escaped,
//!   and each UTF-16 unit of the text written as its low byte. Geometries are as they were
//!   read: a shapefile's lines and polygons are multi-lines and multipolygons.
//! - Any other name gets `.shp`, `.shx` and `.dbf` in place of its extension. The points are
//!   written as they are and every shape record is numbered 1 (the extension doesn't count
//!   them). The shape type is a point's, or a multipoint's if any feature hasn't exactly one
//!   point, a polyline's or a polygon's.
//! - In the `.dbf`, a property is a character field if any feature's value isn't a number: as
//!   long as its longest value as Java's `toString` writes it (`5.0`), though a number in it is
//!   written as a number field writes one (`5`). Else it is a number field: as long as its
//!   longest value with up to 18 decimals and none it doesn't need, with the most decimals any
//!   of them has; each value is written with exactly that many, to the right, and cut to the
//!   field's length from its end. Field names are made legal for dBase as the extension makes
//!   them: letters and digits only, upper case, at most 10 characters, a prefix shared by long
//!   names cut off. The header's date is the caller's (the extension writes the years since
//!   1900 less 1900 again, the month from 0 and the day of the week from Sunday), and its code
//!   page byte is 1.
//! - Beside a shapefile or a grid, but not for a GeoJSON name, a `.prj` with the coordinate
//!   system, if one is set. The extension writes its own form of the coordinate system there;
//!   this is the WKT the coordinate system was read from.

use std::path::{Path, PathBuf};

use geo::{BoundingRect, Geometry};

use crate::java::{decimal, double_to_string, fixed, hash_map_order};
use crate::vector::{ShapeType, Value, VectorDataset};
use crate::{Crs, Envelope, Error, Raster, Result};

/// What `gis:store-dataset` stores.
pub enum Stored<'a> {
    Vector(&'a VectorDataset),
    Raster(&'a Raster),
}

/// Whether `name` ends in `.extension`, in any case.
pub fn has_extension(name: &str, extension: &str) -> bool {
    let suffix = format!(".{extension}");
    name.len() >= suffix.len()
        && name.is_char_boundary(name.len() - suffix.len())
        && name[name.len() - suffix.len()..].eq_ignore_ascii_case(&suffix)
}

/// `name` with `extension` in place of its own: from its last dot when that isn't its first
/// character or last, as the extension does it (a dot in a folder's name counts too).
pub fn with_extension(name: &str, extension: &str) -> String {
    if has_extension(name, extension) {
        return name.to_string();
    }
    let stem = match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => &name[..i],
        _ => name,
    };
    format!("{stem}.{extension}")
}

/// `gis:store-dataset`: the data into the file `name` and the files beside it (the module's
/// notes), with `crs` the model's coordinate system and `date` the three bytes of a `.dbf`
/// header's date. The file the data went in.
pub fn store_dataset(
    data: Stored<'_>,
    name: &str,
    crs: Option<&Crs>,
    date: [u8; 3],
) -> Result<PathBuf> {
    let geojson = has_extension(name, "geojson") || has_extension(name, "json");
    let path = match data {
        Stored::Raster(raster) => {
            let path = PathBuf::from(with_extension(name, "asc"));
            write_file(&path, ascii_grid(raster, line_end()).as_bytes())?;
            path
        }
        Stored::Vector(dataset) if geojson => {
            let path = PathBuf::from(name);
            write_file(&path, &geojson_bytes(dataset))?;
            path
        }
        Stored::Vector(dataset) => {
            let shp = PathBuf::from(with_extension(name, "shp"));
            let (shapes, index) = shapes(dataset);
            write_file(&shp, &shapes)?;
            write_file(&PathBuf::from(with_extension(name, "shx")), &index)?;
            write_file(
                &PathBuf::from(with_extension(name, "dbf")),
                &dbf(dataset, date),
            )?;
            shp
        }
    };
    if !geojson && let Some(wkt) = crs.and_then(Crs::wkt) {
        let prj = with_extension(&path.to_string_lossy(), "prj");
        write_file(Path::new(&prj), wkt.as_bytes())?;
    }
    Ok(path)
}

fn write_file(path: &Path, data: &[u8]) -> Result<()> {
    std::fs::write(path, data).map_err(|source| Error::Io {
        path: path.display().to_string(),
        source,
    })
}

/// The system's line end, as Java's `println` writes it.
fn line_end() -> &'static str {
    if cfg!(windows) { "\r\n" } else { "\n" }
}

// ---- ESRI ASCII grids ----

fn ascii_grid(raster: &Raster, end: &str) -> String {
    let (w, h) = (raster.width, raster.height);
    let cell = (raster.envelope.width() / w as f64).min(raster.envelope.height() / h as f64);
    let mut out = format!(
        "NCOLS {w}{end}NROWS {h}{end}XLLCORNER {}{end}YLLCORNER {}{end}CELLSIZE {}{end}\
         NODATA_VALUE NaN{end}",
        decimal(raster.envelope.min_x, 6),
        decimal(raster.envelope.min_y, 6),
        decimal(cell, 6)
    );
    for (i, row) in raster.values.chunks(w.max(1)).enumerate() {
        if i > 0 {
            out.push_str(end);
        }
        for v in row {
            out.push_str(&decimal(*v, 10));
            out.push(' ');
        }
    }
    out
}

// ---- GeoJSON ----

/// The dataset's GeoJSON, as the bytes the extension writes (the module's notes).
fn geojson_bytes(dataset: &VectorDataset) -> Vec<u8> {
    let features: Vec<String> = dataset
        .features
        .iter()
        .map(|f| {
            let properties: Vec<(&str, String)> = dataset
                .property_names
                .iter()
                .map(String::as_str)
                .zip(f.properties().iter().map(json_value))
                .collect();
            json_object(&[
                ("type", json_string("Feature")),
                ("geometry", geometry_json(&f.geometry)),
                ("properties", json_object(&properties)),
            ])
        })
        .collect();
    let root = json_object(&[
        ("type", json_string("FeatureCollection")),
        ("features", format!("[{}]", features.join(","))),
    ]);
    // Each UTF-16 unit's low byte, as Java's `RandomAccessFile.writeBytes` writes a string.
    root.encode_utf16().map(|u| u as u8).collect()
}

/// An object with its keys in `java.util.HashMap`'s order; a key given twice keeps its first
/// place and its last value.
fn json_object(pairs: &[(&str, String)]) -> String {
    let keys: Vec<&str> = pairs.iter().map(|(k, _)| *k).collect();
    let members: Vec<String> = hash_map_order(&keys)
        .into_iter()
        .map(|i| {
            let value = pairs
                .iter()
                .rev()
                .find(|(k, _)| *k == keys[i])
                .map(|(_, v)| v);
            format!("{}:{}", json_string(keys[i]), value.map_or("null", |v| v))
        })
        .collect();
    format!("{{{}}}", members.join(","))
}

/// A string as json-simple quotes it: `/` escaped too, and the controls, and the characters
/// from U+007F to U+009F and from U+2000 to U+20FF as `\u` and four upper-case digits.
fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '/' => out.push_str("\\/"),
            '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '\u{2000}'..='\u{20ff}' => {
                out.push_str(&format!("\\u{:04X}", u32::from(c)));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_value(v: &Value) -> String {
    match v {
        Value::Number(n) if n.is_finite() => double_to_string(*n),
        Value::Text(s) => json_string(s),
        Value::Bool(b) => b.to_string(),
        Value::Number(_) | Value::Missing => "null".into(),
    }
}

fn json_point(c: geo::Coord<f64>) -> String {
    format!("[{},{}]", double_to_string(c.x), double_to_string(c.y))
}

fn json_line(points: impl Iterator<Item = geo::Coord<f64>>) -> String {
    format!("[{}]", points.map(json_point).collect::<Vec<_>>().join(","))
}

fn json_polygon(p: &geo::Polygon<f64>) -> String {
    let rings: Vec<String> = std::iter::once(p.exterior())
        .chain(p.interiors())
        .map(|ring| json_line(ring.coords().copied()))
        .collect();
    format!("[{}]", rings.join(","))
}

fn json_list(items: impl Iterator<Item = String>) -> String {
    format!("[{}]", items.collect::<Vec<_>>().join(","))
}

fn geometry_json(g: &Geometry<f64>) -> String {
    let (kind, coordinates) = match g {
        Geometry::Point(p) => ("Point", json_point(p.0)),
        Geometry::MultiPoint(m) => ("MultiPoint", json_list(m.iter().map(|p| json_point(p.0)))),
        Geometry::LineString(l) => ("LineString", json_line(l.coords().copied())),
        Geometry::MultiLineString(m) => (
            "MultiLineString",
            json_list(m.iter().map(|l| json_line(l.coords().copied()))),
        ),
        Geometry::Polygon(p) => ("Polygon", json_polygon(p)),
        Geometry::MultiPolygon(m) => ("MultiPolygon", json_list(m.iter().map(json_polygon))),
        _ => return "{}".into(),
    };
    json_object(&[("type", json_string(kind)), ("coordinates", coordinates)])
}

// ---- Shapefiles ----

const POINT: i32 = 1;
const POLYLINE: i32 = 3;
const POLYGON: i32 = 5;
const MULTIPOINT: i32 = 8;

fn points_of(g: &Geometry<f64>) -> Vec<geo::Coord<f64>> {
    use geo::CoordsIter;
    g.coords_iter().collect()
}

/// The parts of a line or polygon record: each line, or each polygon's outer ring and holes.
fn parts_of(g: &Geometry<f64>) -> Vec<Vec<geo::Coord<f64>>> {
    let line = |l: &geo::LineString<f64>| l.coords().copied().collect::<Vec<_>>();
    let polygon = |p: &geo::Polygon<f64>| {
        std::iter::once(p.exterior())
            .chain(p.interiors())
            .map(line)
            .collect::<Vec<_>>()
    };
    match g {
        Geometry::LineString(l) => vec![line(l)],
        Geometry::MultiLineString(m) => m.iter().map(line).collect(),
        Geometry::Polygon(p) => polygon(p),
        Geometry::MultiPolygon(m) => m.iter().flat_map(polygon).collect(),
        Geometry::Line(l) => vec![vec![l.start, l.end]],
        _ => Vec::new(),
    }
}

/// A box as a shapefile has it: the smallest x and y, then the largest. An empty one is JTS's:
/// 0 and 0, then -1 and -1.
fn put_box(out: &mut Vec<u8>, e: Option<Envelope>) {
    let e = e.unwrap_or(Envelope::new(0.0, -1.0, 0.0, -1.0));
    for v in [e.min_x, e.min_y, e.max_x, e.max_y] {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

fn envelope_of(g: &Geometry<f64>) -> Option<Envelope> {
    g.bounding_rect()
        .map(|r| Envelope::new(r.min().x, r.max().x, r.min().y, r.max().y))
}

/// The `.shp` and the `.shx` of a dataset.
fn shapes(dataset: &VectorDataset) -> (Vec<u8>, Vec<u8>) {
    let shape_type = match dataset.shape_type {
        ShapeType::Point
            if dataset
                .features
                .iter()
                .any(|f| points_of(&f.geometry).len() != 1) =>
        {
            MULTIPOINT
        }
        ShapeType::Point => POINT,
        ShapeType::Line => POLYLINE,
        ShapeType::Polygon => POLYGON,
    };
    let envelope = (!dataset.features.is_empty()).then(|| dataset.envelope());
    let header = |out: &mut Vec<u8>| {
        out.extend_from_slice(&9994i32.to_be_bytes());
        out.extend_from_slice(&[0; 20]);
        out.extend_from_slice(&0i32.to_be_bytes());
        out.extend_from_slice(&1000i32.to_le_bytes());
        out.extend_from_slice(&shape_type.to_le_bytes());
        put_box(out, envelope);
        out.extend_from_slice(&[0; 32]);
    };
    let (mut shp, mut shx) = (Vec::new(), Vec::new());
    header(&mut shp);
    header(&mut shx);
    for f in &dataset.features {
        let g = &f.geometry;
        let mut content = Vec::new();
        content.extend_from_slice(&shape_type.to_le_bytes());
        match shape_type {
            POINT => {
                let c = points_of(g)[0];
                content.extend_from_slice(&c.x.to_le_bytes());
                content.extend_from_slice(&c.y.to_le_bytes());
            }
            MULTIPOINT => {
                let points = points_of(g);
                put_box(&mut content, envelope_of(g));
                content.extend_from_slice(&(points.len() as i32).to_le_bytes());
                for c in points {
                    content.extend_from_slice(&c.x.to_le_bytes());
                    content.extend_from_slice(&c.y.to_le_bytes());
                }
            }
            _ => {
                let parts = parts_of(g);
                put_box(&mut content, envelope_of(g));
                content.extend_from_slice(&(parts.len() as i32).to_le_bytes());
                let total: usize = parts.iter().map(Vec::len).sum();
                content.extend_from_slice(&(total as i32).to_le_bytes());
                let mut start = 0i32;
                for part in &parts {
                    content.extend_from_slice(&start.to_le_bytes());
                    start += part.len() as i32;
                }
                for c in parts.iter().flatten() {
                    content.extend_from_slice(&c.x.to_le_bytes());
                    content.extend_from_slice(&c.y.to_le_bytes());
                }
            }
        }
        let words = (content.len() / 2) as i32;
        shx.extend_from_slice(&((shp.len() / 2) as i32).to_be_bytes());
        shx.extend_from_slice(&words.to_be_bytes());
        shp.extend_from_slice(&1i32.to_be_bytes());
        shp.extend_from_slice(&words.to_be_bytes());
        shp.extend_from_slice(&content);
    }
    for file in [&mut shp, &mut shx] {
        let words = (file.len() / 2) as i32;
        file[24..28].copy_from_slice(&words.to_be_bytes());
    }
    (shp, shx)
}

// ---- dBase ----

/// Field names as the extension makes them legal for dBase (the module's notes).
pub fn legal_field_names(names: &[String]) -> Vec<String> {
    const MAX: usize = 10;
    let clean = |s: &str| -> Vec<char> {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_uppercase)
            .collect()
    };
    let work: Vec<Vec<char>> = names.iter().map(|n| clean(n)).collect();
    let mut result = work.clone();
    for i in 0..result.len() {
        while result[i].len() > MAX {
            // The longest prefix, of two characters or more, that later long names share.
            let mut shared: Option<(usize, Vec<usize>)> = None;
            for j in 2..=result[i].len() {
                let prefix = &result[i][..j];
                let matches: Vec<usize> = (i + 1..result.len())
                    .filter(|&k| {
                        result[k].len() > MAX
                            && result[k].len() >= j
                            && result[k][..j]
                                .iter()
                                .zip(prefix)
                                .all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()))
                    })
                    .collect();
                if matches.is_empty() {
                    break;
                }
                shared = Some((j, matches));
            }
            let Some((len, matches)) = shared else {
                break;
            };
            result[i].drain(..len);
            for k in matches {
                result[k].drain(..len);
            }
        }
    }
    for i in 0..result.len() {
        if result[i].len() > MAX {
            result[i].truncate(MAX);
        } else if work[i].len() > MAX && result[i].len() < MAX {
            let mut name: Vec<char> = work[i][..MAX - result[i].len()].to_vec();
            name.extend(&result[i]);
            result[i] = name;
        }
    }
    result
        .into_iter()
        .map(|c| c.into_iter().collect())
        .collect()
}

/// A value as Java's `toString` writes it, which sizes a character field.
fn java_text(v: &Value) -> String {
    match v {
        Value::Number(n) => double_to_string(*n),
        Value::Text(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Missing => String::new(),
    }
}

/// A value as a character field holds it: a number as a number field writes one.
fn field_text(v: &Value) -> String {
    match v {
        Value::Number(n) => decimal(*n, 18),
        other => java_text(other),
    }
}

/// `text` in a field of `length` bytes: cut to the length, padded with spaces on the right, or
/// on the left when it is aligned to the right.
fn justified(out: &mut Vec<u8>, text: &str, length: usize, right: bool) {
    let bytes: Vec<u8> = text.bytes().take(length).collect();
    let pad = std::iter::repeat_n(b' ', length - bytes.len());
    if right {
        out.extend(pad);
        out.extend_from_slice(&bytes);
    } else {
        out.extend_from_slice(&bytes);
        out.extend(pad);
    }
}

fn dbf(dataset: &VectorDataset, date: [u8; 3]) -> Vec<u8> {
    let names = legal_field_names(&dataset.property_names);
    let n = names.len();
    let rows: Vec<Vec<Value>> = dataset.features.iter().map(|f| f.properties()).collect();
    let cell = |row: &[Value], c: usize| row.get(c).cloned().unwrap_or(Value::Missing);
    let text: Vec<bool> = (0..n)
        .map(|c| {
            rows.iter()
                .any(|r| !matches!(cell(r, c), Value::Number(_) | Value::Missing))
        })
        .collect();
    let mut lengths = vec![0usize; n];
    let mut decimals = vec![0usize; n];
    for row in &rows {
        for c in 0..n {
            match cell(row, c) {
                Value::Missing => {}
                v if text[c] => lengths[c] = lengths[c].max(java_text(&v).len()),
                v => {
                    let s = field_text(&v);
                    lengths[c] = lengths[c].max(s.len());
                    if let Some(dot) = s.find('.') {
                        decimals[c] = decimals[c].max(s.len() - dot - 1);
                    }
                }
            }
        }
    }
    let header_len = 32 + 32 * n + 1;
    let record_len = 1 + lengths.iter().sum::<usize>();
    let mut out = Vec::with_capacity(header_len + record_len * rows.len() + 1);
    out.push(0x03);
    out.extend_from_slice(&date);
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    out.extend_from_slice(&(header_len as u16).to_le_bytes());
    out.extend_from_slice(&(record_len as u16).to_le_bytes());
    out.extend_from_slice(&[0; 17]);
    // The code page: MS-DOS's.
    out.push(1);
    out.extend_from_slice(&[0; 2]);
    for c in 0..n {
        let mut name = [0u8; 11];
        for (i, b) in names[c].bytes().take(10).enumerate() {
            name[i] = b;
        }
        out.extend_from_slice(&name);
        out.push(if text[c] { b'C' } else { b'N' });
        out.extend_from_slice(&[0; 4]);
        out.push(lengths[c] as u8);
        out.push(decimals[c] as u8);
        out.extend_from_slice(&[0; 14]);
    }
    out.push(0x0D);
    for row in &rows {
        out.push(b' ');
        for c in 0..n {
            match cell(row, c) {
                Value::Missing => justified(&mut out, "", lengths[c], false),
                v if text[c] => justified(&mut out, &field_text(&v), lengths[c], false),
                Value::Number(x) => justified(&mut out, &fixed(x, decimals[c]), lengths[c], true),
                _ => justified(&mut out, "", lengths[c], false),
            }
        }
    }
    out.push(0x1A);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::Feature;

    #[test]
    fn file_names() {
        assert_eq!(with_extension("out", "shp"), "out.shp");
        assert_eq!(with_extension("out.SHP", "shp"), "out.SHP");
        assert_eq!(with_extension("out.data", "shp"), "out.shp");
        assert_eq!(with_extension(".hidden", "shp"), ".hidden.shp");
        assert!(has_extension("a.GeoJSON", "geojson"));
    }

    #[test]
    fn legal_field_names_share_prefixes() {
        let names: Vec<String> = ["population-total", "population-urban", "name", "x y"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        // The shared POPULATION goes, then the start of each long name comes back to fill
        // ten characters.
        assert_eq!(
            legal_field_names(&names),
            ["POPULTOTAL", "POPULURBAN", "NAME", "XY"]
        );
    }

    fn dataset(names: &[&str], rows: Vec<Vec<Value>>) -> VectorDataset {
        let features = rows
            .into_iter()
            .map(|r| Feature::new(Geometry::Point(geo::Point::new(1.0, 2.0)), r))
            .collect();
        VectorDataset::new(
            ShapeType::Point,
            names.iter().map(|s| s.to_string()).collect(),
            features,
            None,
        )
    }

    #[test]
    fn dbase_fields_as_the_extension_writes_them() {
        let d = dataset(
            &["VALUE", "ENERGY", "LABEL"],
            vec![
                vec![
                    Value::Number(79.64),
                    Value::Number(0.0),
                    Value::Text(String::new()),
                ],
                vec![
                    Value::Number(80.5),
                    Value::Text("high".into()),
                    Value::Text(String::new()),
                ],
            ],
        );
        let bytes = dbf(&d, [0; 3]);
        // Number: 5 long, 2 decimals; text: sized by "high" (and "0.0"), a number written
        // as "0"; an empty text field is 0 long.
        assert_eq!(&bytes[32 + 16..32 + 18], &[5, 2]);
        assert_eq!(&bytes[64 + 16..64 + 18], &[4, 0]);
        assert_eq!(&bytes[96 + 16..96 + 18], &[0, 0]);
        assert_eq!(bytes[29], 1);
        let records = &bytes[32 + 3 * 32 + 1..bytes.len() - 1];
        assert_eq!(records, b" 79.640    80.50high");
    }

    #[test]
    fn grids_end_their_lines_but_the_last() {
        let values = vec![1.0, 2.5, f64::NAN, 4.0];
        let raster = Raster::from_values(2, 2, Envelope::new(0.0, 2.0, 0.0, 2.0), values).unwrap();
        assert_eq!(
            ascii_grid(&raster, "\r\n"),
            "NCOLS 2\r\nNROWS 2\r\nXLLCORNER 0\r\nYLLCORNER 0\r\nCELLSIZE 1\r\nNODATA_VALUE NaN\r\n1 2.5 \r\nNaN 4 "
        );
    }

    #[test]
    fn geojson_as_json_simple_writes_it() {
        let d = dataset(
            &["NAME", "VALUE", "CLASS"],
            vec![vec![
                Value::Text("a/b".into()),
                Value::Number(79.64),
                Value::Text("alpha".into()),
            ]],
        );
        let text = String::from_utf8(geojson_bytes(&d)).unwrap();
        assert_eq!(
            text,
            r#"{"features":[{"geometry":{"coordinates":[1.0,2.0],"type":"Point"},"type":"Feature","properties":{"VALUE":79.64,"CLASS":"alpha","NAME":"a\/b"}}],"type":"FeatureCollection"}"#
        );
    }
}
