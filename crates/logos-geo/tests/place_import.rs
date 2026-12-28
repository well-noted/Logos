//! The real-places path from end to end on local fixtures: plan, approve, fetch, read the
//! GeoTIFFs, resample onto a patch grid, write the world and read it back. No network.

use std::collections::HashMap;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use logos_geo::io::{read_ascii_grid, read_geojson};
use logos_geo::place::download::{FileTransport, Limits};
use logos_geo::place::fetch::{FetchError, Transport, Want, fetch, overpass_to_geojson, plan};
use logos_geo::place::geotiff::read_geotiff;
use logos_geo::place::grid::{Resampling, resample_to_grid};
use logos_geo::place::region::Region;
use logos_geo::place::sources::{self, SourceId};
use logos_geo::place::world::{WorldInputs, write_world};
use tiff::encoder::{TiffEncoder, colortype};
use tiff::tags::Tag;

const CELL: f64 = 0.0005;
const WEST: f64 = 10.0;
const NORTH: f64 = 41.0;

fn fixture() -> Vec<u8> {
    std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/glo30_like.tif"))
        .unwrap()
}

/// A land cover tile over the same extent in finer cells: class 10 west of 10.016, else 80.
fn landcover_tiff() -> Vec<u8> {
    let (w, h, cell) = (160u32, 120u32, 0.0002);
    let mut out = Cursor::new(Vec::new());
    let mut enc = TiffEncoder::new(&mut out).unwrap();
    let mut img = enc.new_image::<colortype::Gray8>(w, h).unwrap();
    let d = img.encoder();
    d.write_tag(Tag::Unknown(33550), &[cell, cell, 0.0][..])
        .unwrap();
    d.write_tag(Tag::Unknown(33922), &[0.0, 0.0, 0.0, WEST, NORTH, 0.0][..])
        .unwrap();
    d.write_tag(
        Tag::Unknown(34735),
        &[
            1u16, 1, 0, 3, 1024, 0, 1, 2, 1025, 0, 1, 1, 2048, 0, 1, 4326,
        ][..],
    )
    .unwrap();
    let data: Vec<u8> = (0..h)
        .flat_map(|_| {
            (0..w).map(|c| {
                if WEST + (c as f64 + 0.5) * cell < 10.016 {
                    10u8
                } else {
                    80
                }
            })
        })
        .collect();
    img.write_data(&data).unwrap();
    out.into_inner()
}

struct Local {
    files: HashMap<String, Vec<u8>>,
    answer: Vec<u8>,
    gets: Mutex<usize>,
}

impl FileTransport for Local {}

impl Transport for Local {
    fn head(&self, url: &str) -> Result<Option<u64>, FetchError> {
        self.files
            .get(url)
            .map(|b| Some(b.len() as u64))
            .ok_or(FetchError::NotFound)
    }
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        *self.gets.lock().unwrap() += 1;
        self.files.get(url).cloned().ok_or(FetchError::NotFound)
    }
    fn post(&self, _: &str, _: &str, _: &str) -> Result<Vec<u8>, FetchError> {
        Ok(self.answer.clone())
    }
}

#[test]
fn the_floating_point_predictor_tiled_deflate_layout_of_the_copernicus_files_reads() {
    let g = logos_geo::place::geotiff::parse_geotiff(&fixture()).unwrap();
    let r = &g.raster;
    assert_eq!((r.width, r.height), (64, 48));
    assert_eq!(g.epsg, Some(4326));
    assert_eq!(g.nodata, Some(-32768.0));
    let e = r.envelope;
    assert!((e.min_x - 10.0).abs() < 1e-12 && (e.max_x - 10.032).abs() < 1e-12);
    assert!((e.max_y - 41.0).abs() < 1e-12 && (e.min_y - 40.976).abs() < 1e-12);
    for (c, row) in [
        (0, 0),
        (63, 0),
        (0, 47),
        (63, 47),
        (33, 33),
        (31, 31),
        (32, 32),
    ] {
        assert_eq!(
            r.value(c, row),
            Some(500.0 + c as f64 + 2.0 * row as f64),
            "{c},{row}"
        );
    }
    assert!(r.value(5, 7).unwrap().is_nan());
}

#[test]
fn from_a_named_press_to_a_world_in_a_folder() {
    let region = Region::centered(10.016, 40.988, 1500.0, 1000.0).unwrap();
    let bbox = region.bbox();
    let dem = sources::dem_tiles_for(SourceId::CopernicusDemGlo30, bbox);
    let wc = sources::worldcover_tiles_for(bbox);
    assert_eq!((dem.len(), wc.len()), (1, 1));
    let stream = serde_json::json!({"elements":[{"type":"way","id":5,"tags":{"waterway":"stream","name":"Rio"},
        "geometry":[{"lon":10.010,"lat":40.988},{"lon":10.022,"lat":40.988}]}]});
    let transport = Local {
        files: HashMap::from([
            (dem[0].url.clone(), fixture()),
            (wc[0].url.clone(), landcover_tiff()),
        ]),
        answer: stream.to_string().into_bytes(),
        gets: Mutex::new(0),
    };

    // 1. The press: names, sizes, licenses. Nothing downloaded yet.
    let plan = plan(
        bbox,
        Want {
            elevation: true,
            land_cover: true,
            waterways: true,
            roads: false,
            lakes: false,
        },
        &transport,
    )
    .unwrap();
    assert_eq!(*transport.gets.lock().unwrap(), 0);
    let presses = plan.presses();
    assert_eq!(
        presses.iter().map(|p| p.name).collect::<Vec<_>>(),
        vec![
            "Copernicus DEM GLO-30",
            "ESA WorldCover 10 m 2021",
            "OpenStreetMap waterways"
        ]
    );
    assert_eq!(presses[0].known_bytes, fixture().len() as u64);

    // 2. The user presses all three; the files are fetched into the cache with their hashes.
    let tmp = std::env::temp_dir().join(format!("logos-geo-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let approved = plan.approve(&plan.sources());
    let got = fetch(
        &approved,
        &tmp.join("cache"),
        &transport,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert_eq!(got.len(), 3);
    assert!(got.iter().all(|f| f.sha256.len() == 64 && f.path.exists()));

    // 3. Read, resample to 30 m patches, write.
    let grid = region.patch_grid(30.0).unwrap();
    let elevation = read_geotiff(&got[0].path).unwrap().raster;
    let cover = read_geotiff(&got[1].path).unwrap().raster;
    let elev = resample_to_grid(&[elevation], &grid, Resampling::Bilinear).unwrap();
    let lc = resample_to_grid(&[cover], &grid, Resampling::Majority).unwrap();
    assert!(
        elev.values.iter().all(|v| !v.is_nan()),
        "the fixture covers the whole area"
    );
    let waterways = overpass_to_geojson(&std::fs::read(&got[2].path).unwrap()).unwrap();

    let data = tmp.join("model").join("data");
    let prov = write_world(
        &data,
        &WorldInputs {
            grid: &grid,
            elevation: Some(&elev),
            elevation_method: Resampling::Bilinear,
            land_cover: Some(&lc),
            waterways_geojson: Some(&waterways),
            rivers_grid: true,
            roads_geojson: None,
            lakes_geojson: None,
            fetched: &got,
        },
        None,
    )
    .unwrap();

    // 4. Read back what NetLogo's gis extension would load, and check the content.
    let e = read_ascii_grid(&data.join("elevation.asc")).unwrap();
    assert_eq!((e.width as u64, e.height as u64), (grid.width, grid.height));
    let wgs = logos_geo::Crs::wgs84();
    let utm = grid.crs().unwrap();
    for (c, r) in [
        (0usize, 0usize),
        (10, 20),
        (grid.width as usize - 1, grid.height as usize - 1),
    ] {
        let x = grid.envelope.min_x + (c as f64 + 0.5) * 30.0;
        let y = grid.envelope.max_y - (r as f64 + 0.5) * 30.0;
        let (lon, lat) = utm.transform(&wgs, x, y).unwrap();
        let want = 500.0 + ((lon - WEST) / CELL - 0.5) + 2.0 * ((NORTH - lat) / CELL - 0.5);
        let got = e.value(c as i64, r as i64).unwrap();
        assert!((got - want).abs() < 0.02, "{c},{r}: {got} vs {want}");
    }
    let l = read_ascii_grid(&data.join("landcover.asc")).unwrap();
    assert_eq!(l.value(0, 0), Some(10.0));
    assert_eq!(l.value(grid.width as i64 - 1, 0), Some(80.0));
    assert_eq!(
        read_geojson(&data.join("waterways.geojson"))
            .unwrap()
            .features
            .len(),
        1
    );
    let rivers = read_ascii_grid(&data.join("rivers.asc")).unwrap();
    assert!(rivers.values.iter().filter(|v| **v == 1.0).count() >= 30);
    assert!(
        std::fs::read_to_string(data.join("ATTRIBUTION.md"))
            .unwrap()
            .contains("OpenStreetMap contributors")
    );
    let toml = prov.to_toml();
    assert!(toml.contains(&got[0].sha256) && toml.contains("[[landscape.place.written]]"));
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn a_window_decodes_only_the_tiles_it_needs_and_matches_the_whole_read() {
    use logos_geo::Envelope;
    use logos_geo::place::geotiff::parse_geotiff_window;
    let bytes = fixture();
    let whole = logos_geo::place::geotiff::parse_geotiff(&bytes)
        .unwrap()
        .raster;
    // Crosses the 32-cell tile seams in both directions: columns 20 to 44, rows 25 to 40.
    let win = Envelope::new(
        WEST + 20.3 * CELL,
        WEST + 44.6 * CELL,
        NORTH - 39.5 * CELL,
        NORTH - 25.2 * CELL,
    );
    let part = parse_geotiff_window(&bytes, Some(win)).unwrap().raster;
    assert_eq!((part.width, part.height), (25, 15));
    for r in 0..part.height as i64 {
        for c in 0..part.width as i64 {
            assert_eq!(part.value(c, r), whole.value(c + 20, r + 25), "{c},{r}");
        }
    }
    assert!((part.envelope.min_x - (WEST + 20.0 * CELL)).abs() < 1e-12);
    assert!((part.envelope.max_y - (NORTH - 25.0 * CELL)).abs() < 1e-12);
    // A window beyond the file is an error; one that covers it is the whole file.
    assert!(parse_geotiff_window(&bytes, Some(Envelope::new(20.0, 21.0, 40.0, 41.0))).is_err());
    let all = parse_geotiff_window(&bytes, Some(Envelope::new(0.0, 99.0, 0.0, 99.0))).unwrap();
    assert_eq!(all.raster.values.len(), 64 * 48);
}

#[test]
fn the_import_step_runs_the_whole_press_and_records_it_in_logos_toml() {
    use logos_geo::place::import::{Options, run};
    let region = Region::centered(10.016, 40.988, 1500.0, 1000.0).unwrap();
    let bbox = region.bbox();
    let dem = sources::dem_tiles_for(SourceId::CopernicusDemGlo30, bbox);
    let wc = sources::worldcover_tiles_for(bbox);
    let stream = serde_json::json!({"elements":[{"type":"way","id":5,"tags":{"waterway":"stream"},
        "geometry":[{"lon":10.010,"lat":40.988},{"lon":10.022,"lat":40.988}]}]});
    let transport = Local {
        files: HashMap::from([
            (dem[0].url.clone(), fixture()),
            (wc[0].url.clone(), landcover_tiff()),
        ]),
        answer: stream.to_string().into_bytes(),
        gets: Mutex::new(0),
    };
    let tmp = std::env::temp_dir().join(format!("logos-geo-run-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let folder = tmp.join("model");
    std::fs::create_dir_all(&folder).unwrap();
    // A model's own table must survive the record.
    std::fs::write(folder.join("logos.toml"), "[project]\nname = \"mine\"\n").unwrap();
    let want = Want {
        elevation: true,
        land_cover: true,
        waterways: true,
        roads: false,
        lakes: false,
    };
    let all = [
        SourceId::CopernicusDemGlo30,
        SourceId::WorldCover2021,
        SourceId::OsmWaterways,
    ];
    let opts = Options {
        region: &region,
        patch_size_m: 30.0,
        want,
        approved: &all,
        folder: &folder,
        cache: &tmp.join("cache"),
        limits: Limits::default(),
    };

    // A layer whose press wasn't approved is refused before anything is fetched.
    let err = run(
        &Options {
            approved: &all[..2],
            ..opts
        },
        &transport,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_err();
    assert!(
        err.to_string()
            .contains("OpenStreetMap waterways is ticked")
    );
    assert_eq!(*transport.gets.lock().unwrap(), 0);
    assert!(!folder.join("data").exists());

    let report = run(&opts, &transport, &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!((report.downloaded_files, report.from_cache), (3, 0));
    assert!(folder.join("data").join("elevation.asc").exists());
    assert!(folder.join("data").join("ATTRIBUTION.md").exists());
    let toml = std::fs::read_to_string(folder.join("logos.toml")).unwrap();
    assert!(
        toml.contains("name = \"mine\""),
        "the model's own table is kept"
    );
    let doc: toml_edit::DocumentMut = toml.parse().unwrap();
    let place = doc["landscape"]["place"].as_table().unwrap();
    assert_eq!(place["zone"].as_integer(), Some(32));
    assert_eq!(place["patch_size_m"].as_float(), Some(30.0));
    let written = place["written"].as_array_of_tables().unwrap();
    assert!(
        written
            .iter()
            .any(|t| t["path"].as_str() == Some("data/elevation.asc"))
    );
    // The elevation is a layer the world opens with, beside a dictionary that carries the credit.
    let relief = doc["landscape"]["layers"]["relief"].as_table().unwrap();
    assert_eq!(relief["file"].as_str(), Some("data/elevation.asc"));
    assert_eq!(relief["basis"].as_str(), Some("observed"));
    assert_eq!(report.layers, vec!["relief".to_string()]);
    let dict =
        std::fs::read_to_string(folder.join("data").join("elevation.dictionary.toml")).unwrap();
    let dict: toml_edit::DocumentMut = dict.parse().unwrap();
    assert!(
        dict["source"]
            .as_str()
            .unwrap()
            .contains("Credit line: produced using Copernicus WorldDEM-30")
    );
    assert!(dict["license"].as_str().unwrap().contains("free of charge"));
    assert_eq!(
        dict["derived"]["sources"]
            .as_array_of_tables()
            .unwrap()
            .len(),
        1
    );
    let descriptor = logos_geo::place::open::Descriptor::read(&folder).unwrap();
    assert!(
        descriptor
            .layers
            .iter()
            .any(|l| l.name == "relief" && l.file == "data/elevation.asc")
    );
    let sources_t = place["sources"].as_array_of_tables().unwrap();
    assert_eq!(sources_t.len(), 3);
    let sha = report.provenance.sources[0].files[0].sha256.clone();
    assert!(toml.contains(&sha));

    // A second import changes nothing and fetches nothing new; the files are its own to
    // replace, and the provider changed nothing. A later second on the clock is no change.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let again = run(&opts, &transport, &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!((again.downloaded_files, again.from_cache), (0, 3));
    assert!(again.changes.is_empty(), "{:?}", again.changes);

    // A file the user made is never overwritten.
    std::fs::write(folder.join("data").join("elevation.asc"), "mine").unwrap();
    let err = run(&opts, &transport, &AtomicBool::new(false), |_| {}).unwrap_err();
    assert!(
        err.to_string()
            .contains("wasn't written by an earlier import")
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("data").join("elevation.asc")).unwrap(),
        "mine"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn a_cancelled_import_writes_nothing_and_keeps_the_cache() {
    use logos_geo::place::import::{Options, run};
    let region = Region::centered(10.016, 40.988, 1500.0, 1000.0).unwrap();
    let dem = sources::dem_tiles_for(SourceId::CopernicusDemGlo30, region.bbox());
    let wc = sources::worldcover_tiles_for(region.bbox());
    let transport = Local {
        files: HashMap::from([
            (dem[0].url.clone(), fixture()),
            (wc[0].url.clone(), landcover_tiff()),
        ]),
        answer: Vec::new(),
        gets: Mutex::new(0),
    };
    let tmp = std::env::temp_dir().join(format!("logos-geo-runcancel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let cancel = AtomicBool::new(false);
    let opts = Options {
        region: &region,
        patch_size_m: 30.0,
        want: Want {
            elevation: true,
            land_cover: true,
            waterways: false,
            roads: false,
            lakes: false,
        },
        approved: &[SourceId::CopernicusDemGlo30, SourceId::WorldCover2021],
        folder: &tmp.join("model"),
        cache: &tmp.join("cache"),
        limits: Limits::default(),
    };
    let err = run(&opts, &transport, &cancel, |p| {
        if let logos_geo::place::fetch::Progress::Done { index: 0, .. } = p {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    })
    .unwrap_err();
    assert!(err.to_string().contains("cancelled"), "{err}");
    assert!(
        !tmp.join("model").exists(),
        "no model folder, data or logos.toml"
    );
    assert_eq!(
        std::fs::read_dir(tmp.join("cache").join("copernicus-dem-glo30"))
            .unwrap()
            .count(),
        1
    );
    assert_eq!(*transport.gets.lock().unwrap(), 1);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn the_pickers_plan_and_import_run_from_typed_text() {
    use logos_geo::place::dto::{ImportJob, Layers, RegionSpec, import, plan};
    let spec = RegionSpec::Centered {
        center: "40.988, 10.016".into(),
        width_m: 1500.0,
        height_m: 1000.0,
    };
    let layers = Layers {
        elevation: true,
        land_cover: true,
        ..Layers::default()
    };
    let bbox = spec.region().unwrap().bbox();
    let dem = sources::dem_tiles_for(SourceId::CopernicusDemGlo30, bbox);
    let wc = sources::worldcover_tiles_for(bbox);
    let transport = Local {
        files: HashMap::from([
            (dem[0].url.clone(), fixture()),
            (wc[0].url.clone(), landcover_tiff()),
        ]),
        answer: Vec::new(),
        gets: Mutex::new(0),
    };
    let p = plan(&spec, layers, &transport).unwrap();
    assert_eq!(*transport.gets.lock().unwrap(), 0);
    assert_eq!(
        p.presses.iter().map(|x| x.key).collect::<Vec<_>>(),
        vec!["copernicus-dem", "worldcover"]
    );
    assert!(p.presses[0].license.contains("Copernicus"));
    let tmp = std::env::temp_dir().join(format!("logos-geo-dto-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let mut said = Vec::new();
    let done = import(
        &ImportJob {
            spec: &spec,
            patch_size_m: 30.0,
            layers,
            approved: &["copernicus-dem".to_string(), "worldcover".to_string()],
            folder: &tmp.join("m"),
            cache: &tmp.join("cache"),
            limits: Limits::default(),
        },
        &transport,
        &AtomicBool::new(false),
        |s| said.push(s),
    )
    .unwrap();
    assert_eq!(said.iter().filter(|s| s.finished).count(), 2);
    assert_eq!((said[0].item, said[0].of, said[0].done), (0, 2, 0));
    assert_eq!(said[0].source, "copernicus-dem");
    assert_eq!(done.layers, vec!["relief".to_string()]);
    assert!(done.credits[0].contains("produced using Copernicus WorldDEM-30"));
    assert!(done.files.contains(&"data/elevation.asc".to_string()));
    assert!(done.files.contains(&"data/landcover.asc".to_string()));
    assert_eq!((done.downloaded_files, done.from_cache), (2, 0));
    let _ = std::fs::remove_dir_all(&tmp);
}

/// What a model made from a place has: its own place block (with the .prj and origin keys an
/// import's record does not write) and nothing else.
fn place_block_for(region: &Region, patch_size_m: f64, extra: &str) -> String {
    let g = region.patch_grid(patch_size_m).unwrap();
    let e = g.envelope;
    format!(
        "[engine]\nkind = \"native\"\n\n[landscape.place]\ncrs = \"WGS 84 / UTM zone {z}{n}\"\nzone = {z}\n\
south = {s}\npatch_size_m = {p}\nwidth = {w}\nheight = {h}\nmin_pxcor = 0\nmin_pycor = 0\n\
envelope = [{a}, {b}, {c}, {d}]\nprj = \"data/place.prj\"\n{extra}",
        z = g.zone,
        n = if g.south { "S" } else { "N" },
        s = g.south,
        p = patch_size_m,
        w = g.width,
        h = g.height,
        a = e.min_x,
        b = e.max_x,
        c = e.min_y,
        d = e.max_y,
    )
}

fn elevation_only() -> Want {
    Want {
        elevation: true,
        land_cover: false,
        waterways: false,
        roads: false,
        lakes: false,
    }
}

#[test]
fn elevation_goes_into_an_open_model_beside_the_place_it_already_has() {
    use logos_geo::place::import::{Options, run};
    let region = Region::centered(10.016, 40.988, 1500.0, 1000.0).unwrap();
    let dem = sources::dem_tiles_for(SourceId::CopernicusDemGlo30, region.bbox());
    let transport = Local {
        files: HashMap::from([(dem[0].url.clone(), fixture())]),
        answer: Vec::new(),
        gets: Mutex::new(0),
    };
    let tmp = std::env::temp_dir().join(format!("logos-geo-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let folder = tmp.join("model");
    std::fs::create_dir_all(folder.join("data")).unwrap();
    std::fs::write(folder.join("data").join("place.prj"), "PRJ").unwrap();
    std::fs::write(
        folder.join("logos.toml"),
        place_block_for(&region, 30.0, ""),
    )
    .unwrap();
    let opts = Options {
        region: &region,
        patch_size_m: 30.0,
        want: elevation_only(),
        approved: &[SourceId::CopernicusDemGlo30],
        folder: &folder,
        cache: &tmp.join("cache"),
        limits: Limits::default(),
    };
    run(&opts, &transport, &AtomicBool::new(false), |_| {}).unwrap();
    let text = std::fs::read_to_string(folder.join("logos.toml")).unwrap();
    let doc: toml_edit::DocumentMut = text.parse().unwrap();
    assert!(text.contains("[engine]"));
    let place = doc["landscape"]["place"].as_table().unwrap();
    assert_eq!(place["prj"].as_str(), Some("data/place.prj"), "{text}");
    assert_eq!(place["min_pxcor"].as_integer(), Some(0));
    assert!(place.contains_key("written") && place.contains_key("sources"));
    assert_eq!(
        std::fs::read_to_string(folder.join("data").join("place.prj")).unwrap(),
        "PRJ"
    );
    let d = logos_geo::place::open::Descriptor::read(&folder).unwrap();
    let relief = d.layers.iter().find(|l| l.name == "relief").unwrap();
    assert_eq!(relief.basis.as_deref(), Some("observed"));
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn elevation_the_caller_fetched_itself_needs_no_press_and_no_tile_from_the_network() {
    use logos_geo::place::fetch::{Fetched, sha256_hex};
    use logos_geo::place::import::{Options, run, run_with_dem};
    let region = Region::centered(10.016, 40.988, 1500.0, 1000.0).unwrap();
    // A transport that has nothing: any request it gets is a failure.
    let transport = Local {
        files: HashMap::new(),
        answer: Vec::new(),
        gets: Mutex::new(0),
    };
    let tmp = std::env::temp_dir().join(format!("logos-geo-own-dem-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let folder = tmp.join("model");
    std::fs::create_dir_all(folder.join("data")).unwrap();
    std::fs::write(folder.join("data").join("place.prj"), "PRJ").unwrap();
    std::fs::write(
        folder.join("logos.toml"),
        place_block_for(&region, 30.0, ""),
    )
    .unwrap();
    let bytes = fixture();
    let tile = tmp.join("own.tif");
    std::fs::write(&tile, &bytes).unwrap();
    let own = Fetched {
        source: SourceId::CopernicusDemGlo30,
        url: "https://dem.example.invalid/area.tif".into(),
        file_name: "own.tif".into(),
        path: tile,
        bytes: bytes.len() as u64,
        sha256: sha256_hex(&bytes),
        from_cache: false,
        fetched_unix: 1,
    };
    let opts = Options {
        region: &region,
        patch_size_m: 30.0,
        want: elevation_only(),
        // No press is approved: the tile was not asked of the network.
        approved: &[],
        folder: &folder,
        cache: &tmp.join("cache"),
        limits: Limits::default(),
    };
    // Without the file in hand the press is still required.
    let err = run(&opts, &transport, &AtomicBool::new(false), |_| {}).unwrap_err();
    assert!(err.to_string().contains("press wasn't approved"), "{err}");
    let report = run_with_dem(&opts, &[own], &transport, &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(*transport.gets.lock().unwrap(), 0);
    assert!(folder.join("data").join("elevation.asc").exists());
    assert_eq!(report.layers, vec!["relief".to_string()]);
    let text = std::fs::read_to_string(folder.join("logos.toml")).unwrap();
    assert!(text.contains("dem.example.invalid"), "{text}");
    let dict =
        std::fs::read_to_string(folder.join("data").join("elevation.dictionary.toml")).unwrap();
    assert!(dict.contains("dem.example.invalid"), "{dict}");
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn the_data_box_is_the_patch_grids_corners_in_degrees() {
    let region = Region::centered(10.016, 40.988, 1500.0, 1000.0).unwrap();
    let b = logos_geo::place::import::data_bbox(&region, 30.0).unwrap();
    let r = region.bbox();
    assert!(b.min_x <= r.min_x && b.max_x >= r.max_x && b.min_y <= r.min_y && b.max_y >= r.max_y);
    assert!(b.max_x - b.min_x < 0.05 && b.max_y - b.min_y < 0.05);
}

#[test]
fn what_cannot_be_written_is_refused_before_anything_is_downloaded() {
    use logos_geo::place::import::{Options, run};
    let region = Region::centered(10.016, 40.988, 1500.0, 1000.0).unwrap();
    let dem = sources::dem_tiles_for(SourceId::CopernicusDemGlo30, region.bbox());
    let transport = Local {
        files: HashMap::from([(dem[0].url.clone(), fixture())]),
        answer: Vec::new(),
        gets: Mutex::new(0),
    };
    let tmp = std::env::temp_dir().join(format!("logos-geo-refuse-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let folder = tmp.join("model");
    std::fs::create_dir_all(&folder).unwrap();
    let opts = Options {
        region: &region,
        patch_size_m: 30.0,
        want: elevation_only(),
        approved: &[SourceId::CopernicusDemGlo30],
        folder: &folder,
        cache: &tmp.join("cache"),
        limits: Limits::default(),
    };
    let try_with = |toml: &str, says: &str| {
        std::fs::write(folder.join("logos.toml"), toml).unwrap();
        let err = run(&opts, &transport, &AtomicBool::new(false), |_| {})
            .unwrap_err()
            .to_string();
        assert!(err.contains(says), "{err}");
        assert_eq!(*transport.gets.lock().unwrap(), 0, "nothing was downloaded");
        assert!(!folder.join("data").exists(), "nothing was written");
        assert_eq!(
            std::fs::read_to_string(folder.join("logos.toml")).unwrap(),
            toml
        );
    };
    // A logos.toml that doesn't parse is refused before anything is fetched or written.
    try_with("[landscape\nbroken", "logos.toml");
    // A model whose world is another size.
    let other = Region::centered(10.016, 40.988, 3000.0, 1000.0).unwrap();
    try_with(
        &place_block_for(&other, 30.0, ""),
        "not the grid of the area",
    );
    try_with(
        &place_block_for(&region, 60.0, ""),
        "not the grid of the area",
    );
    // A relief layer from the user's own file is left alone.
    let own = place_block_for(
        &region,
        30.0,
        "\n[landscape.layers.relief]\nkind = \"relief\"\nfile = \"data/mine.asc\"\n",
    );
    try_with(&own, "already has a relief layer from data/mine.asc");
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn a_region_that_cannot_be_one_world_is_refused_at_once() {
    use logos_geo::place::dto::{Layers, RegionSpec, summary};
    // Across the 180 degree line: a box there is refused, not read as 360 degrees wide.
    let across = RegionSpec::Corners {
        a: "-17, 179.9".into(),
        b: "-16, -179.9".into(),
    };
    let e = across.region().unwrap_err().to_string();
    assert!(e.contains("degrees wide"), "{e}");
    let polar = RegionSpec::Bounds {
        west: 10.0,
        south: 84.5,
        east: 11.0,
        north: 84.9,
    };
    assert!(polar.region().unwrap_err().to_string().contains("latitude"));
    // Millimeter patches over a real area: refused before the area is worked out patch by patch.
    let big = RegionSpec::Corners {
        a: "0, 0".into(),
        b: "1, 1".into(),
    };
    let e = summary(&big, 1.0, Layers::default())
        .unwrap_err()
        .to_string();
    assert!(e.contains("Pick a smaller area or bigger patches"), "{e}");
    assert!(summary(&big, 100.0, Layers::default()).is_ok());
}

#[test]
fn an_open_models_own_grid_is_the_area_its_data_are_made_for() {
    use logos_geo::place::dto::spec_of_model;
    let tmp = std::env::temp_dir().join(format!("logos-geo-ofmodel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    // Near a zone edge, in the south, and with patch sizes that are not round in the zone.
    for (lon, lat, w, h, patch) in [
        (10.016, 40.988, 1500.0, 1000.0, 30.0),
        (11.99, 48.2, 20000.0, 15000.0, 100.0),
        (18.4, -33.9, 9000.0, 7000.0, 45.0),
        (-114.0, 48.5, 5000.0, 5000.0, 7.5),
    ] {
        let region = Region::centered(lon, lat, w, h).unwrap();
        std::fs::write(tmp.join("logos.toml"), place_block_for(&region, patch, "")).unwrap();
        let g = region.patch_grid(patch).unwrap();
        let (spec, p) = spec_of_model(&tmp).unwrap_or_else(|e| panic!("{lon},{lat}: {e}"));
        let back = spec.region().unwrap().patch_grid(p).unwrap();
        assert_eq!(
            (back.width, back.height, back.zone, back.envelope),
            (g.width, g.height, g.zone, g.envelope),
            "{lon},{lat}"
        );
    }
    // No place: refused in words.
    std::fs::write(tmp.join("logos.toml"), "[engine]\nkind = \"native\"\n").unwrap();
    assert!(
        spec_of_model(&tmp)
            .unwrap_err()
            .to_string()
            .contains("no real place")
    );
    let _ = std::fs::remove_dir_all(&tmp);
}
