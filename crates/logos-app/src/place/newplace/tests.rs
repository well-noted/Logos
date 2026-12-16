use super::*;
use logos_geo::place::open::Descriptor;
use logos_geo::place::region::utm_wkt;
use std::sync::Arc;
use std::time::Duration;

use logos_nlogox::Nlogox;
use logos_nlogox::widgets::WidgetData;
use logos_project::EngineKind;
use serde_json::Value as Json;

#[test]
fn name_the_world_names_it_once_and_keeps_a_name_it_has() {
    let dir = tempfile::tempdir().unwrap();
    let toml = dir.path().join("logos.toml");
    std::fs::write(
        &toml,
        "[project]
model = \"m.nlogox\"

[landscape.place]
width = 3
",
    )
    .unwrap();
    name_the_world(dir.path(), None).unwrap();
    assert!(
        std::fs::read_to_string(&toml)
            .unwrap()
            .contains("name = \"My place\"")
    );
    // No name given: the one it has stays.
    name_the_world(dir.path(), Some("  ")).unwrap();
    assert!(
        std::fs::read_to_string(&toml)
            .unwrap()
            .contains("name = \"My place\"")
    );
    name_the_world(dir.path(), Some("Penàguila")).unwrap();
    let text = std::fs::read_to_string(&toml).unwrap();
    assert!(
        text.contains("name = \"Penàguila\"") && !text.contains("My place"),
        "{text}"
    );
    assert!(text.contains("width = 3"), "the place stays");
}

use crate::session::{ChooseEngine, Emit, Sessions, StartNetLogo};

/// Phoenix, about 9.3 km by 11.1 km, in UTM zone 12.
const PHOENIX: PlaceArea = PlaceArea {
    west: -112.1,
    south: 33.4,
    east: -112.0,
    north: 33.5,
};

fn dir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn sessions(engine: EngineKind, start_netlogo: StartNetLogo) -> Arc<Sessions> {
    let native = Arc::new(logos_native_bridge::start().expect("the native bridge"));
    let emit: Emit = Arc::new(|_: &str, _: Json| {});
    let choose: ChooseEngine = Arc::new(move |_: &Path| engine);
    Sessions::new(native, None, choose, start_netlogo, emit)
}

fn native() -> Arc<Sessions> {
    sessions(
        EngineKind::Native,
        Arc::new(|| Err("NetLogo isn't installed".into())),
    )
}

fn setup_index(view: &ModelView) -> usize {
    view.widgets
        .iter()
        .position(|w| {
            matches!(&w.data, WidgetData::Button { forever: false, source, .. }
                if source.trim() == "setup")
        })
        .expect("the setup button")
}

fn numbers(text: &str) -> Vec<f64> {
    text.trim_matches(|c| c == '[' || c == ']' || c == ' ')
        .split_whitespace()
        .map(|n| n.parse().unwrap())
        .collect()
}

#[test]
fn grid_numbers_for_a_known_box() {
    let s = summarize(&PHOENIX, 30.0).unwrap();
    assert_eq!((s.utm_zone, s.south), (12, false));
    // The grid is the region's own, snapped to multiples of the patch size.
    let grid = Region::rectangle(-112.1, 33.4, -112.0, 33.5)
        .unwrap()
        .patch_grid(30.0)
        .unwrap();
    assert_eq!((s.columns, s.rows), (grid.width, grid.height));
    assert_eq!(s.patches, s.columns * s.rows);
    assert_eq!(s.envelope[0] % 30.0, 0.0);
    assert_eq!(s.envelope[2] % 30.0, 0.0);
    assert_eq!(s.envelope[1] - s.envelope[0], s.columns as f64 * 30.0);
    assert_eq!(s.envelope[3] - s.envelope[2], s.rows as f64 * 30.0);
    // 0.1 degree of longitude at 33.45 N is 9.29 km and of latitude 11.07 km.
    assert!((300..=315).contains(&s.columns), "{}", s.columns);
    assert!((365..=375).contains(&s.rows), "{}", s.rows);
    assert!((100.0..110.0).contains(&s.area_km2), "{}", s.area_km2);
    assert_eq!(s.size_class, "runs well");
    // The corners are on the box's edges, a little outside them (the grid covers the box).
    let [sw, se, ne, nw] = s.grid_lon_lat;
    assert!(sw[0] <= -112.1 + 1e-3 && sw[1] <= 33.4 + 1e-3, "{sw:?}");
    assert!(ne[0] >= -112.0 - 1e-3 && ne[1] >= 33.5 - 1e-3, "{ne:?}");
    assert!(se[0] > sw[0] && nw[1] > sw[1]);
    // The size classes.
    assert_eq!(summarize(&PHOENIX, 15.0).unwrap().size_class, "slow");
    assert_eq!(class_word(1_000_001), "too many");
    println!(
        "PHOENIX30 {} x {} area {} env {:?}",
        s.columns, s.rows, s.area_km2, s.envelope
    );
}

#[test]
fn the_summary_refuses_what_cannot_be_a_world() {
    let bad = |a: PlaceArea, size: f64| summarize(&a, size).unwrap_err().message;
    let wide = PlaceArea {
        west: -118.0,
        south: 30.0,
        east: -111.0,
        north: 31.0,
    };
    assert!(bad(wide, 2000.0).contains("6 degrees"));
    let flipped = PlaceArea {
        west: -112.0,
        south: 33.4,
        east: -112.1,
        north: 33.5,
    };
    assert!(!bad(flipped, 30.0).is_empty());
    let polar = PlaceArea {
        west: 0.0,
        south: 80.0,
        east: 1.0,
        north: 85.0,
    };
    assert!(bad(polar, 30.0).contains("84"));
    let over = PlaceArea {
        west: 179.0,
        south: 0.0,
        east: 181.0,
        north: 1.0,
    };
    assert!(bad(over, 30.0).contains("antimeridian"));
    assert!(bad(PHOENIX, 0.0).contains("above zero"));
    assert!(bad(PHOENIX, f64::NAN).contains("above zero"));
    // Six degrees at 30 m is far over a million patches: refused before a grid is built.
    let big = PlaceArea {
        west: -115.0,
        south: 30.0,
        east: -109.0,
        north: 36.0,
    };
    assert!(bad(big, 30.0).contains("patches bigger"));
    // The same box at 2 km is a fine world.
    assert!(summarize(&big, 2000.0).unwrap().patches < 1_000_000);
}

#[test]
fn the_written_model_parses_and_opens_with_w_by_h_patches() {
    let d = dir();
    let path = d.path().join("Phoenix.nlogox");
    let w = write_new_place(&path, &PHOENIX, 30.0).unwrap();
    let s = summarize(&PHOENIX, 30.0).unwrap();
    assert_eq!((w.width, w.height), (s.columns, s.rows));
    // It parses, and the view has the grid's size with the origin in the corner.
    let text = std::fs::read_to_string(&path).unwrap();
    Nlogox::parse(text).expect("parses");
    // logos.toml and the .prj are beside it, and Descriptor::read reads the place.
    let desc = Descriptor::read(d.path()).expect("logos.toml reads");
    assert_eq!(desc.name.as_deref(), Some("Phoenix"));
    assert_eq!(desc.place.width as u64, s.columns);
    assert_eq!(desc.place.height as u64, s.rows);
    assert_eq!(desc.place.patch_size_m, 30.0);
    assert_eq!(desc.place.envelope, Some(s.envelope));
    assert_eq!(desc.place.crs.as_deref(), Some("WGS 84 / UTM zone 12N"));
    let prj = std::fs::read_to_string(d.path().join("data/place.prj")).unwrap();
    assert_eq!(prj, utm_wkt(12, false));
    // It opens on the native engine with W x H patches.
    let sessions = native();
    let opened = sessions.open(&path).expect("open");
    assert_eq!(opened.engine, "native");
    assert!(opened.errors.is_empty(), "{:?}", opened.errors);
    let world = opened.widgets.iter().find_map(|w| match &w.data {
        WidgetData::View {
            min_pxcor,
            max_pxcor,
            min_pycor,
            max_pycor,
            wrap_x,
            wrap_y,
            ..
        } => Some((
            *min_pxcor, *max_pxcor, *min_pycor, *max_pycor, *wrap_x, *wrap_y,
        )),
        _ => None,
    });
    let (x0, x1, y0, y1, wx, wy) = world.expect("a view");
    assert_eq!((x0, y0), (0, 0));
    assert_eq!((x1 as u64 + 1, y1 as u64 + 1), (s.columns, s.rows));
    assert!(!wx && !wy);
    let n = sessions
        .observe(opened.id, &["count patches".into()])
        .unwrap();
    assert_eq!(
        n["values"][0]["text"].as_str().unwrap(),
        (s.columns * s.rows).to_string()
    );
    sessions.close(opened.id).unwrap();
}

#[test]
fn gis_world_envelope_after_setup_is_the_envelope() {
    let d = dir();
    let path = d.path().join("Place.nlogox");
    // A coarse world, so setup is quick.
    let w = write_new_place(&path, &PHOENIX, 500.0).unwrap();
    let sessions = native();
    let view = sessions.open(&path).expect("open");
    sessions.press_button(view.id, setup_index(&view)).unwrap();
    let obs = sessions
        .observe(view.id, &["gis:world-envelope".into()])
        .unwrap();
    assert_eq!(obs["values"][0]["ok"], true, "{obs}");
    let got = numbers(obs["values"][0]["text"].as_str().unwrap());
    assert_eq!(got, w.envelope.to_vec(), "{obs}");
    sessions.close(view.id).unwrap();
}

#[test]
fn refusals_leave_nothing_behind() {
    let d = dir();
    let path = d.path().join("A.nlogox");
    // Not a .nlogox, a missing folder, a box that is not a world.
    assert!(
        write_new_place(&d.path().join("A.nlogo"), &PHOENIX, 30.0)
            .unwrap_err()
            .message
            .contains(".nlogox")
    );
    assert!(write_new_place(&d.path().join("no/such/A.nlogox"), &PHOENIX, 30.0).is_err());
    let big = PlaceArea {
        west: -115.0,
        south: 30.0,
        east: -109.0,
        north: 36.0,
    };
    assert!(write_new_place(&path, &big, 30.0).is_err());
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
    // The file exists: refused, and the file is as it was.
    std::fs::write(&path, "mine").unwrap();
    let e = write_new_place(&path, &PHOENIX, 30.0).unwrap_err().message;
    assert!(e.contains("already exists"), "{e}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine");
    assert!(!d.path().join("logos.toml").exists() && !d.path().join("data").exists());
    std::fs::remove_file(&path).unwrap();
    // The folder already has a [landscape]: refused, and logos.toml is as it was.
    let toml = d.path().join("logos.toml");
    std::fs::write(&toml, "[landscape.world]\nname = \"other\"\n").unwrap();
    let e = write_new_place(&path, &PHOENIX, 30.0).unwrap_err().message;
    assert!(e.contains("already holds a place"), "{e}");
    assert_eq!(
        std::fs::read_to_string(&toml).unwrap(),
        "[landscape.world]\nname = \"other\"\n"
    );
    assert!(!path.exists() && !d.path().join("data").exists());
    // Another table is kept, and the place is added beside it.
    std::fs::write(&toml, "[engine]\nkind = \"native\"\n").unwrap();
    write_new_place(&path, &PHOENIX, 30.0).unwrap();
    let text = std::fs::read_to_string(&toml).unwrap();
    assert!(
        text.contains("[engine]") && text.contains("[landscape.place]"),
        "{text}"
    );
    assert!(Descriptor::read(d.path()).is_ok());
    // A second world in the same folder is refused.
    let e = write_new_place(&d.path().join("B.nlogox"), &PHOENIX, 30.0)
        .unwrap_err()
        .message;
    assert!(e.contains("already holds a place"), "{e}");
}

#[test]
fn a_name_with_cdata_end_parses_and_a_rollback_restores_logos_toml() {
    // `]]>` ends a CDATA section; a name holding it (not a legal file name on Windows, so the text is made
    // from the name directly) must still give a model that parses.
    let summary = summarize(&PHOENIX, 500.0).unwrap();
    Nlogox::parse(model_text(&summary, "A]]>B")).expect("parses with ]]> in the name");
    // A failed start puts back the logos.toml that was there and removes the new files.
    let d = dir();
    let toml = d.path().join("logos.toml");
    let original = "[engine]
kind = \"native\"
"
    .to_string();
    std::fs::write(&toml, &original).unwrap();
    let path = d.path().join("B.nlogox");
    let w = write_new_place(&path, &PHOENIX, 500.0).unwrap();
    assert!(
        std::fs::read_to_string(&toml)
            .unwrap()
            .contains("[landscape.place]")
    );
    remove(&w.created, w.original_toml.as_ref());
    assert_eq!(std::fs::read_to_string(&toml).unwrap(), original);
    assert!(!path.exists() && !d.path().join("data").exists());
    // The retry is then accepted.
    write_new_place(&path, &PHOENIX, 500.0).unwrap();
}

fn netlogo() -> StartNetLogo {
    Arc::new(|| {
        let installs = crate::netlogo::engine::find_installs(None);
        let install =
            crate::netlogo::engine::choose(&installs).ok_or("NetLogo 7.0.4 wasn't found")?;
        let jar = crate::netlogo::engine::bridge_jar().ok_or("the bridge jar wasn't found")?;
        let config = crate::netlogo::engine::run_config(&install.path, &install.version, jar, 0);
        logos_bridge_client::Bridge::spawn(&config)
            .map(Arc::new)
            .map_err(|e| e.to_string())
    })
}

/// A place model as the app makes it with real land data added: the blank place, its
/// elevation (written north up on the world's patches, one patch without data) and five years
/// of monthly rain, wired in by the same functions the app uses.
fn place_with_land_data(folder: &Path) -> (PathBuf, Written) {
    let path = folder.join("Place.nlogox");
    let w = write_new_place(&path, &PHOENIX, 500.0).unwrap();
    let mut asc = format!(
        "ncols {}\nnrows {}\nxllcorner {}\nyllcorner {}\ncellsize 500\nNODATA_value -9999\n",
        w.width, w.height, w.envelope[0], w.envelope[2]
    );
    for r in 0..w.height {
        let row: Vec<String> = (0..w.width)
            .map(|c| {
                if (r, c) == (0, 0) {
                    "-9999".to_string()
                } else {
                    format!("{}", 300.0 + 3.0 * c as f64 + 7.5 * r as f64)
                }
            })
            .collect();
        asc.push_str(&row.join(" "));
        asc.push('\n');
    }
    std::fs::write(folder.join("data/elevation.asc"), asc).unwrap();
    std::fs::create_dir_all(folder.join("data/series")).unwrap();
    let mut csv = String::from("date,value\n");
    for year in 2016..=2020 {
        for month in 1..=12 {
            let v = f64::from(year - 2000) * 1.5 + f64::from(month) * 10.25 + 0.125;
            csv.push_str(&format!("{year}-{month:02},{v}\n"));
        }
    }
    std::fs::write(folder.join("data/series/rain-monthly.csv"), csv).unwrap();
    std::fs::write(
        folder.join(logos_capabilities::rainmodel::NLS_FILE),
        logos_capabilities::rainmodel::generate_nls(),
    )
    .unwrap();
    let mut model = Nlogox::parse(std::fs::read_to_string(&path).unwrap()).unwrap();
    let code = model.code().unwrap();
    let with_elevation = crate::place::elevmodel::connect_code(&code);
    assert!(with_elevation.in_setup, "{:?}", with_elevation.note);
    let (code, in_setup) = logos_capabilities::rainmodel::call_in_setup(
        &logos_capabilities::rainmodel::include_in_code(&with_elevation.code),
    );
    assert!(in_setup);
    model.set_code(&code).unwrap();
    std::fs::write(&path, model.into_text()).unwrap();
    (path, w)
}

/// What a short run reports: the elevation patch by patch, the rain after setup, after two
/// `logos-set-rain` calls, the series' years and the error for a year it lacks.
fn short_run(sessions: &Arc<Sessions>, path: &Path, engine: &str) -> Vec<String> {
    let view = sessions.open(path).expect("open");
    assert_eq!(view.engine, engine);
    assert!(view.errors.is_empty(), "{:?}", view.errors);
    sessions.press_button(view.id, setup_index(&view)).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let mut out = Vec::new();
    let mut see = |reporter: &str| {
        let obs = sessions.observe(view.id, &[reporter.to_string()]).unwrap();
        assert_eq!(obs["values"][0]["ok"], true, "{reporter}: {obs}");
        out.push(obs["values"][0]["text"].as_str().unwrap().to_string());
    };
    see("map [ p -> [ elevation ] of p ] sort patches");
    see("[ rain ] of patch 0 0");
    see("logos-rain-first-year");
    see("logos-rain-last-year");
    see("logos-rain-of-year 2018");
    see("length logos-rain-series");
    see("first logos-rain-series");
    sessions.command(view.id, "logos-set-rain 2017").unwrap();
    see("[ rain ] of patch 1 1");
    sessions.command(view.id, "logos-set-rain 2020").unwrap();
    see("mean [ rain ] of patches");
    let e = sessions
        .command(view.id, "logos-set-rain 2030")
        .unwrap_err();
    out.push(e.message.clone());
    assert!(e.message.contains("covers 2016 to 2020"), "{}", e.message);
    sessions.close(view.id).unwrap();
    out
}

#[test]
fn a_place_model_with_land_data_opens_and_runs_on_the_native_engine() {
    let d = dir();
    let (path, w) = place_with_land_data(d.path());
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("landscape:") && !text.contains("extensions [ gis landscape"));
    let sessions = native();
    let run = short_run(&sessions, &path, "native");
    let elevation = numbers(&run[0]);
    assert_eq!(elevation.len() as u64, w.width * w.height);
    // `sort patches` runs from the top row, left to right: the file's first row is first.
    assert_eq!(elevation[0], -9999.0);
    assert_eq!(elevation[1], 303.0);
    assert_eq!(elevation[w.width as usize], 307.5);
    // 2020: the twelve months of 2020 at 20 * 1.5 + month * 10.25 + 0.125.
    assert_eq!(numbers(&run[1])[0], 12.0 * (30.0 + 0.125) + 10.25 * 78.0);
    assert_eq!((run[2].as_str(), run[3].as_str()), ("2016", "2020"));
    assert_eq!(run[5], "61");
    sessions.shutdown();
}

/// The rain plot draws a point per tick from the first one once the engine knows the plot, which it does when the
/// model opens with the plot in its file. A plot added to a model that is already open is not known to the engine until
/// the model is opened again; the plot says so (`plotWaitingText`).
#[test]
fn the_rain_plot_has_points_after_a_few_ticks() {
    let d = dir();
    let (path, _) = place_with_land_data(d.path());
    let mut model = Nlogox::parse(std::fs::read_to_string(&path).unwrap()).unwrap();
    crate::place::placeshow::show(&mut model, true, true).unwrap();
    std::fs::write(&path, model.into_text()).unwrap();
    let sessions = native();
    let view = sessions.open(&path).expect("open");
    assert!(view.errors.is_empty(), "{:?}", view.errors);
    sessions.press_button(view.id, setup_index(&view)).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    sessions.command(view.id, "repeat 3 [ go ]").unwrap();
    let plots = sessions.plots_now(view.id).unwrap().to_string();
    assert!(plots.contains("Rain over time"), "{plots}");
    assert!(
        plots.contains("\"points\":[["),
        "the plot has points: {plots}"
    );
    sessions.close(view.id).unwrap();
    sessions.shutdown();
}

/// The same model, opened by NetLogo 7.0.4 and by Logos, gives the same numbers.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn a_place_model_with_land_data_gives_the_same_numbers_on_netlogo_and_logos() {
    let d = dir();
    let (path, _) = place_with_land_data(d.path());
    let on_native = native();
    let ours = short_run(&on_native, &path, "native");
    on_native.shutdown();
    let on_netlogo = sessions(EngineKind::NetLogo, netlogo());
    let theirs = short_run(&on_netlogo, &path, "netlogo");
    on_netlogo.shutdown();
    println!("logos   {ours:?}\nnetlogo {theirs:?}");
    assert_eq!(ours.len(), theirs.len());
    for (a, b) in ours.iter().zip(&theirs) {
        assert_eq!(a, b);
    }
}

/// NetLogo itself opens the model, runs setup and reports the same envelope.
#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_opens_the_model_and_reports_the_envelope() {
    let d = dir();
    let path = d.path().join("Place.nlogox");
    let w = write_new_place(&path, &PHOENIX, 500.0).unwrap();
    let sessions = sessions(EngineKind::NetLogo, netlogo());
    let view = sessions.open(&path).expect("open on NetLogo");
    assert_eq!(view.engine, "netlogo");
    assert!(view.errors.is_empty(), "{:?}", view.errors);
    let n = sessions
        .observe(view.id, &["count patches".into()])
        .unwrap();
    assert_eq!(
        n["values"][0]["text"].as_str().unwrap(),
        (w.width * w.height).to_string()
    );
    sessions.press_button(view.id, setup_index(&view)).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let obs = sessions
        .observe(view.id, &["gis:world-envelope".into()])
        .unwrap();
    assert_eq!(obs["values"][0]["ok"], true, "{obs}");
    let got = numbers(obs["values"][0]["text"].as_str().unwrap());
    for (g, e) in got.iter().zip(w.envelope) {
        assert!((g - e).abs() < 1e-6, "{got:?} vs {:?}", w.envelope);
    }
    sessions.close(view.id).unwrap();
    sessions.shutdown();
}

// ---- the lake-and-road demo place: built the way the app builds a place ----

const DEMO: PlaceArea = PlaceArea {
    west: -114.045,
    south: 48.055,
    east: -114.0,
    north: 48.09,
};

/// Overpass answers made up for the demo: no network, the same geometry every time, in the
/// shape Overpass sends (`out geom`).
struct Made {
    roads: Vec<u8>,
    lakes: Vec<u8>,
}

impl logos_geo::place::fetch::Transport for Made {
    fn head(&self, _: &str) -> Result<Option<u64>, logos_geo::place::fetch::FetchError> {
        Err(logos_geo::place::fetch::FetchError::Other(
            "no tiles were asked for".into(),
        ))
    }
    fn get(&self, _: &str) -> Result<Vec<u8>, logos_geo::place::fetch::FetchError> {
        Err(logos_geo::place::fetch::FetchError::Other(
            "no tiles were asked for".into(),
        ))
    }
    fn post(
        &self,
        _: &str,
        form: &str,
        ua: &str,
    ) -> Result<Vec<u8>, logos_geo::place::fetch::FetchError> {
        assert_eq!(ua, "Logos");
        Ok(if form.contains("highway") {
            self.roads.clone()
        } else {
            self.lakes.clone()
        })
    }
}
impl logos_geo::place::download::FileTransport for Made {}

/// A ring of `n` points around (cx, cy) with the radius in UTM meters, as longitude and latitude.
fn ring(utm: &logos_geo::Crs, (cx, cy): (f64, f64), r: f64, n: usize) -> Vec<serde_json::Value> {
    let wgs = logos_geo::Crs::wgs84();
    (0..=n)
        .map(|i| {
            let a = (i % n) as f64 / n as f64 * std::f64::consts::TAU;
            let (lon, lat) = utm
                .transform(&wgs, cx + r * a.cos(), cy + r * 0.7 * a.sin())
                .unwrap();
            serde_json::json!({"lat": lat, "lon": lon})
        })
        .collect()
}

fn made_answers(utm: &logos_geo::Crs, envelope: [f64; 4]) -> Made {
    let [x0, x1, y0, y1] = envelope;
    let (w, h) = (x1 - x0, y1 - y0);
    let wgs = logos_geo::Crs::wgs84();
    let at = |fx: f64, fy: f64| {
        let (lon, lat) = utm.transform(&wgs, x0 + fx * w, y0 + fy * h).unwrap();
        serde_json::json!({"lat": lat, "lon": lon})
    };
    let lake_c = (x0 + 0.38 * w, y0 + 0.62 * h);
    let pond_c = (x0 + 0.8 * w, y0 + 0.2 * h);
    let lakes = serde_json::json!({"elements": [
        {"type": "relation", "id": 1, "tags": {"natural": "water", "water": "lake", "name": "Demo Lake"},
         "members": [
            {"type": "way", "ref": 11, "role": "outer", "geometry": ring(utm, lake_c, 0.26 * w, 32)},
            {"type": "way", "ref": 12, "role": "inner", "geometry": ring(utm, lake_c, 0.07 * w, 16)}]},
        {"type": "way", "id": 2, "tags": {"natural": "water", "water": "pond", "name": "Demo Pond"},
         "geometry": ring(utm, pond_c, 0.07 * w, 16)},
    ]});
    // The main road comes in from the west, bends north of the pond and leaves by the east;
    // the track starts from it and ends inside the area. The road starts 1 km outside the
    // area, so the patches at the western edge still know a road.
    let wx = -1000.0 / w;
    let roads = serde_json::json!({"elements": [
        {"type": "way", "id": 3, "tags": {"highway": "secondary", "name": "Lake Road", "ref": "MT 83"},
         "geometry": [at(wx, 0.3), at(0.45, 0.32), at(0.7, 0.45), at(1.0 + 1000.0 / w, 0.5)]},
        {"type": "way", "id": 4, "tags": {"highway": "track"},
         "geometry": [at(0.45, 0.32), at(0.5, 0.1), at(0.52, 0.0)]},
    ]});
    Made {
        roads: roads.to_string().into_bytes(),
        lakes: lakes.to_string().into_bytes(),
    }
}

/// Builds the demo: the blank place model, then the roads and lakes imported and connected, as
/// the app does it. Returns the model's path and the world's size.
fn build_demo(folder: &Path) -> (PathBuf, Written) {
    use logos_geo::place::dto::{ImportJob, Layers, import, spec_of_model};
    let path = folder.join("Lake and road.nlogox");
    let w = write_new_place(&path, &DEMO, 100.0).unwrap();
    let (spec, patch) = spec_of_model(folder).unwrap();
    let utm = spec
        .region()
        .unwrap()
        .patch_grid(patch)
        .unwrap()
        .crs()
        .unwrap();
    let t = made_answers(&utm, w.envelope);
    let cache = folder.join(".cache");
    let report = import(
        &ImportJob {
            spec: &spec,
            patch_size_m: patch,
            layers: Layers {
                roads: true,
                lakes: true,
                ..Layers::default()
            },
            approved: &["osm-roads".to_string(), "osm-lakes".to_string()],
            folder,
            cache: &cache,
            limits: logos_geo::place::download::Limits::default(),
        },
        &t,
        &std::sync::atomic::AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    let _ = std::fs::remove_dir_all(&cache);
    assert!(
        report.layers.contains(&"road-distance".to_string()),
        "{:?}",
        report.layers
    );
    assert!(
        report.layers.contains(&"lakes".to_string()),
        "{:?}",
        report.layers
    );
    assert_eq!(report.credits.len(), 2);
    let mut model = Nlogox::parse(std::fs::read_to_string(&path).unwrap()).unwrap();
    let edit =
        crate::place::roadlake::apply(&mut model, crate::place::roadlake::held(folder)).unwrap();
    assert!(edit.in_setup && edit.note.is_none(), "{:?}", edit.note);
    std::fs::write(&path, model.into_text()).unwrap();
    (path, w)
}

/// The world's two grids read back from the files: (road distance, lake flag), north row first.
fn demo_files(folder: &Path) -> (Vec<f64>, Vec<f64>) {
    let rd = logos_geo::io::read_ascii_grid(&folder.join("data/road-distance.asc")).unwrap();
    let lk = logos_geo::io::read_ascii_grid(&folder.join("data/lakes.asc")).unwrap();
    (rd.values, lk.values)
}

/// What the model reports after `setup`: the lake patches, the road patches, the shortest and
/// longest distance, and the distance and lake flag of two patches.
fn demo_run(sessions: &Arc<Sessions>, path: &Path) -> Vec<String> {
    let view = sessions.open(path).expect("open");
    assert!(view.errors.is_empty(), "{:?}", view.errors);
    sessions.press_button(view.id, setup_index(&view)).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let mut out = Vec::new();
    for reporter in [
        "count patches with [ lake? ]",
        "count patches with [ road? ]",
        "min [ road-distance ] of patches",
        "max [ road-distance ] of patches",
        "[ road-distance ] of patch 0 0",
        "map [ p -> ifelse-value [ lake? ] of p [ 1 ] [ 0 ] ] sort patches",
    ] {
        let obs = sessions.observe(view.id, &[reporter.to_string()]).unwrap();
        assert_eq!(obs["values"][0]["ok"], true, "{reporter}: {obs}");
        out.push(obs["values"][0]["text"].as_str().unwrap().to_string());
    }
    out
}

#[test]
fn the_lake_and_road_place_builds_end_to_end_and_the_model_reads_its_files() {
    let d = dir();
    let (path, w) = build_demo(d.path());
    let data = d.path().join("data");
    for f in [
        "road-distance.asc",
        "lakes.asc",
        "roads.geojson",
        "lakes.geojson",
        "road-distance.prj",
        "lakes.prj",
        "ATTRIBUTION.md",
    ] {
        assert!(data.join(f).is_file(), "{f}");
    }
    let notice = std::fs::read_to_string(data.join("ATTRIBUTION.md")).unwrap();
    assert!(notice.contains("OpenStreetMap roads") && notice.contains("OpenStreetMap lakes"));
    assert!(notice.contains("Open Database License"));
    let toml = std::fs::read_to_string(d.path().join("logos.toml")).unwrap();
    assert!(
        toml.contains("[landscape.layers.road-distance]")
            && toml.contains("[landscape.layers.lakes]"),
        "{toml}"
    );
    assert!(toml.contains("sha256"));
    let code = Nlogox::parse(std::fs::read_to_string(&path).unwrap())
        .unwrap()
        .code()
        .unwrap();
    for word in [
        "patches-own",
        "road-distance",
        "lake?",
        "to load-roads",
        "to load-lakes",
    ] {
        assert!(code.contains(word), "{word}");
    }
    let info = Nlogox::parse(std::fs::read_to_string(&path).unwrap())
        .unwrap()
        .info()
        .unwrap();
    assert!(info.contains("OpenStreetMap contributors"), "{info}");

    let (rd, lk) = demo_files(d.path());
    assert_eq!(rd.len() as u64, w.width * w.height);
    let lake_patches = lk.iter().filter(|v| **v == 1.0).count();
    let road_patches = rd.iter().filter(|v| **v <= 50.0).count();
    assert!(
        lake_patches > 100 && lake_patches < lk.len() / 2,
        "{lake_patches}"
    );
    assert!(road_patches > 20, "{road_patches}");
    let want = (lake_patches, road_patches);

    let on_native = native();
    let run = demo_run(&on_native, &path);
    on_native.shutdown();
    assert_eq!(numbers(&run[0]), vec![want.0 as f64], "lake patches");
    assert_eq!(numbers(&run[1]), vec![want.1 as f64], "road patches");
    assert_eq!(
        numbers(&run[2]),
        vec![rd.iter().cloned().fold(f64::MAX, f64::min)]
    );
    assert_eq!(
        numbers(&run[3]),
        vec![rd.iter().cloned().fold(f64::MIN, f64::max)]
    );
    // Patch 0 0 is the southwest corner: the last row, first column of the file.
    assert_eq!(
        numbers(&run[4]),
        vec![rd[((w.height - 1) * w.width) as usize]]
    );
    // Every patch's lake flag, in the model's order, is the file's flipped north to south.
    let flags = numbers(&run[5]);
    let (cols, rows) = (w.width as usize, w.height as usize);
    for r in 0..rows {
        for c in 0..cols {
            // `sort patches` runs by pycor descending then pxcor: the file's own order.
            assert_eq!(flags[r * cols + c], lk[r * cols + c], "row {r} column {c}");
        }
    }
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar"]
fn netlogo_compiles_the_lake_and_road_place_and_reports_the_same_numbers_as_logos() {
    let d = dir();
    let (path, _) = build_demo(d.path());
    let on_native = native();
    let ours = demo_run(&on_native, &path);
    on_native.shutdown();
    let on_netlogo = sessions(EngineKind::NetLogo, netlogo());
    let theirs = demo_run(&on_netlogo, &path);
    on_netlogo.shutdown();
    println!("logos   {:?}\nnetlogo {:?}", &ours[..5], &theirs[..5]);
    assert_eq!(ours, theirs);
}

/// Writes the demo into the folder named by `LOGOS_DEMO_OUT` (the folder's contents are the example).
#[test]
#[ignore = "writes examples/place-lake-and-road; run by hand with LOGOS_DEMO_OUT"]
fn write_the_lake_and_road_demo() {
    let out = PathBuf::from(std::env::var("LOGOS_DEMO_OUT").expect("LOGOS_DEMO_OUT"));
    assert!(
        !out.join("logos.toml").exists(),
        "{} is not empty",
        out.display()
    );
    std::fs::create_dir_all(&out).unwrap();
    build_demo(&out);
}
