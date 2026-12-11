//! Starting a model from a real place. Two host commands, both arithmetic and local files only (no network, no land data):
//!
//! - `place_summary`: what a box and a patch size make of a world (zone, patch counts, the size
//!   class, the grid's rectangle in UTM meters and its corners on the ground), for the picker's
//!   gauge and for drawing the snapped grid.
//! - `model_new_from_place`: writes a real `.nlogox` of W x H patches over that grid, the
//!   folder's `data/place.prj` and the `[landscape.place]` table of `logos.toml`, then opens the
//!   model as `model_open` does.
//!
//! The grid is `Region::patch_grid`'s, the one the "Get this area's land" import makes, so
//! that import over the same box and patch size finds the identical world.
//!
//! The box and grid checks and the place files (`data/place.prj`, `[landscape.place]`, `[project]
//! model`) are `modelplace.rs`'s, shared with `model_set_place`; this file keeps the summary, the
//! blank model's text, and creating the model with a rollback.

use std::path::{Path, PathBuf};

use logos_geo::Crs;
use logos_geo::place::region::{Region, SizeClass};
use serde::Serialize;
use toml_edit::DocumentMut;

use crate::place::modelplace::{grid_for, write_place_at};
use crate::session::{AppError, AppResult, ModelView};
use crate::state::{CoreState, blocking};

pub use crate::place::modelplace::PlaceArea;

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlaceSummary {
    pub area_km2: f64,
    pub utm_zone: u8,
    pub south: bool,
    pub patch_size_m: f64,
    pub columns: u64,
    pub rows: u64,
    pub patches: u64,
    /// "runs well", "slow" or "too many".
    pub size_class: &'static str,
    /// The grid's rectangle in UTM meters: `[min_x, max_x, min_y, max_y]`.
    pub envelope: [f64; 4],
    /// The grid's corners on the ground, `[lon, lat]`: south-west, south-east, north-east,
    /// north-west.
    pub grid_lon_lat: [[f64; 2]; 4],
}

fn fail(message: impl Into<String>) -> AppError {
    AppError::new(message.into())
}

fn class_word(patches: u64) -> &'static str {
    match SizeClass::of(patches) {
        SizeClass::RunsWell => "runs well",
        SizeClass::Slow => "slow",
        SizeClass::TooLarge => "too many",
    }
}

pub fn summarize(area: &PlaceArea, patch_size_m: f64) -> AppResult<PlaceSummary> {
    // The checks and the grid are modelplace's, the ones `model_set_place` makes.
    let grid = grid_for(*area, patch_size_m, None).map_err(fail)?;
    let area_m2 = Region::rectangle(area.west, area.south, area.east, area.north)
        .and_then(|r| r.area_m2())
        .map_err(|e| fail(e.to_string()))?;
    let (utm, wgs) = (grid.crs().map_err(|e| fail(e.to_string()))?, Crs::wgs84());
    let e = grid.envelope;
    let mut corners = [[0.0; 2]; 4];
    for (slot, (x, y)) in corners.iter_mut().zip([
        (e.min_x, e.min_y),
        (e.max_x, e.min_y),
        (e.max_x, e.max_y),
        (e.min_x, e.max_y),
    ]) {
        let (lon, lat) = utm.transform(&wgs, x, y).map_err(|e| fail(e.to_string()))?;
        *slot = [lon, lat];
    }
    Ok(PlaceSummary {
        area_km2: area_m2 / 1e6,
        utm_zone: grid.zone,
        south: grid.south,
        patch_size_m: grid.patch_size_m,
        columns: grid.width,
        rows: grid.height,
        patches: grid.patch_count(),
        size_class: class_word(grid.patch_count()),
        envelope: [e.min_x, e.max_x, e.min_y, e.max_y],
        grid_lon_lat: corners,
    })
}

/// Arithmetic only, no network, no switch.
#[tauri::command]
pub async fn place_summary(area: PlaceArea, patch_size_m: f64) -> AppResult<PlaceSummary> {
    blocking(move || summarize(&area, patch_size_m)).await
}

/// What `write_new_place` made.
#[derive(Debug)]
#[cfg_attr(not(test), allow(dead_code))] // read by the tests; the command only needs `created`
pub struct Written {
    pub width: u64,
    pub height: u64,
    pub envelope: [f64; 4],
    /// Files and folders this call created, to be removed if opening fails.
    created: Vec<PathBuf>,
    /// The folder's `logos.toml` as it was before, put back if opening fails.
    original_toml: Option<(PathBuf, String)>,
}

fn io(path: &Path, e: std::io::Error) -> AppError {
    fail(format!("{}: {e}", path.display()))
}

/// `1.5` for a number, with a decimal point, the way the files of this app write floats.
fn fl(v: f64) -> String {
    format!("{v:?}")
}

/// The model's code: setup reads the place, so NetLogo knows the coordinates too.
fn code_text(zone: u8, south: bool, patch_size_m: f64, e: [f64; 4]) -> String {
    let [min_x, max_x, min_y, max_y] = e;
    let hemisphere = if south { "S" } else { "N" };
    format!(
        "extensions [ gis ]\n\
         ; @logos:view3d-extent {minx} {maxx} {miny} {maxy}\n\
         \n\
         to setup\n  clear-all\n  setup-place\n  \
         create-turtles 100 [ setxy random-xcor random-ycor ] ; Written by Logos: a starting group of agents; change the number or the breed.\n  \
         reset-ticks\nend\n\
         \n\
         ; Written by Logos: where this world lies on the ground (UTM zone {zone}{hemisphere}, {size} m patches).\n\
         to setup-place\n  gis:load-coordinate-system \"data/place.prj\"\n  \
         gis:set-world-envelope [ {minx} {maxx} {miny} {maxy} ]\nend\n\
         \n\
         to go\n  tick\nend\n",
        minx = fl(min_x),
        maxx = fl(max_x),
        miny = fl(min_y),
        maxy = fl(max_y),
        size = fl(patch_size_m),
    )
}

/// Text for a CDATA section: a `]]>` in it would end the section early.
fn cdata(text: &str) -> String {
    text.replace("]]>", "]]]]><![CDATA[>")
}

fn info_text(name: &str, summary: &PlaceSummary) -> String {
    format!(
        "## {name}\n\n\
         A blank world on a real place. Each patch is {size} m on a side, and the world is {w} by {h} \
         patches in UTM zone {zone}{hemisphere} (WGS 84). Its coordinates are set by `setup-place` in the \
         code, so a map can show where it lies.\n\n\
         The world holds no land data yet: no elevation, water or land cover. Those come later, from \
         the place's own data.\n",
        size = fl(summary.patch_size_m),
        w = summary.columns,
        h = summary.rows,
        zone = summary.utm_zone,
        hemisphere = if summary.south { "S" } else { "N" },
    )
}

/// NetLogo's blank model with this world: origin in the corner, no wrapping, a patch size that
/// fits the view.
fn model_text(summary: &PlaceSummary, name: &str) -> String {
    let (w, h) = (summary.columns, summary.rows);
    let patch_size = (13.0f64.min(600.0 / w.max(h) as f64) * 1000.0).round() / 1000.0;
    let px = |n: u64| ((n as f64 * patch_size).round() as u64).max(1);
    let code = code_text(
        summary.utm_zone,
        summary.south,
        summary.patch_size_m,
        summary.envelope,
    );
    let info = cdata(&info_text(name, summary));
    let code = cdata(&code);
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <model version=\"NetLogo 7.0.4\" snapToGrid=\"true\">\n\
         \x20 <code><![CDATA[{code}]]></code>\n\
         \x20 <widgets>\n\
         \x20   <view x=\"210\" wrappingAllowedX=\"false\" y=\"10\" frameRate=\"30.0\" minPycor=\"0\" height=\"{vh}\" showTickCounter=\"true\" patchSize=\"{patch_size:?}\" fontSize=\"10\" wrappingAllowedY=\"false\" width=\"{vw}\" tickCounterLabel=\"ticks\" maxPycor=\"{maxy}\" updateMode=\"1\" maxPxcor=\"{maxx}\" minPxcor=\"0\"></view>\n\
         \x20   <button x=\"10\" y=\"10\" height=\"40\" disableUntilTicks=\"false\" forever=\"false\" kind=\"Observer\" width=\"90\">setup</button>\n\
         \x20   <button x=\"105\" y=\"10\" height=\"40\" disableUntilTicks=\"true\" forever=\"true\" kind=\"Observer\" width=\"90\">go</button>\n\
         \x20 </widgets>\n\
         \x20 <info><![CDATA[{info}]]></info>\n\
         \x20 <turtleShapes></turtleShapes>\n\
         \x20 <linkShapes></linkShapes>\n\
         </model>\n",
        vw = px(w),
        vh = px(h),
        maxx = w - 1,
        maxy = h - 1,
    )
}

/// Everything refused before a file is written.
fn check_free(path: &Path) -> AppResult<()> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    if ext.as_deref() != Some("nlogox") {
        return Err(fail(
            "A model made from a place is saved as a .nlogox file.",
        ));
    }
    if path.exists() {
        return Err(fail(format!(
            "{} already exists. Choose another name.",
            path.display()
        )));
    }
    let folder = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| fail("Choose a folder for the model."))?;
    if !folder.is_dir() {
        return Err(fail(format!("{} is not a folder.", folder.display())));
    }
    let toml = folder.join("logos.toml");
    match std::fs::read_to_string(&toml) {
        Ok(text) => {
            let doc: DocumentMut = text.parse().map_err(|e| {
                fail(format!(
                    "{} can't be read, so no place is added to it: {e}",
                    toml.display()
                ))
            })?;
            if doc.get("landscape").is_some() {
                return Err(fail(
                    "This folder already holds a place (its logos.toml has [landscape]). \
                     Choose another folder, so each place has its own.",
                ));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(io(&toml, e)),
    }
    let prj = folder.join("data").join("place.prj");
    if prj.exists() {
        return Err(fail(format!(
            "{} already exists. Choose another folder.",
            prj.display()
        )));
    }
    Ok(())
}

/// Writes the model, `data/place.prj` and the `[landscape.place]` table beside `path`. Nothing
/// is changed when a refusal comes first; a write that fails part way removes what it made.
pub fn write_new_place(path: &Path, area: &PlaceArea, patch_size_m: f64) -> AppResult<Written> {
    check_free(path)?;
    let summary = summarize(area, patch_size_m)?;
    let grid = grid_for(*area, patch_size_m, None).map_err(fail)?;
    let folder = path.parent().expect("checked").to_path_buf();
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut created: Vec<PathBuf> = Vec::new();
    let toml_path = folder.join("logos.toml");
    let original_toml = match std::fs::read_to_string(&toml_path) {
        Ok(text) => Some((toml_path, text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(io(&toml_path, e)),
    };
    let result = (|| -> AppResult<()> {
        // create_new: a file that appeared since the check is not overwritten.
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| io(path, e))?;
        created.push(path.to_path_buf());
        std::io::Write::write_all(&mut file, model_text(&summary, &name).as_bytes())
            .map_err(|e| io(path, e))?;
        drop(file);
        // What modelplace writes, listed before it writes: a failed write is rolled back with
        // them, children first (the list is removed from the back).
        let data = folder.join("data");
        if !data.exists() {
            created.push(data.clone());
        }
        created.push(data.join("place.prj"));
        if original_toml.is_none() {
            created.push(folder.join("logos.toml"));
        }
        write_place_at(&folder, path, &grid, (0, 0)).map_err(fail)?;
        write_world_name(&folder, &name)?;
        Ok(())
    })();
    if let Err(e) = result {
        remove(&created, original_toml.as_ref());
        return Err(e);
    }
    Ok(Written {
        width: summary.columns,
        height: summary.rows,
        envelope: summary.envelope,
        created,
        original_toml,
    })
}

/// Names the world of a model's place (`[landscape.world] name`) when Add a place gave it a name, or when the model has none yet
/// (then `My place`). A name the model already has stays when none is given.
pub(crate) fn name_the_world(folder: &Path, name: Option<&str>) -> AppResult<()> {
    let given = name.map(str::trim).filter(|n| !n.is_empty());
    if given.is_none() {
        let existing = std::fs::read_to_string(folder.join("logos.toml"))
            .ok()
            .and_then(|t| t.parse::<DocumentMut>().ok())
            .and_then(|d| {
                d.get("landscape")?
                    .get("world")?
                    .get("name")?
                    .as_str()
                    .map(|n| !n.trim().is_empty())
            })
            .unwrap_or(false);
        if existing {
            return Ok(());
        }
    }
    write_world_name(folder, given.unwrap_or("My place"))
}

/// `[landscape.world] name`, which the World card and the Landscape tab read; the place files themselves are modelplace's.
fn write_world_name(folder: &Path, name: &str) -> AppResult<()> {
    let path = folder.join("logos.toml");
    let text = std::fs::read_to_string(&path).map_err(|e| io(&path, e))?;
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e| fail(format!("{} can't be read: {e}", path.display())))?;
    let landscape = doc
        .get_mut("landscape")
        .and_then(toml_edit::Item::as_table_like_mut)
        .ok_or_else(|| fail("[landscape] in logos.toml is not a table"))?;
    if landscape.get("world").is_none() {
        let mut world = toml_edit::Table::new();
        world.set_implicit(false);
        landscape.insert("world", toml_edit::Item::Table(world));
    }
    let world = landscape
        .get_mut("world")
        .and_then(toml_edit::Item::as_table_like_mut)
        .ok_or_else(|| fail("[landscape.world] in logos.toml is not a table"))?;
    world.insert("name", toml_edit::value(name));
    std::fs::write(&path, doc.to_string()).map_err(|e| io(&path, e))
}

/// Removes what a failed start made, and puts a `logos.toml` that was there before back as it was.
fn remove(created: &[PathBuf], original_toml: Option<&(PathBuf, String)>) {
    if let Some((path, text)) = original_toml {
        let _ = std::fs::write(path, text);
    }
    for p in created.iter().rev() {
        if p.is_dir() {
            let _ = std::fs::remove_dir(p);
        } else {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Writes <path>, data/place.prj and logos.toml's [landscape.place] (refuses if <path> exists or
/// the folder's logos.toml already has [landscape]); opens it as `model_open` does and adds it
/// to the recent list.
#[tauri::command]
pub async fn model_new_from_place(
    core: CoreState<'_>,
    path: PathBuf,
    area: PlaceArea,
    patch_size_m: f64,
) -> AppResult<ModelView> {
    let core = core.inner().clone();
    blocking(move || {
        let sessions = core.sessions()?;
        let written = write_new_place(&path, &area, patch_size_m)?;
        let view = match sessions.open(&path) {
            Ok(view) => view,
            Err(e) => {
                remove(&written.created, written.original_toml.as_ref());
                return Err(e);
            }
        };
        core.settings
            .lock()
            .map_err(|_| fail("The settings are unavailable; restart the app."))?
            .add_recent(&path);
        core.save_settings();
        Ok(view)
    })
    .await
}

#[cfg(test)]
mod tests;
