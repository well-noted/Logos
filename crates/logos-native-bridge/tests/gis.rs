//! The `gis` extension's primitives that make datasets of agents and agents of datasets, store
//! datasets, project from other ellipsoids and fetch WMS pictures, on the native engine
//! (`prims/gis.rs`, `crates/logos-geo`), against NetLogo 7.0.4. Each case loads the datasets of
//! `crates/logos-geo/tests/gis/data` and reports what it made; stored datasets go to a folder of
//! their own and are loaded back, so a case shows what NetLogo reads from the files it wrote.
//! A small HTTP server on the loopback address stands in for a WMS server: it notes each
//! request and answers with `tests/data/gis/wms.png`, so the requests and the drawings are
//! compared too. NetLogo's answers are in `tests/data/gis.json`, its drawings in
//! `tests/data/gis/drawings`.
//!
//! To record again (needs NetLogo 7.0.4 and the bridge jar; `LOGOS_BRIDGE_JAR` names one):
//! `cargo test -p logos-native-bridge --test gis -- --ignored record`.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use logos_bridge_client::{Bridge, BridgeConfig};
use serde_json::{Value as Json, json};

mod recorded_on_windows;

/// A draw after the case's commands, to see that the generator is where NetLogo's is.
const DRAW: &str = "random 2147483647";

const CODE: &str = r#"extensions [ gis ]
globals [ points lines polygons elevation result other-result ]
breed [ cities city ]
cities-own [ name value class ]
turtles-own [ energy a-rather-long-variable-name a-rather-long-other-name ]
links-own [ weight ]
undirected-link-breed [ roads road ]
undirected-link-breed [ paths path ]
roads-own [ lanes ]
patches-own [ elev zid zname ]

to load
  clear-all
  random-seed 17
  gis:load-coordinate-system "DATA/utm33.prj"
  set points gis:load-dataset "DATA/points.shp"
  set lines gis:load-dataset "DATA/lines.shp"
  set polygons gis:load-dataset "DATA/polygons.shp"
  set elevation gis:load-dataset "DATA/elevation.asc"
  gis:set-world-envelope gis:envelope-union-of gis:envelope-of points gis:envelope-of polygons
end

; The same without a coordinate system: datasets are stored and read back as they are.
to load-plain
  clear-all
  random-seed 17
  set points gis:load-dataset "DATA/points.shp"
  set lines gis:load-dataset "DATA/lines.shp"
  set polygons gis:load-dataset "DATA/polygons.shp"
  set elevation gis:load-dataset "DATA/elevation.asc"
  gis:set-world-envelope gis:envelope-union-of gis:envelope-of points gis:envelope-of polygons
end

to some-turtles
  crt 3 [ setxy random-xcor random-ycor set energy who * 1.5 set a-rather-long-variable-name "x" ]
  create-cities 2 [ setxy random-xcor random-ycor set name (word "city" who) set value 2 set class [1 2] ]
  ask turtle 1 [ set energy "high" set label one-of turtles ]
end

to some-links
  ask turtle 0 [ create-path-with turtle 1 [ set weight 3 ] create-path-with turtle 2 ]
  ask turtle 3 [ create-road-with turtle 4 [ set lanes 2 set color red ] ]
end

to-report feature-values [ dataset ]
  report map [ f -> map [ n -> gis:property-value f n ] gis:property-names dataset ] gis:feature-list-of dataset
end

to-report feature-places [ dataset ]
  report map [ f -> map [ l -> map [ v -> gis:location-of v ] l ] gis:vertex-lists-of f ] gis:feature-list-of dataset
end

to-report about [ dataset ]
  report (list gis:shape-type-of dataset gis:property-names dataset gis:envelope-of dataset feature-values dataset feature-places dataset)
end

to-report about-raster [ raster ]
  report (list gis:width-of raster gis:height-of raster gis:envelope-of raster gis:minimum-of raster gis:maximum-of raster
    map [ c -> cell raster item 0 c item 1 c ] [ [0 0] [1 0] [0 1] [5 3] [39 29] ])
end

to-report cell [ raster x y ]
  report ifelse-value (x < gis:width-of raster and y < gis:height-of raster) [ gis:raster-value raster x y ] [ "outside" ]
end

to-report city-states
  report map [ t -> [ (list who breed name value class precision xcor 6 precision ycor 6 color heading size energy) ] of t ] sort turtles
end

to-report turtle-states
  report map [ t -> [ (list who precision xcor 6 precision ycor 6 color heading size energy label) ] of t ] sort turtles
end

to-report inside? [ feature ]
  report all? turtles [ gis:contained-by? self feature or gis:intersects? self feature ]
end
"#;

/// A case: its name, the commands, and the reporters.
type Case = (&'static str, &'static str, &'static [&'static str]);

const CASES: &[Case] = &[
    (
        "turtle-dataset",
        "load some-turtles set result gis:turtle-dataset turtles set other-result gis:turtle-dataset cities",
        &["about result", "about other-result"],
    ),
    (
        "link-dataset",
        "load some-turtles some-links set result gis:link-dataset links set other-result gis:link-dataset roads",
        &["about result", "about other-result"],
    ),
    (
        "patch-dataset",
        "load ask patches [ set elev pxcor * 2 + pycor / 4 ] ask patch 0 0 [ set elev \"x\" ] set result gis:patch-dataset elev",
        &[
            "about-raster result",
            "about-raster gis:patch-dataset pcolor",
        ],
    ),
    (
        "set-property-value",
        "load set result first gis:feature-list-of points gis:set-property-value result \"name\" \"renamed\" gis:set-property-value result \"VALUE\" 99",
        &[
            "map [ n -> gis:property-value result n ] gis:property-names points",
            "length gis:find-features points \"NAME\" \"renamed\"",
            "gis:property-value first gis:feature-list-of points \"VALUE\"",
            "gis:property-maximum points \"VALUE\"",
        ],
    ),
    (
        "set-property-value-number-to-text",
        "load gis:set-property-value first gis:feature-list-of points \"VALUE\" \"text\"",
        &[],
    ),
    (
        "set-property-value-text-to-number",
        "load gis:set-property-value first gis:feature-list-of points \"NAME\" 5",
        &[],
    ),
    (
        "set-property-value-missing",
        "load gis:set-property-value first gis:feature-list-of points \"NOPE\" 5",
        &[],
    ),
    (
        "store-shapefiles",
        "load-plain gis:set-property-value first gis:feature-list-of points \"NAME\" \"stored\" gis:store-dataset points \"OUT/points\" gis:store-dataset lines \"OUT/lines.shp\" gis:store-dataset polygons \"OUT/polygons.data\" some-turtles gis:store-dataset gis:turtle-dataset turtles \"OUT/turtles\" some-links gis:store-dataset gis:link-dataset links \"OUT/links\"",
        &[
            "about gis:load-dataset \"OUT/points.shp\"",
            "about gis:load-dataset \"OUT/lines.shp\"",
            "about gis:load-dataset \"OUT/polygons.shp\"",
            "about gis:load-dataset \"OUT/turtles.shp\"",
            "about gis:load-dataset \"OUT/links.shp\"",
            "file-exists? \"OUT/points.prj\"",
        ],
    ),
    (
        "store-projected",
        "load gis:store-dataset points \"OUT/projected\" gis:store-dataset elevation \"OUT/projected-grid\"",
        &[
            "file-exists? \"OUT/projected.prj\"",
            "file-exists? \"OUT/projected-grid.prj\"",
        ],
    ),
    (
        "store-geojson",
        "load-plain gis:store-dataset points \"OUT/points.geojson\" gis:store-dataset polygons \"OUT/polygons.json\"",
        &[
            "about gis:load-dataset \"OUT/points.geojson\"",
            "about gis:load-dataset \"OUT/polygons.json\"",
            "file-exists? \"OUT/points.prj\"",
        ],
    ),
    (
        "store-geojson-geographic",
        "load gis:set-coordinate-system WGS84 set result gis:load-dataset \"DATA/places-wgs84.shp\" gis:set-world-envelope gis:envelope-of result gis:store-dataset result \"OUT/places.geojson\"",
        &[
            "about gis:load-dataset \"OUT/places.geojson\"",
            "about result",
        ],
    ),
    (
        "store-rasters",
        "load-plain gis:store-dataset elevation \"OUT/elevation\" ask patches [ set elev pxcor * 2.123456789 + pycor ] gis:store-dataset gis:patch-dataset elev \"OUT/patches.asc\" set other-result gis:load-dataset \"OUT/elevation.asc\" set result gis:load-dataset \"OUT/patches.asc\"",
        &[
            "file-exists? \"OUT/elevation.prj\"",
            "about-raster other-result",
            "about-raster result",
        ],
    ),
    (
        "from-points",
        "load create-cities 1 [ set name \"before\" ] gis:create-turtles-from-points points cities [ set size 2 ]",
        &["count cities", "city-states", DRAW],
    ),
    (
        "from-points-no-commands",
        "load gis:create-turtles-from-points points turtles",
        &["count turtles", "turtle-states", DRAW],
    ),
    (
        "from-points-manual",
        "load gis:create-turtles-from-points-manual points turtles [[\"CLASS\" \"energy\"] [\"NAME\" \"label\"]] [ set size 3 ]",
        &["count turtles", "turtle-states", DRAW],
    ),
    (
        "from-points-manual-unknown",
        "load gis:create-turtles-from-points-manual points turtles [[\"CLASS\" \"nope\"]]",
        &[],
    ),
    (
        "from-points-not-points",
        "load gis:create-turtles-from-points polygons turtles",
        &[],
    ),
    (
        "inside-polygon",
        "load set result first gis:feature-list-of polygons gis:create-turtles-inside-polygon result turtles 7 [ set size 3 ]",
        &[
            "count turtles",
            "inside? result",
            "map [ t -> [ (list who color heading size) ] of t ] sort turtles",
            DRAW,
        ],
    ),
    (
        "inside-polygon-manual",
        "load set result item 1 gis:feature-list-of polygons gis:create-turtles-inside-polygon-manual result turtles 4 [[\"ZONE\" \"energy\"]] [ ]",
        &[
            "count turtles",
            "inside? result",
            "[energy] of turtles",
            DRAW,
        ],
    ),
    (
        "random-point-inside",
        "load set result first gis:feature-list-of polygons set other-result n-values 5 [ gis:random-point-inside result ] foreach other-result [ v -> crt 1 [ setxy item 0 gis:location-of v item 1 gis:location-of v ] ]",
        &["count turtles", "inside? result", DRAW],
    ),
    (
        "random-point-inside-places",
        "load set other-result n-values 5 [ gis:random-point-inside first gis:feature-list-of polygons ]",
        &["map [ v -> gis:location-of v ] other-result"],
    ),
    (
        "inside-polygon-places",
        "load gis:create-turtles-inside-polygon first gis:feature-list-of polygons turtles 7",
        &["map [ t -> [ (list xcor ycor) ] of t ] sort turtles"],
    ),
    (
        "random-point-inside-a-line",
        "load show gis:random-point-inside first gis:feature-list-of lines",
        &[],
    ),
    (
        "apply-coverages",
        "load (gis:apply-coverages polygons [\"ID\" \"ZONE\"] zid zname)",
        &[
            "map [ p -> [ (list zid zname) ] of p ] (list patch 0 0 patch -20 -15 patch 20 15 patch 3 -7 patch -5 9)",
            "count patches with [ is-number? zid and zid = zid ]",
        ],
    ),
    (
        "ellipsoid",
        "load",
        &[
            "gis:project-lat-lon 45.17 15.06",
            "gis:project-lat-lon-from-ellipsoid 45.17 15.06 6378137 298.257223563",
            "gis:project-lat-lon-from-ellipsoid 45.17 15.06 6378206.4 294.9786982",
            "gis:project-lat-lon-from-ellipsoid 45.17 15.06 6378137 0",
            "gis:project-lat-lon-from-ellipsoid 91 15.06 6378137 298.257223563",
            "gis:project-lat-lon-from-ellipsoid 45.17 181 6378137 298.257223563",
        ],
    ),
    (
        "ellipsoid-geographic",
        "load gis:set-coordinate-system \"GEOGCS[\\\"GCS_WGS_1984\\\",DATUM[\\\"D_WGS_1984\\\",SPHEROID[\\\"WGS_1984\\\",6378137.0,298.257223563]],PRIMEM[\\\"Greenwich\\\",0.0],UNIT[\\\"Degree\\\",0.0174532925199433]]\" gis:set-world-envelope [14 16 44 46]",
        &[
            "gis:project-lat-lon 45.17 15.06",
            "gis:project-lat-lon-from-ellipsoid 45.17 15.06 6378137 298.257223563",
            "gis:project-lat-lon-from-ellipsoid 45.17 15.06 6378206.4 294.9786982",
        ],
    ),
    (
        "set-coordinate-system-list",
        "load gis:set-coordinate-system [\"PROJCS\" \"WGS_1984_UTM_Zone_33N\" [\"GEOGCS\" \"GCS_WGS_1984\" [\"DATUM\" \"D_WGS_1984\" [\"SPHEROID\" \"WGS_1984\" 6378137.0 298.257223563]] [\"PRIMEM\" \"Greenwich\" 0.0] [\"UNIT\" \"Degree\" 0.0174532925199433]] [\"PROJECTION\" \"Transverse_Mercator\"] [\"PARAMETER\" \"False_Easting\" 500000.0] [\"PARAMETER\" \"False_Northing\" 0.0] [\"PARAMETER\" \"Central_Meridian\" 15.0] [\"PARAMETER\" \"Scale_Factor\" 0.9996] [\"PARAMETER\" \"Latitude_Of_Origin\" 0.0] [\"UNIT\" \"Meter\" 1.0]]",
        &[
            "gis:project-lat-lon 45.17 15.06",
            "gis:project-lat-lon 45.0 15.0",
        ],
    ),
    (
        "raster-world-envelope",
        "load",
        &[
            "gis:raster-world-envelope elevation 0 0",
            "gis:raster-world-envelope elevation 3 2",
            "(list gis:width-of elevation gis:height-of elevation gis:envelope-of elevation)",
        ],
    ),
    (
        "wms",
        "load gis:import-wms-drawing \"WMSURL/service?map=osm\" \"EPSG:32633\" \"OSM-WMS\" 0 export-world \"OUT/wms.csv\"",
        &[],
    ),
    (
        "wms-space",
        "load gis:import-wms-drawing \"WMSURL/service\" \"EPSG:32633\" \"OSM WMS\" 0",
        &[],
    ),
    (
        "wms-comma",
        "load gis:import-wms-drawing \"WMSURL/service\" \"EPSG:32633\" \"OSM,roads\" 0",
        &[],
    ),
    (
        "wms-transparent",
        "load gis:import-wms-drawing \"WMSURL/service\" \"EPSG:32633\" \"OSM-WMS\" 100 export-world \"OUT/wms-transparent.csv\"",
        &[],
    ),
    (
        "wms-transparency-out-of-range",
        "load gis:import-wms-drawing \"WMSURL/service\" \"EPSG:32633\" \"OSM-WMS\" 256",
        &[],
    ),
    (
        "wms-not-found",
        "load gis:import-wms-drawing \"WMSURL/missing\" \"EPSG:32633\" \"OSM-WMS\" 0",
        &[],
    ),
    ("myworld-no-server", "load show gis:myworld-layers", &[]),
];

/// A geographic coordinate system for `gis:set-coordinate-system`, as NetLogo code.
const WGS84: &str = r#""GEOGCS[\"GCS_WGS_1984\",DATUM[\"D_WGS_1984\",SPHEROID[\"WGS_1984\",6378137.0,298.257223563]],PRIMEM[\"Greenwich\",0.0],UNIT[\"Degree\",0.0174532925199433]]""#;

/// The files a case writes that are compared byte for byte, but for a `.dbf`'s date.
const STORED: &[(&str, &[&str])] = &[
    (
        "store-shapefiles",
        &[
            "points.shp",
            "points.shx",
            "points.dbf",
            "lines.shp",
            "lines.dbf",
            "polygons.shp",
            "polygons.dbf",
            "turtles.shp",
            "turtles.dbf",
            "links.shp",
            "links.dbf",
        ],
    ),
    ("store-geojson", &["points.geojson", "polygons.json"]),
    ("store-rasters", &["elevation.asc", "patches.asc"]),
];

/// A written file as the answer keeps it: text as it is, anything else in hexadecimal, a
/// `.dbf`'s date of writing left out.
fn stored(path: &Path) -> Json {
    let Ok(mut bytes) = std::fs::read(path) else {
        return Json::Null;
    };
    if path.extension().is_some_and(|e| e == "dbf") && bytes.len() > 4 {
        bytes[1..4].fill(0);
    }
    match String::from_utf8(bytes.clone()) {
        Ok(text) if !text.contains('\0') => Json::String(text),
        _ => Json::String(bytes.iter().map(|b| format!("{b:02x}")).collect()),
    }
}

/// The drawings the WMS cases write, compared pixel by pixel.
const DRAWINGS: &[&str] = &["wms.csv", "wms-transparent.csv"];

/// The gis datasets' folder, with forward slashes for NetLogo code.
fn geo_data() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../logos-geo/tests/gis/data")
        .display()
        .to_string()
        .replace('\\', "/")
}

fn model() -> String {
    let code = CODE.replace("DATA", &geo_data());
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<model version="NetLogo 7.0.4" snapToGrid="true">
  <code><![CDATA[{code}]]></code>
  <widgets>
    <view x="210" wrappingAllowedX="false" y="10" frameRate="30.0" minPycor="-15" height="124" showTickCounter="true" patchSize="4.0" fontSize="10" wrappingAllowedY="false" width="164" tickCounterLabel="ticks" maxPycor="15" updateMode="1" maxPxcor="20" minPxcor="-20"></view>
  </widgets>
  <info></info>
  <turtleShapes></turtleShapes>
  <linkShapes></linkShapes>
</model>
"#
    )
}

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/gis")
}

fn data_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/gis.json")
}

/// A WMS server on the loopback address: each request's path and query, noted, and
/// `wms.png` for `/service`, 404 for anything else.
struct Wms {
    url: String,
    requests: Arc<Mutex<Vec<String>>>,
}

fn wms_server() -> Wms {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let url = format!("http://{}", listener.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let noted = requests.clone();
    let png = std::fs::read(data_dir().join("wms.png")).expect("wms.png");
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            // The rest of the request's head.
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).is_err() || header.trim().is_empty() {
                    break;
                }
            }
            let target = line.split_whitespace().nth(1).unwrap_or("").to_string();
            noted.lock().unwrap().push(target.clone());
            let response = if target.starts_with("/service") {
                let mut r = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    png.len()
                )
                .into_bytes();
                r.extend_from_slice(&png);
                r
            } else {
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
            };
            let _ = stream.write_all(&response);
        }
    });
    Wms { url, requests }
}

/// Each case's answers on a bridge: each reporter's value or error, or the commands' error;
/// and the requests the WMS server had, one list per case.
fn answers(bridge: &Bridge, out: &Path) -> Json {
    let wms = wms_server();
    std::fs::create_dir_all(out).unwrap();
    let out_slashes = out.display().to_string().replace('\\', "/");
    let mut answers = serde_json::Map::new();
    let only = std::env::var("GIS_CASES").ok();
    for (name, commands, reporters) in CASES {
        if only
            .as_ref()
            .is_some_and(|o| !o.split(',').any(|c| c == *name))
        {
            continue;
        }
        wms.requests.lock().unwrap().clear();
        let ws = bridge.open_string(&model()).expect("open").workspace;
        let commands = commands
            .replace("OUT", &out_slashes)
            .replace("WMSURL", &wms.url)
            .replace("WGS84", WGS84)
            .replace("DATA", &geo_data());
        let answer = match bridge.command_with_timeout(ws, &commands, Duration::from_secs(60)) {
            Err(e) => {
                json!({ "error": e.to_string().replace(&out_slashes, "OUT").replace(&wms.url, "WMSURL") })
            }
            Ok(()) => {
                let reporters: Vec<String> = reporters
                    .iter()
                    .map(|r| r.replace("OUT", &out_slashes))
                    .collect();
                let observed = bridge
                    .call(
                        "workspace.observe",
                        json!({ "workspace": ws, "reporters": reporters }),
                        Duration::from_secs(60),
                    )
                    .expect("observe");
                let values: Vec<Json> = observed["values"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| match v.get("error") {
                        Some(e) => json!({ "error": e["message"] }),
                        None => v.clone(),
                    })
                    .collect();
                Json::Array(values)
            }
        };
        let requests = wms.requests.lock().unwrap().clone();
        let files: serde_json::Map<String, Json> = STORED
            .iter()
            .filter(|(case, _)| case == name)
            .flat_map(|(_, files)| files.iter())
            .map(|f| ((*f).to_string(), stored(&out.join(f))))
            .collect();
        answers.insert(
            (*name).into(),
            json!({ "answer": answer, "wms": requests, "files": files }),
        );
        let _ = bridge.dispose(ws);
    }
    Json::Object(answers)
}

#[test]
#[ignore = "needs NetLogo 7.0.4 and the bridge jar; writes tests/data/gis.json and tests/data/gis/drawings"]
fn record() {
    let home = logos_bridge_client::find_netlogo_home("7.0.4").expect("NetLogo 7.0.4");
    let jar = std::env::var_os("LOGOS_BRIDGE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../bridge/build/libs/logos-bridge-0.0.0.jar")
        });
    let bridge = Bridge::spawn(&BridgeConfig::new(home, "7.0.4", jar)).expect("the bridge");
    let out = std::env::temp_dir().join(format!("logos-gis-netlogo-{}", std::process::id()));
    let mut recorded = answers(&bridge, &out);
    // Some cases recorded again (`GIS_CASES`) go in with the others.
    if std::env::var_os("GIS_CASES").is_some()
        && let Ok(text) = std::fs::read_to_string(data_file())
    {
        let mut all: Json = serde_json::from_str(&text).unwrap();
        for (name, answer) in recorded.as_object().unwrap() {
            all[name] = answer.clone();
        }
        recorded = all;
    }
    std::fs::write(
        data_file(),
        serde_json::to_string_pretty(&recorded).unwrap() + "\n",
    )
    .unwrap();
    let drawings = data_dir().join("drawings");
    std::fs::create_dir_all(&drawings).unwrap();
    for file in DRAWINGS {
        if out.join(file).exists() {
            std::fs::copy(out.join(file), drawings.join(file)).expect(file);
        }
    }
    let _ = bridge.shutdown();
    let _ = std::fs::remove_dir_all(&out);
}

/// A drawing in a world file: its width, height and RGBA pixels.
fn drawing(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    use base64::Engine;
    let text = std::fs::read_to_string(path).ok()?;
    let line = text
        .lines()
        .find(|l| l.starts_with("\"data:image/png;base64,"))?;
    let data = line
        .trim_matches('"')
        .strip_prefix("data:image/png;base64,")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    Some((
        info.width,
        info.height,
        buffer[..info.buffer_size()].to_vec(),
    ))
}

/// The cases whose answers differ from NetLogo's, with the reason; checked to still differ,
/// so a fix shows.
const KNOWN: &[(&str, &str)] = &[
    (
        "random-point-inside-places",
        "the extension cuts a polygon into the Tinfour library's triangles, the native engine \
         into earcut's: the draws are the same, the points they make aren't",
    ),
    (
        "inside-polygon-places",
        "the same triangles: the turtles' colors and the draws after them match NetLogo's \
         (the inside-polygon case), their places don't",
    ),
];

/// The cases whose numbers went through a projection: the native engine's projections are
/// proj4rs's, the extension's are its own, and they agree to within 1e-5 patches (2.4 mm in
/// these cases' world), as `crates/logos-geo/tests/gis_match.rs` allows.
const PROJECTED: &[&str] = &[
    "ellipsoid",
    "set-coordinate-system-list",
    "store-geojson-geographic",
];

/// Whether two answers are the same, their numbers within `tolerance`.
fn same(a: &Json, b: &Json, tolerance: f64) -> bool {
    match (a, b) {
        (Json::Number(x), Json::Number(y)) => {
            (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() <= tolerance
        }
        (Json::Array(x), Json::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(a, b)| same(a, b, tolerance))
        }
        (Json::Object(x), Json::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| same(v, w, tolerance)))
        }
        _ => a == b,
    }
}

#[test]
fn gis_matches_netlogo() {
    let want: Json =
        serde_json::from_str(&std::fs::read_to_string(data_file()).expect("the recording"))
            .unwrap();
    let mut want = recorded_on_windows::here(want, &[]);
    // ESRI ASCII grids are written a line at a time, with the system's line ends.
    for case in want.as_object_mut().unwrap().values_mut() {
        if let Some(files) = case.get_mut("files").and_then(Json::as_object_mut) {
            for (name, text) in files.iter_mut() {
                if name.ends_with(".asc") {
                    *text = recorded_on_windows::text_file(text.take());
                }
            }
        }
    }
    let out = std::env::temp_dir().join(format!("logos-gis-native-{}", std::process::id()));
    let bridge = logos_native_bridge::start().expect("the native bridge");
    let got = answers(&bridge, &out);
    let mut differ = Vec::new();
    for (name, _, reporters) in CASES {
        let known = KNOWN.iter().any(|(n, _)| n == name);
        let tolerance = if PROJECTED.contains(name) { 1e-5 } else { 0.0 };
        if same(&got[name], &want[name], tolerance) == !known {
            continue;
        }
        if known {
            differ.push(format!("{name}: now matches NetLogo; take it out of KNOWN"));
            continue;
        }
        let (w, g) = (&want[name], &got[name]);
        for (file, content) in w["files"].as_object().into_iter().flatten() {
            if g["files"][file] != *content {
                differ.push(format!("{name}: {file} differs"));
            }
        }
        if w["wms"] != g["wms"] {
            differ.push(format!(
                "{name}: WMS requests\n  NetLogo: {}\n  native:  {}",
                w["wms"], g["wms"]
            ));
        }
        match (w["answer"].as_array(), g["answer"].as_array()) {
            (Some(w), Some(g)) => {
                for (i, r) in reporters.iter().enumerate() {
                    let null = Json::Null;
                    let (wi, gi) = (w.get(i).unwrap_or(&null), g.get(i).unwrap_or(&null));
                    if !same(wi, gi, tolerance) {
                        differ.push(format!(
                            "{name}: {r}\n  NetLogo: {}\n  native:  {}",
                            w.get(i).unwrap_or(&Json::Null),
                            g.get(i).unwrap_or(&Json::Null)
                        ));
                    }
                }
            }
            _ if w["answer"] != g["answer"] => differ.push(format!(
                "{name}\n  NetLogo: {}\n  native:  {}",
                w["answer"], g["answer"]
            )),
            _ => {}
        }
    }
    for file in DRAWINGS {
        let (w, g) = (
            drawing(&data_dir().join("drawings").join(file)),
            drawing(&out.join(file)),
        );
        match (w, g) {
            (Some((ww, wh, w)), Some((gw, gh, g))) if (ww, wh) == (gw, gh) => {
                let off = w.chunks(4).zip(g.chunks(4)).filter(|(a, b)| a != b).count();
                if off > 0 {
                    differ.push(format!("{file}: {off} of {} pixels differ", ww * wh));
                }
            }
            (w, g) => differ.push(format!(
                "{file}: NetLogo's drawing {:?}, native {:?}",
                w.map(|d| (d.0, d.1)),
                g.map(|d| (d.0, d.1))
            )),
        }
    }
    let _ = std::fs::remove_dir_all(&out);
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}
