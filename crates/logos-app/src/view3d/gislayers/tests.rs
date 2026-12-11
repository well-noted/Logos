use super::*;

#[test]
fn feature_labels_reads_only_a_csv_inside_the_model_folder() {
    let d = dir();
    std::fs::create_dir_all(d.join("data")).unwrap();
    std::fs::write(
        d.join("data").join("feature-labels.csv"),
        "name,x,y\nA,1,2\n",
    )
    .unwrap();
    assert_eq!(
        feature_labels(&d, "data/feature-labels.csv").unwrap(),
        "name,x,y\nA,1,2\n"
    );
    for bad in ["../x.csv", "/etc/x.csv", "data/feature-labels.txt", ""] {
        assert!(feature_labels(&d, bad).is_err(), "{bad}");
    }
    assert!(
        feature_labels(&d, "data/missing.csv")
            .unwrap_err()
            .contains("no such file")
    );
    std::fs::write(
        d.join("big.csv"),
        vec![b'a'; (LABELS_MAX_BYTES + 1) as usize],
    )
    .unwrap();
    assert!(feature_labels(&d, "big.csv").is_err());
    let _ = std::fs::remove_dir_all(&d);
}

fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "logos-gislayers-{}-{}",
        std::process::id(),
        rand_tag()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn rand_tag() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
}

const CODE: &str = r#"
extensions [ gis ]
globals [ countries rivers ]
to setup
  gis:load-coordinate-system "data/WGS_84_Geographic.prj"
  set countries gis:load-dataset "data/countries.shp"
  set rivers gis:load-dataset "data/rivers.geojson"
  let f user-file
  let d gis:load-dataset f
  let g gis:load-dataset (word "data/" "x.asc")
  let h gis:load-dataset "data/elevation.asc"
end
"#;

#[test]
fn finds_the_datasets_a_model_names_and_counts_the_ones_it_builds() {
    let d = dir();
    std::fs::create_dir_all(d.join("data")).unwrap();
    std::fs::write(d.join("data/rivers.geojson"), "{}").unwrap();
    let g = find_files(&d, "m.nlogox", CODE);
    let names: Vec<&str> = g.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "data/countries.shp",
            "data/elevation.asc",
            "data/rivers.geojson"
        ]
    );
    let by = |n: &str| g.files.iter().find(|f| f.name == n).unwrap();
    assert!(by("data/rivers.geojson").exists);
    assert!(!by("data/countries.shp").exists);
    assert_eq!(by("data/elevation.asc").kind, "raster");
    assert_eq!(by("data/rivers.geojson").kind, "vector");
    assert!(by("data/countries.shp").path.ends_with("countries.shp"));
    assert!(Path::new(&by("data/countries.shp").path).is_absolute());
    assert_eq!(g.dynamic, 2, "{g:?}");
    assert!(
        g.coordinate_system
            .as_deref()
            .unwrap()
            .ends_with("WGS_84_Geographic.prj")
    );
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn a_model_without_gis_has_nothing() {
    let d = dir();
    let g = find_files(&d, "m.nlogox", "to go tick end");
    assert_eq!(g, GisFiles::default());
    std::fs::remove_dir_all(&d).ok();
}

const GEOJSON: &str = r#"{"type":"FeatureCollection","features":[
      {"type":"Feature","properties":{"name":"A","n":3},"geometry":{"type":"Polygon","coordinates":[[[0,0],[4,0],[4,4],[0,4],[0,0]],[[1,1],[2,1],[2,2],[1,2],[1,1]]]}},
      {"type":"Feature","properties":{"name":"B","n":5},"geometry":{"type":"Polygon","coordinates":[[[5,5],[6,5],[6,6],[5,5]]]}}]}"#;

#[test]
fn a_geojson_polygon_layer_keeps_its_holes_and_properties() {
    let d = dir();
    let f = d.join("p.geojson");
    std::fs::write(&f, GEOJSON).unwrap();
    let out = load_vectors(
        &[f.to_string_lossy().into_owned()],
        None,
        Space::World,
        true,
    )
    .unwrap();
    assert_eq!(out.len(), 1);
    let l = &out[0];
    assert_eq!((l.kind, l.features, l.left_out), ("polygon", 2, 0));
    assert_eq!(l.name, "p.geojson");
    let f0 = &l.geojson["features"][0];
    // logos-geo reads every polygon as a multipolygon: [polygon][ring][position].
    assert_eq!(f0["geometry"]["type"], "MultiPolygon");
    assert_eq!(
        f0["geometry"]["coordinates"][0].as_array().unwrap().len(),
        2,
        "exterior and one hole"
    );
    assert_eq!(f0["properties"]["name"], "A");
    assert_eq!(f0["properties"]["n"], 3.0);
    assert!(
        l.note.is_none(),
        "GeoJSON is longitude and latitude by definition: nothing is assumed"
    );
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn projected_layers_become_longitude_and_latitude_and_a_missing_prj_is_assumed() {
    use logos_geo::geo::{Geometry, Point};
    use logos_geo::{Feature, ShapeType};
    let d = dir();
    let utm = Crs::from_proj_string("+proj=utm +zone=33 +datum=WGS84 +units=m +no_defs").unwrap();
    // A dataset with no coordinate system, as a shapefile with no .prj is read.
    let bare = || {
        VectorDataset::new(
            ShapeType::Point,
            vec![],
            vec![Feature::new(
                Geometry::Point(Point::new(500000.0, 5000000.0)),
                vec![],
            )],
            None,
        )
    };
    let p = d.join("u.shp");
    let ll = layer_of(&p, "u.shp", bare(), Some(&utm), Space::LonLat, false).unwrap();
    let c = &ll.geojson["features"][0]["geometry"]["coordinates"];
    assert!((c[0].as_f64().unwrap() - 15.0).abs() < 1e-6, "{c}");
    assert!((c[1].as_f64().unwrap() - 45.19).abs() < 0.05, "{c}");
    assert!(ll.note.as_deref().unwrap().contains("assumed"));
    assert_eq!(ll.kind, "point");
    // In the world's own coordinates nothing moves.
    let w = layer_of(&p, "u.shp", bare(), Some(&utm), Space::World, false).unwrap();
    assert_eq!(
        w.geojson["features"][0]["geometry"]["coordinates"],
        json!([500000.0, 5000000.0])
    );
    // On a map without a coordinate system for the world, it is usable only if it is degrees.
    let e = layer_of(&p, "u.shp", bare(), None, Space::LonLat, false).unwrap_err();
    assert!(e.contains(".prj"), "{e}");
    let deg = layer_of(&p, "u.shp", bare(), None, Space::LonLat, true).unwrap();
    assert!(deg.note.as_deref().unwrap().contains("assumed"));
    // A dataset with its own coordinate system is moved from it, whatever the world is.
    let mut own = bare();
    own.crs = Some(utm.clone());
    let moved = layer_of(&p, "u.shp", own, None, Space::LonLat, false).unwrap();
    assert!(moved.note.is_none());
    assert!(
        (moved.geojson["features"][0]["geometry"]["coordinates"][0]
            .as_f64()
            .unwrap()
            - 15.0)
            .abs()
            < 1e-6
    );
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn rasters_are_left_out_a_bad_file_is_named_and_a_big_file_is_cut() {
    let d = dir();
    let asc = d.join("g.asc");
    std::fs::write(
        &asc,
        "ncols 1\nnrows 1\nxllcorner 0\nyllcorner 0\ncellsize 1\nNODATA_value -9999\n5\n",
    )
    .unwrap();
    assert!(
        load_vectors(
            &[asc.to_string_lossy().into_owned()],
            None,
            Space::World,
            true
        )
        .unwrap()
        .is_empty()
    );
    let bad = d.join("bad.geojson");
    std::fs::write(&bad, "not json").unwrap();
    let e = load_vectors(
        &[bad.to_string_lossy().into_owned()],
        None,
        Space::World,
        true,
    )
    .unwrap_err();
    assert!(e.contains("bad.geojson"), "{e}");
    let big = d.join("big.geojson");
    let feats: Vec<String> = (0..MAX_FEATURES + 5)
        .map(|i| format!(r#"{{"type":"Feature","properties":{{}},"geometry":{{"type":"Point","coordinates":[{i},0]}}}}"#))
        .collect();
    std::fs::write(
        &big,
        format!(
            r#"{{"type":"FeatureCollection","features":[{}]}}"#,
            feats.join(",")
        ),
    )
    .unwrap();
    let l = &load_vectors(
        &[big.to_string_lossy().into_owned()],
        None,
        Space::World,
        true,
    )
    .unwrap()[0];
    assert_eq!((l.features, l.left_out), (MAX_FEATURES, 5));
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn geometries_become_geojson() {
    use logos_geo::geo::{Geometry, LineString, MultiLineString, MultiPoint, Point, coord};
    let line = Geometry::LineString(LineString::new(vec![
        coord! { x: 0.0, y: 0.0 },
        coord! { x: 1.0, y: 2.0 },
    ]));
    assert_eq!(
        geometry_json(&line),
        json!({ "type": "LineString", "coordinates": [[0.0, 0.0], [1.0, 2.0]] })
    );
    let m = Geometry::MultiPoint(MultiPoint(vec![Point::new(1.0, 2.0), Point::new(3.0, 4.0)]));
    assert_eq!(
        geometry_json(&m)["coordinates"].as_array().unwrap().len(),
        2
    );
    let ml = Geometry::MultiLineString(MultiLineString(vec![LineString::new(vec![
        coord! { x: 0.0, y: 0.0 },
        coord! { x: 1.0, y: 1.0 },
    ])]));
    assert_eq!(geometry_json(&ml)["type"], "MultiLineString");
}

#[test]
fn a_folder_without_a_world_has_no_info_and_a_world_reports_its_layers() {
    let d = dir();
    assert_eq!(world_info(&d), None);
    std::fs::write(
        d.join("logos.toml"),
        r#"[landscape.place]
crs = "WGS 84 / UTM zone 12N"
zone = 12
south = false
patch_size_m = 90.0
width = 2
height = 2
envelope = [0.0, 180.0, 0.0, 180.0]
[landscape.world]
name = "Test world"
era = 1100
era_label = "AD 1100"
[landscape.layers.relief]
kind = "relief"
file = "e.asc"
basis = "stand-in"
[landscape.layers.canals]
kind = "hydrology"
file = "c.geojson"
basis = "reconstructed"
confidence = 0.25
"#,
    )
    .unwrap();
    let w = world_info(&d).expect("a world");
    assert_eq!(w.name.as_deref(), Some("Test world"));
    assert_eq!(w.era_label.as_deref(), Some("AD 1100"));
    let by = |n: &str| w.layers.iter().find(|l| l.name == n).unwrap();
    assert_eq!(
        (by("relief").kind.as_str(), by("relief").basis.as_deref()),
        ("relief", Some("stand-in"))
    );
    assert_eq!(by("canals").confidence, Some(0.25));
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn a_recording_is_read_from_inside_the_models_folder_and_only_from_there() {
    let d = dir();
    let rec = d.join("reference/usual-year");
    std::fs::create_dir_all(rec.join("grids")).unwrap();
    std::fs::write(
        rec.join("recording.json"),
        r#"{"format":1,"label":"A usual year","settings":{"river-flow":8.0},"grids":["grids/land-cover.asc"]}"#,
    )
    .unwrap();
    std::fs::write(
        rec.join("grids/land-cover.asc"),
        "ncols 2\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 10\nNODATA_value -9999\n3 -9999\n1 0\n",
    )
    .unwrap();
    let r = reference_recording(&d, "reference/usual-year").expect("a recording");
    assert_eq!(r.recording["label"], "A usual year");
    assert_eq!(
        r.grids["land-cover"],
        vec![3.0, 0.0, 1.0, 0.0],
        "no-data becomes 0"
    );
    assert!(reference_recording(&d, "../outside").is_err());
    assert!(reference_recording(&d, "/etc").is_err());
    assert!(reference_recording(&d, "").is_err());
    std::fs::write(rec.join("recording.json"), r#"{"format":2,"grids":[]}"#).unwrap();
    assert!(
        reference_recording(&d, "reference/usual-year").is_err(),
        "an unknown format is refused"
    );
    std::fs::write(
        rec.join("recording.json"),
        r#"{"format":1,"grids":["../x.asc"]}"#,
    )
    .unwrap();
    assert!(
        reference_recording(&d, "reference/usual-year").is_err(),
        "a grid outside the recording is refused"
    );
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn a_recording_is_stale_when_the_model_changed_and_not_when_only_the_legend_did() {
    let d = dir();
    let model = d.join("m.nlogox");
    let text =
        "extensions [ landscape ]\n; @logos:view3d look=natural\nto setup\n  clear-all\nend\n";
    std::fs::write(&model, text).unwrap();
    let st = |unsaved| reference_status(&model, "reference/usual-year", unsaved).unwrap();
    assert!(!st(false).found, "no recording yet");
    let rec = d.join("reference/usual-year");
    std::fs::create_dir_all(&rec).unwrap();
    let hash = logos_landscape_record::model_stamp(&model).unwrap();
    // A recording without a stamp version is an older stamp: neither stale nor current.
    std::fs::write(
        rec.join("recording.json"),
        format!(r#"{{"format":1,"label":"A usual year","model_sha256":"{hash}","grids":[]}}"#),
    )
    .unwrap();
    let s = st(false);
    assert!(s.found && !s.stale && s.older_stamp);
    std::fs::write(
        rec.join("recording.json"),
        format!(
            r#"{{"format":1,"label":"A usual year","model_sha256":"{hash}","stamp":2,"grids":[]}}"#
        ),
    )
    .unwrap();
    let s = st(false);
    assert!(s.found && !s.stale && !s.older_stamp && !s.unsaved);
    assert_eq!(s.label.as_deref(), Some("A usual year"));
    // A new label or sentence is no change to what the model computes.
    std::fs::write(
        &model,
        "extensions [ landscape ]\n; @logos:view3d-about \"Words.\"\nto setup\n  clear-all\nend\n",
    )
    .unwrap();
    assert!(!st(false).stale);
    // Code that changed is.
    std::fs::write(
        &model,
        "extensions [ landscape ]\nto setup\n  clear-all\n  reset-ticks\nend\n",
    )
    .unwrap();
    assert!(st(true).stale && st(true).unsaved);
    assert!(reference_status(&model, "../outside", false).is_err());
    assert!(
        make_reference(&d.join("missing.nlogox"), Some(8.0)).is_err(),
        "no such model"
    );
    std::fs::remove_dir_all(&d).ok();
}

/// Whether a showcase folder is in this tree; where it is not (a checkout without the showcases) the test says so and skips.
fn example_is_here(name: &str) -> bool {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name)
        .is_dir();
    if !here {
        eprintln!("skipped: examples/{name} is not in this tree");
    }
    here
}

/// The repository's showcase folders, copied (so a test can switch an era set without touching the tree).
fn showcase(name: &str) -> PathBuf {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name);
    let to = dir();
    fn copy(from: &Path, to: &Path) {
        for entry in std::fs::read_dir(from).unwrap().flatten() {
            let (f, t) = (entry.path(), to.join(entry.file_name()));
            if f.is_dir() {
                std::fs::create_dir_all(&t).unwrap();
                copy(&f, &t);
            } else if f.extension().is_some_and(|e| {
                matches!(
                    e.to_str(),
                    Some("toml" | "csv" | "asc" | "prj" | "geojson" | "md")
                )
            }) {
                std::fs::copy(&f, &t).unwrap();
            }
        }
    }
    copy(&from, &to);
    to
}

#[test]
fn the_dust_bowl_folder_reads_with_its_eras_variants_sources_and_spans() {
    if !example_is_here("dustbowl-real-place") {
        return;
    }
    let d = showcase("dustbowl-real-place");
    let w = world_info(&d).expect("the dust bowl world");
    assert_eq!(w.era, Some(1935.0));
    assert_eq!(w.era_set.as_deref(), Some("as-it-was"));
    assert!(
        w.era_sets.contains_key("land-1935-weather-2017"),
        "{:?}",
        w.era_sets.keys()
    );
    assert_eq!(
        w.era_sets["land-1935-weather-2017"]["weather"],
        Some(2017.0)
    );
    // The flag is computed from the current set (the stored `mixed_eras` is not read).
    let _ = w.eras_mixed;
    assert_eq!(w.groups["weather"], vec!["wind".to_string()]);
    let by = |n: &str| {
        w.layers
            .iter()
            .find(|l| l.name == n)
            .unwrap_or_else(|| panic!("{n}"))
    };
    let relief = by("relief");
    assert_eq!(relief.confidence, Some(0.95));
    assert_eq!(relief.group.as_deref(), Some("land"));
    assert!(relief.file_present && relief.used_by_model);
    // Its source and license come from the dictionary beside the file.
    assert!(
        relief.source.as_deref().is_some_and(|s| !s.is_empty()),
        "{:?}",
        relief.source
    );
    let wind = by("wind");
    assert_eq!(wind.variants.len(), 1);
    assert_eq!(wind.variants[0].era, Some(2017.0));
    assert!(wind.variants[0].present);
    assert_eq!(wind.era_now, Some(1935.0));
    // A series' span is read from its file: the Elkhart rain-days run 1900 to 1939.
    assert_eq!(by("rain-days").span, Some([1900.0, 1939.0]));
    assert_eq!(by("relief").span, None);
    assert!(
        w.place
            .as_ref()
            .is_some_and(|p| p.width == 48 && p.height == 48)
    );
    // Switching the era set changes two keys, and the others stay.
    let before = std::fs::read_to_string(d.join("logos.toml")).unwrap();
    let after = set_era_set(&d, "land-1935-weather-2017").unwrap();
    assert_eq!(after.era_set.as_deref(), Some("land-1935-weather-2017"));
    assert!(after.eras_mixed, "weather 2017 on land 1935");
    assert_eq!(
        after
            .layers
            .iter()
            .find(|l| l.name == "wind")
            .unwrap()
            .era_now,
        Some(2017.0)
    );
    let text = std::fs::read_to_string(d.join("logos.toml")).unwrap();
    assert!(
        text.contains("mixed_eras = true") && text.contains("era_set = \"land-1935-weather-2017\"")
    );
    assert_eq!(before.lines().count(), text.lines().count());
    assert!(set_era_set(&d, "no-such-set").is_err());
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn the_hohokam_and_sedav_folders_read_their_layers_and_places() {
    for (name, layers, utm) in [("hohokam-sedav", 8, 12), ("sedav-vaaki-world", 3, 12)] {
        if !example_is_here(name) {
            continue;
        }
        let d = showcase(name);
        let w = world_info(&d).unwrap_or_else(|| panic!("{name}"));
        assert!(w.layers.len() >= 3, "{name}: {}", w.layers.len());
        if name == "hohokam-sedav" {
            assert_eq!(w.layers.len(), layers);
        }
        assert!(
            w.layers.iter().all(|l| l.file_present),
            "{name}: files are in the folder"
        );
        let place = w.place.expect("a place");
        assert_eq!(place.utm_zone, Some(utm));
        assert_eq!(place.south, Some(false));
        assert!(place.envelope.is_some());
        assert!(w.era_set.is_some() && !w.era_sets.is_empty());
        std::fs::remove_dir_all(&d).ok();
    }
}
