//! "Add my own file": a grid or a year-value table checked read-only
//! ([`check_file`]) and then added to the model's folder ([`add_file`]), with its credit.
//!
//! A grid is **resampled** onto the world's patches (the engine reads only `.asc` grids of exactly
//! the world's size), written as `data/<name>/<name>.asc` with the world's `.prj`, and the file as
//! chosen is kept byte for byte in `data/<name>/source/`. A year-value table is copied as it is
//! (or converted, when the author says its units are inches). `logos.toml` gets the layer, its
//! group and a `[[files]]` entry; the layer's `dictionary.toml` and a line in `ATTRIBUTION.md`
//! carry the source, the license and the author's answer to "I have the right to use this file".
//!
//! Logos uploads nothing, and nothing here blocks an export: the answers are records.
//! Each refusal or warning is a [`Finding`] with an id and its words.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use logos_geo::place::fetch::sha256_hex;
use logos_geo::place::geotiff::parse_geotiff;
use logos_geo::place::grid::{Resampling, degrees_to_meters, resample_to_grid};
use logos_geo::place::open::{Descriptor, LayerInfo, layer_toml};
use logos_geo::place::region::{PatchGrid, utm_wkt};
use logos_geo::{Crs, Envelope, Raster};
use serde::{Deserialize, Serialize};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, Value};

use crate::place::modelplace::{PlaceArea, ensure_project_table, grid_for, utm_of};
use crate::session::AppError;

/// The most a file may weigh: `read_geotiff` holds the whole file in memory.
pub const MAX_BYTES: u64 = 250 * 1024 * 1024;

const KINDS: [&str; 8] = [
    "relief",
    "soils",
    "hydrology",
    "vegetation",
    "landuse",
    "built",
    "bedrock",
    "series",
];
const BASES: [&str; 6] = [
    "observed",
    "reconstructed",
    "corrected",
    "analog",
    "stand-in",
    "assumed",
];

// ---------------------------------------------------------------------------- the contract

/// Where a file is checked against: an open model's folder, or (in the new-place page, before
/// the model exists) the area and patch size the page holds.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum CheckTarget {
    Model {
        id: u64,
    },
    #[serde(rename_all = "camelCase")]
    Area {
        area: PlaceArea,
        patch_size_m: f64,
    },
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Finding {
    pub id: String,
    pub text: String,
}

fn finding(id: &str, text: impl Into<String>) -> Finding {
    Finding {
        id: id.into(),
        text: text.into(),
    }
}

/// What the file is and what is wrong with it, from [`check_file`]. Nothing is written.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileCheck {
    /// `asc`, `geotiff` or `csv`.
    pub format: Option<String>,
    pub bytes: u64,
    pub sha256: Option<String>,
    pub crs: Option<String>,
    pub epsg: Option<u32>,
    pub cells: Option<[u32; 2]>,
    pub cell_m: Option<f64>,
    /// The share of the world's patches the file covers, 0 to 1.
    pub coverage: Option<f64>,
    pub distance_km: Option<f64>,
    pub direction: Option<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub whole_numbers: bool,
    pub rows: Option<u32>,
    pub from: Option<f64>,
    pub to: Option<f64>,
    /// `year`, `month` or `day`.
    pub date_form: Option<String>,
    pub suggested_name: String,
    pub suggested_kind: String,
    pub refusals: Vec<Finding>,
    pub warnings: Vec<Finding>,
    pub notes: Vec<Finding>,
}

/// The layer to add (camelCase from the front end).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewLayer {
    pub name: String,
    pub kind: String,
    pub group: String,
    pub era: Option<f64>,
    pub era_to: Option<f64>,
    pub basis: String,
    pub variable: String,
    pub units: Option<String>,
    pub source: String,
    pub license: Option<String>,
    pub attested: bool,
    /// The answer to "does this include archaeological sites, or data a community governs?":
    /// `yes`, `no` or `unsure`. Stored with the file; never blocks.
    pub site_answer: Option<String>,
}

/// What the world the file is added to is like.
pub struct WorldSpec {
    /// The patch grid in WGS 84 UTM that grids are lined up with; none where there is no place,
    /// or the place is in a system Logos can't line files up with.
    pub grid: Option<PatchGrid>,
    /// Whether the world has a place at all (another check says which refusal).
    pub has_place: bool,
    pub layer_names: Vec<String>,
    /// The span of the world's own relief (max minus min).
    pub relief_range: Option<f64>,
}

impl WorldSpec {
    pub fn of_folder(dir: &Path) -> WorldSpec {
        let Ok(Some(d)) = Descriptor::read_optional(dir) else {
            return WorldSpec {
                grid: None,
                has_place: false,
                layer_names: Vec::new(),
                relief_range: None,
            };
        };
        let grid = match (d.place.envelope, utm_of(dir, d.place.crs.as_deref())) {
            (Some([min_x, max_x, min_y, max_y]), Some((zone, south))) => Some(PatchGrid {
                zone,
                south,
                patch_size_m: d.place.patch_size_m,
                width: d.place.width as u64,
                height: d.place.height as u64,
                envelope: Envelope::new(min_x, max_x, min_y, max_y),
                outline: Vec::new(),
            }),
            _ => None,
        };
        let relief_range = d
            .layers
            .iter()
            .find(|l| l.kind.as_deref() == Some("relief") && l.file.ends_with(".asc"))
            .and_then(|l| std::fs::read_to_string(dir.join(&l.file)).ok())
            .and_then(|text| logos_geo::io::parse_ascii_grid(&text).ok())
            .and_then(|r| Some(r.maximum()? - r.minimum()?))
            .filter(|range| *range > 0.0);
        WorldSpec {
            grid,
            has_place: true,
            layer_names: d.layers.iter().map(|l| l.name.clone()).collect(),
            relief_range,
        }
    }

    pub fn of_area(area: PlaceArea, patch_size_m: f64) -> Result<WorldSpec, String> {
        let grid = grid_for(area, patch_size_m, None)?;
        Ok(WorldSpec {
            grid: Some(grid),
            has_place: true,
            layer_names: Vec::new(),
            relief_range: None,
        })
    }
}

// ---------------------------------------------------------------------------- small helpers

fn human_bytes(n: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    if n as f64 >= MB {
        format!("{:.0} MB", n as f64 / MB)
    } else {
        format!("{:.0} KB", (n as f64 / 1024.0).max(1.0))
    }
}

fn number_text(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e12 {
        format!("{}", v as i64)
    } else {
        format!("{}", (v * 100.0).round() / 100.0)
    }
}

fn stem_of(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A file name as a layer name: lowercase letters, digits and dashes.
pub fn suggest_name(stem: &str) -> String {
    let mut out = String::new();
    for c in stem.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "my-data".into()
    } else {
        out
    }
}

fn valid_layer_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_digit() || c.is_ascii_lowercase() || c == '-')
        && !name.starts_with('-')
        && !name.ends_with('-')
}

/// Whether `text` can be a NetLogo variable here: it starts with a letter and holds letters,
/// digits, `-` and `_`.
fn valid_variable(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn suggest_variable(text: &str) -> String {
    let mut out: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if !out.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
        out = format!("v-{out}");
    }
    out.trim_end_matches('-').to_string()
}

fn kind_for(stem: &str) -> &'static str {
    let s = stem.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| s.contains(w));
    if has(&["rain", "precip", "temp", "weather", "wind"]) {
        "series"
    } else if has(&["soil"]) {
        "soils"
    } else if has(&["river", "canal", "stream", "water", "hydro"]) {
        "hydrology"
    } else if has(&["cover", "veg", "plant", "tree"]) {
        "vegetation"
    } else if has(&["landuse", "land-use", "crop"]) {
        "landuse"
    } else if has(&["built", "house", "building", "settle"]) {
        "built"
    } else if has(&["bedrock", "geolog"]) {
        "bedrock"
    } else {
        "relief"
    }
}

fn is_class_kind(kind: &str) -> bool {
    matches!(
        kind,
        "vegetation" | "landuse" | "built" | "bedrock" | "soils" | "hydrology"
    )
}

/// The great-circle distance in km and the compass word of the bearing from (lat1, lon1) to
/// (lat2, lon2).
fn distance_and_direction(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> (f64, &'static str) {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dl = (lon2 - lon1).to_radians();
    let a = ((p2 - p1) / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    let km = 2.0 * 6371.0088 * a.sqrt().min(1.0).asin();
    let y = dl.sin() * p2.cos();
    let x = p1.cos() * p2.sin() - p1.sin() * p2.cos() * dl.cos();
    let bearing = (y.atan2(x).to_degrees() + 360.0) % 360.0;
    const WORDS: [&str; 8] = [
        "north",
        "north-east",
        "east",
        "south-east",
        "south",
        "south-west",
        "west",
        "north-west",
    ];
    (km, WORDS[((bearing + 22.5) / 45.0) as usize % 8])
}

/// The words for a WGS 84 or WGS 84 UTM EPSG code.
fn epsg_words(code: u32) -> Option<String> {
    match code {
        4326 => Some("WGS 84".into()),
        32601..=32660 => Some(format!("WGS 84 / UTM zone {}N", code - 32600)),
        32701..=32760 => Some(format!("WGS 84 / UTM zone {}S", code - 32700)),
        _ => None,
    }
}

/// The name a WKT gives its system: `PROJCS["WGS_1984_UTM_Zone_12N", ...` is that name.
fn wkt_name(wkt: &str) -> Option<String> {
    let at = wkt.find("[\"")? + 2;
    let end = wkt[at..].find('"')?;
    Some(wkt[at..at + end].replace('_', " "))
}

fn source_cell_m(raster: &Raster) -> f64 {
    let (cw, ch) = (raster.cell_width(), raster.cell_height());
    match &raster.crs {
        Some(crs) if crs.is_geographic() => {
            let lat = (raster.envelope.min_y + raster.envelope.max_y) / 2.0;
            let (x, y) = degrees_to_meters(cw, lat);
            let _ = ch;
            (x + y) / 2.0
        }
        _ => (cw + ch) / 2.0,
    }
}

/// The raster's middle in longitude and latitude.
fn lon_lat_of_middle(raster_envelope: Envelope, crs: &Crs) -> Option<(f64, f64)> {
    let x = (raster_envelope.min_x + raster_envelope.max_x) / 2.0;
    let y = (raster_envelope.min_y + raster_envelope.max_y) / 2.0;
    // A geographic system may give radians in its own unit: `transform` returns degrees.
    crs.transform(&Crs::wgs84(), x, y).ok()
}

/// The method that puts a grid on the patches: the value under each patch center when the patch
/// is no more than 1.5 source cells wide, else every cell under the patch binned into it
/// (average for measured values, the most frequent class for classes).
fn method_for(raster: &Raster, patch_size_m: f64, class: bool) -> Resampling {
    let fine = patch_size_m <= 1.5 * source_cell_m(raster);
    match (fine, class) {
        (true, true) => Resampling::Nearest,
        (true, false) => Resampling::Bilinear,
        (false, true) => Resampling::Majority,
        (false, false) => Resampling::Average,
    }
}

// ---------------------------------------------------------------------------- the check

enum Opened {
    Grid {
        raster: Box<Raster>,
        format: &'static str,
    },
    Table(Table1),
}

struct Table1 {
    /// (date text, value, date as a year)
    rows: Vec<(String, Option<f64>, f64)>,
    form: &'static str,
}

fn indefinite(format: &str) -> &'static str {
    match format {
        "geotiff" => "a GeoTIFF",
        "asc" => "an .asc grid",
        _ => "a CSV table",
    }
}

/// Checks the file against the world: read-only. Every refusal and warning that
/// needs only the file (and the world's grid) is in the result.
pub fn check_file(
    world: &WorldSpec,
    path: &Path,
    kind: Option<&str>,
    units: Option<&str>,
) -> FileCheck {
    let mut c = FileCheck {
        suggested_name: suggest_name(&stem_of(path)),
        suggested_kind: kind_for(&stem_of(path)).to_string(),
        ..FileCheck::default()
    };
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let format = match ext.as_str() {
        "asc" => "asc",
        "tif" | "tiff" => "geotiff",
        "csv" => "csv",
        _ => {
            c.refusals.push(finding(
                "R-2",
                format!(
                    "Logos can't add a .{ext} file. It adds grids (an .asc \
                     with its .prj, or a GeoTIFF) and year-value tables (a .csv with date and \
                     value columns). Lines, points, and scanned maps: Coming soon."
                ),
            ));
            return c;
        }
    };
    c.format = Some(format.to_string());
    if format == "csv" {
        c.suggested_kind = "series".into();
    } else if c.suggested_kind == "series" {
        c.suggested_kind = "relief".into();
    }
    let bytes_len = match std::fs::metadata(path) {
        Ok(m) => m.len(),
        Err(e) => {
            c.refusals.push(finding(
                "R-3",
                format!("This file doesn't open as {}: {e}.", indefinite(format)),
            ));
            return c;
        }
    };
    c.bytes = bytes_len;
    if bytes_len > MAX_BYTES {
        c.refusals.push(finding(
            "R-20",
            format!(
                "This file is {}. Logos adds files up to 250 MB. Clip it to \
                 your area first (in QGIS: Raster › Extraction › Clipper).",
                human_bytes(bytes_len)
            ),
        ));
        return c;
    }
    if !world.has_place {
        c.refusals.push(finding(
            "R-24",
            "This model has no place yet, so the file can't be lined up with it. Add a place first.",
        ));
        return c;
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            c.refusals.push(finding(
                "R-3",
                format!("This file doesn't open as {}: {e}.", indefinite(format)),
            ));
            return c;
        }
    };
    c.sha256 = Some(sha256_hex(&bytes));
    let opened = match open_file(&mut c, format, path, &bytes) {
        Some(o) => o,
        None => return c,
    };
    match opened {
        Opened::Grid { raster, format } => check_grid(&mut c, world, &raster, format, kind, units),
        Opened::Table(table) => check_table(&mut c, &table, units),
    }
    c
}

fn open_file(c: &mut FileCheck, format: &str, path: &Path, bytes: &[u8]) -> Option<Opened> {
    let stem = stem_of(path);
    match format {
        "asc" => {
            let text = String::from_utf8_lossy(bytes);
            let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
            let mut raster = match logos_geo::io::parse_ascii_grid(text) {
                Ok(r) => r,
                Err(message) => {
                    c.refusals.push(finding(
                        "R-3",
                        format!("This file doesn't open as an .asc grid: {message}."),
                    ));
                    return None;
                }
            };
            let prj = path.with_extension("prj");
            let wkt = match std::fs::read_to_string(&prj) {
                Ok(w) => w,
                Err(_) => {
                    c.refusals.push(finding(
                        "R-4",
                        format!(
                            "This grid has no coordinate system: there's no {stem}.prj beside \
                             it. Put the .prj that came with it in the same folder, then \
                             choose the grid again."
                        ),
                    ));
                    return None;
                }
            };
            match Crs::from_wkt(&wkt) {
                Ok(crs) => raster.crs = Some(crs),
                Err(e) => {
                    c.refusals.push(finding(
                        "R-7",
                        format!("Logos can't read the coordinate system in {stem}.prj: {e}."),
                    ));
                    return None;
                }
            }
            c.crs = wkt_name(&wkt);
            Some(Opened::Grid {
                raster: Box::new(raster),
                format: "asc",
            })
        }
        "geotiff" => {
            let tiff = match parse_geotiff(bytes) {
                Ok(t) => t,
                Err(message) => {
                    c.refusals.push(finding(
                        "R-3",
                        format!("This file doesn't open as a GeoTIFF: {message}."),
                    ));
                    return None;
                }
            };
            c.epsg = tiff.epsg;
            c.notes
                .push(finding("N-1", "Logos uses the file's first band."));
            match (tiff.epsg, tiff.raster.crs.is_some()) {
                (None, _) => {
                    c.refusals.push(finding(
                        "R-5",
                        "This GeoTIFF doesn't say where it is: it has no coordinate-system tags. \
                         Save it again with its coordinate system (in QGIS: Export › Save As, \
                         with a CRS), then choose it again.",
                    ));
                    None
                }
                (Some(code), false) => {
                    c.refusals.push(finding(
                        "R-6",
                        format!(
                            "Logos can't place this GeoTIFF's coordinate system yet \
                             (EPSG:{code}). A GeoTIFF must be in WGS 84 \
                             (latitude and longitude) or a WGS 84 UTM zone. An .asc grid with \
                             its .prj can be in other systems."
                        ),
                    ));
                    None
                }
                (Some(code), true) => {
                    c.crs = epsg_words(code);
                    Some(Opened::Grid {
                        raster: Box::new(tiff.raster),
                        format: "geotiff",
                    })
                }
            }
        }
        _ => open_table(c, bytes).map(Opened::Table),
    }
}

fn parse_date(text: &str) -> Option<(&'static str, f64)> {
    let t = text.trim();
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    let parts: Vec<&str> = t.split('-').collect();
    match parts.as_slice() {
        [y] if (1..=4).contains(&y.len()) && digits(y, y.len()) => {
            Some(("year", y.parse::<f64>().ok()?))
        }
        [y, m] if digits(y, 4) && digits(m, 2) => {
            let month: f64 = m.parse().ok()?;
            ((1.0..=12.0).contains(&month)).then(|| {
                (
                    "month",
                    y.parse::<f64>().unwrap_or(0.0) + (month - 1.0) / 12.0,
                )
            })
        }
        [y, m, d] if digits(y, 4) && digits(m, 2) && digits(d, 2) => {
            let (month, day): (u32, u32) = (m.parse().ok()?, d.parse().ok()?);
            let year: i32 = y.parse().ok()?;
            let date = chrono::NaiveDate::from_ymd_opt(year, month, day)?;
            use chrono::Datelike;
            Some(("day", year as f64 + (date.ordinal0() as f64) / 365.25))
        }
        _ => None,
    }
}

fn open_table(c: &mut FileCheck, bytes: &[u8]) -> Option<Table1> {
    let text = String::from_utf8_lossy(bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let Some(first) = lines.first() else {
        c.refusals.push(finding(
            "R-3",
            "This file doesn't open as a CSV table: it is empty.",
        ));
        return None;
    };
    let cut = |line: &str| -> Vec<String> {
        line.split(',')
            .map(|f| f.trim().trim_matches('"').trim().to_string())
            .collect()
    };
    let names = cut(first);
    let lower: Vec<String> = names.iter().map(|n| n.to_ascii_lowercase()).collect();
    if !(lower.len() >= 2 && matches!(lower[0].as_str(), "date" | "year") && lower[1] == "value") {
        let first_three: Vec<&str> = names.iter().take(3).map(String::as_str).collect();
        c.refusals.push(finding(
            "R-13",
            format!(
                "A year-value table needs two columns named date and value (or year and \
                 value) in its first row. This one starts with: {}.",
                first_three.join(", ")
            ),
        ));
        return None;
    }
    let mut rows: Vec<(String, Option<f64>, f64)> = Vec::new();
    let mut forms: BTreeSet<u8> = BTreeSet::new();
    let mut seen: Vec<(String, usize)> = Vec::new();
    for (i, line) in lines.iter().enumerate().skip(1) {
        let n = i + 1;
        let fields = cut(line);
        let date = fields.first().cloned().unwrap_or_default();
        let Some((form, year)) = parse_date(&date) else {
            c.refusals.push(finding(
                "R-14",
                format!(
                    "Row {n} has a date Logos can't read: \"{date}\". Use a year (1935), a \
                     month (1935-04) or a day (1935-04-14)."
                ),
            ));
            return None;
        };
        forms.insert(match form {
            "year" => 0,
            "month" => 1,
            _ => 2,
        });
        let value_text = fields.get(1).cloned().unwrap_or_default();
        let value = if value_text.is_empty() {
            None
        } else {
            match value_text.parse::<f64>() {
                Ok(v) if v.is_finite() => Some(v),
                _ => {
                    c.refusals.push(finding(
                        "R-15",
                        format!(
                            "Row {n} ({date}) has a value that isn't a number: \"{value_text}\". \
                             Leave it empty for a missing value."
                        ),
                    ));
                    return None;
                }
            }
        };
        if let Some((_, a)) = seen.iter().find(|(d, _)| *d == date) {
            c.refusals.push(finding(
                "R-16",
                format!("{date} appears twice (rows {a} and {n}). Each date may appear once."),
            ));
            return None;
        }
        seen.push((date.clone(), n));
        rows.push((date, value, year));
    }
    if forms.len() > 1 {
        let words: Vec<&str> = forms
            .iter()
            .map(|f| match f {
                0 => "years",
                1 => "months",
                _ => "days",
            })
            .collect();
        c.refusals.push(finding(
            "R-17",
            format!(
                "The dates mix {}. Use one form for the whole table.",
                if words.len() == 2 {
                    format!("{} and {}", words[0], words[1])
                } else {
                    "years, months and days".to_string()
                }
            ),
        ));
        return None;
    }
    if rows.is_empty() {
        c.refusals.push(finding(
            "R-3",
            "This file doesn't open as a CSV table: it has a header and no rows.",
        ));
        return None;
    }
    let form = match forms.iter().next() {
        Some(0) => "year",
        Some(1) => "month",
        _ => "day",
    };
    Some(Table1 { rows, form })
}

fn check_table(c: &mut FileCheck, t: &Table1, units: Option<&str>) {
    c.date_form = Some(t.form.to_string());
    c.rows = Some(t.rows.len() as u32);
    let years = t.rows.iter().map(|r| r.2);
    c.from = years
        .clone()
        .fold(None, |a: Option<f64>, y| Some(a.map_or(y, |a| a.min(y))));
    c.to = years.fold(None, |a: Option<f64>, y| Some(a.map_or(y, |a| a.max(y))));
    let values: Vec<f64> = t.rows.iter().filter_map(|r| r.1).collect();
    c.min = values.iter().copied().reduce(f64::min);
    c.max = values.iter().copied().reduce(f64::max);
    c.whole_numbers = values.iter().all(|v| *v == v.trunc());
    c.suggested_kind = "series".into();
    let rain_units = matches!(units, Some("mm") | Some("in"));
    if rain_units
        && let Some((date, Some(v), _)) = t.rows.iter().find(|r| r.1.is_some_and(|v| v < 0.0))
    {
        let n = t.rows.iter().position(|r| r.0 == *date).unwrap_or(0) + 2;
        c.refusals.push(finding(
            "R-11",
            format!(
                "Rain can't be below zero: row {n} ({date}) says {}.",
                number_text(*v)
            ),
        ));
        return;
    }
    if units == Some("mm") {
        // Yearly totals, for the years that are whole.
        let mut totals: std::collections::BTreeMap<i64, (f64, usize)> = Default::default();
        for (_, v, year) in &t.rows {
            if let Some(v) = v {
                let e = totals.entry(year.floor() as i64).or_insert((0.0, 0));
                e.0 += v;
                e.1 += 1;
            }
        }
        let whole = match t.form {
            "year" => 1,
            "month" => 12,
            _ => 360,
        };
        let totals: Vec<f64> = totals
            .values()
            .filter(|(_, n)| *n >= whole)
            .map(|(sum, _)| *sum)
            .collect();
        if !totals.is_empty() && totals.iter().all(|t| *t < 30.0) {
            let lo = totals.iter().copied().fold(f64::MAX, f64::min);
            let hi = totals.iter().copied().fold(f64::MIN, f64::max);
            c.warnings.push(finding(
                "R-11a",
                format!(
                    "These yearly totals run from {} to {}. As millimeters that's drier than \
                     any desert; if they're inches, choose \"inches\" and Logos converts them.",
                    number_text(lo),
                    number_text(hi)
                ),
            ));
        }
    }
}

fn check_grid(
    c: &mut FileCheck,
    world: &WorldSpec,
    raster: &Raster,
    format: &str,
    kind: Option<&str>,
    units: Option<&str>,
) {
    let _ = format;
    c.cells = Some([raster.width as u32, raster.height as u32]);
    c.cell_m = Some(source_cell_m(raster));
    let finite: Vec<f64> = raster
        .values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .collect();
    c.min = finite.iter().copied().reduce(f64::min);
    c.max = finite.iter().copied().reduce(f64::max);
    c.whole_numbers = !finite.is_empty() && finite.iter().all(|v| *v == v.trunc());
    let Some(grid) = &world.grid else {
        c.refusals.push(finding(
            "R-24",
            "This model's place isn't in a WGS 84 UTM zone, so Logos can't line a file up with \
             it yet. Add a place first.",
        ));
        return;
    };
    let kind = kind.unwrap_or(&c.suggested_kind).to_string();
    // the values, before any resampling.
    let factor = match units {
        Some("ft") => 0.3048,
        _ => 1.0,
    };
    if kind == "relief"
        && matches!(units, None | Some("m") | Some("ft"))
        && let (Some(lo), Some(hi)) = (c.min, c.max)
    {
        let (lo_m, hi_m) = (lo * factor, hi * factor);
        if lo_m < -450.0 || hi_m > 8900.0 {
            c.refusals.push(finding(
                "R-10",
                format!(
                    "These heights run from {} to {}. That can't be meters on Earth. If they're feet, choose \"feet\" under Units and Logos converts them.",
                    number_text(lo),
                    number_text(hi)
                ),
            ));
        } else if units != Some("ft")
            && let Some(own) = world.relief_range
            && (hi - lo) > 0.0
        {
            let ratio = (hi - lo) / own;
            if (3.0..=3.6).contains(&ratio) {
                c.warnings.push(finding(
                    "R-10a",
                    "These heights are about 3.3 times the world's own elevation: they look like feet. Choose \"feet\" under Units if they are.",
                ));
            }
        }
    }
    if matches!(kind.as_str(), "vegetation" | "landuse")
        && !c.whole_numbers
        && let Some(v) = finite.iter().find(|v| **v != v.trunc())
    {
        c.refusals.push(finding(
            "R-12",
            format!(
                "Land-cover classes are whole numbers, but this grid has values like {}. \
                 Choose another kind for a measured value, or check the file.",
                number_text(*v)
            ),
        ));
    }
    if !c.refusals.is_empty() {
        return;
    }
    // Coverage of the world, by resampling.
    let class = is_class_kind(&kind) && c.whole_numbers;
    let method = method_for(raster, grid.patch_size_m, class);
    let out = match resample_to_grid(std::slice::from_ref(raster), grid, method) {
        Ok(r) => r,
        Err(e) => {
            c.refusals.push(finding(
                "R-3",
                format!("This file doesn't open as a grid Logos can place: {e}."),
            ));
            return;
        }
    };
    let covered = out.values.iter().filter(|v| v.is_finite()).count();
    let total = out.values.len().max(1);
    c.coverage = Some(covered as f64 / total as f64);
    c.notes.push(finding(
        "N-2",
        format!(
            "Resampled onto the world's {} × {} patches of {} m by {}. The original is kept as \
             it is.",
            grid.width,
            grid.height,
            number_text(grid.patch_size_m),
            method.name()
        ),
    ));
    if covered == 0 {
        let file_middle = raster
            .crs
            .as_ref()
            .and_then(|crs| lon_lat_of_middle(raster.envelope, crs));
        let world_middle = grid
            .crs()
            .ok()
            .and_then(|crs| lon_lat_of_middle(grid.envelope, &crs));
        let text = match (file_middle, world_middle) {
            (Some((flon, flat)), Some((wlon, wlat))) => {
                let (km, word) = distance_and_direction(wlat, wlon, flat, flon);
                c.distance_km = Some(km);
                c.direction = Some(word.to_string());
                let away = if km < 10.0 {
                    "less than 10 km".to_string()
                } else {
                    format!("{} km", ((km / 10.0).round() * 10.0) as i64)
                };
                format!(
                    "This file doesn't cover the world. Its middle is about {away} {word} of \
                     the world's middle ({flat:.2}, {flon:.2}; world: {wlat:.2}, {wlon:.2}). \
                     Check that you chose the right file, or the right place for the model."
                )
            }
            _ => "This file doesn't cover the world. Check that you chose the right file, or \
                  the right place for the model."
                .to_string(),
        };
        c.refusals.push(finding("R-8", text));
    } else if covered < total {
        let pct = (covered as f64 * 100.0 / total as f64).round() as i64;
        let words = if pct == 0 {
            "less than 1%".to_string()
        } else {
            format!("{pct}%")
        };
        c.warnings.push(finding(
            "R-9",
            format!(
                "It covers {words} of the world. The other patches get no value and show as \
                 gaps on the map."
            ),
        ));
    }
}

// ---------------------------------------------------------------------------- the add

fn refuse(f: &Finding) -> AppError {
    let mut e = AppError::new(f.text.clone());
    e.detail = Some(f.id.clone());
    e
}

fn io(path: &Path, e: std::io::Error) -> AppError {
    AppError::new(format!("{}: {e}", path.display()))
}

/// What the file's units become: the factor to meters or millimeters, and the units written.
fn converted(units: Option<&str>) -> (f64, Option<&'static str>) {
    match units {
        Some("ft") => (0.3048, Some("m")),
        Some("in") => (25.4, Some("mm")),
        _ => (1.0, None),
    }
}

/// Everything a refused add must leave as it was.
struct Undo {
    logos_toml: Option<String>,
    attribution: Option<String>,
    created: Vec<PathBuf>,
}

impl Undo {
    fn restore(&self, dir: &Path) {
        for p in &self.created {
            let _ = std::fs::remove_dir_all(p);
        }
        let put = |name: &str, old: &Option<String>| match old {
            Some(text) => {
                let _ = std::fs::write(dir.join(name), text);
            }
            None => {
                let _ = std::fs::remove_file(dir.join(name));
            }
        };
        put("logos.toml", &self.logos_toml);
        put("ATTRIBUTION.md", &self.attribution);
    }
}

/// Adds the file to the model in `dir` (saved as `model`): refuses, writing nothing, when the
/// box is not ticked or any check refuses; otherwise writes the grid or table, its dictionary, the credit and the `logos.toml` entries.
/// `today` is the date written as the day it was added (`YYYY-MM-DD`).
pub fn add_file(
    dir: &Path,
    model: &Path,
    path: &Path,
    layer: &NewLayer,
    today: &str,
) -> Result<(), AppError> {
    if !layer.attested {
        return Err(refuse(&finding(
            "R-1",
            "The file wasn't added: the box \"I have the right to use this file\" isn't ticked.",
        )));
    }
    if !model.is_file() {
        return Err(refuse(&finding(
            "R-23",
            "Save the model first: an added file goes into the model's folder.",
        )));
    }
    let world = WorldSpec::of_folder(dir);
    let kind = layer.kind.as_str();
    let c = check_file(&world, path, Some(kind), layer.units.as_deref());
    if let Some(r) = c.refusals.first() {
        return Err(refuse(r));
    }
    let is_table = c.format.as_deref() == Some("csv");
    if !KINDS.contains(&kind) || (is_table != (kind == "series")) {
        return Err(refuse(&finding(
            "R-2a",
            if is_table {
                "A year-value table is a series over time: choose \"A series over time\"."
            } else {
                "A grid can't be a series over time: choose what it shows."
            },
        )));
    }
    if !valid_layer_name(&layer.name) {
        return Err(refuse(&finding(
            "R-18a",
            "A layer name uses lowercase letters, digits and dashes, and starts and ends with a \
             letter or digit.",
        )));
    }
    let folder_rel = format!("data/{}", layer.name);
    if world.layer_names.contains(&layer.name)
        || std::fs::read_dir(dir.join(&folder_rel))
            .map(|mut d| d.next().is_some())
            .unwrap_or(false)
    {
        return Err(refuse(&finding(
            "R-18",
            format!(
                "This model already has a layer named \"{}\". Choose another name.",
                layer.name
            ),
        )));
    }
    if !valid_variable(&layer.variable) {
        return Err(refuse(&finding(
            "R-19",
            format!(
                "\"{}\" can't be a NetLogo variable: it can't start with a digit or hold \
                 spaces. Try \"{}\".",
                layer.variable,
                suggest_variable(&layer.variable)
            ),
        )));
    }
    if layer.source.trim().is_empty() {
        return Err(refuse(&finding(
            "R-21",
            "Say where this file came from: a citation, a web address, or \"My own field work\". \
             It travels with the file as its credit.",
        )));
    }
    if !BASES.contains(&layer.basis.as_str()) {
        return Err(refuse(&finding(
            "R-22",
            "Choose how these data were made (Observed, Reconstructed, Corrected, Analog, \
             Stand-in or Assumed).",
        )));
    }
    if layer.group.trim().is_empty() {
        return Err(refuse(&finding(
            "R-18b",
            "Choose a group for the layer, or make a new one.",
        )));
    }

    let undo = Undo {
        logos_toml: std::fs::read_to_string(dir.join("logos.toml")).ok(),
        attribution: std::fs::read_to_string(dir.join("ATTRIBUTION.md")).ok(),
        created: vec![dir.join(&folder_rel)],
    };
    let result = write_all(dir, model, path, layer, &world, &c, &folder_rel, today);
    if result.is_err() {
        undo.restore(dir);
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn write_all(
    dir: &Path,
    model: &Path,
    path: &Path,
    layer: &NewLayer,
    world: &WorldSpec,
    c: &FileCheck,
    folder_rel: &str,
    today: &str,
) -> Result<(), AppError> {
    let folder = dir.join(folder_rel);
    std::fs::create_dir_all(&folder).map_err(|e| io(&folder, e))?;
    let original_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (factor, written_units) = converted(layer.units.as_deref());
    let units_out = written_units
        .map(str::to_string)
        .or_else(|| layer.units.clone());
    let is_table = c.format.as_deref() == Some("csv");
    let bytes = std::fs::read(path).map_err(|e| io(path, e))?;
    let original_sha = sha256_hex(&bytes);

    let (main_rel, format_text, resampling) = if is_table {
        let rel = format!("{folder_rel}/{}.csv", layer.name);
        if factor == 1.0 {
            std::fs::write(dir.join(&rel), &bytes).map_err(|e| io(&dir.join(&rel), e))?;
        } else {
            let text = String::from_utf8_lossy(&bytes);
            let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
            let mut out = String::from("date,value\n");
            for line in text.lines().filter(|l| !l.trim().is_empty()).skip(1) {
                let mut fields = line.split(',').map(|f| f.trim().trim_matches('"').trim());
                let date = fields.next().unwrap_or("");
                let value = fields.next().unwrap_or("");
                match value.parse::<f64>() {
                    Ok(v) => out.push_str(&format!("{date},{}\n", v * factor)),
                    Err(_) => out.push_str(&format!("{date},\n")),
                }
            }
            std::fs::write(dir.join(&rel), out).map_err(|e| io(&dir.join(&rel), e))?;
        }
        (rel, "csv, columns date and value".to_string(), None)
    } else {
        let grid = world.grid.as_ref().expect("checked: the world has a grid");
        let raster = read_grid(path, c.format.as_deref())?;
        let class = is_class_kind(&layer.kind) && c.whole_numbers;
        let method = method_for(&raster, grid.patch_size_m, class);
        let mut out = resample_to_grid(std::slice::from_ref(&raster), grid, method)
            .map_err(|e| AppError::new(e.to_string()))?;
        if factor != 1.0 {
            for v in &mut out.values {
                *v *= factor;
            }
        }
        let rel = format!("{folder_rel}/{}.asc", layer.name);
        logos_geo::io::write_ascii_grid(&out, &dir.join(&rel))
            .map_err(|e| AppError::new(e.to_string()))?;
        let prj = world_prj(dir, grid);
        let prj_rel = format!("{folder_rel}/{}.prj", layer.name);
        std::fs::write(dir.join(&prj_rel), prj).map_err(|e| io(&dir.join(&prj_rel), e))?;
        let source_dir = folder.join("source");
        std::fs::create_dir_all(&source_dir).map_err(|e| io(&source_dir, e))?;
        std::fs::write(source_dir.join(&original_name), &bytes).map_err(|e| io(&source_dir, e))?;
        if c.format.as_deref() == Some("asc") {
            let from = path.with_extension("prj");
            let to = source_dir.join(
                from.file_name()
                    .map(|n| n.to_os_string())
                    .unwrap_or_default(),
            );
            std::fs::copy(&from, &to).map_err(|e| io(&to, e))?;
        }
        (
            rel,
            format!(
                "Esri ASCII grid, {} x {} patches of {} m, {}",
                grid.width,
                grid.height,
                number_text(grid.patch_size_m),
                format_args!(
                    "WGS 84 / UTM zone {}{}",
                    grid.zone,
                    if grid.south { "S" } else { "N" }
                )
            ),
            Some(method.name()),
        )
    };
    let written = std::fs::read(dir.join(&main_rel)).map_err(|e| io(&dir.join(&main_rel), e))?;
    let sha = sha256_hex(&written);

    let (era, era_to) = if is_table {
        (None, None)
    } else {
        (layer.era, layer.era_to.filter(|to| Some(*to) != layer.era))
    };
    let dictionary_rel = format!("{folder_rel}/{}.dictionary.toml", layer.name);
    let license = layer
        .license
        .as_deref()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case("i don't know"));
    let info = LayerInfo {
        name: layer.name.clone(),
        kind: Some(layer.kind.clone()),
        group: Some(layer.group.trim().to_string()),
        era,
        era_to,
        file: main_rel.clone(),
        basis: Some(layer.basis.clone()),
        sha256: Some(sha.clone()),
        variable: Some(layer.variable.clone()),
        units: units_out.clone(),
        source: Some(layer.source.trim().to_string()),
        license: license.map(str::to_string),
        attested: Some(true),
        attested_on: Some(today.to_string()),
        added_by: Some("user".into()),
        dictionary: Some(dictionary_rel.clone()),
        site_answer: layer.site_answer.clone(),
        ..LayerInfo::default()
    };
    let era_text = match (era, era_to) {
        (Some(a), Some(b)) => format!("{} to {}", number_text(a), number_text(b)),
        (Some(a), None) => number_text(a),
        _ => "era not given".to_string(),
    };
    let description = format!(
        "{}: {}, {}, {}",
        layer.name, layer.kind, layer.basis, era_text
    );
    let dictionary = dictionary_text(
        &info,
        &description,
        &format_text,
        c,
        &original_name,
        &original_sha,
        resampling,
        layer.units.as_deref().filter(|_| factor != 1.0),
        is_table,
        today,
    );
    std::fs::write(dir.join(&dictionary_rel), dictionary)
        .map_err(|e| io(&dir.join(&dictionary_rel), e))?;

    merge_into_logos_toml(dir, &info, &description, &main_rel)?;
    let model_file = model
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    ensure_project_table(dir, &model_file).map_err(AppError::new)?;
    append_attribution(dir, &info, &era_text)?;
    // What was written must read back as a world.
    Descriptor::read(dir).map_err(|e| AppError::new(e.to_string()))?;
    Ok(())
}

fn read_grid(path: &Path, format: Option<&str>) -> Result<Raster, AppError> {
    if format == Some("asc") {
        logos_geo::io::read_ascii_grid(path).map_err(|e| AppError::new(e.to_string()))
    } else {
        logos_geo::place::geotiff::read_geotiff(path)
            .map(|t| t.raster)
            .map_err(|e| AppError::new(e.to_string()))
    }
}

/// The world's `.prj`: the one the folder keeps, else the WGS 84 UTM zone's.
fn world_prj(dir: &Path, grid: &PatchGrid) -> String {
    let named = std::fs::read_to_string(dir.join("logos.toml"))
        .ok()
        .and_then(|t| t.parse::<DocumentMut>().ok())
        .and_then(|d| {
            d.get("landscape")?
                .get("place")?
                .get("prj")?
                .as_str()
                .map(str::to_string)
        })
        .unwrap_or_else(|| "data/place.prj".to_string());
    std::fs::read_to_string(dir.join(named)).unwrap_or_else(|_| utm_wkt(grid.zone, grid.south))
}

#[allow(clippy::too_many_arguments)]
fn dictionary_text(
    info: &LayerInfo,
    description: &str,
    format_text: &str,
    c: &FileCheck,
    original_name: &str,
    original_sha: &str,
    resampling: Option<&str>,
    converted_from: Option<&str>,
    is_table: bool,
    today: &str,
) -> String {
    let mut doc = DocumentMut::new();
    let root = doc.as_table_mut();
    let s = |v: &str| Item::Value(Value::from(v));
    root.insert("description", s(description));
    root.insert("source", s(info.source.as_deref().unwrap_or("")));
    root.insert("url", s(""));
    root.insert("retrieved", s(today));
    root.insert("format", s(format_text));
    let mut columns = toml_edit::ArrayOfTables::new();
    let mut column = |name: &str, kind: &str, unit: Option<&str>| {
        let mut t = Table::new();
        t.insert("name", s(name));
        t.insert("type", s(kind));
        if let Some(u) = unit {
            t.insert("unit", s(u));
        }
        columns.push(t);
    };
    if is_table {
        column("date", "text", None);
        column("value", "number", info.units.as_deref());
    } else {
        column(
            info.variable.as_deref().unwrap_or("value"),
            "number",
            info.units.as_deref(),
        );
    }
    root.insert("column", Item::ArrayOfTables(columns));
    let mut era = Table::new();
    if is_table {
        if let (Some(from), Some(to)) = (c.from, c.to) {
            era.insert("from", Item::Value(Value::from(from.floor() as i64)));
            era.insert("to", Item::Value(Value::from(to.floor() as i64)));
        }
    } else if let Some(from) = info.era {
        era.insert("from", Item::Value(Value::from(from)));
        era.insert("to", Item::Value(Value::from(info.era_to.unwrap_or(from))));
    }
    if let Some(basis) = &info.basis {
        era.insert("basis", s(basis));
    }
    root.insert("era", Item::Table(era));
    let mut license = Table::new();
    license.insert("name", s(info.license.as_deref().unwrap_or("not recorded")));
    // A record, not a gate.
    license.insert("redistribute", s("unknown"));
    root.insert("license", Item::Table(license));
    let mut rights = Table::new();
    rights.insert("attested", Item::Value(Value::from(true)));
    rights.insert("statement", s("I have the right to use this file"));
    rights.insert("on", s(info.attested_on.as_deref().unwrap_or(today)));
    root.insert("rights", Item::Table(rights));
    if let Some(answer) = &info.site_answer {
        let mut sensitivity = Table::new();
        // The class comes from the answer: only a plain "no" is public; "yes" and "unsure" are
        // unreviewed, with `indigenous` left unset for the person who reviews it.
        let (class, note) = logos_project::sensitivity::class_for_upload_answer(answer);
        sensitivity.insert("class", s(class.as_str()));
        sensitivity.insert("answer", s(answer));
        if let Some(note) = note {
            sensitivity.insert("note", s(note));
        }
        root.insert("sensitivity", Item::Table(sensitivity));
    }
    let mut added = Table::new();
    added.insert("by", s("user"));
    added.insert(
        "original",
        s(&if is_table {
            original_name.to_string()
        } else {
            format!("source/{original_name}")
        }),
    );
    added.insert("original_sha256", s(original_sha));
    added.insert("original_crs", s(c.crs.as_deref().unwrap_or("")));
    if let Some(method) = resampling {
        added.insert("resampling", s(method));
    }
    added.insert("converted_from", s(converted_from.unwrap_or("")));
    root.insert("added", Item::Table(added));
    doc.to_string()
}

/// Puts the layer, its group membership and a `[[files]]` entry into `logos.toml`, touching
/// nothing else in the file.
fn merge_into_logos_toml(
    dir: &Path,
    info: &LayerInfo,
    description: &str,
    main_rel: &str,
) -> Result<(), AppError> {
    let path = dir.join("logos.toml");
    let text = std::fs::read_to_string(&path).map_err(|e| io(&path, e))?;
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e| AppError::new(format!("{} can't be read: {e}", path.display())))?;
    let fresh: DocumentMut = layer_toml(info)
        .parse()
        .map_err(|e| AppError::new(format!("the layer's table did not parse: {e}")))?;
    let table = fresh["landscape"]["layers"][info.name.as_str()].clone();
    let landscape = doc
        .get_mut("landscape")
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| AppError::new("logos.toml has no [landscape] tables"))?;
    if landscape.get("layers").is_none() {
        let mut layers = Table::new();
        layers.set_implicit(true);
        landscape.insert("layers", Item::Table(layers));
    }
    landscape
        .get_mut("layers")
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| AppError::new("[landscape.layers] is not a table"))?
        .insert(&info.name, table);
    // The group: its members, or a new group.
    let group = info.group.clone().unwrap_or_default();
    if landscape.get("groups").is_none() {
        let mut groups = Table::new();
        groups.set_implicit(false);
        landscape.insert("groups", Item::Table(groups));
    }
    let groups = landscape
        .get_mut("groups")
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| AppError::new("[landscape.groups] is not a table"))?;
    match groups.get_mut(&group).and_then(Item::as_array_mut) {
        Some(members) => members.push(info.name.as_str()),
        None => {
            let mut members = toml_edit::Array::new();
            members.push(info.name.as_str());
            groups.insert(&group, Item::Value(Value::Array(members)));
        }
    }
    // The [[files]] entry, so Publish and the NetLogo block find it.
    let mut entry = Table::new();
    entry.insert("path", Item::Value(Value::from(main_rel)));
    entry.insert("role", Item::Value(Value::from("input")));
    if let Some(dictionary) = &info.dictionary {
        entry.insert("dictionary", Item::Value(Value::from(dictionary.as_str())));
    }
    entry.insert(
        "description",
        Item::Value(Value::from(format!(
            "{description} (added by the model's author)"
        ))),
    );
    match doc.get_mut("files").and_then(Item::as_array_of_tables_mut) {
        Some(files) => files.push(entry),
        None => {
            let mut files = ArrayOfTables::new();
            files.push(entry);
            doc.insert("files", Item::ArrayOfTables(files));
        }
    }
    std::fs::write(&path, doc.to_string()).map_err(|e| io(&path, e))
}

const ATTRIBUTION_HEADING: &str = "## Files added by the model's author";

fn append_attribution(dir: &Path, info: &LayerInfo, era_text: &str) -> Result<(), AppError> {
    let path = dir.join("ATTRIBUTION.md");
    let mut text = std::fs::read_to_string(&path).unwrap_or_else(|_| "# Attribution\n".to_string());
    if !text.contains(ATTRIBUTION_HEADING) {
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&format!("\n{ATTRIBUTION_HEADING}\n\n"));
    } else if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!(
        "- {} ({}, {}): {} License: {}. Added by the model's author, who confirmed the right to \
         use it ({}).\n",
        info.name,
        info.kind.as_deref().unwrap_or(""),
        era_text,
        {
            let s = info.source.as_deref().unwrap_or("").trim();
            if s.ends_with('.') || s.ends_with('!') || s.ends_with('?') {
                s.to_string()
            } else {
                format!("{s}.")
            }
        },
        info.license.as_deref().unwrap_or("not recorded"),
        info.attested_on.as_deref().unwrap_or("")
    ));
    std::fs::write(&path, text).map_err(|e| io(&path, e))
}

/// Undoes an add: the layer's folder moves to `data/.removed/` (nothing is deleted), and its
/// entries leave `logos.toml` and `ATTRIBUTION.md`. Only a layer the author added.
pub fn remove_added(dir: &Path, name: &str) -> Result<(), AppError> {
    let d = Descriptor::read(dir).map_err(|e| AppError::new(e.to_string()))?;
    let layer = d.layer(name).map_err(|e| AppError::new(e.to_string()))?;
    if layer.added_by.as_deref() != Some("user") {
        return Err(AppError::new(format!(
            "\"{name}\" is not a file added by the model's author, so Logos won't remove it."
        )));
    }
    let path = dir.join("logos.toml");
    let text = std::fs::read_to_string(&path).map_err(|e| io(&path, e))?;
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e| AppError::new(format!("{} can't be read: {e}", path.display())))?;
    let prefix = format!("data/{name}/");
    if let Some(landscape) = doc.get_mut("landscape").and_then(Item::as_table_like_mut) {
        if let Some(layers) = landscape
            .get_mut("layers")
            .and_then(Item::as_table_like_mut)
        {
            layers.remove(name);
        }
        if let Some(groups) = landscape
            .get_mut("groups")
            .and_then(Item::as_table_like_mut)
        {
            let mut empty = Vec::new();
            for (group, members) in groups.iter_mut() {
                if let Some(members) = members.as_array_mut() {
                    members.retain(|m| m.as_str() != Some(name));
                    if members.is_empty() {
                        empty.push(group.get().to_string());
                    }
                }
            }
            // A group that only this layer was in goes with it.
            for group in empty {
                groups.remove(&group);
            }
        }
    }
    if let Some(files) = doc.get_mut("files").and_then(Item::as_array_of_tables_mut) {
        files.retain(|t| {
            !t.get("path")
                .and_then(Item::as_str)
                .is_some_and(|p| p.starts_with(&prefix))
        });
    }
    std::fs::write(&path, doc.to_string()).map_err(|e| io(&path, e))?;
    let attribution = dir.join("ATTRIBUTION.md");
    if let Ok(text) = std::fs::read_to_string(&attribution) {
        let lead = format!("- {name} (");
        let kept: Vec<&str> = text.lines().filter(|l| !l.starts_with(&lead)).collect();
        let mut out = kept.join("\n");
        out.push('\n');
        std::fs::write(&attribution, out).map_err(|e| io(&attribution, e))?;
    }
    let from = dir.join("data").join(name);
    if from.exists() {
        let removed = dir.join("data").join(".removed");
        std::fs::create_dir_all(&removed).map_err(|e| io(&removed, e))?;
        let mut to = removed.join(name);
        let mut n = 1;
        while to.exists() {
            n += 1;
            to = removed.join(format!("{name}-{n}"));
        }
        std::fs::rename(&from, &to).map_err(|e| io(&to, e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
