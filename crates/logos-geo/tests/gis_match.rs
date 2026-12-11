//! logos-geo against NetLogo's gis extension.
//!
//! `tests/gis/record-gis.nlogox`, run in NetLogo 7.0.4, writes `tests/gis/gis-recorded.txt`:
//! one line per key, the key and the gis extension's value written with `file-write`. The
//! `match_gis_*` tests compute the same keys here and compare, except the keys listed in
//! `KNOWN_DIFFERENCES`. Record again (and commit the file) after changing the model.
//!
//! The other tests check that the datasets read as written, the reader of recorded lines
//! works, and every recorded key has a Rust side.

use std::path::PathBuf;

use geo::Geometry;
use logos_geo::vector::{self, Value};
use logos_geo::{
    Crs, Dataset, Envelope, GisSpace, Raster, SamplingMethod, VectorDataset, World, load_dataset,
};

// ---- The probes; the same lists are in record-gis.nlogox ----

const PROBE_POINTS: [(f64, f64); 9] = [
    (0.0, 0.0),
    (-10.3, 4.7),
    (12.25, -6.5),
    (19.9, 13.2),
    (-19.6, -14.4),
    (5.5, 5.5),
    (-3.21, -9.87),
    (8.0, 0.49),
    (-20.4, 15.4),
];
const LAT_LON_PROBES: [(f64, f64); 5] = [
    (45.17, 15.06),
    (45.15, 15.002),
    (45.19, 15.12),
    (45.205, 15.05),
    (45.0, 15.0),
];
const PROBE_PATCHES: [(i32, i32); 4] = [(0, 0), (-20, -15), (20, 15), (3, -7)];
const METHODS: [&str; 4] = ["NEAREST_NEIGHBOR", "BILINEAR", "BICUBIC", "BICUBIC_2"];
const RESAMPLE_ENVELOPE: [f64; 4] = [501_000.0, 509_000.0, 5_001_000.0, 5_006_000.0];

fn gis_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/gis")
}

// ---- NetLogo values, as file-write writes them ----

#[derive(Clone, Debug, PartialEq)]
enum Lit {
    Num(f64),
    Str(String),
    Bool(bool),
    List(Vec<Lit>),
    Nobody,
    /// Anything else, such as an extension object.
    Other(String),
}

fn parse_line(line: &str) -> Result<(String, Lit), String> {
    let chars: Vec<char> = line.chars().collect();
    let mut at = 0;
    let key = match parse_lit(&chars, &mut at)? {
        Lit::Str(k) => k,
        other => return Err(format!("a line starts with {other:?}, not a key")),
    };
    let value = parse_lit(&chars, &mut at)?;
    Ok((key, value))
}

fn parse_lit(chars: &[char], at: &mut usize) -> Result<Lit, String> {
    while chars.get(*at).is_some_and(|c| c.is_whitespace()) {
        *at += 1;
    }
    match chars.get(*at) {
        None => Err("the line ends early".into()),
        Some('[') => {
            *at += 1;
            let mut items = Vec::new();
            loop {
                while chars.get(*at).is_some_and(|c| c.is_whitespace()) {
                    *at += 1;
                }
                if chars.get(*at) == Some(&']') {
                    *at += 1;
                    return Ok(Lit::List(items));
                }
                items.push(parse_lit(chars, at)?);
            }
        }
        Some('"') => {
            *at += 1;
            let mut s = String::new();
            loop {
                match chars.get(*at) {
                    None => return Err("a string isn't closed".into()),
                    Some('"') => {
                        *at += 1;
                        return Ok(Lit::Str(s));
                    }
                    Some('\\') => {
                        let c = chars.get(*at + 1).copied().unwrap_or('\\');
                        s.push(match c {
                            'n' => '\n',
                            't' => '\t',
                            'r' => '\r',
                            other => other,
                        });
                        *at += 2;
                    }
                    Some(&c) => {
                        s.push(c);
                        *at += 1;
                    }
                }
            }
        }
        Some('{') => {
            let start = *at;
            let mut depth = 0;
            while let Some(&c) = chars.get(*at) {
                *at += 1;
                match c {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            Ok(Lit::Other(chars[start..*at].iter().collect()))
        }
        Some(_) => {
            let start = *at;
            while chars
                .get(*at)
                .is_some_and(|c| !c.is_whitespace() && *c != ']' && *c != '[')
            {
                *at += 1;
            }
            let word: String = chars[start..*at].iter().collect();
            Ok(match word.as_str() {
                "true" => Lit::Bool(true),
                "false" => Lit::Bool(false),
                "nobody" => Lit::Nobody,
                "NaN" => Lit::Num(f64::NAN),
                "Infinity" => Lit::Num(f64::INFINITY),
                "-Infinity" => Lit::Num(f64::NEG_INFINITY),
                _ => word.parse().map(Lit::Num).unwrap_or(Lit::Other(word)),
            })
        }
    }
}

fn is_error(l: &Lit) -> bool {
    matches!(l, Lit::List(items) if items.first() == Some(&Lit::Str("error".into())))
}

/// How far numbers may differ: `abs + rel * max(|a|, |b|)`.
#[derive(Clone, Copy)]
struct Tolerance {
    abs: f64,
    rel: f64,
}

const EXACT: Tolerance = Tolerance {
    abs: 1e-9,
    rel: 1e-12,
};

/// Where `recorded` and `computed` first differ, or `None` when they match. Two errors match
/// whatever their messages.
fn difference(recorded: &Lit, computed: &Lit, tol: Tolerance, path: &str) -> Option<String> {
    if is_error(recorded) && is_error(computed) {
        return None;
    }
    let differs = || {
        Some(format!(
            "{path}: recorded {recorded:?}, computed {computed:?}"
        ))
    };
    match (recorded, computed) {
        (Lit::Num(a), Lit::Num(b)) => {
            let same = (a.is_nan() && b.is_nan())
                || a == b
                || (a - b).abs() <= tol.abs + tol.rel * a.abs().max(b.abs());
            if same { None } else { differs() }
        }
        (Lit::List(a), Lit::List(b)) => {
            if a.len() != b.len() {
                return Some(format!(
                    "{path}: recorded {} items, computed {}",
                    a.len(),
                    b.len()
                ));
            }
            a.iter()
                .zip(b)
                .enumerate()
                .find_map(|(i, (x, y))| difference(x, y, tol, &format!("{path}[{i}]")))
        }
        _ if recorded == computed => None,
        _ => differs(),
    }
}

// ---- Turning results into NetLogo values ----

fn num(n: f64) -> Lit {
    Lit::Num(n)
}

fn text(s: &str) -> Lit {
    Lit::Str(s.into())
}

fn error() -> Lit {
    Lit::List(vec![text("error"), Lit::Other("(computed)".into())])
}

fn ok() -> Lit {
    text("ok")
}

fn envelope(e: Envelope) -> Lit {
    Lit::List(e.to_list().into_iter().map(num).collect())
}

fn location(p: Option<(f64, f64)>) -> Lit {
    match p {
        Some((x, y)) => Lit::List(vec![num(x), num(y)]),
        None => Lit::List(vec![]),
    }
}

fn value(v: &Value) -> Lit {
    match v {
        Value::Number(n) => num(*n),
        Value::Text(s) => text(s),
        Value::Bool(b) => Lit::Bool(*b),
        Value::Missing => text(""),
    }
}

fn names(d: &VectorDataset, features: &[usize]) -> Lit {
    Lit::List(
        features
            .iter()
            .map(|&k| value(&d.property_value(k, "NAME").unwrap()))
            .collect(),
    )
}

fn ids(d: &VectorDataset, features: &[usize]) -> Lit {
    Lit::List(
        features
            .iter()
            .map(|&k| value(&d.property_value(k, "ID").unwrap()))
            .collect(),
    )
}

fn patches(list: &[(i32, i32)]) -> Lit {
    Lit::List(
        list.iter()
            .map(|&(x, y)| Lit::List(vec![num(x as f64), num(y as f64)]))
            .collect(),
    )
}

fn raster_values(r: &Raster) -> Lit {
    Lit::List(r.values.iter().copied().map(num).collect())
}

// ---- The Rust side of record-gis.nlogox ----

struct Loaded {
    space: GisSpace,
    polygons: VectorDataset,
    lines: VectorDataset,
    points: VectorDataset,
    places: VectorDataset,
    elevation: Raster,
}

fn load() -> Loaded {
    let data = gis_dir().join("data");
    let mut space = GisSpace::new(World::new(-20, 20, -15, 15));
    let wkt = std::fs::read_to_string(data.join("utm33.prj")).expect("utm33.prj");
    space.crs = Some(Crs::from_wkt(&wkt).expect("utm33.prj reads"));
    let vector = |name: &str| match load_dataset(&data.join(name), space.crs.as_ref()) {
        Ok(Dataset::Vector(v)) => v,
        other => panic!("{name}: {other:?}"),
    };
    let polygons = vector("polygons.shp");
    let lines = vector("lines.shp");
    let points = vector("points.shp");
    let places = vector("places-wgs84.shp");
    let elevation = match load_dataset(&data.join("elevation.asc"), space.crs.as_ref()) {
        Ok(Dataset::Raster(r)) => r,
        other => panic!("elevation.asc: {other:?}"),
    };
    Loaded {
        space,
        polygons,
        lines,
        points,
        places,
        elevation,
    }
}

/// Every key the model records except `netlogo-version`, in the model's order.
fn computed() -> Vec<(String, Lit)> {
    let Loaded {
        mut space,
        polygons,
        lines,
        points,
        places,
        mut elevation,
    } = load();
    let mut out: Vec<(String, Lit)> = Vec::new();
    let mut put = |k: &str, v: Lit| out.push((k.to_string(), v));
    let w = space.world;
    put(
        "world",
        Lit::List(
            [w.min_pxcor, w.max_pxcor, w.min_pycor, w.max_pycor]
                .map(|n| num(n as f64))
                .to_vec(),
        ),
    );
    put("load", ok());
    let vectors = [
        ("polygons", &polygons),
        ("lines", &lines),
        ("points", &points),
        ("places", &places),
    ];
    for (name, d) in vectors {
        put(&format!("envelope {name}"), envelope(d.envelope()));
        put(&format!("shape-type {name}"), text(d.shape_type.name()));
        put(
            &format!("property-names {name}"),
            Lit::List(d.property_names.iter().map(|n| text(n)).collect()),
        );
        put(
            &format!("feature-count {name}"),
            num(d.features.len() as f64),
        );
        put(
            &format!("properties {name}"),
            Lit::List(
                d.features
                    .iter()
                    .map(|f| Lit::List(f.properties().iter().map(value).collect()))
                    .collect(),
            ),
        );
    }
    put("envelope elevation", envelope(elevation.envelope));
    put(
        "envelope-union polygons lines",
        envelope(polygons.envelope().union(lines.envelope())),
    );

    space
        .set_world_envelope(polygons.envelope())
        .expect("set-world-envelope");
    put("set-world-envelope", ok());
    put("world-envelope", envelope(space.world_envelope().unwrap()));
    let loc = |x: f64, y: f64| location(space.location_of(x, y).unwrap());
    for (name, d) in vectors {
        let all = (0..d.features.len())
            .map(|k| {
                Lit::List(
                    d.vertex_lists(k)
                        .iter()
                        .map(|vl| Lit::List(vl.iter().map(|&(x, y)| loc(x, y)).collect()))
                        .collect(),
                )
            })
            .collect();
        put(&format!("vertices {name}"), Lit::List(all));
    }
    for (name, d) in [("polygons", &polygons), ("lines", &lines)] {
        let all = (0..d.features.len())
            .map(|k| match d.centroid(k) {
                Some((x, y)) => loc(x, y),
                None => error(),
            })
            .collect();
        put(&format!("centroids {name}"), Lit::List(all));
    }
    put(
        "project-lat-lon",
        Lit::List(
            LAT_LON_PROBES
                .iter()
                .map(|&(lat, lon)| location(space.project_lat_lon(lat, lon).unwrap()))
                .collect(),
        ),
    );
    put(
        "envelope patches",
        Lit::List(
            PROBE_PATCHES
                .iter()
                .map(|&(x, y)| envelope(space.patch_envelope(x, y).unwrap()))
                .collect(),
        ),
    );
    let turtles: Vec<Geometry<f64>> = PROBE_POINTS
        .iter()
        .map(|&(x, y)| space.turtle_geometry(x, y).unwrap())
        .collect();
    put(
        "envelope turtles",
        Lit::List(turtles.iter().map(|t| envelope(Envelope::of(t))).collect()),
    );

    let t = |s: &str| Value::Text(s.into());
    let n = Value::Number;
    put(
        "find CLASS beta",
        names(&points, &points.find_features("CLASS", &t("beta")).unwrap()),
    );
    put(
        "find NAME P01*",
        names(&points, &points.find_features("NAME", &t("P01*")).unwrap()),
    );
    put(
        "find NAME *5",
        names(&points, &points.find_features("NAME", &t("*5")).unwrap()),
    );
    put(
        "find ZONE forest",
        ids(
            &polygons,
            &polygons.find_features("ZONE", &t("forest")).unwrap(),
        ),
    );
    let p005 = points.property_value(4, "VALUE").unwrap();
    put(
        "find VALUE of P005",
        names(&points, &points.find_features("VALUE", &p005).unwrap()),
    );
    put(
        "find-one CLASS gamma",
        match points.find_one_feature("CLASS", &t("gamma")).unwrap() {
            Some(k) => value(&points.property_value(k, "NAME").unwrap()),
            None => error(),
        },
    );
    put(
        "find-one ZONE sea",
        match polygons.find_one_feature("ZONE", &t("sea")).unwrap() {
            Some(_) => text("found"),
            None => Lit::Nobody,
        },
    );
    put(
        "less-than VALUE 25",
        names(&points, &points.find_less_than("VALUE", &n(25.0)).unwrap()),
    );
    put(
        "greater-than VALUE 75",
        names(
            &points,
            &points.find_greater_than("VALUE", &n(75.0)).unwrap(),
        ),
    );
    put(
        "range VALUE 40 60",
        names(
            &points,
            &points.find_range("VALUE", &n(40.0), &n(60.0)).unwrap(),
        ),
    );
    put(
        "less-than NAME P010",
        names(&points, &points.find_less_than("NAME", &t("P010")).unwrap()),
    );
    let some = |v: Option<f64>| v.map(num).unwrap_or_else(error);
    put(
        "minimum VALUE",
        some(points.property_minimum("VALUE").unwrap()),
    );
    put(
        "maximum VALUE",
        some(points.property_maximum("VALUE").unwrap()),
    );
    put(
        "minimum AREA_HA",
        some(polygons.property_minimum("AREA_HA").unwrap()),
    );
    put(
        "maximum AREA_HA",
        some(polygons.property_maximum("AREA_HA").unwrap()),
    );

    let pf: Vec<&Geometry<f64>> = polygons.features.iter().map(|f| &f.geometry).collect();
    let lf: Vec<&Geometry<f64>> = lines.features.iter().map(|f| &f.geometry).collect();
    let table = |rows: &[&Geometry<f64>],
                 cols: &[&Geometry<f64>],
                 f: &dyn Fn(&Geometry<f64>, &Geometry<f64>) -> Lit| {
        Lit::List(
            rows.iter()
                .map(|a| Lit::List(cols.iter().map(|b| f(a, b)).collect()))
                .collect(),
        )
    };
    put(
        "relationship polygons polygons",
        table(&pf, &pf, &|a, b| text(&vector::relationship(a, b))),
    );
    put(
        "relationship polygons lines",
        table(&pf, &lf, &|a, b| text(&vector::relationship(a, b))),
    );
    put(
        "intersects polygons polygons",
        table(&pf, &pf, &|a, b| Lit::Bool(vector::intersects(a, b))),
    );
    put(
        "contains polygons polygons",
        table(&pf, &pf, &|a, b| Lit::Bool(vector::contains(a, b))),
    );
    put(
        "contained-by polygons polygons",
        table(&pf, &pf, &|a, b| Lit::Bool(vector::contained_by(a, b))),
    );
    put(
        "have-relationship T*T***T** polygons",
        table(&pf, &pf, &|a, b| {
            Lit::Bool(vector::have_relationship(a, b, "T*T***T**").unwrap())
        }),
    );
    put(
        "containing polygons per turtle",
        Lit::List(
            turtles
                .iter()
                .map(|t| {
                    let inside: Vec<usize> = (0..pf.len())
                        .filter(|&k| vector::contains(pf[k], t))
                        .collect();
                    ids(&polygons, &inside)
                })
                .collect(),
        ),
    );
    put(
        "intersects polygons-dataset per turtle",
        Lit::List(
            turtles
                .iter()
                .map(|t| Lit::Bool(polygons.intersects(t)))
                .collect(),
        ),
    );
    put(
        "intersecting patches per polygon",
        Lit::List(
            pf.iter()
                .map(|g| patches(&space.intersecting_patches(g).unwrap()))
                .collect(),
        ),
    );
    put(
        "intersecting patches per line",
        Lit::List(
            lf.iter()
                .map(|g| patches(&space.intersecting_patches(g).unwrap()))
                .collect(),
        ),
    );
    put(
        "intersecting patches places",
        patches(&space.patches_intersecting_dataset(&places).unwrap()),
    );

    put(
        "coverage-minimum-threshold",
        num(space.coverage_minimum_threshold),
    );
    put(
        "coverage-maximum-threshold",
        num(space.coverage_maximum_threshold),
    );
    let coverage = |space: &GisSpace, property: &str| {
        Lit::List(
            space
                .apply_coverage(&polygons, property)
                .unwrap()
                .iter()
                .map(value)
                .collect(),
        )
    };
    put("apply-coverage ID", ok());
    put("coverage ID", coverage(&space, "ID"));
    put("apply-coverage ZONE", ok());
    put("coverage ZONE", coverage(&space, "ZONE"));
    space.coverage_minimum_threshold = 0.5;
    put("set-coverage-minimum-threshold 0.5", ok());
    put("apply-coverage ID 0.5", ok());
    put("coverage ID 0.5", coverage(&space, "ID"));

    put("raster width", num(elevation.width as f64));
    put("raster height", num(elevation.height as f64));
    put("raster minimum", some(elevation.minimum()));
    put("raster maximum", some(elevation.maximum()));
    put("raster values", raster_values(&elevation));
    put(
        "raster-value 40 0",
        elevation.value(40, 0).map(num).unwrap_or_else(error),
    );
    put(
        "sampling-method default",
        text(elevation.sampling_method.name()),
    );
    let sample_patches: Vec<(i32, i32)> = space
        .world
        .patches()
        .filter(|&(x, y)| x == 0 || y == 0)
        .collect();
    for m in METHODS {
        elevation.sampling_method = SamplingMethod::from_name(m).unwrap();
        put(&format!("set-sampling-method {m}"), ok());
        put(
            &format!("sampling-method {m}"),
            text(elevation.sampling_method.name()),
        );
        put(
            &format!("sample turtles {m}"),
            Lit::List(
                PROBE_POINTS
                    .iter()
                    .map(|&(x, y)| num(space.raster_sample_point(&elevation, x, y).unwrap()))
                    .collect(),
            ),
        );
        put(
            &format!("sample patches {m}"),
            Lit::List(
                sample_patches
                    .iter()
                    .map(|&(x, y)| num(space.raster_sample_patch(&elevation, x, y).unwrap()))
                    .collect(),
            ),
        );
        put(&format!("apply-raster {m}"), ok());
        put(
            &format!("applied {m}"),
            Lit::List(
                space
                    .apply_raster(&elevation)
                    .unwrap()
                    .into_iter()
                    .map(num)
                    .collect(),
            ),
        );
        let resampled = elevation
            .resample(
                Envelope::from_list(RESAMPLE_ENVELOPE),
                16,
                10,
                elevation.sampling_method,
            )
            .unwrap();
        put(&format!("resample {m}"), raster_values(&resampled));
    }
    let c33 = elevation
        .convolve(3, 3, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0], 1, 1)
        .unwrap();
    put("convolve 3 3 key 1 1", raster_values(&c33));
    let c12 = elevation.convolve(1, 2, &[-1.0, 1.0], 0, 0).unwrap();
    put("convolve 1 2 key 0 0", raster_values(&c12));
    let created_envelope = Envelope::from_list([0.0, 4.0, 0.0, 3.0]);
    let mut scratch = Raster::filled(4, 3, created_envelope, 0.0).unwrap();
    put("create-raster", raster_values(&scratch));
    scratch.set_value(1, 2, 5.0).unwrap();
    put("set-raster-value", ok());
    put("set-raster-value", raster_values(&scratch));
    put("envelope created raster", envelope(scratch.envelope));
    out
}

/// Keys where logos-geo knowingly differs from the gis extension, and why. They are reported
/// but not compared.
const KNOWN_DIFFERENCES: &[(&str, &str)] = &[
    (
        "intersects polygons-dataset per turtle",
        "the gis extension fails on overlapping polygons taken as one geometry (side location \
         conflict); logos-geo answers feature by feature",
    ),
    (
        "applied ",
        "gis:apply-raster in NetLogo 7.0.4 maps patch row r to raster row (32r + 12) / 31, \
         leaves the bottom patch row unchanged and gives the row above it no data; logos-geo \
         resamples onto the patch grid correctly, by a project decision",
    ),
];

/// Tolerances by key: coordinates that went through a projection may differ by millimeters
/// between implementations, and the gis extension's bicubic kernel comes from a table that
/// differs from the formula in the seventh significant digit.
fn tolerance(key: &str) -> Tolerance {
    if key.contains("BICUBIC") {
        Tolerance {
            abs: 1e-5,
            rel: 0.0,
        }
    } else if key == "envelope places" {
        Tolerance {
            abs: 1e-3,
            rel: 0.0,
        }
    } else if key == "vertices places" || key == "project-lat-lon" {
        // 1e-5 patches is 2.4 mm at this scale.
        Tolerance {
            abs: 1e-5,
            rel: 0.0,
        }
    } else {
        EXACT
    }
}

/// Compares the keys that start with one of `prefixes`; panics listing every mismatch.
fn compare(prefixes: &[&str]) {
    let path = gis_dir().join("gis-recorded.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "{} is missing: run tests/gis/record-gis.nlogox in NetLogo 7.0.4 and commit its output",
            path.display()
        )
    });
    let mut recorded: Vec<(String, Lit)> = Vec::new();
    for (i, line) in text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
    {
        recorded.push(parse_line(line).unwrap_or_else(|e| panic!("line {}: {e}", i + 1)));
    }
    let computed = computed();
    let wanted = |k: &str| prefixes.iter().any(|p| k.starts_with(p));
    let mut problems = Vec::new();
    let mut compared = 0;
    // A key can appear twice ("set-raster-value"); pair them in order.
    let mut used = vec![false; recorded.len()];
    for (key, mine) in computed.iter().filter(|(k, _)| wanted(k)) {
        let Some(i) = (0..recorded.len()).find(|&i| !used[i] && &recorded[i].0 == key) else {
            problems.push(format!("{key}: not in the recording"));
            continue;
        };
        used[i] = true;
        if let Some((_, why)) = KNOWN_DIFFERENCES.iter().find(|(k, _)| key.starts_with(k)) {
            println!("{key}: not compared: {why}");
            continue;
        }
        compared += 1;
        let theirs = &recorded[i].1;
        if is_error(theirs) && !is_error(mine) {
            problems.push(format!("{key}: NetLogo gave an error: {theirs:?}"));
        } else if let Some(d) = difference(theirs, mine, tolerance(key), key) {
            let short: String = d.chars().take(400).collect();
            problems.push(short);
        }
    }
    assert!(compared > 0, "no keys start with {prefixes:?}");
    assert!(
        problems.is_empty(),
        "{} of {compared} keys differ from the gis extension:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

// ---- Always run ----

#[test]
fn datasets_read_as_written() {
    let l = load();
    assert_eq!(l.polygons.features.len(), 5);
    assert_eq!(l.polygons.property_names, vec!["ID", "ZONE", "AREA_HA"]);
    // The hole stays with polygon 3, and polygon 4 has two parts.
    assert_eq!(l.polygons.vertex_lists(2).len(), 2);
    assert_eq!(l.polygons.vertex_lists(3).len(), 2);
    assert_eq!(
        l.polygons.envelope().to_list(),
        [500_000.0, 510_000.0, 5_000_000.0, 5_007_500.0]
    );
    assert_eq!(l.lines.vertex_lists(1).len(), 2);
    assert_eq!(l.points.features.len(), 60);
    assert_eq!(
        l.points.property_value(0, "name"),
        Some(Value::Text("P001".into()))
    );
    assert!(
        l.points
            .property_value(0, "VALUE")
            .unwrap()
            .as_number()
            .is_some()
    );
    // Places were moved from longitude and latitude into UTM zone 33N.
    let center = l.places.vertex_lists(0)[0][0];
    assert!(center.0 > 504_000.0 && center.0 < 506_000.0, "{center:?}");
    assert!(
        center.1 > 5_001_000.0 && center.1 < 5_003_000.0,
        "{center:?}"
    );
    assert_eq!((l.elevation.width, l.elevation.height), (40, 30));
    assert!(l.elevation.value(30, 2).unwrap().is_nan());
    assert_eq!(l.elevation.value(0, 0), Some(100.0));
}

#[test]
fn recorded_lines_parse() {
    let (k, v) = parse_line(r#""envelope polygons" [500000 510000 5000000 5007500.5]"#).unwrap();
    assert_eq!(k, "envelope polygons");
    assert_eq!(
        v,
        Lit::List(vec![num(500000.0), num(510000.0), num(5e6), num(5007500.5)])
    );
    let (_, v) =
        parse_line(r#""x" [["a \"b\"" true] [] nobody NaN -1.5E-7 {{gis:Feature 1}}]"#).unwrap();
    let Lit::List(items) = v else { panic!() };
    assert_eq!(items[0], Lit::List(vec![text("a \"b\""), Lit::Bool(true)]));
    assert_eq!(items[1], Lit::List(vec![]));
    assert_eq!(items[2], Lit::Nobody);
    assert!(matches!(items[3], Lit::Num(n) if n.is_nan()));
    assert_eq!(items[4], num(-1.5e-7));
    assert_eq!(items[5], Lit::Other("{{gis:Feature 1}}".into()));
    let (_, e) = parse_line(r#""x" ["error" "Extension exception: no"]"#).unwrap();
    assert!(difference(&e, &error(), EXACT, "x").is_none());
    assert!(difference(&num(1.0), &num(1.0 + 1e-6), EXACT, "x").is_some());
    assert!(parse_line(r#""x" ["open"#).is_err());
}

#[test]
fn every_recorded_key_has_a_rust_side() {
    let keys: Vec<String> = computed().into_iter().map(|(k, _)| k).collect();
    // The model's keys, read from its source.
    let model = std::fs::read_to_string(gis_dir().join("record-gis.nlogox")).unwrap();
    for line in model.lines() {
        let line = line.trim();
        let Some(rest) = line
            .strip_prefix("rec \"")
            .or_else(|| line.strip_prefix("run-step \""))
        else {
            continue;
        };
        let key = &rest[..rest.find('"').unwrap()];
        if key != "netlogo-version" {
            assert!(keys.iter().any(|k| k == key), "{key} has no Rust side");
        }
    }
    assert!(keys.len() > 80, "{} keys", keys.len());
}

// ---- Compared with tests/gis/gis-recorded.txt ----

#[test]
fn match_gis_reading() {
    compare(&[
        "world",
        "load",
        "envelope ",
        "shape-type ",
        "property-names ",
        "feature-count ",
        "properties ",
    ]);
}

#[test]
fn match_gis_transformation_and_crs() {
    compare(&[
        "set-world-envelope",
        "world-envelope",
        "vertices ",
        "centroids ",
        "project-lat-lon",
    ]);
}

#[test]
fn match_gis_feature_queries() {
    compare(&[
        "find",
        "less-than",
        "greater-than",
        "range",
        "minimum ",
        "maximum ",
    ]);
}

#[test]
fn match_gis_spatial_queries() {
    compare(&[
        "relationship",
        "intersects",
        "contains",
        "contained-by",
        "have-relationship",
        "containing",
        "intersecting",
    ]);
}

#[test]
fn match_gis_coverage() {
    compare(&["coverage", "apply-coverage", "set-coverage"]);
}

#[test]
fn match_gis_raster_algebra() {
    compare(&[
        "raster",
        "sampling-method",
        "set-sampling-method",
        "sample ",
        "apply-raster",
        "applied",
        "resample",
        "convolve",
        "create-raster",
        "set-raster-value",
        "envelope created raster",
    ]);
}
