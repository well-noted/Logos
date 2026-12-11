//! Reading datasets: shapefiles (with their `.dbf` and `.prj`), GeoJSON and ESRI ASCII grids
//! (`.asc`, `.grd`); writing ASCII grids.

use std::path::Path;

use geo::{Geometry, Intersects};

use crate::vector::{Feature, ShapeType, Value, VectorDataset};
use crate::{Crs, Envelope, Error, Raster, Result};

/// A dataset `gis:load-dataset` returns.
#[derive(Clone, Debug)]
pub enum Dataset {
    Vector(VectorDataset),
    Raster(Raster),
}

impl Dataset {
    /// `gis:envelope-of` a dataset.
    pub fn envelope(&self) -> Envelope {
        match self {
            Dataset::Vector(v) => v.envelope(),
            Dataset::Raster(r) => r.envelope,
        }
    }
}

/// `gis:load-dataset`: reads the file by its extension, with the coordinate system from the
/// `.prj` file beside it (GeoJSON is WGS 84). With `target` (the coordinate system
/// `gis:load-coordinate-system` set), a vector dataset that has a coordinate system is
/// transformed into it.
pub fn load_dataset(path: &Path, target: Option<&Crs>) -> Result<Dataset> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    let mut dataset = match ext.as_str() {
        "shp" => Dataset::Vector(read_shapefile(path)?),
        "asc" | "grd" => Dataset::Raster(read_ascii_grid(path)?),
        "geojson" | "json" => Dataset::Vector(read_geojson(path)?),
        _ => {
            return Err(format_error(
                path,
                "unknown kind of dataset (.shp, .geojson, .json, .asc and .grd are read)",
            ));
        }
    };
    if let Some(target) = target {
        match &mut dataset {
            Dataset::Vector(v) if v.crs.is_some() => v.reproject(target)?,
            Dataset::Raster(r) if r.crs.as_ref().is_some_and(|c| c != target) => {
                return Err(format_error(
                    path,
                    "transforming a raster into another coordinate system isn't supported yet",
                ));
            }
            _ => {}
        }
    }
    Ok(dataset)
}

/// The coordinate system in the `.prj` file beside a dataset, if there is one.
pub fn read_prj(dataset_path: &Path) -> Result<Option<Crs>> {
    let prj = dataset_path.with_extension("prj");
    if !logos_platform_fs::exists(&prj) {
        return Ok(None);
    }
    Crs::from_wkt(&read_text(&prj)?).map(Some)
}

fn read_text(path: &Path) -> Result<String> {
    logos_platform_fs::read_to_string(path).map_err(|source| Error::Io {
        path: path.display().to_string(),
        source,
    })
}

fn format_error(path: &Path, message: impl Into<String>) -> Error {
    Error::Format {
        path: path.display().to_string(),
        message: message.into(),
    }
}

// ---- Shapefiles ----

/// A shapefile with its attribute table. Lines read as multi-line strings and polygons as
/// multipolygons, with each hole put in the outer ring that holds it.
pub fn read_shapefile(path: &Path) -> Result<VectorDataset> {
    let err = |e: &dyn std::fmt::Display| format_error(path, e.to_string());
    let dbf_path = path.with_extension("dbf");
    let dbf = logos_platform_fs::read(&dbf_path)
        .map_err(|e| err(&format!("cannot read {}: {e}", dbf_path.display())))?;
    let (names, records) = parse_dbf(&dbf).map_err(|e| err(&e))?;
    // In a web page the file is read from the page's table (`logos-platform-fs`); on a computer
    // the reader opens it directly.
    #[cfg(target_arch = "wasm32")]
    let reader = shapefile::ShapeReader::new(std::io::Cursor::new(
        logos_platform_fs::read(path).map_err(|e| err(&e))?,
    ))
    .map_err(|e| err(&e))?;
    #[cfg(not(target_arch = "wasm32"))]
    let reader = shapefile::ShapeReader::from_path(path).map_err(|e| err(&e))?;
    shapefile_of(reader, names, records, read_prj(path)?).map_err(|e| err(&e))
}

/// [`read_shapefile`] from the files' bytes: the `.shp`, its `.dbf`, and the coordinate system
/// of its `.prj` if it has one. For a reader that has checked and read the files itself.
pub fn read_shapefile_from(
    shp: &[u8],
    dbf: &[u8],
    crs: Option<Crs>,
) -> std::result::Result<VectorDataset, String> {
    let (names, records) = parse_dbf(dbf)?;
    let reader =
        shapefile::ShapeReader::new(std::io::Cursor::new(shp)).map_err(|e| e.to_string())?;
    shapefile_of(reader, names, records, crs)
}

fn shapefile_of<T: std::io::Read + std::io::Seek>(
    mut reader: shapefile::ShapeReader<T>,
    names: Vec<String>,
    records: Vec<Vec<Value>>,
    crs: Option<Crs>,
) -> std::result::Result<VectorDataset, String> {
    let shape_type = match reader.header().shape_type {
        shapefile::ShapeType::Point
        | shapefile::ShapeType::PointZ
        | shapefile::ShapeType::PointM
        | shapefile::ShapeType::Multipoint
        | shapefile::ShapeType::MultipointZ
        | shapefile::ShapeType::MultipointM => ShapeType::Point,
        shapefile::ShapeType::Polyline
        | shapefile::ShapeType::PolylineZ
        | shapefile::ShapeType::PolylineM => ShapeType::Line,
        shapefile::ShapeType::Polygon
        | shapefile::ShapeType::PolygonZ
        | shapefile::ShapeType::PolygonM => ShapeType::Polygon,
        other => return Err(format!("{other} shapes aren't supported")),
    };
    let mut features = Vec::new();
    let mut records = records.into_iter();
    for shape in reader.iter_shapes() {
        let shape = shape.map_err(|e| e.to_string())?;
        let properties = records
            .next()
            .unwrap_or_else(|| vec![Value::Missing; names.len()]);
        features.push(Feature::new(shape_geometry(&shape), properties));
    }
    Ok(VectorDataset::new(shape_type, names, features, crs))
}

/// A dBASE table (a shapefile's `.dbf`): its field names and each record's values in order.
/// Read here rather than by the `dbase` crate so that a number field whose text isn't a number
/// (Ticket Sales' road addresses hold "144-32") is a missing value instead of failing the
/// whole table. Text is read as UTF-8, any bytes that aren't kept as replacement characters.
fn parse_dbf(bytes: &[u8]) -> std::result::Result<(Vec<String>, Vec<Vec<Value>>), String> {
    let u16_at = |i: usize| {
        bytes
            .get(i..i + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
    };
    let u32_at = |i: usize| {
        bytes
            .get(i..i + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let truncated = || "the table is cut short".to_string();
    let count = u32_at(4).ok_or_else(truncated)? as usize;
    let header = usize::from(u16_at(8).ok_or_else(truncated)?);
    let width = usize::from(u16_at(10).ok_or_else(truncated)?);
    let mut fields = Vec::new();
    let mut at = 32;
    while at + 32 <= header && bytes.get(at).is_some_and(|b| *b != 0x0D) {
        let d = &bytes[at..at + 32];
        let name: String = d[..11]
            .iter()
            .take_while(|b| **b != 0)
            .map(|b| char::from(*b))
            .collect();
        fields.push((name, d[11], usize::from(d[16])));
        at += 32;
    }
    let mut records = Vec::with_capacity(count);
    for r in 0..count {
        let start = header + r * width;
        let Some(row) = bytes.get(start..start + width) else {
            break;
        };
        let mut values = Vec::with_capacity(fields.len());
        let mut pos = 1;
        for (_, kind, len) in &fields {
            let raw = row.get(pos..pos + len).unwrap_or(&[]);
            pos += len;
            values.push(dbf_field(*kind, raw));
        }
        records.push(values);
    }
    Ok((fields.into_iter().map(|(n, _, _)| n).collect(), records))
}

/// One field's value by its dBASE type.
fn dbf_field(kind: u8, raw: &[u8]) -> Value {
    let text = String::from_utf8_lossy(raw);
    let trimmed = text.trim();
    match kind {
        b'C' => Value::Text(text.trim_end().to_string()),
        b'N' | b'F' => trimmed.parse().map_or(Value::Missing, Value::Number),
        b'L' => match trimmed.chars().next() {
            Some('T' | 't' | 'Y' | 'y') => Value::Bool(true),
            Some('F' | 'f' | 'N' | 'n') => Value::Bool(false),
            _ => Value::Missing,
        },
        b'D' if !trimmed.is_empty() => Value::Text(trimmed.to_string()),
        b'I' if raw.len() == 4 => Value::Number(f64::from(i32::from_le_bytes([
            raw[0], raw[1], raw[2], raw[3],
        ]))),
        b'O' if raw.len() == 8 => {
            let mut b = [0u8; 8];
            b.copy_from_slice(raw);
            Value::Number(f64::from_le_bytes(b))
        }
        _ => Value::Missing,
    }
}

fn xy<P: shapefile::record::traits::HasXY>(p: &P) -> geo::Coord<f64> {
    geo::coord! { x: p.x(), y: p.y() }
}

fn shape_geometry(shape: &shapefile::Shape) -> Geometry<f64> {
    use shapefile::Shape as S;
    match shape {
        S::Point(p) => Geometry::Point(xy(p).into()),
        S::PointM(p) => Geometry::Point(xy(p).into()),
        S::PointZ(p) => Geometry::Point(xy(p).into()),
        S::Multipoint(m) => multipoint(m.points()),
        S::MultipointM(m) => multipoint(m.points()),
        S::MultipointZ(m) => multipoint(m.points()),
        S::Polyline(l) => lines(l.parts()),
        S::PolylineM(l) => lines(l.parts()),
        S::PolylineZ(l) => lines(l.parts()),
        S::Polygon(p) => polygons(p.rings()),
        S::PolygonM(p) => polygons(p.rings()),
        S::PolygonZ(p) => polygons(p.rings()),
        S::NullShape | S::Multipatch(_) => {
            Geometry::GeometryCollection(geo::GeometryCollection::default())
        }
    }
}

fn multipoint<P: shapefile::record::traits::HasXY>(points: &[P]) -> Geometry<f64> {
    Geometry::MultiPoint(points.iter().map(|p| geo::Point::from(xy(p))).collect())
}

fn lines<P: shapefile::record::traits::HasXY>(parts: &[Vec<P>]) -> Geometry<f64> {
    Geometry::MultiLineString(geo::MultiLineString::new(
        parts
            .iter()
            .map(|part| part.iter().map(xy).collect())
            .collect(),
    ))
}

fn polygons<P: shapefile::record::traits::HasXY>(
    rings: &[shapefile::PolygonRing<P>],
) -> Geometry<f64> {
    let mut shells: Vec<(geo::LineString<f64>, Vec<geo::LineString<f64>>)> = Vec::new();
    let mut holes = Vec::new();
    for ring in rings {
        let line: geo::LineString<f64> = ring.points().iter().map(xy).collect();
        match ring {
            shapefile::PolygonRing::Outer(_) => shells.push((line, Vec::new())),
            shapefile::PolygonRing::Inner(_) => holes.push(line),
        }
    }
    for hole in holes {
        let first = hole.0.first().copied();
        let owner = first
            .and_then(|c| {
                shells.iter().position(|(shell, _)| {
                    geo::Polygon::new(shell.clone(), vec![]).intersects(&geo::Point::from(c))
                })
            })
            .or(shells.len().checked_sub(1));
        match owner {
            Some(k) => shells[k].1.push(hole),
            // A hole with no outer ring is taken as an outer ring.
            None => shells.push((hole, Vec::new())),
        }
    }
    Geometry::MultiPolygon(
        shells
            .into_iter()
            .map(|(shell, holes)| geo::Polygon::new(shell, holes))
            .collect(),
    )
}

// ---- GeoJSON ----

/// A GeoJSON file: a feature collection, one feature or one geometry, in WGS 84. Its
/// properties as the gis extension reads them (research into its source: the facts, no
/// code): listed in `java.util.HashMap`'s order (each feature's in that order for its own
/// properties, the names new to the dataset put so into one more map, whose order lists them);
/// a property is a number if its first value is one, else text, `true` and `false` as text; a
/// feature without it has 0 or empty text.
pub fn read_geojson(path: &Path) -> Result<VectorDataset> {
    parse_geojson(&read_text(path)?).map_err(|m| format_error(path, m))
}

pub fn parse_geojson(text: &str) -> std::result::Result<VectorDataset, String> {
    use serde_json::Value as J;
    let root: J = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let ordered: Ordered = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let collection = root.get("type").and_then(J::as_str) == Some("FeatureCollection");
    let items: Vec<&J> = match root.get("type").and_then(J::as_str) {
        Some("FeatureCollection") => root
            .get("features")
            .and_then(J::as_array)
            .ok_or("a FeatureCollection without features")?
            .iter()
            .collect(),
        Some(_) => vec![&root],
        None => return Err("not GeoJSON: no type".into()),
    };
    let ordered_items: Vec<&Ordered> = match ordered.get("features") {
        Some(Ordered::Array(features)) if collection => features.iter().collect(),
        _ => vec![&ordered],
    };
    // Each property's name and whether it is a number, in the order the extension puts them.
    let mut kinds: Vec<(String, bool)> = Vec::new();
    for (item, keys) in items.iter().zip(&ordered_items) {
        let keys = keys
            .get("properties")
            .map(Ordered::keys)
            .unwrap_or_default();
        for i in crate::java::hash_map_order(&keys) {
            let key = keys[i];
            let number = matches!(
                item.get("properties").and_then(|p| p.get(key)),
                Some(J::Number(_))
            );
            match kinds.iter().find(|(k, _)| k == key) {
                Some((_, was)) if *was != number => {
                    let kind = |n: bool| if n { "NUMBER" } else { "STRING" };
                    return Err(format!(
                        "All features properties of the same name must be of the same \
                         datatype. The property {key}has one value of type of {}and one \
                         property type of {}",
                        kind(*was),
                        kind(number)
                    ));
                }
                Some(_) => {}
                None => kinds.push((key.to_string(), number)),
            }
        }
    }
    let order = crate::java::hash_map_order(&kinds.iter().map(|(k, _)| k).collect::<Vec<_>>());
    let columns: Vec<(String, bool)> = order.into_iter().map(|i| kinds[i].clone()).collect();
    let mut rows: Vec<(Geometry<f64>, Vec<Value>)> = Vec::new();
    let mut shape_type = None;
    for item in items {
        let (geometry, props) = if item.get("type").and_then(J::as_str) == Some("Feature") {
            (item.get("geometry"), item.get("properties"))
        } else {
            (Some(item), None)
        };
        let geometry = match geometry {
            Some(g) if !g.is_null() => {
                let (g, kind) = geojson_geometry(g)?;
                shape_type.get_or_insert(kind);
                g
            }
            _ => Geometry::GeometryCollection(geo::GeometryCollection::default()),
        };
        let values = columns
            .iter()
            .map(|(name, number)| match props.and_then(|p| p.get(name)) {
                None if *number => Value::Number(0.0),
                None => Value::Text(String::new()),
                Some(J::Number(n)) => Value::Number(n.as_f64().unwrap_or(f64::NAN)),
                Some(J::String(s)) => Value::Text(s.clone()),
                Some(J::Bool(b)) => Value::Text(b.to_string()),
                Some(J::Null) => Value::Missing,
                Some(other) => Value::Text(other.to_string()),
            })
            .collect();
        rows.push((geometry, values));
    }
    let features = rows
        .into_iter()
        .map(|(geometry, values)| Feature::new(geometry, values))
        .collect();
    Ok(VectorDataset::new(
        shape_type.unwrap_or(ShapeType::Point),
        columns.into_iter().map(|(name, _)| name).collect(),
        features,
        Some(Crs::wgs84()),
    ))
}

/// A JSON value with its objects' keys in the text's order, which `serde_json::Value` doesn't
/// keep (it sorts them).
enum Ordered {
    Object(Vec<(String, Ordered)>),
    Array(Vec<Ordered>),
    Other,
}

impl Ordered {
    fn get(&self, key: &str) -> Option<&Ordered> {
        match self {
            Ordered::Object(members) => members.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn keys(&self) -> Vec<&str> {
        match self {
            Ordered::Object(members) => members.iter().map(|(k, _)| k.as_str()).collect(),
            _ => Vec::new(),
        }
    }
}

impl<'de> serde::Deserialize<'de> for Ordered {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = Ordered;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("JSON")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Ordered, A::Error> {
                let mut members = Vec::new();
                while let Some(member) = map.next_entry::<String, Ordered>()? {
                    members.push(member);
                }
                Ok(Ordered::Object(members))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Ordered, A::Error> {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element::<Ordered>()? {
                    items.push(item);
                }
                Ok(Ordered::Array(items))
            }
            fn visit_bool<E>(self, _: bool) -> std::result::Result<Ordered, E> {
                Ok(Ordered::Other)
            }
            fn visit_i64<E>(self, _: i64) -> std::result::Result<Ordered, E> {
                Ok(Ordered::Other)
            }
            fn visit_u64<E>(self, _: u64) -> std::result::Result<Ordered, E> {
                Ok(Ordered::Other)
            }
            fn visit_f64<E>(self, _: f64) -> std::result::Result<Ordered, E> {
                Ok(Ordered::Other)
            }
            fn visit_str<E>(self, _: &str) -> std::result::Result<Ordered, E> {
                Ok(Ordered::Other)
            }
            fn visit_unit<E>(self) -> std::result::Result<Ordered, E> {
                Ok(Ordered::Other)
            }
        }
        d.deserialize_any(Visitor)
    }
}

fn geojson_geometry(
    g: &serde_json::Value,
) -> std::result::Result<(Geometry<f64>, ShapeType), String> {
    use serde_json::Value as J;
    fn position(v: &J) -> std::result::Result<geo::Coord<f64>, String> {
        let a = v.as_array().ok_or("a position isn't a list")?;
        match (a.first().and_then(J::as_f64), a.get(1).and_then(J::as_f64)) {
            (Some(x), Some(y)) => Ok(geo::coord! { x: x, y: y }),
            _ => Err("a position needs two numbers".into()),
        }
    }
    fn list(v: &J) -> std::result::Result<&Vec<J>, String> {
        v.as_array()
            .ok_or_else(|| "expected a list of coordinates".to_string())
    }
    fn line(v: &J) -> std::result::Result<geo::LineString<f64>, String> {
        list(v)?
            .iter()
            .map(position)
            .collect::<std::result::Result<Vec<_>, _>>()
            .map(Into::into)
    }
    fn polygon(v: &J) -> std::result::Result<geo::Polygon<f64>, String> {
        let rings = list(v)?
            .iter()
            .map(line)
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut rings = rings.into_iter();
        let shell = rings.next().ok_or("a polygon without rings")?;
        Ok(geo::Polygon::new(shell, rings.collect()))
    }
    let kind = g.get("type").and_then(J::as_str).unwrap_or("");
    let coords = g.get("coordinates").unwrap_or(&J::Null);
    Ok(match kind {
        "Point" => (Geometry::Point(position(coords)?.into()), ShapeType::Point),
        "MultiPoint" => (
            Geometry::MultiPoint(
                list(coords)?
                    .iter()
                    .map(|p| position(p).map(geo::Point::from))
                    .collect::<std::result::Result<Vec<_>, _>>()?
                    .into(),
            ),
            ShapeType::Point,
        ),
        "LineString" => (
            Geometry::MultiLineString(geo::MultiLineString::new(vec![line(coords)?])),
            ShapeType::Line,
        ),
        "MultiLineString" => (
            Geometry::MultiLineString(geo::MultiLineString::new(
                list(coords)?
                    .iter()
                    .map(line)
                    .collect::<std::result::Result<_, _>>()?,
            )),
            ShapeType::Line,
        ),
        "Polygon" => (
            Geometry::MultiPolygon(geo::MultiPolygon::new(vec![polygon(coords)?])),
            ShapeType::Polygon,
        ),
        "MultiPolygon" => (
            Geometry::MultiPolygon(geo::MultiPolygon::new(
                list(coords)?
                    .iter()
                    .map(polygon)
                    .collect::<std::result::Result<_, _>>()?,
            )),
            ShapeType::Polygon,
        ),
        other => return Err(format!("{other} geometries aren't supported")),
    })
}

// ---- ESRI ASCII grids ----

/// An ESRI ASCII grid, with the coordinate system from its `.prj` file.
pub fn read_ascii_grid(path: &Path) -> Result<Raster> {
    let mut raster = parse_ascii_grid(&read_text(path)?).map_err(|m| format_error(path, m))?;
    raster.crs = read_prj(path)?;
    Ok(raster)
}

/// An ESRI ASCII grid's text: the header (`ncols`, `nrows`, `xllcorner` or `xllcenter`,
/// `yllcorner` or `yllcenter`, `cellsize` or `dx` and `dy`, and an optional `NODATA_value`),
/// then the values row by row from the top. No-data cells become NaN.
pub fn parse_ascii_grid(text: &str) -> std::result::Result<Raster, String> {
    let mut words = text.split_whitespace().peekable();
    let mut header: Vec<(String, f64)> = Vec::new();
    while let Some(w) = words.peek() {
        if !w.starts_with(|c: char| c.is_ascii_alphabetic()) || w.eq_ignore_ascii_case("nan") {
            break;
        }
        let key = words.next().unwrap_or_default().to_ascii_lowercase();
        let value = words
            .next()
            .and_then(|v| v.parse::<f64>().ok())
            .ok_or_else(|| format!("{key} has no number"))?;
        header.push((key, value));
    }
    let get = |k: &str| header.iter().find(|(h, _)| h == k).map(|(_, v)| *v);
    let width = get("ncols").ok_or("no ncols")? as usize;
    let height = get("nrows").ok_or("no nrows")? as usize;
    let (dx, dy) = match (get("cellsize"), get("dx"), get("dy")) {
        (Some(c), _, _) => (c, c),
        (None, Some(dx), Some(dy)) => (dx, dy),
        _ => return Err("no cellsize".into()),
    };
    let min_x = match (get("xllcorner"), get("xllcenter")) {
        (Some(x), _) => x,
        (None, Some(x)) => x - dx / 2.0,
        _ => return Err("no xllcorner".into()),
    };
    let min_y = match (get("yllcorner"), get("yllcenter")) {
        (Some(y), _) => y,
        (None, Some(y)) => y - dy / 2.0,
        _ => return Err("no yllcorner".into()),
    };
    let nodata = get("nodata_value");
    let values = words
        .map(|w| {
            w.parse::<f64>()
                .map(|v| if Some(v) == nodata { f64::NAN } else { v })
                .map_err(|_| format!("{w} isn't a number"))
        })
        .collect::<std::result::Result<Vec<f64>, String>>()?;
    let envelope = Envelope::new(
        min_x,
        min_x + dx * width as f64,
        min_y,
        min_y + dy * height as f64,
    );
    Raster::from_values(width, height, envelope, values).map_err(|e| e.to_string())
}

/// An ESRI ASCII grid's text, with NaN written as -9999.
pub fn format_ascii_grid(raster: &Raster) -> String {
    let (dx, dy) = (raster.cell_width(), raster.cell_height());
    let mut out = format!(
        "ncols {}\nnrows {}\nxllcorner {}\nyllcorner {}\n",
        raster.width, raster.height, raster.envelope.min_x, raster.envelope.min_y
    );
    if dx == dy {
        out.push_str(&format!("cellsize {dx}\n"));
    } else {
        out.push_str(&format!("dx {dx}\ndy {dy}\n"));
    }
    out.push_str("NODATA_value -9999\n");
    for row in raster.values.chunks(raster.width) {
        let line: Vec<String> = row
            .iter()
            .map(|v| {
                if v.is_nan() {
                    "-9999".to_string()
                } else {
                    v.to_string()
                }
            })
            .collect();
        out.push_str(&line.join(" "));
        out.push('\n');
    }
    out
}

pub fn write_ascii_grid(raster: &Raster, path: &Path) -> Result<()> {
    std::fs::write(path, format_ascii_grid(raster)).map_err(|source| Error::Io {
        path: path.display().to_string(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_field_that_is_not_a_number_has_no_value() {
        assert_eq!(dbf_field(b'N', b"  12.50"), Value::Number(12.5));
        assert_eq!(dbf_field(b'N', b" 144-32"), Value::Missing);
        assert_eq!(dbf_field(b'N', b"       "), Value::Missing);
        assert_eq!(
            dbf_field(b'C', b"Main St   "),
            Value::Text("Main St".into())
        );
        assert_eq!(dbf_field(b'L', b"T"), Value::Bool(true));
    }

    #[test]
    fn ascii_grids_round_trip() {
        let text = "ncols 3\nNROWS 2\nxllcenter 5\nyllcorner 100\ncellsize 10\nNODATA_value -9999\n1 2 3\n4 -9999 6.5\n";
        let r = parse_ascii_grid(text).unwrap();
        assert_eq!(r.envelope.to_list(), [0.0, 30.0, 100.0, 120.0]);
        assert_eq!(r.value(2, 1), Some(6.5));
        assert!(r.value(1, 1).unwrap().is_nan());
        let again = parse_ascii_grid(&format_ascii_grid(&r)).unwrap();
        assert_eq!(again.envelope, r.envelope);
        assert_eq!(format_ascii_grid(&again), format_ascii_grid(&r));
        assert!(
            parse_ascii_grid("ncols 2\nnrows 1\nxllcorner 0\nyllcorner 0\ncellsize 1\n1\n")
                .is_err()
        );
    }

    #[test]
    fn geojson_features_and_properties() {
        let text = r#"{"type":"FeatureCollection","features":[
            {"type":"Feature","geometry":{"type":"Polygon","coordinates":[[[0,0],[4,0],[4,4],[0,4],[0,0]],[[1,1],[1,2],[2,2],[1,1]]]},
             "properties":{"NAME":"a","SIZE":3}},
            {"type":"Feature","geometry":{"type":"MultiPolygon","coordinates":[[[[10,10],[11,10],[11,11],[10,10]]]]},
             "properties":{"SIZE":4.5,"OPEN":true}}]}"#;
        let d = parse_geojson(text).unwrap();
        assert_eq!(d.shape_type, ShapeType::Polygon);
        // NetLogo's order; a missing text is empty, true is text.
        assert_eq!(d.property_names, vec!["SIZE", "NAME", "OPEN"]);
        assert_eq!(
            d.property_value(1, "name"),
            Some(Value::Text(String::new()))
        );
        assert_eq!(d.property_value(1, "SIZE"), Some(Value::Number(4.5)));
        assert_eq!(
            d.property_value(1, "OPEN"),
            Some(Value::Text("true".into()))
        );
        assert_eq!(d.vertex_lists(0).len(), 2);
        assert_eq!(d.envelope().to_list(), [0.0, 11.0, 0.0, 11.0]);
        assert!(d.crs.as_ref().unwrap().is_geographic());
        assert!(parse_geojson(r#"{"type":"Feature","geometry":{"type":"Curve"}}"#).is_err());
    }
}
