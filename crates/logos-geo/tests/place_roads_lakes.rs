//! Roads and lakes through the real-places path: the named presses, the cache, the files
//! written and the notices. A mock transport answers the Overpass queries; no network.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use logos_geo::io::{read_ascii_grid, read_geojson};
use logos_geo::place::fetch::{FetchError, Progress, Transport, Want, fetch, plan};
use logos_geo::place::grid::Resampling;
use logos_geo::place::osm::{lakes_to_geojson, roads_to_geojson};
use logos_geo::place::region::Region;
use logos_geo::place::sources::SourceId;
use logos_geo::place::world::{WorldInputs, write_world};

struct Overpass {
    roads: Vec<u8>,
    lakes: Vec<u8>,
    posts: Mutex<Vec<String>>,
}

impl Transport for Overpass {
    fn head(&self, _: &str) -> Result<Option<u64>, FetchError> {
        Err(FetchError::Other("no tiles were asked for".into()))
    }
    fn get(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        Err(FetchError::Other("no tiles were asked for".into()))
    }
    fn post(&self, _: &str, form: &str, ua: &str) -> Result<Vec<u8>, FetchError> {
        assert_eq!(ua, "Logos");
        self.posts.lock().unwrap().push(form.to_string());
        // The query is url-encoded: tell the two by what they name.
        Ok(if form.contains("highway") {
            self.roads.clone()
        } else {
            self.lakes.clone()
        })
    }
}

fn answers(region: &Region) -> (Vec<u8>, Vec<u8>) {
    // A road across the middle of the area, west to east, and a lake in its northwest.
    let b = region.bbox();
    let (cx, cy) = ((b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0);
    let (w, e) = (b.min_x - 0.01, b.max_x + 0.01);
    let roads = serde_json::json!({"elements":[
        {"type":"way","id":1,"tags":{"highway":"secondary","name":"Lake Road"},
         "geometry":[{"lon":w,"lat":cy},{"lon":e,"lat":cy}]}]});
    let (x0, x1) = (
        b.min_x + (cx - b.min_x) * 0.2,
        b.min_x + (cx - b.min_x) * 0.8,
    );
    let (y0, y1) = (cy + (b.max_y - cy) * 0.3, cy + (b.max_y - cy) * 0.8);
    let p = |lon: f64, lat: f64| serde_json::json!({"lon": lon, "lat": lat});
    let lakes = serde_json::json!({"elements":[
        {"type":"way","id":2,"tags":{"natural":"water","water":"lake","name":"Bowman"},
         "geometry":[p(x0,y0),p(x1,y0),p(x1,y1),p(x0,y1),p(x0,y0)]}]});
    (
        roads.to_string().into_bytes(),
        lakes.to_string().into_bytes(),
    )
}

const WANT: Want = Want {
    elevation: false,
    land_cover: false,
    waterways: false,
    roads: true,
    lakes: true,
};

#[test]
fn roads_and_lakes_are_named_presses_fetched_cached_and_written_with_odbl_notices() {
    let region = Region::centered(-114.0, 48.5, 3000.0, 2000.0).unwrap();
    let (roads, lakes) = answers(&region);
    let t = Overpass {
        roads,
        lakes,
        posts: Mutex::new(Vec::new()),
    };

    let plan = plan(region.bbox(), WANT, &t).unwrap();
    assert!(
        t.posts.lock().unwrap().is_empty(),
        "planning sends no query"
    );
    let presses = plan.presses();
    assert_eq!(
        presses.iter().map(|p| p.name).collect::<Vec<_>>(),
        vec![
            "OpenStreetMap roads",
            "OpenStreetMap lakes and water bodies"
        ]
    );
    assert!(presses[0].license.contains("ODbL") && presses[0].host.starts_with("overpass-api.de"));
    assert_eq!(presses[0].size_text(), "size not given (1 request)");

    // Pressing only the roads fetches only the roads.
    let tmp = std::env::temp_dir().join(format!("logos-geo-roads-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let only_roads = plan.approve(&[SourceId::OsmRoads]);
    let got = fetch(
        &only_roads,
        &tmp.join("cache"),
        &t,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(t.posts.lock().unwrap().len(), 1);

    // Then both: the roads come from the cache, the lakes are fetched.
    let all = plan.approve(&plan.sources());
    let got = fetch(
        &all,
        &tmp.join("cache"),
        &t,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert_eq!(t.posts.lock().unwrap().len(), 2);
    assert!(got[0].from_cache && !got[1].from_cache);

    let roads_json = roads_to_geojson(&std::fs::read(&got[0].path).unwrap()).unwrap();
    let lakes_json = lakes_to_geojson(&std::fs::read(&got[1].path).unwrap()).unwrap();
    let grid = region.patch_grid(50.0).unwrap();
    let data = tmp.join("model").join("data");
    let prov = write_world(
        &data,
        &WorldInputs {
            grid: &grid,
            elevation: None,
            elevation_method: Resampling::Bilinear,
            land_cover: None,
            waterways_geojson: None,
            rivers_grid: false,
            roads_geojson: Some(&roads_json),
            lakes_geojson: Some(&lakes_json),
            fetched: &got,
        },
        None,
    )
    .unwrap();

    assert_eq!(
        read_geojson(&data.join("roads.geojson"))
            .unwrap()
            .features
            .len(),
        1
    );
    assert_eq!(
        read_geojson(&data.join("lakes.geojson"))
            .unwrap()
            .features
            .len(),
        1
    );
    let d = read_ascii_grid(&data.join("road-distance.asc")).unwrap();
    // The road runs along the middle; the two rows beside it are within half a patch (25 m)
    // of it, and the northern and southern edges are about 1 km away.
    let (mid, col) = (grid.height as i64 / 2, grid.width as i64 / 2);
    let near = d
        .value(col, mid)
        .unwrap()
        .min(d.value(col, mid - 1).unwrap());
    assert!(near <= 50.0, "{near}");
    assert!(d.value(0, 0).unwrap() > 900.0 && d.value(0, grid.height as i64 - 1).unwrap() > 900.0);
    let m = read_ascii_grid(&data.join("lakes.asc")).unwrap();
    let wet = m.values.iter().filter(|v| **v == 1.0).count();
    assert!(wet > 100, "{wet}");
    assert_eq!(
        m.value(grid.width as i64 - 1, grid.height as i64 - 1),
        Some(0.0)
    );

    let notice = std::fs::read_to_string(data.join("ATTRIBUTION.md")).unwrap();
    assert!(notice.contains("OpenStreetMap roads") && notice.contains("OpenStreetMap lakes"));
    assert!(notice.contains("`road-distance.asc`") && notice.contains("`lakes.asc`"));
    assert!(notice.contains("OpenStreetMap contributors"));
    let toml = prov.to_toml();
    assert!(toml.contains("name = \"OpenStreetMap roads\"") && toml.contains(&got[1].sha256));
    for f in [
        "roads.geojson",
        "road-distance.asc",
        "lakes.geojson",
        "lakes.asc",
    ] {
        assert!(toml.contains(&format!("path = \"{f}\"")), "{f}");
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn a_cancel_between_roads_and_lakes_keeps_the_first_and_leaves_nothing_half_written() {
    let region = Region::centered(-114.0, 48.5, 3000.0, 2000.0).unwrap();
    let (roads, lakes) = answers(&region);
    let t = Overpass {
        roads,
        lakes,
        posts: Mutex::new(Vec::new()),
    };
    let plan = plan(region.bbox(), WANT, &t).unwrap();
    let tmp = std::env::temp_dir().join(format!("logos-geo-cancel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let cancel = AtomicBool::new(false);
    let err = fetch(
        &plan.approve(&plan.sources()),
        &tmp.join("cache"),
        &t,
        &cancel,
        |p| {
            if let Progress::Done { index: 0, .. } = p {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("cancelled after 1 of 2"));
    let kept: Vec<_> = std::fs::read_dir(tmp.join("cache").join("osm-roads"))
        .unwrap()
        .collect();
    assert_eq!(kept.len(), 1);
    assert!(!tmp.join("cache").join("osm-lakes").exists());
    assert!(!tmp.join("model").exists(), "no world folder was made");
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Roads another day than the lakes (or than the elevation): the second import adds its files
/// and keeps the first one's record, notice and hashes, so a later import still recognizes the
/// first one's files as its own and the credits stay whole.
#[test]
fn a_later_import_keeps_what_an_earlier_one_wrote_and_credited() {
    let region = Region::centered(-114.0, 48.5, 3000.0, 2000.0).unwrap();
    let (roads, lakes) = answers(&region);
    let roads_json = roads_to_geojson(&roads).unwrap();
    let lakes_json = lakes_to_geojson(&lakes).unwrap();
    let grid = region.patch_grid(50.0).unwrap();
    let tmp = std::env::temp_dir().join(format!("logos-geo-merge-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let data = tmp.join("data");
    let lakes_only = write_world(
        &data,
        &WorldInputs {
            grid: &grid,
            elevation: None,
            elevation_method: Resampling::Bilinear,
            land_cover: None,
            waterways_geojson: None,
            rivers_grid: false,
            roads_geojson: None,
            lakes_geojson: Some(&lakes_json),
            fetched: &[],
        },
        None,
    )
    .unwrap();
    let both = write_world(
        &data,
        &WorldInputs {
            grid: &grid,
            elevation: None,
            elevation_method: Resampling::Bilinear,
            land_cover: None,
            waterways_geojson: None,
            rivers_grid: false,
            roads_geojson: Some(&roads_json),
            lakes_geojson: None,
            fetched: &[],
        },
        Some(&lakes_only),
    )
    .unwrap();
    let paths: Vec<&str> = both.written.iter().map(|w| w.path.as_str()).collect();
    for f in [
        "lakes.geojson",
        "lakes.asc",
        "roads.geojson",
        "road-distance.asc",
    ] {
        assert!(paths.contains(&f), "{f} is missing from {paths:?}");
    }
    assert_eq!(paths.iter().filter(|p| **p == "ATTRIBUTION.md").count(), 1);
    let names: Vec<&str> = both.sources.iter().map(|s| sources_name(s.id)).collect();
    assert_eq!(
        names,
        vec![
            "OpenStreetMap lakes and water bodies",
            "OpenStreetMap roads"
        ]
    );
    let notice = std::fs::read_to_string(data.join("ATTRIBUTION.md")).unwrap();
    assert!(notice.contains("OpenStreetMap lakes") && notice.contains("OpenStreetMap roads"));
    // The lakes file the first import wrote is still the first import's: a third import may
    // rewrite it, and a changed file would be refused.
    let again = write_world(
        &data,
        &WorldInputs {
            grid: &grid,
            elevation: None,
            elevation_method: Resampling::Bilinear,
            land_cover: None,
            waterways_geojson: None,
            rivers_grid: false,
            roads_geojson: None,
            lakes_geojson: Some(&lakes_json),
            fetched: &[],
        },
        Some(&both),
    );
    assert!(again.is_ok(), "{again:?}");
    let _ = std::fs::remove_dir_all(&tmp);
}

fn sources_name(id: SourceId) -> &'static str {
    logos_geo::place::sources::info(id).name
}
