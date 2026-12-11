use super::*;
use logos_geo::place::open::LayerData;

/// A world of 10 x 10 patches of 90 m in WGS 84 UTM zone 12N, with a saved model file.
fn world(name: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("logos-dataadd-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("data/relief")).unwrap();
    let model = dir.join("m.nlogox");
    std::fs::write(&model, "<model/>").unwrap();
    std::fs::write(dir.join("data/place.prj"), utm_wkt(12, false)).unwrap();
    let mut elevation = String::from(
        "ncols 10\nnrows 10\nxllcorner 400000\nyllcorner 3700000\ncellsize 90\nNODATA_value -9999\n",
    );
    for row in 0..10 {
        elevation.push_str(
            &(0..10)
                .map(|c| (300 + row * 10 + c).to_string())
                .collect::<Vec<_>>()
                .join(" "),
        );
        elevation.push('\n');
    }
    std::fs::write(dir.join("data/relief/elevation.asc"), elevation).unwrap();
    std::fs::write(
        dir.join("logos.toml"),
        r#"[landscape.place]
crs = "WGS 84 / UTM zone 12N"
zone = 12
south = false
patch_size_m = 90.0
width = 10
height = 10
min_pxcor = 0
min_pycor = 0
envelope = [400000.0, 400900.0, 3700000.0, 3700900.0]
prj = "data/place.prj"

[[landscape.place.sources]]
name = "Copernicus DEM GLO-30"

[landscape.world]
name = "Test world"
era = 1935

[landscape.groups]
land = ["relief"]

[landscape.era_sets.as-it-was]
land = 1935

[landscape.layers.relief]
kind = "relief"
group = "land"
file = "data/relief/elevation.asc"
basis = "stand-in"
"#,
    )
    .unwrap();
    (dir, model)
}

/// An .asc grid of `w` x `h` cells of `cell` units from (`x0`, `y0`), valued by `f(col, row)`,
/// with a `.prj` if given.
#[allow(clippy::too_many_arguments)]
fn asc(
    path: &Path,
    w: usize,
    h: usize,
    x0: f64,
    y0: f64,
    cell: f64,
    prj: Option<String>,
    f: impl Fn(usize, usize) -> f64,
) {
    let mut text = format!(
        "ncols {w}\nnrows {h}\nxllcorner {x0}\nyllcorner {y0}\ncellsize {cell}\nNODATA_value -9999\n"
    );
    for row in 0..h {
        text.push_str(
            &(0..w)
                .map(|c| f(c, row).to_string())
                .collect::<Vec<_>>()
                .join(" "),
        );
        text.push('\n');
    }
    std::fs::write(path, text).unwrap();
    if let Some(prj) = prj {
        std::fs::write(path.with_extension("prj"), prj).unwrap();
    }
}

/// A one-strip float GeoTIFF; `epsg` writes a GeoKeyDirectory for it, none writes no keys.
fn geotiff(
    w: u16,
    h: u16,
    west: f64,
    north: f64,
    cell: f64,
    values: &[f32],
    epsg: Option<u16>,
) -> Vec<u8> {
    let keys: Vec<u16> = match epsg {
        None => Vec::new(),
        Some(4326) => vec![1, 1, 0, 2, 1024, 0, 1, 2, 2048, 0, 1, 4326],
        Some(code) => vec![1, 1, 0, 2, 1024, 0, 1, 1, 3072, 0, 1, code],
    };
    let n: u16 = if keys.is_empty() { 12 } else { 13 };
    let ifd_len = 2 + 12 * n as usize + 4;
    let (scale_at, tie_at) = (8 + ifd_len, 8 + ifd_len + 24);
    let keys_at = tie_at + 48;
    let pixels_at = keys_at + keys.len() * 2;
    let mut b = Vec::new();
    b.extend_from_slice(b"II");
    b.extend_from_slice(&42u16.to_le_bytes());
    b.extend_from_slice(&8u32.to_le_bytes());
    b.extend_from_slice(&n.to_le_bytes());
    let mut entry = |tag: u16, kind: u16, count: u32, value: u32| {
        b.extend_from_slice(&tag.to_le_bytes());
        b.extend_from_slice(&kind.to_le_bytes());
        b.extend_from_slice(&count.to_le_bytes());
        b.extend_from_slice(&value.to_le_bytes());
    };
    entry(256, 3, 1, w as u32);
    entry(257, 3, 1, h as u32);
    entry(258, 3, 1, 32);
    entry(259, 3, 1, 1);
    entry(262, 3, 1, 1);
    entry(273, 4, 1, pixels_at as u32);
    entry(277, 3, 1, 1);
    entry(278, 3, 1, h as u32);
    entry(279, 4, 1, (w as u32) * (h as u32) * 4);
    entry(339, 3, 1, 3);
    entry(33550, 12, 3, scale_at as u32);
    entry(33922, 12, 6, tie_at as u32);
    if !keys.is_empty() {
        entry(34735, 3, keys.len() as u32, keys_at as u32);
    }
    b.extend_from_slice(&0u32.to_le_bytes());
    for v in [cell, cell, 0.0] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    for v in [0.0, 0.0, 0.0, west, north, 0.0] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    for k in &keys {
        b.extend_from_slice(&k.to_le_bytes());
    }
    for v in values {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b
}

fn layer(name: &str, kind: &str) -> NewLayer {
    NewLayer {
        name: name.into(),
        kind: kind.into(),
        group: "land".into(),
        era: Some(1912.0),
        era_to: None,
        basis: "observed".into(),
        variable: "elevation".into(),
        units: Some("m".into()),
        source: "Smith, J. (2019). Field survey of the Salt River terraces.".into(),
        license: Some("CC BY 4.0".into()),
        attested: true,
        site_answer: Some("no".into()),
    }
}

fn ids(v: &[Finding]) -> Vec<&str> {
    v.iter().map(|f| f.id.as_str()).collect()
}

/// A grid file over the world, in the world's own system, with cells of 30 m.
fn terraces(dir: &Path) -> PathBuf {
    let p = dir.join("terraces.asc");
    asc(
        &p,
        30,
        30,
        400000.0,
        3700000.0,
        30.0,
        Some(utm_wkt(12, false)),
        |c, _| 300.0 + c as f64,
    );
    p
}

/// An add that must be refused: its id and words, with `logos.toml` as it was and nothing
/// written for the layer.
fn refused(dir: &Path, model: &Path, path: &Path, layer: &NewLayer) -> (String, String) {
    let before = std::fs::read_to_string(dir.join("logos.toml")).unwrap();
    let e = add_file(dir, model, path, layer, "2026-11-24").unwrap_err();
    assert_eq!(
        std::fs::read_to_string(dir.join("logos.toml")).unwrap(),
        before,
        "logos.toml is as it was"
    );
    assert!(
        !dir.join("data").join(&layer.name).exists() || layer.name == "relief",
        "nothing was written"
    );
    assert!(!dir.join("ATTRIBUTION.md").exists());
    (e.detail.unwrap_or_default(), e.message)
}

#[test]
fn a_yes_answer_is_unreviewed_never_public() {
    let (dir, model) = world("yes-answer");
    let file = terraces(&dir);
    let mut l = layer("terraces-1912", "relief");
    l.site_answer = Some("yes".into());
    add_file(&dir, &model, &file, &l, "2026-11-24").unwrap();
    let dictionary: DocumentMut =
        std::fs::read_to_string(dir.join("data/terraces-1912/terraces-1912.dictionary.toml"))
            .unwrap()
            .parse()
            .unwrap();
    let s = &dictionary["sensitivity"];
    assert_eq!(s["class"].as_str(), Some("unreviewed"));
    assert_eq!(s["answer"].as_str(), Some("yes"));
    assert!(s.get("indigenous").is_none());
    assert!(s["note"].as_str().is_some_and(|n| !n.is_empty()));
    // And the dictionary reads back through the project's own reader.
    let text =
        std::fs::read_to_string(dir.join("data/terraces-1912/terraces-1912.dictionary.toml"))
            .unwrap();
    let d = logos_project::DataDictionary::parse(&text).unwrap();
    assert!(d.has_unclassified_site_answer());
    assert_eq!(d.file_class(), logos_project::Class::Restricted);
    assert_eq!(d.sensitivity.unwrap().indigenous, None);
}

#[test]
fn a_grid_is_resampled_onto_the_worlds_patches_and_keeps_its_credit() {
    let (dir, model) = world("grid");
    let file = terraces(&dir);
    let spec = WorldSpec::of_folder(&dir);
    let c = check_file(&spec, &file, Some("relief"), Some("m"));
    assert!(c.refusals.is_empty(), "{:?}", c.refusals);
    assert_eq!(c.format.as_deref(), Some("asc"));
    assert_eq!(c.coverage, Some(1.0));
    assert_eq!(c.cells, Some([30, 30]));
    assert_eq!((c.min, c.max), (Some(300.0), Some(329.0)));
    assert_eq!(c.suggested_name, "terraces");
    assert_eq!(ids(&c.notes), vec!["N-2"]);
    assert!(
        c.notes[0]
            .text
            .contains("10 × 10 patches of 90 m by average"),
        "{}",
        c.notes[0].text
    );
    assert_eq!(c.sha256.as_deref().map(str::len), Some(64));

    add_file(
        &dir,
        &model,
        &file,
        &layer("terraces-1912", "relief"),
        "2026-11-24",
    )
    .unwrap();
    // The grid is the world's size: each patch is the mean of the three columns under it.
    let d = Descriptor::read(&dir).unwrap();
    let loaded = d.load("terraces-1912", None).unwrap();
    let LayerData::Grid(values) = loaded.data else {
        panic!("a grid")
    };
    assert_eq!(values.len(), 100);
    assert_eq!(values[0], 301.0);
    assert_eq!(values[9], 328.0);
    assert_eq!(
        loaded.sha256.len(),
        64,
        "the recorded hash was checked on load"
    );
    let l = d.layer("terraces-1912").unwrap();
    assert_eq!(l.added_by.as_deref(), Some("user"));
    assert_eq!(l.attested, Some(true));
    assert_eq!(l.attested_on.as_deref(), Some("2026-11-24"));
    assert_eq!(l.era, Some(1912.0));
    assert_eq!(l.license.as_deref(), Some("CC BY 4.0"));
    assert_eq!(l.site_answer.as_deref(), Some("no"));
    assert_eq!(
        d.groups["land"],
        vec!["relief".to_string(), "terraces-1912".to_string()]
    );
    // The files: the grid and its .prj in the world's system, the original byte for byte.
    let base = dir.join("data/terraces-1912");
    assert!(
        std::fs::read_to_string(base.join("terraces-1912.prj"))
            .unwrap()
            .contains("UTM_Zone_12N")
    );
    assert_eq!(
        std::fs::read(base.join("source/terraces.asc")).unwrap(),
        std::fs::read(&file).unwrap()
    );
    assert!(base.join("source/terraces.prj").is_file());
    let dictionary: DocumentMut =
        std::fs::read_to_string(base.join("terraces-1912.dictionary.toml"))
            .unwrap()
            .parse()
            .unwrap();
    assert_eq!(
        dictionary["source"].as_str(),
        Some("Smith, J. (2019). Field survey of the Salt River terraces.")
    );
    assert_eq!(dictionary["license"]["name"].as_str(), Some("CC BY 4.0"));
    assert_eq!(dictionary["rights"]["attested"].as_bool(), Some(true));
    assert_eq!(dictionary["sensitivity"]["answer"].as_str(), Some("no"));
    assert_eq!(dictionary["sensitivity"]["class"].as_str(), Some("public"));
    assert_eq!(dictionary["era"]["from"].as_float(), Some(1912.0));
    assert_eq!(dictionary["added"]["resampling"].as_str(), Some("average"));
    assert_eq!(
        dictionary["added"]["original"].as_str(),
        Some("source/terraces.asc")
    );
    // logos.toml: the [project] table and the [[files]] entry, and the rest as it was.
    let text = std::fs::read_to_string(dir.join("logos.toml")).unwrap();
    assert!(text.contains("[project]\nmodel = \"m.nlogox\""), "{text}");
    assert!(text.contains("[[files]]") && text.contains("role = \"input\""));
    assert!(
        text.contains("[[landscape.place.sources]]"),
        "the import's record stays"
    );
    let attribution = std::fs::read_to_string(dir.join("ATTRIBUTION.md")).unwrap();
    assert!(attribution.contains("## Files added by the model's author"));
    assert!(
        attribution.contains(
            "- terraces-1912 (relief, 1912): Smith, J. (2019). Field survey of the Salt River \
                 terraces. License: CC BY 4.0. Added by the model's author, who confirmed the \
                 right to use it (2026-11-24)."
        ),
        "{attribution}"
    );
    // The data panel reads it.
    let info = crate::view3d::gislayers::world_info(&dir).unwrap();
    let mine = info
        .layers
        .iter()
        .find(|l| l.name == "terraces-1912")
        .unwrap();
    assert_eq!(mine.added_by.as_deref(), Some("user"));
    assert_eq!(mine.attested, Some(true));
    assert!(mine.file_present);
    // A name that is taken is refused.
    let e = add_file(
        &dir,
        &model,
        &file,
        &layer("terraces-1912", "relief"),
        "2026-11-24",
    )
    .unwrap_err();
    assert_eq!(e.detail.as_deref(), Some("R-18"));
    assert_eq!(
        e.message,
        "This model already has a layer named \"terraces-1912\". Choose another name."
    );
}

#[test]
fn feet_and_inches_are_converted_and_the_dictionary_says_so() {
    let (dir, model) = world("feet");
    let p = dir.join("feet.asc");
    asc(
        &p,
        10,
        10,
        400000.0,
        3700000.0,
        90.0,
        Some(utm_wkt(12, false)),
        |_, _| 1000.0,
    );
    let mut l = layer("feet", "relief");
    l.units = Some("ft".into());
    add_file(&dir, &model, &p, &l, "2026-11-24").unwrap();
    let d = Descriptor::read(&dir).unwrap();
    let LayerData::Grid(values) = d.load("feet", None).unwrap().data else {
        panic!()
    };
    assert!((values[0] - 304.8).abs() < 1e-9, "{}", values[0]);
    assert_eq!(d.layer("feet").unwrap().units.as_deref(), Some("m"));
    let dictionary = std::fs::read_to_string(dir.join("data/feet/feet.dictionary.toml")).unwrap();
    assert!(
        dictionary.contains("converted_from = \"ft\""),
        "{dictionary}"
    );
}

#[test]
fn a_year_value_table_is_a_series_for_the_whole_world() {
    let (dir, model) = world("series");
    let p = dir.join("rain.csv");
    let mut text = String::from("date,value\n");
    for year in [1981, 1982] {
        for month in 1..=12 {
            text.push_str(&format!(
                "{year}-{month:02},{}\n",
                if month == 7 { 80.0 } else { 20.0 }
            ));
        }
    }
    std::fs::write(&p, &text).unwrap();
    let spec = WorldSpec::of_folder(&dir);
    let c = check_file(&spec, &p, None, Some("mm"));
    assert!(c.refusals.is_empty() && c.warnings.is_empty(), "{c:?}");
    assert_eq!((c.rows, c.date_form.as_deref()), (Some(24), Some("month")));
    assert_eq!(c.suggested_kind, "series");
    assert_eq!((c.min, c.max), (Some(20.0), Some(80.0)));
    assert!((c.from.unwrap() - 1981.0).abs() < 1e-9 && c.to.unwrap() > 1982.0);

    let mut l = layer("rain", "series");
    l.variable = "rain".into();
    l.units = Some("mm".into());
    l.era = None;
    add_file(&dir, &model, &p, &l, "2026-11-24").unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("data/rain/rain.csv")).unwrap(),
        text,
        "copied as it is"
    );
    let d = Descriptor::read(&dir).unwrap();
    assert!(matches!(
        d.load("rain", None).unwrap().data,
        LayerData::Rows { .. }
    ));
    let info = crate::view3d::gislayers::world_info(&dir).unwrap();
    let rain = info.layers.iter().find(|l| l.name == "rain").unwrap();
    assert_eq!(rain.span, Some([1981.0, 1982.0]));
    assert_eq!(rain.kind, "series");
    // Inches are converted, and the original stays in source/.
    let q = dir.join("inches.csv");
    std::fs::write(&q, "year,value\n1990,10\n1991,\n1992,20\n").unwrap();
    let mut l = layer("rain-in", "series");
    l.variable = "rain".into();
    l.units = Some("in".into());
    add_file(&dir, &model, &q, &l, "2026-11-24").unwrap();
    let converted = std::fs::read_to_string(dir.join("data/rain-in/rain-in.csv")).unwrap();
    assert_eq!(converted, "date,value\n1990,254\n1991,\n1992,508\n");
}

#[test]
fn a_geotiff_in_wgs84_or_utm_is_added_and_other_systems_are_refused_with_a_way_out() {
    let (dir, model) = world("tiff");
    let spec = WorldSpec::of_folder(&dir);
    // UTM zone 12N, finer than the patches.
    let values: Vec<f32> = (0..900).map(|i| 300.0 + (i % 30) as f32).collect();
    let p = dir.join("t.tif");
    std::fs::write(
        &p,
        geotiff(30, 30, 400000.0, 3700900.0, 30.0, &values, Some(32612)),
    )
    .unwrap();
    let c = check_file(&spec, &p, Some("relief"), Some("m"));
    assert!(c.refusals.is_empty(), "{:?}", c.refusals);
    assert_eq!(c.epsg, Some(32612));
    assert_eq!(c.crs.as_deref(), Some("WGS 84 / UTM zone 12N"));
    assert_eq!(c.coverage, Some(1.0));
    assert!(ids(&c.notes).contains(&"N-1"));
    add_file(&dir, &model, &p, &layer("t", "relief"), "2026-11-24").unwrap();
    let LayerData::Grid(v) = Descriptor::read(&dir)
        .unwrap()
        .load("t", None)
        .unwrap()
        .data
    else {
        panic!()
    };
    assert_eq!(v[0], 301.0);
    // WGS 84 latitude and longitude, around the world's middle.
    let wgs = Crs::wgs84();
    let utm = logos_geo::place::region::utm_crs(12, false).unwrap();
    let (lon, lat) = utm.transform(&wgs, 400450.0, 3700450.0).unwrap();
    let q = dir.join("g.tif");
    let cell = 0.0004;
    std::fs::write(
        &q,
        geotiff(
            100,
            100,
            lon - 50.0 * cell,
            lat + 50.0 * cell,
            cell,
            &vec![350.0; 10_000],
            Some(4326),
        ),
    )
    .unwrap();
    let c = check_file(&spec, &q, Some("relief"), Some("m"));
    assert!(c.refusals.is_empty() && c.coverage == Some(1.0), "{c:?}");
    // NAD83 UTM (EPSG:26912) is refused with its code and the way out.
    let r = dir.join("nad83.tif");
    std::fs::write(
        &r,
        geotiff(30, 30, 400000.0, 3700900.0, 30.0, &values, Some(26912)),
    )
    .unwrap();
    let c = check_file(&spec, &r, Some("relief"), None);
    assert_eq!(ids(&c.refusals), vec!["R-6"]);
    assert!(
        c.refusals[0].text.contains("EPSG:26912")
            && c.refusals[0]
                .text
                .contains("An .asc grid with its .prj can be in other systems.")
    );
    // No coordinate-system tags at all.
    let s = dir.join("nokeys.tif");
    std::fs::write(
        &s,
        geotiff(30, 30, 400000.0, 3700900.0, 30.0, &values, None),
    )
    .unwrap();
    assert_eq!(
        ids(&check_file(&spec, &s, Some("relief"), None).refusals),
        vec!["R-5"]
    );
    // Not a TIFF at all.
    let u = dir.join("bad.tif");
    std::fs::write(&u, b"not a tiff").unwrap();
    let c = check_file(&spec, &u, Some("relief"), None);
    assert_eq!(ids(&c.refusals), vec!["R-3"]);
    assert!(
        c.refusals[0]
            .text
            .starts_with("This file doesn't open as a GeoTIFF: ")
    );
}

#[test]
fn the_checks_that_refuse_say_so_in_d5s_words() {
    let (dir, _model) = world("refusals");
    let spec = WorldSpec::of_folder(&dir);
    let utm = Some(utm_wkt(12, false));
    let first = |p: &Path, kind: &str, units: Option<&str>| -> Finding {
        let c = check_file(&spec, p, Some(kind), units);
        c.refusals
            .first()
            .cloned()
            .unwrap_or_else(|| panic!("no refusal for {}: {c:?}", p.display()))
    };
    // not a file type it adds.
    let shp = dir.join("lines.shp");
    std::fs::write(&shp, b"x").unwrap();
    let f = first(&shp, "relief", None);
    assert_eq!(f.id, "R-2");
    assert!(
        f.text
            .starts_with("Logos can't add a .shp file.")
    );
    // no .prj beside the grid.
    let bare = dir.join("bare.asc");
    asc(&bare, 10, 10, 400000.0, 3700000.0, 90.0, None, |_, _| 1.0);
    let f = first(&bare, "relief", None);
    assert_eq!(f.id, "R-4");
    assert!(f.text.contains("there's no bare.prj beside it"));
    // a .prj that can't be read.
    let junk = dir.join("junk.asc");
    asc(
        &junk,
        10,
        10,
        400000.0,
        3700000.0,
        90.0,
        Some("this is not a coordinate system".into()),
        |_, _| 1.0,
    );
    assert_eq!(first(&junk, "relief", None).id, "R-7");
    // a grid that doesn't parse.
    let broken = dir.join("broken.asc");
    std::fs::write(&broken, "ncols 2\nnrows 2\n").unwrap();
    std::fs::write(broken.with_extension("prj"), utm_wkt(12, false)).unwrap();
    assert_eq!(first(&broken, "relief", None).id, "R-3");
    // a grid 100 km east of the world, with how far and which way.
    let far = dir.join("far.asc");
    asc(
        &far,
        10,
        10,
        500000.0,
        3700000.0,
        90.0,
        utm.clone(),
        |_, _| 1.0,
    );
    let f = first(&far, "relief", None);
    assert_eq!(f.id, "R-8");
    assert!(
        f.text.contains("about 100 km east of the world's middle"),
        "{}",
        f.text
    );
    // half the world is covered; a warning, and the add goes ahead.
    let half = dir.join("half.asc");
    asc(
        &half,
        15,
        30,
        400000.0,
        3700000.0,
        30.0,
        utm.clone(),
        |_, _| 310.0,
    );
    let c = check_file(&spec, &half, Some("relief"), Some("m"));
    assert!(c.refusals.is_empty(), "{:?}", c.refusals);
    assert_eq!(ids(&c.warnings), vec!["R-9"]);
    assert!(
        c.warnings[0]
            .text
            .starts_with("It covers 50% of the world."),
        "{}",
        c.warnings[0].text
    );
    // heights that can't be meters: about 3.3 times the world's own relief.
    let tall = dir.join("tall.asc");
    asc(
        &tall,
        10,
        10,
        400000.0,
        3700000.0,
        90.0,
        utm.clone(),
        |c, _| 20000.0 + c as f64,
    );
    let f = first(&tall, "relief", Some("m"));
    assert_eq!(f.id, "R-10");
    assert!(
        f.text
            .starts_with("These heights run from 20000 to 20009. That can't be meters on Earth.")
    );
    let feet = dir.join("feet.asc");
    asc(
        &feet,
        10,
        10,
        400000.0,
        3700000.0,
        90.0,
        utm.clone(),
        |c, row| 300.0 * 3.2808 + (row * 10 + c) as f64 * 3.2808,
    );
    let c = check_file(&spec, &feet, Some("relief"), Some("m"));
    assert_eq!(ids(&c.warnings), vec!["R-10a"], "{c:?}");
    assert!(
        check_file(&spec, &feet, Some("relief"), Some("ft"))
            .warnings
            .is_empty()
    );
    // land cover with a fraction.
    let cover = dir.join("cover.asc");
    asc(
        &cover,
        10,
        10,
        400000.0,
        3700000.0,
        90.0,
        utm.clone(),
        |c, _| c as f64 + 0.5,
    );
    let f = first(&cover, "vegetation", None);
    assert_eq!(f.id, "R-12");
    assert!(f.text.contains("values like 0.5"));
    // over 250 MB, said before anything is read.
    let big = dir.join("big.tif");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(MAX_BYTES + 1)
        .unwrap();
    let f = first(&big, "relief", None);
    assert_eq!(f.id, "R-20");
    assert!(f.text.starts_with("This file is 250 MB."), "{}", f.text);
    // a folder with no place.
    let nowhere = dir.join("nowhere");
    std::fs::create_dir_all(&nowhere).unwrap();
    let none = WorldSpec::of_folder(&nowhere);
    let c = check_file(&none, &far, Some("relief"), None);
    assert_eq!(ids(&c.refusals), vec!["R-24"]);
    assert!(c.refusals[0].text.ends_with("Add a place first."));
}

#[test]
fn table_refusals_name_the_row_and_the_value() {
    let (dir, _model) = world("tables");
    let spec = WorldSpec::of_folder(&dir);
    let csv = |name: &str, text: &str| {
        let p = dir.join(name);
        std::fs::write(&p, text).unwrap();
        p
    };
    let first = |p: &Path, units: Option<&str>| {
        check_file(&spec, p, None, units)
            .refusals
            .first()
            .cloned()
            .unwrap_or_else(|| panic!("no refusal"))
    };
    let f = first(&csv("a.csv", "when,amount,x\n1935,1\n"), None);
    assert_eq!(f.id, "R-13");
    assert!(f.text.ends_with("This one starts with: when, amount, x."));
    let f = first(&csv("b.csv", "date,value\n1935,1\nlast year,2\n"), None);
    assert_eq!(
        (f.id.as_str(), f.text.as_str()),
        (
            "R-14",
            "Row 3 has a date Logos can't read: \"last year\". Use a year (1935), a month \
                 (1935-04) or a day (1935-04-14)."
        )
    );
    let f = first(&csv("c.csv", "date,value\n1935,1\n1936,wet\n"), None);
    assert_eq!(
        (f.id.as_str(), f.text.as_str()),
        (
            "R-15",
            "Row 3 (1936) has a value that isn't a number: \"wet\". Leave it empty for a \
                 missing value."
        )
    );
    let f = first(&csv("d.csv", "date,value\n1935,1\n1936,2\n1935,3\n"), None);
    assert_eq!(
        (f.id.as_str(), f.text.as_str()),
        (
            "R-16",
            "1935 appears twice (rows 2 and 4). Each date may appear once."
        )
    );
    let f = first(&csv("e.csv", "date,value\n1935,1\n1936-04,2\n"), None);
    assert_eq!(
        (f.id.as_str(), f.text.as_str()),
        (
            "R-17",
            "The dates mix years and months. Use one form for the whole table."
        )
    );
    let f = first(&csv("f.csv", "date,value\n1935,5\n1936,-2\n"), Some("mm"));
    assert_eq!(
        (f.id.as_str(), f.text.as_str()),
        ("R-11", "Rain can't be below zero: row 3 (1936) says -2.")
    );
    // yearly totals under 30 as millimeters is a warning, not a refusal.
    let c = check_file(
        &spec,
        &csv("g.csv", "year,value\n1990,2\n1991,3\n1992,4\n"),
        None,
        Some("mm"),
    );
    assert!(c.refusals.is_empty());
    assert_eq!(ids(&c.warnings), vec!["R-11a"]);
    assert!(
        c.warnings[0]
            .text
            .starts_with("These yearly totals run from 2 to 4.")
    );
    // A day is a date, and one that isn't on the calendar is not.
    let c = check_file(
        &spec,
        &csv("h.csv", "date,value\n2000-02-29,1\n2000-03-01,2\n"),
        None,
        None,
    );
    assert!(
        c.refusals.is_empty() && c.date_form.as_deref() == Some("day"),
        "{c:?}"
    );
    assert_eq!(
        ids(&check_file(
            &spec,
            &csv("i.csv", "date,value\n2001-02-29,1\n"),
            None,
            None
        )
        .refusals),
        vec!["R-14"]
    );
}

#[test]
fn an_add_that_is_refused_writes_nothing() {
    let (dir, model) = world("refused-adds");
    let file = terraces(&dir);
    let mut l = layer("terraces-1912", "relief");
    // the box is not ticked.
    l.attested = false;
    let (id, text) = refused(&dir, &model, &file, &l);
    assert_eq!(id, "R-1");
    assert_eq!(
        text,
        "The file wasn't added: the box \"I have the right to use this file\" isn't ticked."
    );
    l.attested = true;
    // Taken, by the world's own layer.
    let mut taken = l.clone();
    taken.name = "relief".into();
    assert_eq!(refused(&dir, &model, &file, &taken).0, "R-18");
    let mut bad = l.clone();
    bad.variable = "1912 height".into();
    let (id, text) = refused(&dir, &model, &file, &bad);
    assert_eq!(id, "R-19");
    assert_eq!(
        text,
        "\"1912 height\" can't be a NetLogo variable: it can't start with a digit or hold \
             spaces. Try \"v-1912-height\"."
    );
    let mut no_source = l.clone();
    no_source.source = "  ".into();
    assert_eq!(refused(&dir, &model, &file, &no_source).0, "R-21");
    let mut no_basis = l.clone();
    no_basis.basis = String::new();
    assert_eq!(refused(&dir, &model, &file, &no_basis).0, "R-22");
    // the model is not saved.
    let unsaved = dir.join("unsaved.nlogox");
    let e = add_file(&dir, &unsaved, &file, &l, "2026-11-24").unwrap_err();
    assert_eq!(e.detail.as_deref(), Some("R-23"));
    assert_eq!(
        e.message,
        "Save the model first: an added file goes into the model's folder."
    );
    // A grid is not a series.
    let mut series = l.clone();
    series.kind = "series".into();
    assert_eq!(refused(&dir, &model, &file, &series).0, "R-2a");
    // A check's refusal stops the add with its own id (no .prj).
    let bare = dir.join("bare.asc");
    asc(&bare, 10, 10, 400000.0, 3700000.0, 90.0, None, |_, _| 1.0);
    assert_eq!(refused(&dir, &model, &bare, &l).0, "R-4");
    // No license is fine: "not recorded".
    let mut none = l.clone();
    none.license = None;
    add_file(&dir, &model, &file, &none, "2026-11-24").unwrap();
    let text = std::fs::read_to_string(dir.join("ATTRIBUTION.md")).unwrap();
    assert!(text.contains("License: not recorded."));
    assert!(
        std::fs::read_to_string(dir.join("data/terraces-1912/terraces-1912.dictionary.toml"))
            .unwrap()
            .contains("name = \"not recorded\"")
    );
}

#[test]
fn a_new_place_page_checks_against_the_area_before_the_model_exists() {
    let area = PlaceArea {
        west: -112.2,
        south: 33.4,
        east: -112.0,
        north: 33.6,
    };
    let spec = WorldSpec::of_area(area, 90.0).unwrap();
    let grid = spec.grid.clone().unwrap();
    let dir = std::env::temp_dir().join(format!("logos-dataadd-area-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("cover.asc");
    let e = grid.envelope;
    asc(
        &p,
        20,
        20,
        e.min_x - 100.0,
        e.min_y - 100.0,
        (e.width().max(e.height()) + 200.0) / 20.0, // square cells: cover the taller side too
        Some(utm_wkt(12, false)),
        |_, _| 350.0,
    );
    // Cells of about 1 km under 90 m patches: the cell under each patch center is read.
    let c = check_file(&spec, &p, Some("relief"), Some("m"));
    assert!(c.refusals.is_empty(), "{:?}", c.refusals);
    assert_eq!(c.coverage, Some(1.0));
    assert!(
        c.notes[0].text.contains("by bilinear"),
        "{}",
        c.notes[0].text
    );
    // A box that is too wide for a place is refused in the picker's words.
    let wide = PlaceArea {
        west: -115.0,
        east: -108.0,
        ..area
    };
    assert!(
        WorldSpec::of_area(wide, 500.0)
            .err()
            .unwrap()
            .contains("wider than 6 degrees")
    );
}

#[test]
fn switching_the_era_set_after_an_add_keeps_the_credit_and_the_flag() {
    let (dir, model) = world("era-set-after-add");
    let text = std::fs::read_to_string(dir.join("logos.toml")).unwrap();
    std::fs::write(
        dir.join("logos.toml"),
        text.replace(
            "[landscape.era_sets.as-it-was]\nland = 1935\n",
            "[landscape.era_sets.as-it-was]\nland = 1935\n\n[landscape.era_sets.later]\nland = 1935\n",
        ),
    )
    .unwrap();
    let file = terraces(&dir);
    add_file(
        &dir,
        &model,
        &file,
        &layer("terraces-1912", "relief"),
        "2026-11-24",
    )
    .unwrap();
    let before = std::fs::read_to_string(dir.join("logos.toml")).unwrap();
    let info = crate::view3d::gislayers::set_era_set(&dir, "later").unwrap();
    assert_eq!(info.era_set.as_deref(), Some("later"));
    let after = std::fs::read_to_string(dir.join("logos.toml")).unwrap();
    for key in [
        "attested = true",
        "attested_on = \"2026-11-24\"",
        "added_by = \"user\"",
        "license = \"CC BY 4.0\"",
        "[[files]]",
        "[project]",
        "[[landscape.place.sources]]",
    ] {
        assert!(after.contains(key), "{key} is kept\n{after}");
    }
    assert!(after.contains("era_set = \"later\""));
    assert_eq!(
        before.lines().count() + 1,
        after.lines().count(),
        "one line added (era_set), nothing else moved"
    );
    let mine = info
        .layers
        .iter()
        .find(|l| l.name == "terraces-1912")
        .unwrap();
    assert_eq!((mine.attested, mine.source.is_some()), (Some(true), true));
}

#[test]
fn undoing_an_add_moves_the_files_aside_and_takes_its_entries_out() {
    let (dir, model) = world("undo");
    let file = terraces(&dir);
    add_file(
        &dir,
        &model,
        &file,
        &layer("terraces-1912", "relief"),
        "2026-11-24",
    )
    .unwrap();
    // Only a file the author added can be removed.
    assert!(
        remove_added(&dir, "relief")
            .unwrap_err()
            .message
            .contains("not a file added by the model's author")
    );
    remove_added(&dir, "terraces-1912").unwrap();
    assert!(!dir.join("data/terraces-1912").exists());
    assert!(
        dir.join("data/.removed/terraces-1912/terraces-1912.asc")
            .is_file(),
        "moved, not deleted"
    );
    let d = Descriptor::read(&dir).unwrap();
    assert!(d.layer("terraces-1912").is_err());
    assert_eq!(d.groups["land"], vec!["relief".to_string()]);
    let text = std::fs::read_to_string(dir.join("logos.toml")).unwrap();
    assert!(!text.contains("[[files]]") && !text.contains("terraces-1912"));
    assert!(
        !std::fs::read_to_string(dir.join("ATTRIBUTION.md"))
            .unwrap()
            .contains("terraces-1912 (")
    );
    // The same name can be added again.
    add_file(
        &dir,
        &model,
        &file,
        &layer("terraces-1912", "relief"),
        "2026-11-24",
    )
    .unwrap();
}
