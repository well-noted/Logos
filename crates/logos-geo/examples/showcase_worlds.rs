//! Makes the two showcase worlds' folders from files that are already on disk. It reads
//! files only; it never touches the network.
//!
//! **Morton County**: the model's `data/` folder already
//! holds the place (`crates/logos-geo/examples/dustbowl_morton.rs` made it). This writes
//! `logos.toml` beside the model: the patch grid, the world's era, each layer as a column of the
//! patch table, the wind as a series with a variant for 2017, and each file's SHA-256.
//!
//! ```text
//! cargo run -p logos-geo --example showcase_worlds -- morton <model folder>
//! ```
//!
//! **S'edav Va'aki**: the window around Canal
//! System 2 on the north bank of the Salt, cut from the two Copernicus GLO-30 tiles that cover
//! it, in patches of 90 m in UTM zone 12N, with the canals traced
//! from Turney's 1929 map laid on it.
//!
//! ```text
//! cargo run --release -p logos-geo --example showcase_worlds -- sedav-vaaki \
//!     <folder with the two GLO-30 tiles> examples/hohokam-irrigation/data examples/sedav-vaaki-world
//! ```
//!
//! The confidences written are the ones the landscape layer scheme gives these pieces
//! (observed relief and soils, the era's own wind); where a piece here is not one of those,
//! no confidence is written.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use logos_geo::Envelope;
use logos_geo::place::fetch::{Fetched, sha256_hex};
use logos_geo::place::geotiff::read_geotiff_window;
use logos_geo::place::grid::{Resampling, degrees_to_meters, resample_to_grid};
use logos_geo::place::open::{Descriptor, LayerInfo, Place, Variant, write_descriptor};
use logos_geo::place::region::Region;
use logos_geo::place::sources::{SourceId, dem_tile};
use logos_geo::place::world::{WorldInputs, iso_utc, write_world};

fn layer(name: &str, kind: &str, group: &str, file: &str) -> LayerInfo {
    LayerInfo {
        name: name.into(),
        kind: Some(kind.into()),
        group: Some(group.into()),
        file: file.into(),
        ..LayerInfo::default()
    }
}

fn groups(layers: &[LayerInfo]) -> BTreeMap<String, Vec<String>> {
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for layer in layers {
        if let Some(group) = &layer.group {
            groups
                .entry(group.clone())
                .or_default()
                .push(layer.name.clone());
        }
    }
    groups
}

// ---- Morton County ----------------------------------------------------------------------------

fn morton(folder: &Path) {
    let table = "data/morton-patches.csv";
    let column = |name: &str, kind: &str, group: &str, column: &str| LayerInfo {
        column: Some(column.into()),
        ..layer(name, kind, group, table)
    };
    // The relief is observed (3DEP of about 2015 on land that
    // changed little; 0.95), the soils are the soil survey's (0.85).
    let scored = |layer: LayerInfo, basis: &str, confidence: f64| LayerInfo {
        basis: Some(basis.into()),
        confidence: Some(confidence),
        ..layer
    };
    let mut layers = vec![
        scored(
            column("relief", "relief", "land", "elevation_m"),
            "observed",
            0.95,
        ),
        // The survey's sections are the grid itself, so they get no score.
        LayerInfo {
            basis: Some("observed".into()),
            ..column("section", "survey", "land", "section_id")
        },
        LayerInfo {
            basis: Some("observed".into()),
            ..column("quarter", "survey", "land", "quarter_id")
        },
    ];
    for (name, source) in [
        ("soil-weg", "weg"),
        ("soil-wei", "wei"),
        ("capability", "capability"),
        ("soil-depth-cm", "depth_cm"),
        ("soil-density", "density_g_cm3"),
        ("soil-awc", "awc"),
        ("sand", "sand"),
        ("silt", "silt"),
        ("clay", "clay"),
        ("organic-matter", "om"),
        ("caco3", "caco3"),
        ("sub-sand", "sub_sand"),
        ("sub-silt", "sub_silt"),
        ("sub-clay", "sub_clay"),
        ("sub-organic-matter", "sub_om"),
        ("sub-caco3", "sub_caco3"),
    ] {
        layers.push(scored(
            column(name, "soils", "soils", source),
            "observed",
            0.85,
        ));
    }
    // The wind: Dodge City's of 1935, four observations a day, is the era's own (0.69); the
    // model as built runs Dodge City's of 2017, which under the era set that says so is the
    // weather of 2017 (the same formula with the year's own date: 0.69).
    let mut wind = scored(
        layer(
            "wind",
            "series",
            "weather",
            "data/dodge-city-wind-1935-months.csv",
        ),
        "observed",
        0.69,
    );
    wind.variants.insert(
        "2017".into(),
        Variant {
            file: "data/morton-wind-months.csv".into(),
            basis: Some("observed".into()),
            confidence: Some(0.69),
            ..Variant::default()
        },
    );
    layers.push(wind);
    layers.push(LayerInfo {
        basis: Some("observed".into()),
        ..layer(
            "census",
            "series",
            "records",
            "data/morton-county-census.csv",
        )
    });
    layers.push(LayerInfo {
        basis: Some("observed".into()),
        ..layer("rain-days", "series", "records", "data/rain-days.csv")
    });
    let mut uses: Vec<String> = layers
        .iter()
        .filter(|l| l.group.as_deref() != Some("records"))
        .map(|l| l.name.clone())
        .collect();
    uses.retain(|name| !name.starts_with("sub-"));
    let mut descriptor = Descriptor {
        folder: folder.to_path_buf(),
        name: Some("Morton County, Kansas, 1935".into()),
        era: Some(1935.0),
        era_label: Some("1935".into()),
        // The model as built: the land of 1935 under the wind of 2017.
        era_set: Some("land-1935-weather-2017".into()),
        uses,
        place: Place {
            width: 48,
            height: 48,
            // A quarter of a mile: a patch is a quarter-quarter section.
            patch_size_m: 402.336,
            min_pxcor: 0,
            min_pycor: 0,
            envelope: None,
            crs: Some(
                "The Public Land Survey's own grid: townships 32 and 33 south, ranges 41 and 42 \
                 west of the sixth principal meridian, each section cut evenly in sixteen. Not a \
                 projection: a patch is 38.6 to 40.5 acres"
                    .into(),
            ),
        },
        groups: groups(&layers),
        era_sets: BTreeMap::from([
            (
                "as-it-was".to_string(),
                BTreeMap::from([("weather".to_string(), Some(1935.0))]),
            ),
            (
                "land-1935-weather-2017".to_string(),
                BTreeMap::from([("weather".to_string(), Some(2017.0))]),
            ),
        ]),
        layers,
    };
    descriptor.hash_files().expect("the model's data files");
    write_descriptor(&descriptor, None).expect("logos.toml");
    report(&descriptor);
}

// ---- S'edav Va'aki ----------------------------------------------------------------------------

/// The window around Canal System 2, in degrees.
const WINDOW: (f64, f64, f64, f64) = (-112.040, 33.402, -111.932, 33.492);
const PATCH_M: f64 = 90.0;

fn sedav_vaaki(tiles: &Path, canals: &Path, folder: &Path) {
    let region = Region::rectangle(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3).expect("the window");
    let grid = region.patch_grid(PATCH_M).expect("a patch grid");
    let b = region.bbox();
    let window = Envelope::new(
        b.min_x - 0.003,
        b.max_x + 0.003,
        b.min_y - 0.003,
        b.max_y + 0.003,
    );
    // The two tiles the window lies across: longitude 112 west runs through it.
    let mut rasters = Vec::new();
    let mut fetched = Vec::new();
    for lon in [-113, -112] {
        let tile = dem_tile(SourceId::CopernicusDemGlo30, lon, 33);
        let path = tiles.join(&tile.file_name);
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("{}: {e} (the tile was to be there)", path.display()));
        let modified = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        fetched.push(Fetched {
            source: SourceId::CopernicusDemGlo30,
            url: tile.url,
            file_name: tile.file_name,
            path: path.clone(),
            bytes: bytes.len() as u64,
            sha256: sha256_hex(&bytes),
            from_cache: true,
            fetched_unix: modified,
        });
        rasters.push(
            read_geotiff_window(&path, window)
                .expect("a readable tile")
                .raster,
        );
    }
    let source_cell = degrees_to_meters(rasters[0].cell_width(), 33.45).0;
    let method = Resampling::for_elevation(PATCH_M, source_cell);
    let elevation = resample_to_grid(&rasters, &grid, method).expect("the elevation on the grid");
    let missing = elevation.values.iter().filter(|v| v.is_nan()).count();
    assert_eq!(missing, 0, "{missing} patches have no elevation");

    // The files this program writes are its own to replace.
    let relief = folder.join("data/relief");
    let hydrology = folder.join("data/hydrology");
    for dir in [&relief, &hydrology] {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).expect("the data folders");
    }
    let mut provenance = write_world(
        &relief,
        &WorldInputs {
            grid: &grid,
            elevation: Some(&elevation),
            elevation_method: method,
            land_cover: None,
            waterways_geojson: None,
            rivers_grid: false,
            roads_geojson: None,
            lakes_geojson: None,
            fetched: &fetched,
        },
        None,
    )
    .expect("the relief");
    // The notices go beside the model, with the canals' source after the elevation's; the
    // record names each file by its place in the model's folder.
    let notices = std::fs::read_to_string(relief.join("ATTRIBUTION.md")).expect("the notices");
    std::fs::remove_file(relief.join("ATTRIBUTION.md")).expect("the notices moved");
    let notices = format!("{}\n{TURNEY_NOTICE}", notices.trim_end());
    std::fs::write(folder.join("ATTRIBUTION.md"), &notices).expect("ATTRIBUTION.md");
    for written in &mut provenance.written {
        if written.path == "ATTRIBUTION.md" {
            written.sha256 = sha256_hex(notices.as_bytes());
        } else {
            written.path = format!("data/relief/{}", written.path);
        }
    }
    for (from, to) in [
        ("canals.geojson", "canals-turney1929.geojson"),
        ("canals.prj", "canals-turney1929.prj"),
    ] {
        std::fs::copy(canals.join(from), hydrology.join(to))
            .unwrap_or_else(|e| panic!("{}: {e}", canals.join(from).display()));
    }
    let traced = sha256_hex(&std::fs::read(hydrology.join("canals-turney1929.geojson")).unwrap());
    let tiles_record: String = fetched
        .iter()
        .map(|f| {
            format!(
                "\n[[derived.sources]]\nfile = \"{}\"\nurl = \"{}\"\nbytes = {}\nsha256 = \"{}\"\n",
                f.file_name, f.url, f.bytes, f.sha256
            )
        })
        .collect();
    std::fs::write(
        relief.join("elevation.dictionary.toml"),
        format!(
            "description = \"Elevation of the S'edav Va'aki window (formerly called Pueblo \
             Grande): one value for each patch of {PATCH_M} m in WGS 84 / UTM zone 12N, the {} \
             of the Copernicus GLO-30 cells under the patch, in meters, to the centimeter. \
             GLO-30 is a surface model of 2011 to 2015: in the city it is the top of buildings \
             and trees, not the ground of AD 1100.\"\nsource = \"Copernicus DEM GLO-30\"\n\
             retrieved = \"{}\"\nformat = \"ESRI ASCII grid\"\nlicense = \"Copernicus DEM \
             license: the notice is in ATTRIBUTION.md beside the model\"\n\n[era]\nfrom = 2011\n\
             to = 2015\nbasis = \"stand-in\"\n\n[derived]\nby = \
             \"crates/logos-geo/examples/showcase_worlds.rs\"\nresampling = \"{}\"\n{tiles_record}",
            method.name(),
            iso_utc(fetched[0].fetched_unix),
            method.name(),
        ),
    )
    .expect("the relief's dictionary");
    std::fs::write(
        hydrology.join("canals-turney1929.dictionary.toml"),
        format!(
            "description = \"Canals of Canal System 2 and its neighbors, traced by eye from O. A. \
             Turney's Map of Prehistoric Irrigation Canals (fifth edition, 1929), in WGS 84 / UTM \
             zone 12N. Each line has its own confidence (0.25 to 0.30) and the method of its \
             tracing in its properties; positions are good to about 300 to 800 m.\"\nsource = \
             \"examples/hohokam-irrigation/data/canals.geojson (stage H2 of the Hohokam model; \
             its TRACE-CHECK.md has the check against the Salt River and today's canals)\"\n\
             format = \"GeoJSON\"\nlicense = \"The map: No Copyright - United States (Arizona \
             Memory Project). Only coordinates traced from it are here\"\nsha256 = \"{traced}\"\n\
             \n[era]\nfrom = 700\nto = 1450\nbasis = \"reconstructed\"\n"
        ),
    )
    .expect("the canals' dictionary");

    let e = grid.envelope;
    let layers = vec![
        // A stand-in: today's surface as it is. A different piece (3DEP with
        // the built surface stripped) would be the one to score, so no confidence is written for this one.
        LayerInfo {
            basis: Some("stand-in".into()),
            ..layer("relief", "relief", "land", "data/relief/elevation.asc")
        },
        // The least of the lines' own confidences, which are in the file.
        LayerInfo {
            basis: Some("reconstructed".into()),
            confidence: Some(0.25),
            ..layer(
                "canals",
                "hydrology",
                "water",
                "data/hydrology/canals-turney1929.geojson",
            )
        },
    ];
    // The Salt River's line, if `examples/sedav-vaaki-world/tools/trace_river.py` has put it
    // in the folder: the model's river is that line, not a guess from where water gathers on
    // today's surface. The file and its dictionary are written by that script.
    let mut layers = layers;
    let mut uses: Vec<String> = vec!["relief".into(), "canals".into()];
    if hydrology.join("salt-river-turney1929.geojson").is_file() {
        layers.push(LayerInfo {
            basis: Some("stand-in".into()),
            ..layer(
                "river",
                "hydrology",
                "water",
                "data/hydrology/salt-river-turney1929.geojson",
            )
        });
        uses.push("river".into());
    }
    let mut descriptor = Descriptor {
        folder: folder.to_path_buf(),
        name: Some("S'edav Va'aki, AD 1100".into()),
        era: Some(1100.0),
        era_label: Some("AD 1100".into()),
        era_set: Some("as-it-was".into()),
        uses,
        place: Place {
            width: grid.width as usize,
            height: grid.height as usize,
            patch_size_m: grid.patch_size_m,
            min_pxcor: 0,
            min_pycor: 0,
            envelope: Some([e.min_x, e.max_x, e.min_y, e.max_y]),
            crs: Some("WGS 84 / UTM zone 12N".into()),
        },
        groups: groups(&layers),
        era_sets: BTreeMap::from([(
            "as-it-was".to_string(),
            BTreeMap::from([
                ("land".to_string(), Some(1100.0)),
                ("water".to_string(), Some(1100.0)),
            ]),
        )]),
        layers,
    };
    descriptor.hash_files().expect("the world's files");
    write_descriptor(&descriptor, Some(&provenance.to_toml())).expect("logos.toml");
    let (low, high) = elevation
        .values
        .iter()
        .fold((f64::MAX, f64::MIN), |(l, h), &v| (l.min(v), h.max(v)));
    println!(
        "{} by {} patches of {PATCH_M} m, elevation {low:.1} to {high:.1} m ({}), easting {} to \
         {}, northing {} to {}",
        grid.width,
        grid.height,
        method.name(),
        e.min_x,
        e.max_x,
        e.min_y,
        e.max_y
    );
    report(&descriptor);
}

const TURNEY_NOTICE: &str = "
## The canals

`data/hydrology/canals-turney1929.geojson` is traced from O. A. Turney, *Map of Prehistoric
Irrigation Canals*, fifth edition, 1929, State Historian, Phoenix: after the copy in the Arizona
Memory Project, State of Arizona Research Library, Historic Maps of Arizona (call number
G4332.S3.E15 1929.T8; rights statement \"No Copyright - United States\"). Only coordinates traced
from the map are here, not the image. Positions are good to about 300 to 800 m.

The place is S'edav Va'aki (formerly called Pueblo Grande). Turney's labels are kept as he wrote
them, as historical labels.
";

/// Reads the folder back as the engine will, and says what it holds.
fn report(written: &Descriptor) {
    let world = Descriptor::read(&written.folder).expect("the world reads back");
    assert_eq!(world.layers, written.layers);
    for set in world.era_sets.keys() {
        for layer in &world.layers {
            // Loading checks the file against the SHA-256 the TOML records.
            world
                .load(&layer.name, Some(set))
                .unwrap_or_else(|e| panic!("{}, {set}: {e}", layer.name));
        }
    }
    println!(
        "{}: {} layers, era sets {:?}, written to {}",
        world.name.as_deref().unwrap_or(""),
        world.layers.len(),
        world.era_sets.keys().collect::<Vec<_>>(),
        world.folder.join("logos.toml").display()
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let paths: Vec<PathBuf> = args.iter().skip(1).map(PathBuf::from).collect();
    match (args.first().map(String::as_str), paths.as_slice()) {
        (Some("morton"), [folder]) => morton(folder),
        (Some("sedav-vaaki"), [tiles, canals, folder]) => sedav_vaaki(tiles, canals, folder),
        _ => {
            eprintln!(
                "usage: showcase_worlds morton <the model's folder>\n       showcase_worlds \
                 sedav-vaaki <the GLO-30 tiles' folder> <the canal layer's folder> <the world's \
                 folder>"
            );
            std::process::exit(2);
        }
    }
}
