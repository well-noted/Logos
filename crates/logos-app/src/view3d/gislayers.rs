//! The model's own gis vector data (shapefiles and GeoJSON loaded with `gis:load-dataset`), for the
//! Landscape tab's map and 3D view.
//!
//! The engines don't hand a loaded dataset back (the bridge reports it as `{{gis:VectorDataset}}`), so
//! this works from the files instead: [`find_files`] reads the model's code the way project detection
//! does and lists the files named in `gis:load-dataset "..."` calls (resolved against the model's
//! folder), counts the calls whose file name is built at run time, and notes the first
//! `gis:load-coordinate-system "..."` file. [`load_vectors`] reads each file with `logos-geo` and
//! returns it as GeoJSON in the world's coordinates or in longitude and latitude. It works the same
//! on both engines.

use std::path::{Path, PathBuf};

use logos_geo::{Crs, Dataset, VectorDataset, load_dataset};
use logos_project::detect::{Reason, detect};
use serde::Serialize;
use serde_json::{Value as Json, json};

/// The most features read from one file for the map and the 3D view; more are left out and counted.
pub const MAX_FEATURES: usize = 20_000;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GisFile {
    /// The absolute path, for `load_vectors`.
    pub path: String,
    /// As the model's code wrote it, relative to the model's folder.
    pub name: String,
    /// "vector" (.shp, .geojson, .json) or "raster" (.asc, .grd: not drawn here).
    pub kind: &'static str,
    pub exists: bool,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GisFiles {
    pub files: Vec<GisFile>,
    /// `gis:load-dataset` calls whose file name is built at run time.
    pub dynamic: usize,
    /// The file of the first `gis:load-coordinate-system "..."`, absolute, when it names one.
    pub coordinate_system: Option<String>,
}

fn kind_of(path: &str) -> &'static str {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "asc" | "grd" => "raster",
        _ => "vector",
    }
}

/// The gis files a model's code names. `dir` is the model's folder and `model` its file name.
pub fn find_files(dir: &Path, model: &str, code: &str) -> GisFiles {
    let d = detect(dir, model, code);
    let mut out = GisFiles::default();
    let mut seen = std::collections::BTreeSet::new();
    for f in &d.files {
        let primitive = f.reasons.iter().find_map(|r| match r {
            Reason::Code { primitive, .. } => Some(primitive.as_str()),
            _ => None,
        });
        match primitive {
            Some("gis:load-dataset") if seen.insert(f.path.clone()) => out.files.push(GisFile {
                path: dir.join(&f.path).to_string_lossy().into_owned(),
                name: f.path.clone(),
                kind: kind_of(&f.path),
                exists: f.exists,
            }),
            Some("gis:load-coordinate-system") if out.coordinate_system.is_none() => {
                out.coordinate_system = Some(dir.join(&f.path).to_string_lossy().into_owned());
            }
            _ => {}
        }
    }
    out.dynamic = d
        .dynamic
        .iter()
        .filter(|x| x.primitive == "gis:load-dataset")
        .count();
    out
}

fn position(c: &logos_geo::geo::Coord<f64>) -> Json {
    json!([c.x, c.y])
}

fn ring(r: &logos_geo::geo::LineString<f64>) -> Json {
    Json::Array(r.0.iter().map(position).collect())
}

fn polygon(p: &logos_geo::geo::Polygon<f64>) -> Json {
    let mut rings = vec![ring(p.exterior())];
    rings.extend(p.interiors().iter().map(ring));
    Json::Array(rings)
}

/// A GeoJSON geometry for one of `logos-geo`'s.
pub fn geometry_json(g: &logos_geo::geo::Geometry<f64>) -> Json {
    use logos_geo::geo::Geometry as G;
    match g {
        G::Point(p) => json!({ "type": "Point", "coordinates": [p.x(), p.y()] }),
        G::MultiPoint(m) => {
            json!({ "type": "MultiPoint", "coordinates": m.0.iter().map(|p| json!([p.x(), p.y()])).collect::<Vec<_>>() })
        }
        G::Line(l) => {
            json!({ "type": "LineString", "coordinates": [[l.start.x, l.start.y], [l.end.x, l.end.y]] })
        }
        G::LineString(l) => json!({ "type": "LineString", "coordinates": ring(l) }),
        G::MultiLineString(m) => {
            json!({ "type": "MultiLineString", "coordinates": m.0.iter().map(ring).collect::<Vec<_>>() })
        }
        G::Polygon(p) => json!({ "type": "Polygon", "coordinates": polygon(p) }),
        G::MultiPolygon(m) => {
            json!({ "type": "MultiPolygon", "coordinates": m.0.iter().map(polygon).collect::<Vec<_>>() })
        }
        G::Rect(r) => json!({ "type": "Polygon", "coordinates": polygon(&r.to_polygon()) }),
        G::Triangle(t) => json!({ "type": "Polygon", "coordinates": polygon(&t.to_polygon()) }),
        G::GeometryCollection(c) => {
            json!({ "type": "GeometryCollection", "geometries": c.0.iter().map(geometry_json).collect::<Vec<_>>() })
        }
    }
}

fn property_json(v: logos_geo::Value) -> Json {
    match v {
        logos_geo::Value::Number(n) => json!(n),
        logos_geo::Value::Text(t) => json!(t),
        logos_geo::Value::Bool(b) => json!(b),
        logos_geo::Value::Missing => Json::Null,
    }
}

/// One dataset as the page receives it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VectorLayer {
    pub path: String,
    pub name: String,
    /// "point", "line" or "polygon".
    pub kind: &'static str,
    pub features: usize,
    /// Features left out because the file has more than [`MAX_FEATURES`].
    pub left_out: usize,
    /// Said when the coordinate system was assumed rather than read from a `.prj` file.
    pub note: Option<String>,
    pub geojson: Json,
}

/// Where the coordinates are wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Space {
    /// The world's own coordinate system (the one the patches are laid out in).
    World,
    /// Longitude and latitude (for the map).
    LonLat,
}

fn read_crs(p: &Path) -> Result<Crs, String> {
    let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    Crs::from_wkt(&text)
        .or_else(|_| Crs::from_proj_string(text.trim()))
        .map_err(|e| format!("can't read the coordinate system in {}: {e}", p.display()))
}

fn layer_of(
    path: &Path,
    name: &str,
    mut v: VectorDataset,
    world_crs: Option<&Crs>,
    space: Space,
    geographic: bool,
) -> Result<VectorLayer, String> {
    let mut note = None;
    let own = v.crs.is_some();
    if !own {
        // No `.prj` beside the file: it is taken to be in the world's coordinate system.
        v.crs = world_crs.cloned();
        note = Some(match world_crs {
            Some(_) => "No .prj beside this file: assumed to be in the world's coordinate system.".to_owned(),
            None => "No .prj beside this file and no coordinate system for the world: assumed to share the world's coordinates.".to_owned(),
        });
    }
    let target = match space {
        Space::World => world_crs.cloned(),
        Space::LonLat => Some(Crs::wgs84()),
    };
    match (&target, v.crs.is_some()) {
        (Some(t), true) => v
            .reproject(t)
            .map_err(|e| format!("{}: {e}", path.display()))?,
        (Some(_), false) | (None, _) => {
            if space == Space::LonLat && !geographic && v.crs.is_none() {
                return Err(format!(
                    "{name}: the world's coordinates aren't degrees: pick the world's .prj file to place it on a map"
                ));
            }
        }
    }
    let total = v.features.len();
    let names = v.property_names.clone();
    let features: Vec<Json> = v
        .features
        .iter()
        .take(MAX_FEATURES)
        .map(|f| {
            let props: serde_json::Map<String, Json> = names
                .iter()
                .cloned()
                .zip(f.properties().into_iter().map(property_json))
                .take(24)
                .collect();
            json!({ "type": "Feature", "geometry": geometry_json(&f.geometry), "properties": props })
        })
        .collect();
    Ok(VectorLayer {
        path: path.to_string_lossy().into_owned(),
        name: name.to_owned(),
        kind: match v.shape_type {
            logos_geo::ShapeType::Point => "point",
            logos_geo::ShapeType::Line => "line",
            logos_geo::ShapeType::Polygon => "polygon",
        },
        features: features.len(),
        left_out: total.saturating_sub(features.len()),
        note,
        geojson: json!({ "type": "FeatureCollection", "features": features }),
    })
}

/// Loads each vector file as GeoJSON in `space`. `world_prj` is the world's coordinate system file
/// (the one the model loads, or the one the user picked); `geographic` says the world's own
/// coordinates are degrees. A file that can't be read is reported by name and the others still load.
pub fn load_vectors(
    paths: &[String],
    world_prj: Option<&Path>,
    space: Space,
    geographic: bool,
) -> Result<Vec<VectorLayer>, String> {
    let world_crs = world_prj.map(read_crs).transpose()?;
    let mut out = Vec::new();
    for p in paths {
        let path = PathBuf::from(p);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| p.clone());
        match load_dataset(&path, None).map_err(|e| e.to_string())? {
            Dataset::Vector(v) => out.push(layer_of(
                &path,
                &name,
                v,
                world_crs.as_ref(),
                space,
                geographic,
            )?),
            Dataset::Raster(_) => {}
        }
    }
    Ok(out)
}

/// What a landscape model's `logos.toml` says about its world: the public view's title and its honest caption,
/// and what the data panel reads (its era and source views): era sets, layers with their
/// variants, source and license, and whether the model reads each one.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorldInfo {
    pub name: Option<String>,
    pub era_label: Option<String>,
    pub layers: Vec<WorldLayer>,
    /// The base era, an astronomical year (1 BC is 0).
    pub era: Option<f64>,
    /// The current era set.
    pub era_set: Option<String>,
    /// Each era set: an era for a group or a layer; none is the layer's own.
    pub era_sets:
        std::collections::BTreeMap<String, std::collections::BTreeMap<String, Option<f64>>>,
    /// Each group's layers.
    pub groups: std::collections::BTreeMap<String, Vec<String>>,
    /// The layers the model's processes read; empty is all of them.
    pub uses: Vec<String>,
    /// Whether the layers the model reads are of more than one era under the current set. Computed from the set, never the
    /// stored `mixed_eras`.
    pub eras_mixed: bool,
    /// The place the folder holds, where `[landscape.place]` gives its grid.
    pub place: Option<crate::place::modelplace::PlaceInfo>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorldLayer {
    pub name: String,
    pub kind: String,
    pub basis: Option<String>,
    pub confidence: Option<f64>,
    /// The layer's dictionary's description.
    pub description: Option<String>,
    pub group: Option<String>,
    /// The layer's own era: its `era`, else the world's.
    pub era: Option<f64>,
    /// The layer's era under the current era set.
    pub era_now: Option<f64>,
    /// The last year of a layer that spans eras (a file the author added).
    pub era_to: Option<f64>,
    pub file: String,
    /// Whether the layer's file is in the folder.
    pub file_present: bool,
    /// Whether the model's processes read the layer.
    pub used_by_model: bool,
    pub variable: Option<String>,
    pub units: Option<String>,
    /// From the layer's own table, else its dictionary.
    pub source: Option<String>,
    pub license: Option<String>,
    pub attested: Option<bool>,
    pub attested_on: Option<String>,
    /// `"user"` for a file the model's author added.
    pub added_by: Option<String>,
    pub site_answer: Option<String>,
    pub dictionary: Option<String>,
    /// The first and last year a series covers, from its file's `year` or `date` column.
    pub span: Option<[f64; 2]>,
    pub variants: Vec<WorldVariant>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorldVariant {
    /// The era as the TOML's key writes it.
    pub era_tag: String,
    pub era: Option<f64>,
    pub file: String,
    pub basis: Option<String>,
    pub confidence: Option<f64>,
    pub present: bool,
}

/// A recording of a run (`logos landscape export ... --recording`): its `recording.json` as it is and each grid it lists as numbers
/// (no-data cells as 0), for the 3D view to show beside the live run. Display only: nothing here touches the model.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceRecording {
    pub recording: serde_json::Value,
    pub grids: std::collections::BTreeMap<String, Vec<f64>>,
}

/// What is known about the recording the model's reference line names: whether it is there, and whether the model has changed since it
/// was made (the model file's hash, which ignores line endings and the view's own comment lines, against the one it is stamped with).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceStatus {
    pub found: bool,
    pub label: Option<String>,
    /// The saved model has changed, in a way that can change results, since the recording was made (`logos_landscape_record::stamp`).
    pub stale: bool,
    /// The recording was made with an older stamp (no `"stamp"`, or a lower one), which can't be compared with the saved model's: it is
    /// neither stale nor current, and the view says it was made with an older stamp.
    pub older_stamp: bool,
    /// The open model has changes that are not saved (a recording is made from the saved file).
    pub unsaved: bool,
}

/// The status of the recording in `folder` (inside the model's folder) for the model file on disk.
pub fn reference_status(
    model_file: &Path,
    folder: &str,
    unsaved: bool,
) -> Result<ReferenceStatus, String> {
    if !stays_inside(folder) {
        return Err(format!(
            "{folder:?} is not a folder inside the model's folder"
        ));
    }
    let dir = model_file
        .parent()
        .ok_or("the model has no folder")?
        .join(folder);
    let Ok(text) = std::fs::read_to_string(dir.join("recording.json")) else {
        return Ok(ReferenceStatus {
            found: false,
            label: None,
            stale: false,
            older_stamp: false,
            unsaved,
        });
    };
    let recording: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let now = logos_landscape_record::model_stamp(model_file)?;
    let state = logos_landscape_record::stamp_state(
        recording["model_sha256"].as_str(),
        recording["stamp"].as_u64(),
        &now,
    );
    Ok(ReferenceStatus {
        found: true,
        label: recording["label"].as_str().map(str::to_owned),
        stale: state == logos_landscape_record::StampState::Changed,
        older_stamp: state == logos_landscape_record::StampState::Older,
        unsaved,
    })
}

/// Makes the recording the saved model's reference line names, with the scenario setting at `value` (none when the line gives the value
/// itself, as `soil-conservation?=true` does): the same code as `logos landscape export --recording`, run in a bridge process of its own
/// on the file on disk, so the live run is not touched and the files are the same.
pub fn make_reference(model_file: &Path, value: Option<f64>) -> Result<String, String> {
    let code = logos_landscape_record::code_of(model_file)?;
    let r = logos_landscape_record::parse_hints(&code).reference.ok_or(
        "The saved model has no recorded run named yet. Add one under \"Compare with a recorded run\" in the panel and save the model.",
    )?;
    if !stays_inside(&r.folder) {
        return Err(format!(
            "{:?} is not a folder inside the model's folder",
            r.folder
        ));
    }
    // A scenario word that carries its own value (`soil-conservation?=true`) needs none from the caller; one that is only a name needs a number.
    let sets: Vec<(String, logos_landscape_record::SetValue)> =
        match logos_landscape_record::ref_word(&r.scenario) {
            Some(logos_landscape_record::RefWord::Setting { fixed: Some(_), .. }) => Vec::new(),
            Some(logos_landscape_record::RefWord::Setting { name, fixed: None }) => {
                match value.filter(|v| v.is_finite()) {
                    Some(v) => vec![(name, logos_landscape_record::SetValue::Number(v))],
                    None => return Err(format!("{name} needs a number")),
                }
            }
            _ => {
                return Err(format!(
                    "{:?} is not a setting: the first word after the folder names the setting that makes the case",
                    r.scenario
                ));
            }
        };
    let dir = model_file
        .parent()
        .ok_or("the model has no folder")?
        .join(&r.folder);
    // The files of an older recording go first, so nothing of it is left beside the new one (only the files a recording has).
    let _ = std::fs::remove_file(dir.join("recording.json"));
    let _ = std::fs::remove_dir_all(dir.join("grids"));
    let _ = std::fs::remove_dir_all(dir.join("frames"));
    let arg = model_file.to_str().ok_or("the model's path is not text")?;
    // With every step as frames, so the 3D tab's player can go through the recorded run.
    logos_landscape_record::record_frames(arg, &dir, 1, &sets, true, true)
}

/// The largest names file read (docs/feature-labels.md): a few hundred names are a few kilobytes.
const LABELS_MAX_BYTES: u64 = 1 << 20;

/// The model's file of names for its map (`; @logos:view3d-labels <file>`), as text, read from inside the model's folder only:
/// a `.csv`, relative, with no `..`, at most a megabyte. The front end reads its rows; nothing here touches the model.
pub fn feature_labels(model_dir: &Path, file: &str) -> Result<String, String> {
    if !stays_inside(file) || !file.to_ascii_lowercase().ends_with(".csv") {
        return Err(format!(
            "The names file must be a .csv inside the model's folder; \"{file}\" is not."
        ));
    }
    let path = model_dir.join(file);
    let meta = std::fs::metadata(&path).map_err(|_| {
        format!("The model names {file} for its map, but there is no such file beside it.")
    })?;
    if !meta.is_file() {
        return Err(format!("{file} is not a file."));
    }
    if meta.len() > LABELS_MAX_BYTES {
        return Err(format!(
            "{file} is larger than a megabyte, too large for a names file."
        ));
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("Can't read {file}: {e}"))?;
    String::from_utf8(bytes).map_err(|_| format!("{file} is not UTF-8 text."))
}

/// A path that stays inside the folder it is joined to: relative, with no `..`.
fn stays_inside(p: &str) -> bool {
    let path = Path::new(p);
    !p.is_empty()
        && !path.is_absolute()
        && path.components().all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
}

/// Reads the recording in `folder` (relative to the model's own folder, never leaving it).
pub fn reference_recording(model_dir: &Path, folder: &str) -> Result<ReferenceRecording, String> {
    if !stays_inside(folder) {
        return Err(format!(
            "{folder:?} is not a folder inside the model's folder"
        ));
    }
    let dir = model_dir.join(folder);
    let text = std::fs::read_to_string(dir.join("recording.json"))
        .map_err(|e| format!("{}: {e}", dir.join("recording.json").display()))?;
    let recording: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if recording["format"] != 1 {
        return Err("this recording is in a format this app does not read".into());
    }
    let mut grids = std::collections::BTreeMap::new();
    for g in recording["grids"].as_array().cloned().unwrap_or_default() {
        let rel = g.as_str().unwrap_or_default();
        if !stays_inside(rel) {
            return Err(format!("{rel:?} is not a file inside the recording"));
        }
        let path = dir.join(rel);
        let grid_text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let raster =
            logos_geo::io::parse_ascii_grid(&grid_text).map_err(|e| format!("{rel}: {e}"))?;
        let name = Path::new(rel)
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let values = raster
            .values
            .iter()
            .map(|v| if v.is_finite() { *v } else { 0.0 })
            .collect();
        grids.insert(name, values);
    }
    Ok(ReferenceRecording { recording, grids })
}

/// The world a folder holds, or none when its `logos.toml` has no `[landscape]` tables.
pub fn world_info(dir: &Path) -> Option<WorldInfo> {
    use logos_geo::place::open::Descriptor;
    let d = Descriptor::read_optional(dir).ok()??;
    let eras_mixed = d.eras_mixed(None).unwrap_or(false);
    let layers = d
        .layers
        .iter()
        .map(|l| world_layer(dir, &d, l))
        .collect::<Vec<_>>();
    Some(WorldInfo {
        name: d.name.clone(),
        era_label: d.era_label.clone(),
        layers,
        era: d.era,
        era_set: d.era_set.clone(),
        era_sets: d.era_sets.clone(),
        groups: d.groups.clone(),
        uses: d.uses.clone(),
        eras_mixed,
        place: Some(crate::place::modelplace::info_of(dir, &d)),
    })
}

/// A layer's dictionary: the one its table names, else `<file>.dictionary.toml` beside the file (the stem of the file's name
/// with `.dictionary.toml`), as the showcases write them.
fn dictionary_of(
    dir: &Path,
    layer: &logos_geo::place::open::LayerInfo,
) -> Option<(String, toml_edit::DocumentMut)> {
    let named = layer.dictionary.clone().or_else(|| {
        let file = Path::new(&layer.file);
        let stem = file.file_stem()?.to_string_lossy().into_owned();
        let parent = file
            .parent()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        Some(if parent.is_empty() {
            format!("{stem}.dictionary.toml")
        } else {
            format!("{parent}/{stem}.dictionary.toml")
        })
    })?;
    let text = std::fs::read_to_string(dir.join(&named)).ok()?;
    Some((named, text.parse().ok()?))
}

/// The most of a series file read for its span.
const SPAN_READ_MAX: u64 = 20 * 1024 * 1024;

/// The first and last year of a table with a `year` or a `date` column.
fn series_span(dir: &Path, file: &str) -> Option<[f64; 2]> {
    use logos_geo::place::open::{Cell, csv};
    let path = dir.join(file);
    if !file.to_ascii_lowercase().ends_with(".csv")
        || std::fs::metadata(&path).ok()?.len() > SPAN_READ_MAX
    {
        return None;
    }
    let text = std::fs::read_to_string(&path).ok()?;
    let (header, rows) = csv(text.strip_prefix('\u{feff}').unwrap_or(&text)).ok()?;
    let lower: Vec<String> = header
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();
    let at = lower
        .iter()
        .position(|h| h == "year")
        .or_else(|| lower.iter().position(|h| h == "date"))?;
    let year = |cell: &Cell| match cell {
        Cell::Number(n) => Some(*n),
        // "1935-04" and "1935-04-14" begin with the year.
        Cell::Text(t) => t.trim().split('-').next()?.parse::<f64>().ok(),
    };
    let years: Vec<f64> = rows
        .iter()
        .filter_map(|r| r.get(at).and_then(year))
        .collect();
    let (lo, hi) = years
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), y| (lo.min(*y), hi.max(*y)));
    (lo <= hi).then_some([lo, hi])
}

fn world_layer(
    dir: &Path,
    d: &logos_geo::place::open::Descriptor,
    l: &logos_geo::place::open::LayerInfo,
) -> WorldLayer {
    let dictionary = dictionary_of(dir, l);
    let text_of = |key: &str| -> Option<String> {
        dictionary
            .as_ref()?
            .1
            .get(key)?
            .as_str()
            .map(str::to_string)
    };
    let dictionary_license = || -> Option<String> {
        let doc = &dictionary.as_ref()?.1;
        match doc.get("license")? {
            item if item.is_str() => item.as_str().map(str::to_string),
            item => item.get("name")?.as_str().map(str::to_string),
        }
    };
    let kind = l.kind.clone().unwrap_or_default();
    let is_series =
        kind == "series" || (l.column.is_none() && l.file.to_ascii_lowercase().ends_with(".csv"));
    WorldLayer {
        name: l.name.clone(),
        kind,
        basis: l.basis.clone(),
        confidence: l.confidence,
        description: text_of("description"),
        group: d.group_of(l).map(str::to_string),
        era: d.own_era(l),
        era_now: d.layer_era(l, None).ok().flatten(),
        era_to: l.era_to,
        file: l.file.clone(),
        file_present: dir.join(&l.file).is_file(),
        used_by_model: d.uses.is_empty() || d.uses.contains(&l.name),
        variable: l.variable.clone(),
        units: l.units.clone(),
        source: l.source.clone().or_else(|| text_of("source")),
        license: l.license.clone().or_else(dictionary_license),
        attested: l.attested,
        attested_on: l.attested_on.clone(),
        added_by: l.added_by.clone(),
        site_answer: l.site_answer.clone(),
        dictionary: l
            .dictionary
            .clone()
            .or_else(|| dictionary.as_ref().map(|(name, _)| name.clone())),
        span: if is_series {
            series_span(dir, &l.file)
        } else {
            None
        },
        variants: l
            .variants
            .iter()
            .map(|(tag, v)| WorldVariant {
                era_tag: tag.clone(),
                era: tag.parse::<f64>().ok(),
                file: v.file.clone(),
                basis: v.basis.clone(),
                confidence: v.confidence,
                present: dir.join(&v.file).is_file(),
            })
            .collect(),
    }
}

/// Makes `set` the world's current era set in the folder's `logos.toml` (two keys change, nothing else), and gives the world as
/// it now reads. The model's code is not touched; undoing is choosing the previous set again.
pub fn set_era_set(dir: &Path, set: &str) -> Result<WorldInfo, String> {
    logos_geo::place::open::write_era_set(dir, set).map_err(|e| e.to_string())?;
    world_info(dir).ok_or_else(|| "the world did not read back".to_string())
}

#[cfg(test)]
mod tests;
