//! `logos landscape export`: a landscape model's terrain, water and land cover as plain files that open in QGIS.
//!
//! The elevation and every other patch variable are ESRI ASCII grids (`.asc`) with the world's `.prj`; the canals, the
//! river and the land-cover classes are GeoJSON in the world's coordinate system, one `.prj` beside each; `world.json`
//! says what the world is, its layers' basis and confidence, and which files hold what. The model's own layer files
//! are copied as they are. With the model run (the default: its `setup`, then `--steps` of `go` on the native engine),
//! the patch variables it names in its `; @logos:view3d` hint lines are exported too, so anyone can check them against
//! their own data. Nothing here draws a random number or changes a model's state beyond running it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use logos_geo::place::open::{Descriptor, Place};
#[cfg(test)]
use logos_landscape_record::{Hints, Reference, is_reader, numbers_of, recording_json};
use logos_landscape_record::{
    SetValue, ascii_grid, code_of, fingerprint_recording, model_path, named_vars, parse_hints,
    record_frames, run_and_read,
};
use serde_json::{Value as Json, json};

pub const USAGE: &str = "\
  logos landscape fingerprint MODEL [--steps N] [--set name=value]... [--out FILE]
                   the run of --recording with nothing written but hashes of the grids and the derived counts (for a model
                   that reads restricted data, whose recording cannot ship)
  logos landscape export MODEL OUT_DIR [--steps N] [--set name=value]... [--no-run] [--vars a,b,c] [--seed N] [--force] [--recording [--frames]]

  landscape export   write a landscape model's world as files for QGIS and other tools: the elevation and
                 the variables the model names for its view as ASCII grids, the canals, the river and the
                 land-cover classes as GeoJSON, each with its coordinate system (.prj), and world.json
                 saying what each file is; MODEL is the .nlogox or its folder
    --steps N      steps of go after setup (default 1)
    --set NAME=VALUE   a number (a slider) or true or false (a switch) to give a model variable before setup; repeat for more
    --seed N       give the model's random numbers this seed (random-seed N) before setup, so a model that draws them
                   gives the same run each time (not used with --recording)
    --no-run       only the model's own layer files, copied; the model is not run
    --vars LIST    patch variables to export as grids, besides the view's own
    --force        write into a folder that is not empty
    --recording    write only a recording of the run (the grids the view needs and recording.json, stamped with the model's hash and the settings),
                   for the folder the model's `; @logos:view3d-reference` line names
    --frames       with --recording, also every step of the run (after setup and after each go) in frames/: each grid's values a line a
                   step, steps.json (ticks, counts, the shown values, the haze) and turtles.json, read without changing the run
";

fn cell_ring(place: &Place, col: usize, row: usize, cols: usize) -> Vec<[f64; 2]> {
    let [min_x, _, _, max_y] = place.envelope.unwrap_or([0.0, 0.0, 0.0, 0.0]);
    let s = place.patch_size_m;
    let x0 = min_x + col as f64 * s;
    let x1 = min_x + (col + cols) as f64 * s;
    let y1 = max_y - row as f64 * s;
    let y0 = y1 - s;
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]]
}

/// The patches whose value is `class`, as rectangles (a run of patches along a row is one rectangle).
pub fn class_polygons(values: &[f64], class: f64, place: &Place) -> Vec<Vec<[f64; 2]>> {
    let mut out = Vec::new();
    for (row, cells) in values.chunks(place.width).enumerate() {
        let mut col = 0;
        while col < cells.len() {
            if (cells[col] - class).abs() < 1e-9 {
                let start = col;
                while col < cells.len() && (cells[col] - class).abs() < 1e-9 {
                    col += 1;
                }
                out.push(cell_ring(place, start, row, col - start));
            } else {
                col += 1;
            }
        }
    }
    out
}

fn crs_member(place: &Place) -> Option<Json> {
    // "WGS 84 / UTM zone 12N" is EPSG:32612 (north) or 327xx (south).
    let text = place.crs.as_deref()?;
    let zone = text.split("zone ").nth(1)?;
    let n: u32 = zone
        .trim_end_matches(|c: char| c.is_alphabetic())
        .trim()
        .parse()
        .ok()?;
    let south = zone.trim().ends_with('S');
    text.starts_with("WGS 84 / UTM").then(|| {
        json!({ "type": "name", "properties": { "name": format!("urn:ogc:def:crs:EPSG::{}", if south { 32700 + n } else { 32600 + n }) } })
    })
}

fn collection(place: &Place, features: Vec<Json>) -> Json {
    let mut c = json!({ "type": "FeatureCollection", "features": features });
    if let Some(crs) = crs_member(place) {
        c["crs"] = crs;
    }
    c
}

/// The land-cover classes as GeoJSON: one multipolygon for each class value present, with its label when the model named it.
pub fn classes_geojson(values: &[f64], labels: &BTreeMap<i64, String>, place: &Place) -> Json {
    let mut present: Vec<i64> = values
        .iter()
        .filter(|v| v.is_finite())
        .map(|v| v.round() as i64)
        .collect();
    present.sort_unstable();
    present.dedup();
    let features = present
        .into_iter()
        .map(|c| {
            let polys: Vec<Json> = class_polygons(values, c as f64, place)
                .into_iter()
                .map(|r| json!([r]))
                .collect();
            json!({
                "type": "Feature",
                "properties": { "class": c, "label": labels.get(&c) },
                "geometry": { "type": "MultiPolygon", "coordinates": polys },
            })
        })
        .collect();
    collection(place, features)
}

/// The river as GeoJSON: the patches where `river` is at least `above` of its largest value (any value above 0 when `above` is 0),
/// each with its share of that largest value.
pub fn river_geojson(river: &[f64], above: f64, place: &Place) -> Json {
    let max = river
        .iter()
        .cloned()
        .filter(|v| v.is_finite())
        .fold(0.0, f64::max);
    let mut features = Vec::new();
    if max > 0.0 {
        for (row, cells) in river.chunks(place.width).enumerate() {
            for (col, &v) in cells.iter().enumerate() {
                if v.is_finite() && v > 0.0 && v / max >= above {
                    features.push(json!({
                        "type": "Feature",
                        "properties": { "share": v / max },
                        "geometry": { "type": "Polygon", "coordinates": [cell_ring(place, col, row, 1)] },
                    }));
                }
            }
        }
    }
    collection(place, features)
}

/// The canals as GeoJSON lines through their patches' centers, head gate first, with the water passing each vertex.
pub fn canals_geojson(
    canal: &[f64],
    order: &[f64],
    flow: Option<&[f64]>,
    names: &[String],
    place: &Place,
) -> Json {
    let [min_x, _, _, max_y] = place.envelope.unwrap_or([0.0, 0.0, 0.0, 0.0]);
    let s = place.patch_size_m;
    let mut by: BTreeMap<i64, Vec<(f64, usize)>> = BTreeMap::new();
    for (i, (&c, &o)) in canal.iter().zip(order).enumerate() {
        if c.is_finite() && c >= 1.0 && o.is_finite() && o >= 0.0 {
            by.entry(c.round() as i64).or_default().push((o, i));
        }
    }
    let mut features = Vec::new();
    for (id, mut cells) in by {
        if cells.len() < 2 {
            continue;
        }
        cells.sort_by(|a, b| a.0.total_cmp(&b.0));
        let coords: Vec<[f64; 2]> = cells
            .iter()
            .map(|&(_, i)| {
                let (col, row) = (i % place.width, i / place.width);
                [
                    min_x + (col as f64 + 0.5) * s,
                    max_y - (row as f64 + 0.5) * s,
                ]
            })
            .collect();
        let water: Vec<f64> = cells
            .iter()
            .map(|&(_, i)| flow.map_or(f64::NAN, |f| f[i]))
            .map(|v| if v.is_finite() { v } else { 0.0 })
            .collect();
        features.push(json!({
            "type": "Feature",
            "properties": {
                "canal": id,
                "name": names.get((id - 1) as usize),
                "flow_m3_per_s": water,
            },
            "geometry": { "type": "LineString", "coordinates": coords },
        }));
    }
    collection(place, features)
}

fn write(
    out: &Path,
    name: &str,
    text: &str,
    files: &mut Vec<Json>,
    what: &str,
) -> Result<(), String> {
    let path = out.join(name);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    files.push(json!({ "file": name, "what": what }));
    Ok(())
}

/// `logos landscape fingerprint MODEL [--steps N] [--set name=value]... [--out FILE]`: the run of `--recording` with nothing written
/// but this text (hashes of the grids, the derived counts, the model's hash and the settings), for a model whose recording cannot ship
/// because it reads restricted data. Printed, or written to FILE.
fn fingerprint_command(rest: &[&str]) -> Result<(), String> {
    let (mut model, mut steps, mut out) = (None, 1u32, None);
    let mut sets: Vec<(String, SetValue)> = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i] {
            "--steps" => {
                i += 1;
                steps = rest
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .ok_or("--steps needs a number")?;
            }
            "--set" => {
                i += 1;
                let (name, value) = rest
                    .get(i)
                    .and_then(|s| s.split_once('='))
                    .ok_or("--set needs NAME=VALUE")?;
                let value = SetValue::parse(value).ok_or_else(|| {
                    format!("--set {name}: {value} is not a number or true or false")
                })?;
                sets.push((name.to_owned(), value));
            }
            "--out" => {
                i += 1;
                out = Some(rest.get(i).ok_or("--out needs a file")?.to_string());
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown option {other}\n\n{USAGE}"));
            }
            other if model.is_none() => model = Some(other),
            _ => return Err(format!("usage:\n{USAGE}")),
        }
        i += 1;
    }
    let model = model.ok_or_else(|| format!("usage:\n{USAGE}"))?;
    let text = fingerprint_recording(model, steps, &sets)?;
    match out {
        Some(f) => std::fs::write(&f, text).map_err(|e| format!("{f}: {e}")),
        None => {
            print!("{text}");
            Ok(())
        }
    }
}

pub fn run(args: &[&str]) -> Result<(), String> {
    if let ["fingerprint", rest @ ..] = args {
        return fingerprint_command(rest);
    }
    let ["export", rest @ ..] = args else {
        return Err(format!("usage:\n{USAGE}"));
    };
    let (mut positional, mut steps, mut run, mut force) = (Vec::new(), 1u32, true, false);
    let mut recording = false;
    let mut frames = false;
    let mut seed: Option<i64> = None;
    let mut sets: Vec<(String, SetValue)> = Vec::new();
    let mut extra: Vec<String> = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i] {
            "--steps" => {
                i += 1;
                steps = rest
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .ok_or("--steps needs a number")?;
            }
            "--vars" => {
                i += 1;
                extra = rest
                    .get(i)
                    .ok_or("--vars needs a list")?
                    .split(',')
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "--set" => {
                i += 1;
                let (name, value) = rest
                    .get(i)
                    .and_then(|s| s.split_once('='))
                    .ok_or("--set needs NAME=VALUE")?;
                let ok = !name.is_empty()
                    && name
                        .chars()
                        .all(|c| c.is_alphanumeric() || "-_?!*<>=".contains(c));
                let value = SetValue::parse(value).ok_or_else(|| {
                    format!("--set {name}: {value} is not a number or true or false")
                })?;
                if !ok {
                    return Err(format!(
                        "--set {name}: not a variable name and a number or true or false"
                    ));
                }
                sets.push((name.to_owned(), value));
            }
            "--seed" => {
                i += 1;
                seed = Some(
                    rest.get(i)
                        .and_then(|s| s.parse().ok())
                        .ok_or("--seed needs a whole number")?,
                );
            }
            "--no-run" => run = false,
            "--force" => force = true,
            "--recording" => recording = true,
            "--frames" => frames = true,
            other if other.starts_with("--") => {
                return Err(format!("unknown option {other}\n\n{USAGE}"));
            }
            other => positional.push(other),
        }
        i += 1;
    }
    let [model_arg, out_arg] = positional.as_slice() else {
        return Err(format!("usage:\n{USAGE}"));
    };
    if frames && !recording {
        return Err("--frames goes with --recording".into());
    }
    if recording {
        let message = record_frames(model_arg, Path::new(out_arg), steps, &sets, force, frames)?;
        println!("{message}");
        return Ok(());
    }
    let (folder, model) = model_path(model_arg)?;
    let descriptor = Descriptor::read(&folder).map_err(|e| e.to_string())?;
    let place = descriptor.place.clone();
    let out = PathBuf::from(out_arg);
    if out.exists()
        && std::fs::read_dir(&out)
            .map(|mut d| d.next().is_some())
            .unwrap_or(false)
        && !force
    {
        return Err(format!(
            "{} is not empty: use --force to write into it",
            out.display()
        ));
    }
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut files: Vec<Json> = Vec::new();

    // The model's own layer files, as they are, with the coordinate system beside each.
    let mut prj: Option<String> = None;
    for layer in &descriptor.layers {
        let src = folder.join(&layer.file);
        let name = format!(
            "layers/{}",
            src.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        );
        if let Ok(text) = std::fs::read(&src) {
            let dest = out.join(&name);
            std::fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::write(&dest, text).map_err(|e| format!("{}: {e}", dest.display()))?;
            files.push(json!({ "file": name, "what": format!("layer {} ({}), as the model holds it", layer.name, layer.kind.clone().unwrap_or_default()) }));
        }
        let sib = src.with_extension("prj");
        if let Ok(text) = std::fs::read_to_string(&sib) {
            let pname = format!("layers/{}", sib.file_name().unwrap().to_string_lossy());
            write(&out, &pname, &text, &mut files, "its coordinate system")?;
            prj.get_or_insert(text);
        }
    }

    if run {
        let code = code_of(&model)?;
        let hints = parse_hints(&code);
        let mut vars: Vec<String> = Vec::new();
        let want = [
            &hints.height,
            &hints.color,
            &hints.river,
            &hints.canal,
            &hints.order,
            &hints.flow,
        ];
        for v in want
            .into_iter()
            .flatten()
            .cloned()
            .chain(extra.iter().cloned())
        {
            if !vars.iter().any(|x| x.eq_ignore_ascii_case(&v)) {
                vars.push(v);
            }
        }
        if vars.is_empty() {
            return Err("the model names no variables for its view (no `; @logos:view3d` lines) and --vars gave none".into());
        }
        let named = named_vars(&vars, &hints);
        let read = run_and_read(
            &model,
            steps,
            &sets,
            &named,
            &[],
            hints.names.as_deref(),
            seed,
        )?;
        let (grids, names) = (read.grids, read.names);
        let get = |v: &Option<String>| {
            v.as_ref().and_then(|n| {
                grids
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(n))
                    .map(|(_, g)| g.as_slice())
            })
        };
        for (name, g) in &grids {
            let asc = ascii_grid(g, &place)?;
            write(
                &out,
                &format!("grids/{name}.asc"),
                &asc,
                &mut files,
                &format!(
                    "patch variable {name} after setup and {steps} step(s), one value for each patch"
                ),
            )?;
            if let Some(p) = &prj {
                write(
                    &out,
                    &format!("grids/{name}.prj"),
                    p,
                    &mut files,
                    "its coordinate system",
                )?;
            }
        }
        if let (Some(color), Some(g)) = (&hints.color, get(&hints.color)) {
            let labels: BTreeMap<i64, String> = hints
                .classes
                .iter()
                .filter(|(v, _, _)| v.eq_ignore_ascii_case(color))
                .map(|(_, val, l)| (val.round() as i64, l.clone()))
                .collect();
            let j = classes_geojson(g, &labels, &place);
            write(
                &out,
                "land-cover.geojson",
                &serde_json::to_string_pretty(&j).unwrap_or_default(),
                &mut files,
                &format!("the classes of {color} as polygons, labeled as the model names them"),
            )?;
        }
        if let Some(g) = get(&hints.river) {
            let j = river_geojson(g, hints.above, &place);
            write(
                &out,
                "river.geojson",
                &serde_json::to_string_pretty(&j).unwrap_or_default(),
                &mut files,
                "the patches the model counts as river, with their share of the strongest flow",
            )?;
        }
        if let (Some(c), Some(o)) = (get(&hints.canal), get(&hints.order)) {
            let j = canals_geojson(c, o, get(&hints.flow), &names, &place);
            write(
                &out,
                "canals-flow.geojson",
                &serde_json::to_string_pretty(&j).unwrap_or_default(),
                &mut files,
                "each canal through its patches from the head gate, with the water passing each vertex",
            )?;
        }
        if let Some(p) = &prj {
            for f in ["land-cover", "river", "canals-flow"] {
                if out.join(format!("{f}.geojson")).exists() {
                    write(
                        &out,
                        &format!("{f}.prj"),
                        p,
                        &mut files,
                        "its coordinate system",
                    )?;
                }
            }
        }
    }

    let layers: Vec<Json> = descriptor
        .layers
        .iter()
        .map(|l| json!({ "name": l.name, "kind": l.kind, "basis": l.basis, "confidence": l.confidence, "file": l.file, "era": l.era }))
        .collect();
    let world = json!({
        "name": descriptor.name,
        "era": descriptor.era,
        "era_label": descriptor.era_label,
        "crs": place.crs,
        "patch_size_m": place.patch_size_m,
        "size_patches": [place.width, place.height],
        "envelope": place.envelope,
        "layers": layers,
        "files": files,
        "note": "Elevation layers marked basis stand-in are today's surface, not the ground of the world's era: check the layer's own dictionary.",
    });
    std::fs::write(
        out.join("world.json"),
        serde_json::to_string_pretty(&world).unwrap_or_default(),
    )
    .map_err(|e| e.to_string())?;
    println!("wrote {} files to {}", files.len() + 1, out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> Place {
        Place {
            width: 4,
            height: 3,
            patch_size_m: 10.0,
            min_pxcor: 0,
            min_pycor: 0,
            envelope: Some([1000.0, 1040.0, 2000.0, 2030.0]),
            crs: Some("WGS 84 / UTM zone 12N".into()),
        }
    }

    #[test]
    fn hints_are_read_the_way_the_view_reads_them() {
        let code = "; @logos:view3d height=elevation color=land-cover\n; @logos:view3d look=natural\n; @logos:view3d-class land-cover 3 \"Field, watered\" #5f9a46\n; @logos:view3d-class land-cover 5 \"Canal\" water\n; @logos:view3d-water river=accum above=0.2 canal=canal order=canal-order flow=canal-flow names=canal-names\nto go end";
        let h = parse_hints(code);
        assert_eq!(
            (h.height.as_deref(), h.color.as_deref()),
            (Some("elevation"), Some("land-cover"))
        );
        assert_eq!(h.river.as_deref(), Some("accum"));
        assert_eq!(h.above, 0.2);
        assert_eq!(
            (
                h.canal.as_deref(),
                h.order.as_deref(),
                h.flow.as_deref(),
                h.names.as_deref()
            ),
            (
                Some("canal"),
                Some("canal-order"),
                Some("canal-flow"),
                Some("canal-names")
            )
        );
        assert_eq!(
            h.classes,
            vec![
                ("land-cover".into(), 3.0, "Field, watered".into()),
                ("land-cover".into(), 5.0, "Canal".into())
            ]
        );
        assert_eq!(parse_hints("to go end"), Hints::default());
    }

    #[test]
    fn an_observed_list_is_numbers_and_a_failure_says_why() {
        assert_eq!(
            numbers_of(&json!({ "ok": [1, 2.5, "x"] })).unwrap()[..2],
            [1.0, 2.5]
        );
        assert!(numbers_of(&json!({ "ok": [1, "x"] })).unwrap()[1].is_nan());
        assert_eq!(
            numbers_of(&json!({ "error": "no such variable" })).unwrap_err(),
            "no such variable"
        );
        assert!(
            numbers_of(&json!({ "weird": 1 }))
                .unwrap_err()
                .contains("weird")
        );
    }

    #[test]
    fn an_ascii_grid_has_the_worlds_rectangle_and_one_row_for_each_row_of_patches() {
        let v: Vec<f64> = (0..12).map(|i| i as f64).collect();
        let g = ascii_grid(&v, &place()).unwrap();
        let lines: Vec<&str> = g.lines().collect();
        assert_eq!(
            &lines[..6],
            [
                "ncols 4",
                "nrows 3",
                "xllcorner 1000",
                "yllcorner 2000",
                "cellsize 10",
                "NODATA_value -9999"
            ]
        );
        assert_eq!(lines[6], "0 1 2 3", "the first row is the top row");
        assert_eq!(lines[8], "8 9 10 11");
        let mut w = v.clone();
        w[5] = f64::NAN;
        assert!(ascii_grid(&w, &place()).unwrap().contains("4 -9999 6 7"));
        assert!(ascii_grid(&v[..5], &place()).is_err());
    }

    #[test]
    fn classes_become_polygons_with_runs_merged_and_labels_kept() {
        // 4 by 3 patches: class 3 is a run of two patches in the top row and one in the bottom row.
        let v = [3.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 3.0, 0.0];
        let polys = class_polygons(&v, 3.0, &place());
        assert_eq!(polys.len(), 2);
        // The run of two in the top row spans x 1000 to 1020 and y 2020 to 2030.
        assert_eq!(
            polys[0],
            vec![
                [1000.0, 2020.0],
                [1020.0, 2020.0],
                [1020.0, 2030.0],
                [1000.0, 2030.0],
                [1000.0, 2020.0]
            ]
        );
        let labels: BTreeMap<i64, String> = [(3, "Field, watered".to_owned())].into();
        let j = classes_geojson(&v, &labels, &place());
        let fs = j["features"].as_array().unwrap();
        assert_eq!(fs.len(), 2, "class 0 and class 3");
        let f3 = fs.iter().find(|f| f["properties"]["class"] == 3).unwrap();
        assert_eq!(f3["properties"]["label"], "Field, watered");
        assert_eq!(f3["geometry"]["coordinates"].as_array().unwrap().len(), 2);
        assert_eq!(
            j["crs"]["properties"]["name"],
            "urn:ogc:def:crs:EPSG::32612"
        );
    }

    #[test]
    fn the_river_is_the_strong_patches_with_their_share() {
        let mut v = vec![0.0; 12];
        v[0] = 1000.0;
        v[1] = 300.0;
        v[2] = 100.0;
        let j = river_geojson(&v, 0.2, &place());
        let fs = j["features"].as_array().unwrap();
        assert_eq!(fs.len(), 2, "the weak patch is not river");
        assert_eq!(fs[0]["properties"]["share"], 1.0);
        assert_eq!(
            river_geojson(&v, 0.0, &place())["features"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert!(
            river_geojson(&[0.0; 12], 0.2, &place())["features"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn canals_run_head_gate_first_through_patch_centers_with_their_water_and_names() {
        let canal = [1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0];
        // Canal 1 is listed against its patches' order: place 0 is the right-hand patch.
        let order = [
            2.0, 1.0, 0.0, -1.0, -1.0, -1.0, -1.0, -1.0, -1.0, 0.0, -1.0, -1.0,
        ];
        let flow = [1.0, 2.0, 3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 5.0, 0.0, 0.0];
        let names = vec!["Canal One".to_owned(), "Canal Two".to_owned()];
        let j = canals_geojson(&canal, &order, Some(&flow), &names, &place());
        let fs = j["features"].as_array().unwrap();
        assert_eq!(fs.len(), 1, "canal 2 has one patch: no line");
        let c = &fs[0];
        assert_eq!(c["properties"]["name"], "Canal One");
        assert_eq!(c["properties"]["flow_m3_per_s"], json!([3.0, 2.0, 1.0]));
        assert_eq!(
            c["geometry"]["coordinates"],
            json!([[1025.0, 2025.0], [1015.0, 2025.0], [1005.0, 2025.0]])
        );
        let dry = canals_geojson(&canal, &order, None, &[], &place());
        assert_eq!(
            dry["features"][0]["properties"]["flow_m3_per_s"],
            json!([0.0, 0.0, 0.0])
        );
    }

    #[test]
    fn the_coordinate_system_is_named_for_utm_north_and_south_and_left_out_otherwise() {
        let mut p = place();
        assert_eq!(
            crs_member(&p).unwrap()["properties"]["name"],
            "urn:ogc:def:crs:EPSG::32612"
        );
        p.crs = Some("WGS 84 / UTM zone 33S".into());
        assert_eq!(
            crs_member(&p).unwrap()["properties"]["name"],
            "urn:ogc:def:crs:EPSG::32733"
        );
        p.crs = Some("Lambert Conformal Conic".into());
        assert!(crs_member(&p).is_none());
    }

    #[test]
    fn a_model_path_is_a_file_or_a_folder_with_one_model() {
        let d = std::env::temp_dir().join(format!("logos-landscape-cli-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert!(
            model_path(d.to_str().unwrap())
                .unwrap_err()
                .contains("no .nlogox")
        );
        std::fs::write(d.join("a.nlogox"), "x").unwrap();
        assert_eq!(
            model_path(d.to_str().unwrap()).unwrap().1,
            d.join("a.nlogox")
        );
        std::fs::write(d.join("b.nlogox"), "x").unwrap();
        assert!(
            model_path(d.to_str().unwrap())
                .unwrap_err()
                .contains("more than one")
        );
        assert_eq!(
            model_path(d.join("b.nlogox").to_str().unwrap()).unwrap().0,
            d
        );
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn the_command_refuses_what_it_cannot_do_before_writing_anything() {
        assert!(run(&[]).is_err());
        assert!(run(&["export"]).unwrap_err().contains("usage"));
        assert!(
            run(&["export", "a", "b", "--nope"])
                .unwrap_err()
                .contains("unknown option")
        );
        assert!(
            run(&["export", "a", "b", "--steps"])
                .unwrap_err()
                .contains("--steps needs a number")
        );
        assert!(
            run(&["export", "a", "b", "--set"])
                .unwrap_err()
                .contains("NAME=VALUE")
        );
        assert!(
            run(&["export", "a", "b", "--set", "river-flow=lots"])
                .unwrap_err()
                .contains("not a number")
        );
        assert!(
            run(&["export", "a", "b", "--set", "x y=3"])
                .unwrap_err()
                .contains("not a variable name")
        );
    }

    #[test]
    fn a_model_can_name_a_reporter_for_its_river_and_only_a_reader_counts() {
        let code = "; @logos:view3d height=elevation color=land-cover\n; @logos:view3d-water river=accum above=0.2 canal=canal order=canal-order flow=canal-flow\n; @logos:view3d-river \"ifelse-value (member? self river) [1] [0]\"\nto go end";
        let h = parse_hints(code);
        assert_eq!(
            h.river_where.as_deref(),
            Some("ifelse-value (member? self river) [1] [0]")
        );
        assert_eq!(h.river.as_deref(), Some("river-band"));
        assert_eq!(h.above, 0.0);
        let bad = parse_hints(
            "; @logos:view3d-river \"ask patches [ set pcolor red ]\"\n; @logos:view3d-water river=accum above=0.2",
        );
        assert_eq!(bad.river_where, None);
        assert_eq!(bad.river.as_deref(), Some("accum"));
        assert!(is_reader("count patches with [land-cover = 3]"));
        assert!(!is_reader("count patches; die"));
        assert!(!is_reader("run \"setup\""));
        assert!(!is_reader(""));
    }

    #[test]
    fn a_model_can_name_a_recording_and_counts() {
        let code = "; @logos:view3d-count \"fields watered\" \"count patches with [land-cover = 3]\" \"count patches with [land-cover >= 1]\"\n; @logos:view3d-count \"bad\" \"ask patches [ die ]\" \"count patches\"\n; @logos:view3d-reference \"A usual year\" reference/usual-year river-flow seepage field-need";
        let h = parse_hints(code);
        assert_eq!(h.counts.len(), 1, "the count that only reads");
        assert_eq!(h.counts[0].0, "fields watered");
        assert_eq!(
            h.reference,
            Some(Reference {
                label: "A usual year".into(),
                folder: "reference/usual-year".into(),
                scenario: "river-flow".into(),
                others: vec!["seepage".into(), "field-need".into()],
            })
        );
        assert_eq!(parse_hints("to go end").reference, None);
    }

    #[test]
    fn a_recording_says_what_it_was_made_from_and_is_the_same_text_every_time() {
        let a = recording_json(
            "A usual year",
            "m.nlogox",
            "abc123",
            1,
            None,
            &[("river-flow".into(), SetValue::Number(8.0))],
            &[
                ("river-flow".into(), SetValue::Number(8.0)),
                ("seepage".into(), SetValue::Number(2.0)),
            ],
            &[("fields watered".into(), 12.0, 40.0)],
            &["land-cover".into(), "canal".into()],
        );
        let b = recording_json(
            "A usual year",
            "m.nlogox",
            "abc123",
            1,
            None,
            &[("river-flow".into(), SetValue::Number(8.0))],
            &[
                ("river-flow".into(), SetValue::Number(8.0)),
                ("seepage".into(), SetValue::Number(2.0)),
            ],
            &[("fields watered".into(), 12.0, 40.0)],
            &["land-cover".into(), "canal".into()],
        );
        assert_eq!(a, b);
        let j: Json = serde_json::from_str(&a).unwrap();
        assert_eq!(j["model_sha256"], "abc123");
        assert_eq!(j["settings"]["seepage"], 2.0);
        assert_eq!(j["set"]["river-flow"], 8.0);
        assert_eq!(j["counts"][0]["whole"], 40.0);
        assert_eq!(j["grids"][1], "grids/canal.asc");
        assert!(a.ends_with("}\n"));
        assert!(
            j.get("seed").is_none(),
            "a recording with no seed does not mention one"
        );
    }

    #[test]
    fn a_switch_and_a_seed_are_recorded_exactly() {
        let text = recording_json(
            "With soil conservation",
            "m.nlogox",
            "abc123",
            120,
            Some(1935),
            &[("soil-conservation?".into(), SetValue::Flag(true))],
            &[
                ("soil-conservation?".into(), SetValue::Flag(true)),
                ("shelterbelts?".into(), SetValue::Flag(false)),
            ],
            &[],
            &["topsoil".into()],
        );
        let j: Json = serde_json::from_str(&text).unwrap();
        assert_eq!(j["set"]["soil-conservation?"], true);
        assert_eq!(j["settings"]["shelterbelts?"], false);
        assert_eq!(j["seed"], 1935);
        assert_eq!(j["steps"], 120);
        assert_eq!(SetValue::parse("true"), Some(SetValue::Flag(true)));
        assert_eq!(SetValue::parse("2.5"), Some(SetValue::Number(2.5)));
        assert_eq!(SetValue::parse("yes"), None);
        assert_eq!(SetValue::parse("NaN"), None);
        assert_eq!(SetValue::Flag(false).command_text(), "false");
        assert_eq!(SetValue::Number(8.0).command_text(), "8");
    }

    #[test]
    fn the_words_of_a_reference_line_are_settings_values_steps_and_a_seed() {
        use logos_landscape_record::{RefWord, ref_word};
        assert_eq!(
            ref_word("river-flow"),
            Some(RefWord::Setting {
                name: "river-flow".into(),
                fixed: None
            })
        );
        assert_eq!(
            ref_word("soil-conservation?=true"),
            Some(RefWord::Setting {
                name: "soil-conservation?".into(),
                fixed: Some(SetValue::Flag(true))
            })
        );
        assert_eq!(
            ref_word("drought-severity=40"),
            Some(RefWord::Setting {
                name: "drought-severity".into(),
                fixed: Some(SetValue::Number(40.0))
            })
        );
        assert_eq!(ref_word("steps:120"), Some(RefWord::Steps(120)));
        assert_eq!(ref_word("seed:-7"), Some(RefWord::Seed(-7)));
        assert_eq!(ref_word("steps:0"), None);
        assert_eq!(ref_word("two words"), None);
    }
}
