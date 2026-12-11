//! A place for a model that is already open: the patch
//! grid over an area, written beside the saved model as `data/place.prj` and `[landscape.place]`
//! in `logos.toml`. The model's code is not touched. [`place_info`] is what the Landscape tab
//! reads back (`WorldInfo.place`).

use std::path::Path;

use logos_geo::place::open::Descriptor;
use logos_geo::place::region::{PatchGrid, Region, SLOW_MAX, SizeClass, utm_wkt};
use serde::{Deserialize, Serialize};
use toml_edit::{Array, DocumentMut, Item, Table, Value};

/// The area, in degrees on WGS 84.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlaceArea {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

/// The place as the Landscape tab reads it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlaceInfo {
    /// `[min_x, max_x, min_y, max_y]` in the world's coordinates (meters).
    pub envelope: Option<[f64; 4]>,
    pub patch_size_m: f64,
    pub width: usize,
    pub height: usize,
    pub utm_zone: Option<u8>,
    pub south: Option<bool>,
    /// The coordinate system in words, as `logos.toml` gives it.
    pub crs: Option<String>,
    /// The `.prj` file of the world's coordinate system, absolute, when the folder has one.
    pub prj: Option<String>,
}

/// The zone and hemisphere of a world in WGS 84 UTM: `[landscape.place]`'s `zone` and `south`,
/// else read from its `crs` words ("WGS 84 / UTM zone 12N").
pub fn utm_of(folder: &Path, crs: Option<&str>) -> Option<(u8, bool)> {
    let text = std::fs::read_to_string(folder.join("logos.toml")).ok()?;
    let doc: DocumentMut = text.parse().ok()?;
    let place = doc.get("landscape")?.get("place")?;
    let zone = place
        .get("zone")
        .and_then(Item::as_integer)
        .and_then(|z| u8::try_from(z).ok())
        .filter(|z| (1..=60).contains(z));
    if let Some(zone) = zone {
        let south = place.get("south").and_then(Item::as_bool).unwrap_or(false);
        return Some((zone, south));
    }
    let words = crs?;
    let at = words.find("UTM zone ")? + "UTM zone ".len();
    let digits: String = words[at..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let zone: u8 = digits.parse().ok().filter(|z| (1..=60).contains(z))?;
    let hemisphere = words[at + digits.len()..].chars().next();
    Some((zone, matches!(hemisphere, Some('S' | 's'))))
}

/// The place a folder's `logos.toml` describes, or none where it has no `[landscape.place]`.
pub fn place_info(folder: &Path) -> Option<PlaceInfo> {
    let d = Descriptor::read_optional(folder).ok()??;
    Some(info_of(folder, &d))
}

pub(crate) fn info_of(folder: &Path, d: &Descriptor) -> PlaceInfo {
    let p = &d.place;
    let utm = utm_of(folder, p.crs.as_deref());
    let prj = prj_of(folder);
    PlaceInfo {
        envelope: p.envelope,
        patch_size_m: p.patch_size_m,
        width: p.width,
        height: p.height,
        utm_zone: utm.map(|(z, _)| z),
        south: utm.map(|(_, s)| s),
        crs: p.crs.clone(),
        prj,
    }
}

fn prj_of(folder: &Path) -> Option<String> {
    let named = std::fs::read_to_string(folder.join("logos.toml"))
        .ok()
        .and_then(|t| t.parse::<DocumentMut>().ok())
        .and_then(|doc| {
            doc.get("landscape")?
                .get("place")?
                .get("prj")?
                .as_str()
                .map(str::to_string)
        });
    let rel = named.unwrap_or_else(|| "data/place.prj".to_string());
    let path = folder.join(&rel);
    path.is_file().then(|| path.display().to_string())
}

/// Adds `[project] model = "<file>"` to `logos.toml` where the file has no `[project]` table:
/// without it the project can't be opened for Publish or an export. Nothing else is touched.
pub fn ensure_project_table(folder: &Path, model_file: &str) -> Result<(), String> {
    let path = folder.join("logos.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let doc: DocumentMut = text
        .parse()
        .map_err(|e| format!("{} can't be read: {e}", path.display()))?;
    if doc.get("project").is_some() {
        return Ok(());
    }
    let mut project = Table::new();
    project.insert("model", Item::Value(Value::from(model_file)));
    // First in the file, as the showcases' other projects have it.
    let mut fresh = DocumentMut::new();
    fresh.insert("project", Item::Table(project));
    let mut out = fresh.to_string();
    if !text.is_empty() {
        out.push('\n');
        out.push_str(&text);
    }
    std::fs::write(&path, out).map_err(|e| format!("{}: {e}", path.display()))
}

/// What a box of `area` asks of the patch size, refused in the picker's words before any grid is
/// built.
fn region_of(area: PlaceArea, patch_size_m: f64) -> Result<Region, String> {
    if !patch_size_m.is_finite() || patch_size_m <= 0.0 {
        return Err("A patch size must be above zero meters.".into());
    }
    if [area.west, area.south, area.east, area.north]
        .iter()
        .any(|v| !v.is_finite())
    {
        return Err("The edges of the place must be numbers.".into());
    }
    if area.west < -180.0 || area.east > 180.0 {
        return Err("The box crosses the antimeridian or leaves the map; a place can't.".into());
    }
    if area.south < -80.0 || area.north > 84.0 {
        return Err("Logos places boxes between 80° S and 84° N.".into());
    }
    if area.east - area.west > 6.0 {
        return Err("The box is wider than 6 degrees: choose a smaller place.".into());
    }
    let region = Region::rectangle(area.west, area.south, area.east, area.north)
        .map_err(|e| e.to_string())?;
    let m2 = region.area_m2().map_err(|e| e.to_string())?;
    if m2 / (patch_size_m * patch_size_m) > SLOW_MAX as f64 * 1.1 {
        return Err(format!(
            "This box at {patch_size_m} m patches is far above a million patches, which NetLogo \
             can't hold. Make the box smaller or the patches bigger."
        ));
    }
    Ok(region)
}

/// The grid for a place. Keeping the world's size (`world` is its width and height): the
/// patch size is the box's width over the world's, and the box must be the world's shape.
/// Fitting the world to the place (`world` is none): the grid is the box's own.
pub fn grid_for(
    area: PlaceArea,
    patch_size_m: f64,
    world: Option<(usize, usize)>,
) -> Result<PatchGrid, String> {
    let region = region_of(area, patch_size_m)?;
    let Some((w, h)) = world else {
        let grid = region.patch_grid(patch_size_m).map_err(|e| e.to_string())?;
        return too_large(grid);
    };
    // The box's own size in meters decides the patch size that makes it the world's width.
    let bbox = region.projected_outline().map_err(|e| e.to_string())?;
    let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for &(x, y) in &bbox {
        x0 = x0.min(x);
        x1 = x1.max(x);
        y0 = y0.min(y);
        y1 = y1.max(y);
    }
    let ps = (x1 - x0) / w as f64;
    let rows = (y1 - y0) / ps;
    if (rows - h as f64).abs() > 0.02 * h as f64 + 1.0 {
        return Err(format!(
            "The box is {:.0} by {:.0} meters, which is not the shape of this model's world \
             ({w} by {h} patches). Draw the box in the world's shape, or fit the world to the \
             place.",
            x1 - x0,
            y1 - y0
        ));
    }
    let mut grid = region.patch_grid(ps).map_err(|e| e.to_string())?;
    // The snapped corner can land one patch off the world's size; the world's size wins.
    grid.width = w as u64;
    grid.height = h as u64;
    grid.envelope = logos_geo::Envelope::new(
        grid.envelope.min_x,
        grid.envelope.min_x + w as f64 * ps,
        grid.envelope.min_y,
        grid.envelope.min_y + h as f64 * ps,
    );
    too_large(grid)
}

fn too_large(grid: PatchGrid) -> Result<PatchGrid, String> {
    if grid.size_class() == SizeClass::TooLarge {
        return Err(format!(
            "That place is {} patches, which is too large for NetLogo (up to {SLOW_MAX}). Make \
             the box smaller or the patches bigger.",
            grid.patch_count()
        ));
    }
    Ok(grid)
}

/// The command's whole job, apart from finding the model: gives a saved model a place.
///
/// * `view` is the model's view as `[min_pxcor, max_pxcor, min_pycor, max_pycor]`, or none.
/// * `fit_world` false: the world keeps its size and its coordinates. The patch size is the box's
///   width over the world's, so `patch_size_m` is only a hint that the picker's gauge used, and the
///   box must be the world's shape (refused in words if not). `min_pxcor`/`min_pycor` of the place
///   are the world's own, so a centered world (`-16..16`) has its corner at the box's south-west.
/// * `fit_world` true (or no view): the grid is the box's own at `patch_size_m`, with its
///   south-west patch at (0, 0). The host does not touch the model: the front end resizes the world
///   to the returned `width` by `height` with `model_edit_widget` (an undoable edit), min corner 0.
///
/// The code and the view are never changed here. The place is files beside the model
/// (`data/place.prj`, `[landscape.place]`), so it is not on the model's undo stack; a model that
/// already has a place is refused.
pub fn set_place(
    dir: &Path,
    model: &Path,
    area: PlaceArea,
    patch_size_m: f64,
    fit_world: bool,
    view: Option<[i64; 4]>,
) -> Result<PlaceInfo, String> {
    if !model.is_file() {
        return Err("Save the model first: the place is kept beside it, in logos.toml.".into());
    }
    let keep = view.filter(|_| !fit_world);
    let extent = |min: i64, max: i64| -> Result<usize, String> {
        if max < min {
            return Err("The model's view is inverted (its maximum is below its minimum).".into());
        }
        max.checked_sub(min)
            .and_then(|d| d.checked_add(1))
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| "The model's view is too large to place.".to_string())
    };
    let size = match keep {
        Some(v) => Some((extent(v[0], v[1])?, extent(v[2], v[3])?)),
        None => None,
    };
    let grid = grid_for(area, patch_size_m, size)?;
    let origin = keep.map_or((0, 0), |v| (v[0], v[2]));
    write_place_at(dir, model, &grid, origin)
}

/// Writes `data/place.prj` and `[landscape.place]` for `grid` beside the saved model `model`,
/// and `[project] model` if the file has none. Refuses a folder that already has a place.
#[cfg(test)] // the plain form (corner 0, 0), used by the tests; newplace.rs calls write_place_at
pub fn write_place(dir: &Path, model: &Path, grid: &PatchGrid) -> Result<PlaceInfo, String> {
    write_place_at(dir, model, grid, (0, 0))
}

/// `write_place` with the world's own south-west corner (`min_pxcor`, `min_pycor`).
pub fn write_place_at(
    dir: &Path,
    model: &Path,
    grid: &PatchGrid,
    origin: (i64, i64),
) -> Result<PlaceInfo, String> {
    if !model.is_file() {
        return Err("Save the model first: the place is kept beside it, in logos.toml.".into());
    }
    let path = dir.join("logos.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e| format!("{} can't be read: {e}", path.display()))?;
    if doc.get("landscape").and_then(|l| l.get("place")).is_some() {
        return Err("This model already has a place. Open the Landscape tab to see it.".into());
    }
    let crs_words = format!(
        "WGS 84 / UTM zone {}{}",
        grid.zone,
        if grid.south { "S" } else { "N" }
    );
    let mut place = Table::new();
    place.insert("crs", Item::Value(Value::from(crs_words)));
    place.insert("zone", Item::Value(Value::from(grid.zone as i64)));
    place.insert("south", Item::Value(Value::from(grid.south)));
    place.insert("patch_size_m", Item::Value(Value::from(grid.patch_size_m)));
    place.insert("width", Item::Value(Value::from(grid.width as i64)));
    place.insert("height", Item::Value(Value::from(grid.height as i64)));
    place.insert("min_pxcor", Item::Value(Value::from(origin.0)));
    place.insert("min_pycor", Item::Value(Value::from(origin.1)));
    let e = grid.envelope;
    let mut envelope = Array::new();
    for v in [e.min_x, e.max_x, e.min_y, e.max_y] {
        envelope.push(v);
    }
    place.insert("envelope", Item::Value(Value::Array(envelope)));
    place.insert("prj", Item::Value(Value::from("data/place.prj")));

    std::fs::create_dir_all(dir.join("data")).map_err(|e| format!("data/: {e}"))?;
    std::fs::write(dir.join("data/place.prj"), utm_wkt(grid.zone, grid.south))
        .map_err(|e| format!("data/place.prj: {e}"))?;

    if doc.get("landscape").is_none() {
        let mut landscape = Table::new();
        landscape.set_implicit(true);
        doc.insert("landscape", Item::Table(landscape));
    }
    let landscape = doc
        .get_mut("landscape")
        .and_then(Item::as_table_like_mut)
        .ok_or("[landscape] in logos.toml is not a table")?;
    landscape.insert("place", Item::Table(place));
    std::fs::write(&path, doc.to_string()).map_err(|e| format!("{}: {e}", path.display()))?;

    let model_file = model
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or("the model has no file name")?;
    ensure_project_table(dir, &model_file)?;
    place_info(dir).ok_or_else(|| "the place was written but did not read back".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("logos-modelplace-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const AREA: PlaceArea = PlaceArea {
        west: -112.2,
        south: 33.4,
        east: -112.0,
        north: 33.6,
    };

    #[test]
    fn a_place_is_written_beside_the_saved_model_and_reads_back() {
        let dir = folder("write");
        let model = dir.join("m.nlogox");
        std::fs::write(&model, "<model/>").unwrap();
        let grid = grid_for(AREA, 90.0, None).unwrap();
        let info = write_place(&dir, &model, &grid).unwrap();
        assert_eq!(info.width as u64, grid.width);
        assert_eq!(info.height as u64, grid.height);
        assert_eq!(info.utm_zone, Some(12));
        assert_eq!(info.south, Some(false));
        assert_eq!(info.patch_size_m, 90.0);
        let prj = info.prj.expect("data/place.prj is there");
        assert!(
            std::fs::read_to_string(prj)
                .unwrap()
                .contains("UTM_Zone_12N")
        );
        let text = std::fs::read_to_string(dir.join("logos.toml")).unwrap();
        assert!(text.contains("[project]") && text.contains("model = \"m.nlogox\""));
        // The descriptor the engine reads takes it.
        let d = Descriptor::read(&dir).unwrap();
        assert_eq!(d.place.width as u64, grid.width);
        assert_eq!(d.place.envelope.map(|e| e[0]), Some(grid.envelope.min_x));
        // A second place is refused, and the file is as it was.
        let before = text.clone();
        assert!(
            write_place(&dir, &model, &grid)
                .unwrap_err()
                .contains("already has a place")
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("logos.toml")).unwrap(),
            before
        );
    }

    #[test]
    fn other_tables_of_logos_toml_stay() {
        let dir = folder("keep");
        let model = dir.join("m.nlogox");
        std::fs::write(&model, "<model/>").unwrap();
        std::fs::write(
            dir.join("logos.toml"),
            "[project]\nmodel = \"m.nlogox\"\n\n[python]\nversion = \"3.12\"\n",
        )
        .unwrap();
        let grid = grid_for(AREA, 90.0, None).unwrap();
        write_place(&dir, &model, &grid).unwrap();
        let text = std::fs::read_to_string(dir.join("logos.toml")).unwrap();
        assert!(text.contains("[python]") && text.contains("version = \"3.12\""));
        assert_eq!(text.matches("[project]").count(), 1);
    }

    #[test]
    fn an_unsaved_model_is_refused() {
        let dir = folder("unsaved");
        let grid = grid_for(AREA, 90.0, None).unwrap();
        let err = write_place(&dir, &dir.join("missing.nlogox"), &grid).unwrap_err();
        assert!(err.starts_with("Save the model first"), "{err}");
        assert!(!dir.join("logos.toml").exists());
    }

    #[test]
    fn boxes_the_picker_refuses_are_refused_in_words() {
        let wide = PlaceArea {
            west: -115.0,
            east: -108.0,
            ..AREA
        };
        assert!(
            grid_for(wide, 500.0, None)
                .unwrap_err()
                .contains("wider than 6 degrees")
        );
        let polar = PlaceArea {
            south: 82.0,
            north: 83.0,
            ..AREA
        };
        assert!(
            grid_for(
                PlaceArea {
                    south: -81.0,
                    north: -80.5,
                    ..polar
                },
                90.0,
                None
            )
            .unwrap_err()
            .contains("80° S")
        );
        assert!(
            grid_for(AREA, 0.0, None)
                .unwrap_err()
                .contains("above zero")
        );
        assert!(
            grid_for(AREA, 5.0, None)
                .unwrap_err()
                .contains("million patches")
        );
        let backwards = PlaceArea {
            west: -112.0,
            east: -112.2,
            ..AREA
        };
        assert!(grid_for(backwards, 90.0, None).is_err());
    }

    #[test]
    fn keeping_the_worlds_size_needs_a_box_of_its_shape() {
        // The box is about 18.5 km wide and 22.2 km tall: a 100 by 120 world fits it.
        let grid = grid_for(AREA, 90.0, Some((100, 120))).unwrap();
        assert_eq!((grid.width, grid.height), (100, 120));
        let ps = grid.patch_size_m;
        assert!((ps - 185.0).abs() < 8.0, "{ps}");
        assert!((grid.envelope.max_x - grid.envelope.min_x - 100.0 * ps).abs() < 1e-6);
        // A square world does not.
        let err = grid_for(AREA, 90.0, Some((100, 100))).unwrap_err();
        assert!(err.contains("not the shape"), "{err}");
    }

    #[test]
    fn utm_is_read_from_zone_keys_or_from_the_words() {
        let dir = folder("utm");
        std::fs::write(
            dir.join("logos.toml"),
            "[landscape.place]\ncrs = \"WGS 84 / UTM zone 33S\"\npatch_size_m = 10.0\nwidth = 2\nheight = 2\n",
        )
        .unwrap();
        assert_eq!(
            utm_of(&dir, Some("WGS 84 / UTM zone 33S")),
            Some((33, true))
        );
        assert_eq!(utm_of(&dir, None), None);
        std::fs::write(
            dir.join("logos.toml"),
            "[landscape.place]\nzone = 12\nsouth = false\npatch_size_m = 10.0\nwidth = 2\nheight = 2\n",
        )
        .unwrap();
        assert_eq!(utm_of(&dir, None), Some((12, false)));
    }

    #[test]
    fn a_model_with_no_place_gets_one_and_keeps_its_world() {
        let dir = folder("keep-size");
        let model = dir.join("m.nlogox");
        std::fs::write(&model, "<model/>").unwrap();
        // A centered 100 by 120 world, as File > Open gives for most models.
        let view = Some([-50, 49, -60, 59]);
        let info = set_place(&dir, &model, AREA, 90.0, false, view).unwrap();
        assert_eq!((info.width, info.height), (100, 120));
        // The patch size follows from the box; the argument is only a hint.
        assert!(
            (info.patch_size_m - 185.0).abs() < 8.0,
            "{}",
            info.patch_size_m
        );
        let e = info.envelope.unwrap();
        assert!((e[1] - e[0] - 100.0 * info.patch_size_m).abs() < 1e-6);
        assert!((e[3] - e[2] - 120.0 * info.patch_size_m).abs() < 1e-6);
        // The world's own south-west corner is the place's.
        let d = Descriptor::read(&dir).unwrap();
        assert_eq!((d.place.min_pxcor, d.place.min_pycor), (-50, -60));
        // The patch of the corner covers the envelope's south-west.
        assert_eq!(d.place.envelope.map(|v| v[0]), Some(e[0]));
    }

    #[test]
    fn fitting_the_world_gives_the_boxs_own_grid_from_the_origin() {
        let dir = folder("fit");
        let model = dir.join("m.nlogox");
        std::fs::write(&model, "<model/>").unwrap();
        // The world is square and the box is not: with fit_world that is no refusal.
        let view = Some([-16, 16, -16, 16]);
        let grid = grid_for(AREA, 90.0, None).unwrap();
        let info = set_place(&dir, &model, AREA, 90.0, true, view).unwrap();
        assert_eq!(info.patch_size_m, 90.0);
        assert_eq!(
            (info.width as u64, info.height as u64),
            (grid.width, grid.height)
        );
        let d = Descriptor::read(&dir).unwrap();
        assert_eq!((d.place.min_pxcor, d.place.min_pycor), (0, 0));
    }

    #[test]
    fn keeping_the_size_refuses_a_box_of_the_wrong_shape_and_writes_nothing() {
        let dir = folder("wrong-shape");
        let model = dir.join("m.nlogox");
        std::fs::write(&model, "<model/>").unwrap();
        let err = set_place(&dir, &model, AREA, 90.0, false, Some([0, 99, 0, 99])).unwrap_err();
        assert!(err.contains("not the shape"), "{err}");
        assert!(!dir.join("logos.toml").exists() && !dir.join("data").exists());
    }

    #[test]
    fn an_untitled_model_is_told_to_save_first() {
        let dir = folder("untitled");
        let err = set_place(&dir, &dir.join("none.nlogox"), AREA, 90.0, true, None).unwrap_err();
        assert!(err.starts_with("Save the model first"), "{err}");
    }

    #[test]
    fn an_inverted_or_huge_view_is_refused() {
        let dir = folder("badview");
        let model = dir.join("m.nlogox");
        std::fs::write(&model, "<model/>").unwrap();
        let e = set_place(&dir, &model, AREA, 90.0, false, Some([5, 0, 0, 9])).unwrap_err();
        assert!(e.contains("inverted"), "{e}");
        let e = set_place(
            &dir,
            &model,
            AREA,
            90.0,
            false,
            Some([i64::MIN, i64::MAX, 0, 9]),
        )
        .unwrap_err();
        assert!(e.contains("too large"), "{e}");
        assert!(!dir.join("logos.toml").exists());
    }
}
