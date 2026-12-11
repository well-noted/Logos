//! Writes the datasets in `tests/gis/data/` that `tests/gis/record-gis.nlogox` (run in NetLogo)
//! and `tests/gis_match.rs` read. The output is the same on every run.
//!
//! `cargo run -p logos-geo --example gis_fixtures`
//!
//! All data is made up, in WGS 84 / UTM zone 33N over [500000 510000 5000000 5007500], except
//! `places-wgs84`, which is in longitude and latitude so that loading it tests the transform.

use std::path::{Path, PathBuf};

use geo::Area;
use logos_geo::{Envelope, Raster, io};
use shapefile::dbase::{self, FieldValue, TableWriterBuilder};
use shapefile::{Point, Polygon, PolygonRing, Polyline, Writer};

const UTM33: &str = r#"PROJCS["WGS_1984_UTM_Zone_33N",GEOGCS["GCS_WGS_1984",DATUM["D_WGS_1984",SPHEROID["WGS_1984",6378137.0,298.257223563]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]],PROJECTION["Transverse_Mercator"],PARAMETER["False_Easting",500000.0],PARAMETER["False_Northing",0.0],PARAMETER["Central_Meridian",15.0],PARAMETER["Scale_Factor",0.9996],PARAMETER["Latitude_Of_Origin",0.0],UNIT["Meter",1.0]]"#;
const WGS84: &str = r#"GEOGCS["GCS_WGS_1984",DATUM["D_WGS_1984",SPHEROID["WGS_1984",6378137.0,298.257223563]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]]"#;

fn main() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/gis/data");
    std::fs::create_dir_all(&dir).expect("create tests/gis/data");
    write(&dir.join("utm33.prj"), UTM33);
    polygons(&dir);
    lines(&dir);
    points(&dir);
    places(&dir);
    elevation(&dir);
    println!("wrote {}", dir.display());
}

fn write(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}

/// Rings of a polygon, each with whether it is an outer ring.
type Rings = Vec<(Vec<(f64, f64)>, bool)>;
/// Parts of a line.
type Parts = Vec<Vec<(f64, f64)>>;

fn ring(coords: &[(f64, f64)]) -> Vec<Point> {
    coords.iter().map(|&(x, y)| Point::new(x, y)).collect()
}

fn rect(x0: f64, x1: f64, y0: f64, y1: f64) -> Vec<(f64, f64)> {
    vec![(x0, y0), (x0, y1), (x1, y1), (x1, y0)]
}

fn area_ha(rings: &[(Vec<(f64, f64)>, bool)]) -> f64 {
    let a: f64 = rings
        .iter()
        .map(|(r, outer)| {
            let poly = geo::Polygon::new(geo::LineString::from(r.clone()), vec![]);
            let a = poly.unsigned_area();
            if *outer { a } else { -a }
        })
        .sum();
    // Hectares to four decimals: whole square meters.
    a.round() / 10_000.0
}

fn field(name: &str) -> dbase::FieldName {
    name.try_into().expect("a dBase field name")
}

fn polygons(dir: &Path) {
    let shapes: Vec<(f64, &str, Rings)> = vec![
        (
            1.0,
            "farm",
            vec![(rect(500_000.0, 503_000.0, 5_000_000.0, 5_003_000.0), true)],
        ),
        (
            2.0,
            "forest",
            vec![(
                vec![
                    (503_000.0, 5_000_000.0),
                    (503_000.0, 5_002_500.0),
                    (504_500.0, 5_004_000.0),
                    (506_500.0, 5_003_500.0),
                    (507_000.0, 5_000_500.0),
                ],
                true,
            )],
        ),
        (
            3.0,
            "forest",
            vec![
                (rect(500_500.0, 504_500.0, 5_004_000.0, 5_007_500.0), true),
                (rect(501_500.0, 502_500.0, 5_005_000.0, 5_006_000.0), false),
            ],
        ),
        (
            4.0,
            "lake",
            vec![
                (
                    vec![
                        (507_000.0, 5_004_500.0),
                        (508_500.0, 5_007_500.0),
                        (510_000.0, 5_004_500.0),
                    ],
                    true,
                ),
                (rect(505_000.0, 505_800.0, 5_006_500.0, 5_007_200.0), true),
            ],
        ),
        (
            5.0,
            "farm",
            vec![(
                vec![
                    (503_000.0, 5_002_200.0),
                    (502_200.0, 5_003_000.0),
                    (503_000.0, 5_003_800.0),
                    (503_800.0, 5_003_000.0),
                ],
                true,
            )],
        ),
    ];
    let table = TableWriterBuilder::new()
        .add_numeric_field(field("ID"), 4, 0)
        .add_character_field(field("ZONE"), 20)
        .add_numeric_field(field("AREA_HA"), 12, 4);
    let mut w = Writer::from_path(dir.join("polygons.shp"), table).expect("polygons.shp");
    for (id, zone, rings) in &shapes {
        let shape = Polygon::with_rings(
            rings
                .iter()
                .map(|(r, outer)| {
                    if *outer {
                        PolygonRing::Outer(ring(r))
                    } else {
                        PolygonRing::Inner(ring(r))
                    }
                })
                .collect(),
        );
        let mut rec = dbase::Record::default();
        rec.insert("ID".into(), FieldValue::Numeric(Some(*id)));
        rec.insert("ZONE".into(), FieldValue::Character(Some(zone.to_string())));
        rec.insert("AREA_HA".into(), FieldValue::Numeric(Some(area_ha(rings))));
        w.write_shape_and_record(&shape, &rec).expect("polygon");
    }
    write(&dir.join("polygons.prj"), UTM33);
}

fn lines(dir: &Path) {
    let shapes: Vec<(f64, &str, Parts)> = vec![
        (
            1.0,
            "river",
            vec![vec![
                (500_000.0, 5_006_000.0),
                (503_000.0, 5_005_500.0),
                (506_000.0, 5_004_200.0),
                (510_000.0, 5_003_000.0),
            ]],
        ),
        (
            2.0,
            "road",
            vec![
                vec![(501_000.0, 5_000_500.0), (501_000.0, 5_007_000.0)],
                vec![(502_000.0, 5_003_800.0), (509_000.0, 5_003_800.0)],
            ],
        ),
        (
            3.0,
            "track",
            vec![vec![(504_000.0, 5_001_000.0), (505_000.0, 5_002_000.0)]],
        ),
    ];
    let table = TableWriterBuilder::new()
        .add_numeric_field(field("ID"), 4, 0)
        .add_character_field(field("NAME"), 20);
    let mut w = Writer::from_path(dir.join("lines.shp"), table).expect("lines.shp");
    for (id, name, parts) in &shapes {
        let shape = Polyline::with_parts(parts.iter().map(|p| ring(p)).collect());
        let mut rec = dbase::Record::default();
        rec.insert("ID".into(), FieldValue::Numeric(Some(*id)));
        rec.insert("NAME".into(), FieldValue::Character(Some(name.to_string())));
        w.write_shape_and_record(&shape, &rec).expect("line");
    }
    write(&dir.join("lines.prj"), UTM33);
}

/// A linear congruential generator, so the points are the same on every run.
fn lcg(state: &mut u64) -> f64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*state >> 11) as f64 / (1u64 << 53) as f64
}

fn points(dir: &Path) {
    let classes = ["alpha", "beta", "gamma", "Beta"];
    let table = TableWriterBuilder::new()
        .add_character_field(field("NAME"), 10)
        .add_numeric_field(field("VALUE"), 10, 2)
        .add_character_field(field("CLASS"), 10);
    let mut w = Writer::from_path(dir.join("points.shp"), table).expect("points.shp");
    let mut s = 2026;
    for i in 1..=60 {
        let x = 500_000.0 + (lcg(&mut s) * 10_000.0).round();
        let y = 5_000_000.0 + (lcg(&mut s) * 7_500.0).round();
        let value = (lcg(&mut s) * 10_000.0).round() / 100.0;
        let class = classes[(lcg(&mut s) * 4.0) as usize];
        let mut rec = dbase::Record::default();
        rec.insert(
            "NAME".into(),
            FieldValue::Character(Some(format!("P{i:03}"))),
        );
        rec.insert("VALUE".into(), FieldValue::Numeric(Some(value)));
        rec.insert("CLASS".into(), FieldValue::Character(Some(class.into())));
        w.write_shape_and_record(&Point::new(x, y), &rec)
            .expect("point");
    }
    write(&dir.join("points.prj"), UTM33);
}

fn places(dir: &Path) {
    let places = [
        ("Center", 15.06, 45.17),
        ("West", 15.002, 45.15),
        ("East", 15.12, 45.19),
        ("North", 15.05, 45.205),
        ("South", 15.08, 45.15),
        ("Outside", 15.3, 45.4),
        ("Edge", 14.995, 45.16),
    ];
    let table = TableWriterBuilder::new().add_character_field(field("NAME"), 10);
    let mut w = Writer::from_path(dir.join("places-wgs84.shp"), table).expect("places-wgs84.shp");
    for (name, lon, lat) in places {
        let mut rec = dbase::Record::default();
        rec.insert("NAME".into(), FieldValue::Character(Some(name.into())));
        w.write_shape_and_record(&Point::new(lon, lat), &rec)
            .expect("place");
    }
    write(&dir.join("places-wgs84.prj"), WGS84);
}

fn elevation(dir: &Path) {
    let (cols, rows) = (40, 30);
    let mut values = Vec::with_capacity(cols * rows);
    for r in 0..rows {
        for c in 0..cols {
            let no_data = (30..35).contains(&c) && (2..6).contains(&r);
            let (cf, rf) = (c as f64, r as f64);
            let v = 100.0 + 3.0 * cf + 2.0 * rf + 10.0 * (cf / 5.0).sin() * (rf / 4.0).cos();
            values.push(if no_data {
                f64::NAN
            } else {
                (v * 1000.0).round() / 1000.0
            });
        }
    }
    let raster = Raster::from_values(
        cols,
        rows,
        Envelope::new(500_000.0, 510_000.0, 5_000_000.0, 5_007_500.0),
        values,
    )
    .expect("elevation raster");
    io::write_ascii_grid(&raster, &dir.join("elevation.asc")).expect("elevation.asc");
    write(&dir.join("elevation.prj"), UTM33);
}
