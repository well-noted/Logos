//! Fetches and derives the data of the Dust Bowl model on a real place: a 12-mile square of
//! Morton County, Kansas.
//!
//! `cargo run -p logos-geo --example dustbowl_morton -- <data folder> <model data folder> [--offline]`
//!
//! **This program opens connections**, to the public services named below and to no other,
//! through `curl`: it is the one place where the set of downloads is written down. Everything it
//! fetches is kept in `<data folder>/cache`
//! (so a second run, or `--offline`, fetches nothing) and copied under a plain name to
//! `<data folder>/raw`, and `<data folder>/dictionary.toml` records each file's address, day,
//! license, size and SHA-256. What the model reads is derived into `<model data folder>`.
//!
//! The downloads, all works of the U.S. government:
//!
//! 1. The Public Land Survey's sections over the county (BLM), to lay the grid of
//!    quarter-quarter sections of the window's four townships.
//! 2. A window of elevation over the grid (USGS 3DEP), about an arc-second to a cell.
//! 3. The soil survey's map units that touch the grid, their soils and horizons (NRCS Soil
//!    Data Access): three queries.
//! 4. Dodge City's hourly wind for 1935 and for 2017 (NOAA GHCN hourly, the successor of the
//!    Integrated Surface Database), a year's file each.
//! 5. Elkhart's daily rain and temperature, 1900 to 1939 (NOAA GHCN-Daily): the Morton-area
//!    station.
//! 6. The county tables of the 1935 and 1940 Censuses of Agriculture for Kansas (three scanned
//!    tables, from the Internet Archive's copy of Cornell's mirror of the USDA archive, which
//!    no longer serves them). They are read by hand, not by this program.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

use logos_geo::Envelope;
use logos_geo::place::fetch::{FetchError, Transport, human_bytes, sha256_hex};
use logos_geo::place::geotiff::parse_geotiff;
use logos_geo::place::us::{self, Section, SurveyGrid, Township, UsSource};
use logos_geo::wind::dictionary::{SeriesDictionary, date_from_unix};
use logos_geo::wind::fetch::{self as wind_fetch, CachedTransport, Offline, Pins, WindRequest};
use logos_geo::wind::series::{Place, Series};
use logos_geo::wind::sources::{self, WindSource};
use logos_geo::wind::transfer::{Recipe, Speed, transfer};

/// What this program says it is to the services.
const USER_AGENT: &str = "logos-geo-example (curl)";

/// The window: townships 32 and 33 south, ranges 41 and 42 west of the sixth principal
/// meridian, north of the Cimarron River around Richfield.
const TOWNSHIPS: [(u32, u32); 4] = [(32, 41), (32, 42), (33, 41), (33, 42)];

/// A box around Morton County, for the survey's sections.
const COUNTY: (f64, f64, f64, f64) = (-102.05, -101.55, 36.99, 37.40);

const DODGE_CITY: &str = "USW00013985";
const ELKHART: &str = "USC00142432";

/// The winds strong enough to move soil, for the rose: 5 m/s at 2 m is about 6.5 m/s at 10 m.
const ROSE_FROM: f64 = 6.5;

/// The network through `curl`, one request at a time with a pause between them.
struct Curl;

impl Curl {
    fn run(args: &[&str]) -> std::result::Result<(u32, Vec<u8>), FetchError> {
        std::thread::sleep(std::time::Duration::from_millis(1200));
        let body = std::env::temp_dir().join(format!("logos-geo-curl-{}.body", std::process::id()));
        let out = Command::new("curl")
            .args(["-sS", "-L", "--max-time", "600", "-A", USER_AGENT, "-o"])
            .arg(&body)
            .args(["-w", "%{http_code}"])
            .args(args)
            .output()
            .map_err(|e| FetchError::Other(format!("curl did not start: {e}")))?;
        let code: u32 = String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse()
            .unwrap_or(0);
        let data = std::fs::read(&body).unwrap_or_default();
        let _ = std::fs::remove_file(&body);
        if !out.status.success() {
            return Err(FetchError::Other(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ));
        }
        Ok((code, data))
    }

    fn answer(code: u32, data: Vec<u8>) -> std::result::Result<Vec<u8>, FetchError> {
        match code {
            200 => Ok(data),
            404 => Err(FetchError::NotFound),
            other => Err(FetchError::Other(format!(
                "the server answered {other}: {}",
                String::from_utf8_lossy(&data[..data.len().min(200)])
            ))),
        }
    }
}

impl Transport for Curl {
    fn head(&self, url: &str) -> std::result::Result<Option<u64>, FetchError> {
        std::thread::sleep(std::time::Duration::from_millis(600));
        let out = Command::new("curl")
            .args([
                "-sS",
                "-L",
                "-I",
                "--max-time",
                "120",
                "-A",
                USER_AGENT,
                url,
            ])
            .output()
            .map_err(|e| FetchError::Other(format!("curl did not start: {e}")))?;
        let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
        // The last status line and length are the final answer's, after any redirects.
        let status = text
            .lines()
            .rfind(|line| line.starts_with("http/"))
            .and_then(|line| line.split_whitespace().nth(1)?.parse::<u32>().ok());
        match status {
            Some(200) => Ok(text
                .lines()
                .filter_map(|line| line.strip_prefix("content-length:"))
                .next_back()
                .and_then(|n| n.trim().parse().ok())),
            Some(404) => Err(FetchError::NotFound),
            // A service that doesn't answer HEAD is no error: the size is not known.
            _ => Ok(None),
        }
    }

    fn get(&self, url: &str) -> std::result::Result<Vec<u8>, FetchError> {
        let (code, data) = Curl::run(&[url])?;
        Curl::answer(code, data)
    }

    fn post(
        &self,
        url: &str,
        form: &str,
        _user_agent: &str,
    ) -> std::result::Result<Vec<u8>, FetchError> {
        let (code, data) = Curl::run(&["--data", form, url])?;
        Curl::answer(code, data)
    }
}

/// One fetched file, for the dictionary.
struct Kept {
    file: String,
    what: String,
    source: String,
    license: String,
    url: String,
    request: String,
    bytes: u64,
    sha256: String,
}

struct Work<'a> {
    transport: &'a dyn Transport,
    raw: PathBuf,
    kept: Vec<Kept>,
}

impl Work<'_> {
    /// Fetches one file (a get, or a post of `form`), keeps a named copy and records it.
    fn fetch(
        &mut self,
        file: &str,
        what: &str,
        source: &UsSource,
        url: &str,
        form: Option<&str>,
    ) -> Vec<u8> {
        let data = match form {
            None => self.transport.get(url),
            Some(form) => self.transport.post(url, form, USER_AGENT),
        }
        .unwrap_or_else(|e| panic!("{file}: {url}: {e}"));
        self.keep(
            file,
            what,
            source.name,
            source.license,
            url,
            form.unwrap_or(""),
            &data,
        );
        data
    }

    #[allow(clippy::too_many_arguments)]
    fn keep(
        &mut self,
        file: &str,
        what: &str,
        source: &str,
        license: &str,
        url: &str,
        request: &str,
        data: &[u8],
    ) {
        std::fs::write(self.raw.join(file), data).expect("the raw folder can be written");
        println!(
            "  {file}: {} ({})",
            human_bytes(data.len() as u64),
            &sha256_hex(data)[..12]
        );
        self.kept.push(Kept {
            file: file.to_string(),
            what: what.to_string(),
            source: source.to_string(),
            license: license.to_string(),
            url: url.to_string(),
            request: request.to_string(),
            bytes: data.len() as u64,
            sha256: sha256_hex(data),
        });
    }
}

fn toml_string(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn township(t: u32, r: u32) -> Township {
    Township {
        state: ['K', 'S'],
        meridian: 6,
        township: t,
        township_dir: 'S',
        range: r,
        range_dir: 'W',
    }
}

/// The soil of a map unit, as the model takes it.
#[derive(Clone, Debug)]
struct Soil {
    name: String,
    share: f64,
    weg: f64,
    wei: f64,
    capability: f64,
    depth_cm: f64,
    density: f64,
    awc: f64,
    top: [f64; 5],
    sub: [f64; 5],
    /// Whether the survey has horizons for it.
    known: bool,
}

/// A soil the survey gives no horizons for (water, pits): taken as ground that doesn't blow.
fn unknown_soil(name: &str, share: f64, weg: f64, wei: f64, capability: f64) -> Soil {
    Soil {
        name: name.to_string(),
        share,
        weg,
        wei,
        capability,
        depth_cm: 20.0,
        density: 1.4,
        awc: 0.15,
        top: [0.0, 0.0, 100.0, 10.0, 0.0],
        sub: [0.0, 0.0, 100.0, 10.0, 0.0],
        known: false,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: dustbowl_morton <data folder> <model data folder> [--offline]");
        std::process::exit(2);
    }
    let (data, model) = (PathBuf::from(&args[1]), PathBuf::from(&args[2]));
    let offline = args.iter().any(|a| a == "--offline");
    let raw = data.join("raw");
    for dir in [&raw, &model] {
        std::fs::create_dir_all(dir).expect("the folders can be made");
    }
    let cache = data.join("cache");
    let online = CachedTransport::new(Curl, &cache);
    let replay = CachedTransport::new(Offline, &cache);
    let transport: &dyn Transport = if offline { &replay } else { &online };
    let mut work = Work {
        transport,
        raw,
        kept: Vec::new(),
    };
    let today = date_from_unix(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    );

    // ---- 1. The survey grid ---------------------------------------------------------------
    println!("The Public Land Survey's sections over Morton County:");
    let county = Envelope::new(COUNTY.0, COUNTY.1, COUNTY.2, COUNTY.3);
    let geojson = work.fetch(
        "plss-sections-morton.geojson",
        "The Public Land Survey's sections that touch a box around Morton County, Kansas.",
        &us::BLM_PLSS,
        &us::plss_sections_url(county),
        None,
    );
    let sections: Vec<Section> =
        us::read_plss_sections(&geojson, "plss-sections-morton.geojson").expect("sections");
    let mut by_township: BTreeMap<Township, usize> = BTreeMap::new();
    for section in &sections {
        *by_township.entry(section.township).or_default() += 1;
    }
    for (t, n) in &by_township {
        println!("  {}: {n} sections", t.label());
    }
    let townships: Vec<Township> = TOWNSHIPS.iter().map(|&(t, r)| township(t, r)).collect();
    let grid = SurveyGrid::new(&townships, &sections).expect("the window's townships are whole");
    let around = grid.bbox(0.004);
    println!(
        "  window: {} by {} cells, longitude {:.4} to {:.4}, latitude {:.4} to {:.4}",
        grid.width, grid.height, around.min_x, around.max_x, around.min_y, around.max_y
    );
    let acres: Vec<f64> = grid.cells.iter().map(|c| c.acres).collect();
    println!(
        "  cells of {:.1} to {:.1} acres (mean {:.2})",
        acres.iter().copied().fold(f64::INFINITY, f64::min),
        acres.iter().copied().fold(0.0, f64::max),
        acres.iter().sum::<f64>() / acres.len() as f64
    );

    // ---- 2. Elevation ---------------------------------------------------------------------
    println!("Elevation (USGS 3DEP):");
    let (wide, high) = (
        (around.width() * 3600.0).round() as u32,
        (around.height() * 3600.0).round() as u32,
    );
    let tiff = work.fetch(
        "elevation-3dep-window.tif",
        "Elevation over the window, about an arc-second to a cell, meters (NAVD88), resampled by the service from its finest layer.",
        &us::USGS_3DEP,
        &us::dep3_window_url(around, wide, high).expect("a window within the service's size"),
        None,
    );
    let elevation = parse_geotiff(&tiff).expect("a GeoTIFF").raster;
    // A cell's elevation: the mean over its quarter-quarter (an eighth of a section's side
    // either way from its middle).
    let (half_lon, half_lat) = (
        0.5 * 402.336 / (111_320.0 * 37.22f64.to_radians().cos()),
        0.5 * 402.336 / 110_574.0,
    );
    let heights: Vec<f64> = grid
        .cells
        .iter()
        .map(|c| {
            elevation.sample_area(Envelope::new(
                c.lon - half_lon,
                c.lon + half_lon,
                c.lat - half_lat,
                c.lat + half_lat,
            ))
        })
        .collect();
    assert!(
        heights.iter().all(|h| h.is_finite()),
        "every cell has an elevation"
    );
    println!(
        "  {} by {} cells; the window runs from {:.0} to {:.0} m",
        elevation.width,
        elevation.height,
        heights.iter().copied().fold(f64::INFINITY, f64::min),
        heights.iter().copied().fold(0.0, f64::max)
    );

    // ---- 3. Soils -------------------------------------------------------------------------
    println!("Soils (NRCS Soil Data Access):");
    let sql = us::sda_polygons_sql(around);
    let answer = work.fetch(
        "ssurgo-mapunit-polygons.json",
        "The soil survey's map unit polygons that touch the window, each with its outline.",
        &us::NRCS_SDA,
        us::SDA_ENDPOINT,
        Some(&us::sda_form(&sql)),
    );
    let rows = us::read_sda_table(&answer, "ssurgo-mapunit-polygons.json").expect("polygons");
    let mut outlines = Vec::new();
    let mut outline_keys = Vec::new();
    for row in &rows {
        let key: u64 = row
            .text("mukey")
            .and_then(|k| k.parse().ok())
            .expect("a map unit key");
        outlines
            .push(us::read_wkt_polygons(row.text("wkt").expect("an outline")).expect("an outline"));
        outline_keys.push(key);
    }
    let cell_keys: Vec<u64> = grid
        .cells
        .iter()
        .map(|c| {
            let at = us::outline_at(&outlines, c.lon, c.lat)
                .unwrap_or_else(|| panic!("no soil map unit at {} {}", c.lon, c.lat));
            outline_keys[at]
        })
        .collect();
    let used: BTreeSet<u64> = cell_keys.iter().copied().collect();
    let used: Vec<u64> = used.into_iter().collect();
    println!(
        "  {} polygons; {} map units under the cells' middles",
        rows.len(),
        used.len()
    );
    let components = us::read_sda_table(
        &work.fetch(
            "ssurgo-components.json",
            "The soils (components) of those map units: share, wind erodibility group and index, capability class.",
            &us::NRCS_SDA,
            us::SDA_ENDPOINT,
            Some(&us::sda_form(&us::sda_components_sql(&used))),
        ),
        "ssurgo-components.json",
    )
    .expect("components");
    let horizons = us::read_sda_table(
        &work.fetch(
            "ssurgo-horizons.json",
            "The horizons of those soils: depths, texture, organic matter, calcium carbonate, bulk density, available water.",
            &us::NRCS_SDA,
            us::SDA_ENDPOINT,
            Some(&us::sda_form(&us::sda_horizons_sql(&used))),
        ),
        "ssurgo-horizons.json",
    )
    .expect("horizons");
    // A map unit's soil is its largest component that has horizons (the first, in the query's
    // order); with none, the largest, as ground that doesn't blow.
    let mut soils: BTreeMap<u64, Soil> = BTreeMap::new();
    for &key in &used {
        let mut fallback = None;
        for component in components
            .iter()
            .filter(|c| c.text("mukey") == Some(&key.to_string()))
        {
            let name = component.text("compname").unwrap_or("unnamed");
            let share = component.number("comppct_r").unwrap_or(0.0);
            let weg = match component.text("weg") {
                Some("4L") => 4.5,
                Some(group) => group.parse().unwrap_or(8.0),
                None => 8.0,
            };
            let wei = component.number("wei").unwrap_or(0.0);
            let capability = component.number("nirrcapcl").unwrap_or(8.0);
            let cokey = component.text("cokey").unwrap_or("");
            let layers: Vec<_> = horizons
                .iter()
                .filter(|h| h.text("cokey") == Some(cokey))
                .filter(|h| h.number("sandtotal_r").is_some() && h.number("claytotal_r").is_some())
                .collect();
            if fallback.is_none() {
                fallback = Some(unknown_soil(name, share, weg, wei, capability));
            }
            let Some(top) = layers.first() else { continue };
            let below = layers.get(1).unwrap_or(top);
            let texture = |h: &us::SdaRow| {
                [
                    h.number("sandtotal_r").unwrap_or(0.0),
                    h.number("silttotal_r").unwrap_or(0.0),
                    h.number("claytotal_r").unwrap_or(0.0),
                    h.number("om_r").unwrap_or(0.0),
                    h.number("caco3_r").unwrap_or(0.0),
                ]
            };
            soils.insert(
                key,
                Soil {
                    name: name.to_string(),
                    share,
                    weg,
                    wei,
                    capability,
                    depth_cm: top.number("hzdepb_r").unwrap_or(20.0)
                        - top.number("hzdept_r").unwrap_or(0.0),
                    density: top.number("dbthirdbar_r").unwrap_or(1.4),
                    awc: top.number("awc_r").unwrap_or(0.15),
                    top: texture(top),
                    sub: texture(below),
                    known: true,
                },
            );
            break;
        }
        soils.entry(key).or_insert_with(|| {
            fallback.unwrap_or_else(|| unknown_soil("no component", 0.0, 8.0, 0.0, 8.0))
        });
    }
    let mut tally: BTreeMap<String, usize> = BTreeMap::new();
    for key in &cell_keys {
        *tally.entry(soils[key].name.clone()).or_default() += 1;
    }
    let mut common: Vec<(&String, &usize)> = tally.iter().collect();
    common.sort_by(|a, b| b.1.cmp(a.1));
    for (name, n) in common.iter().take(8) {
        println!("  {name}: {n} cells");
    }
    let unknown = cell_keys.iter().filter(|k| !soils[k].known).count();
    println!("  {unknown} cells on soils with no horizons (taken as ground that doesn't blow)");

    // ---- The patch table ------------------------------------------------------------------
    let mut table = String::from(
        "pxcor,pycor,elevation_m,section_id,quarter_id,weg,wei,capability,depth_cm,density_g_cm3,awc,\
         sand,silt,clay,om,caco3,sub_sand,sub_silt,sub_clay,sub_om,sub_caco3\n",
    );
    let mut key_table = String::from(
        "pxcor,pycor,township,range,section,quarter,acres,longitude,latitude,mukey,soil,soil_share_pct\n",
    );
    for (i, cell) in grid.cells.iter().enumerate() {
        let soil = &soils[&cell_keys[i]];
        let (px, py) = (cell.col, grid.height - 1 - cell.row);
        let section_id = cell.township.township * 10_000 + cell.township.range * 100 + cell.section;
        let list = |values: &[f64; 5]| {
            let texts: Vec<String> = values.iter().map(|v| v.to_string()).collect();
            texts.join(",")
        };
        table.push_str(&format!(
            "{px},{py},{:.2},{section_id},{},{},{},{},{},{},{},{},{}\n",
            heights[i],
            cell.quarter_id,
            soil.weg,
            soil.wei,
            soil.capability,
            soil.depth_cm,
            soil.density,
            soil.awc,
            list(&soil.top),
            list(&soil.sub)
        ));
        key_table.push_str(&format!(
            "{px},{py},{}{},{}{},{},{},{:.2},{:.6},{:.6},{},{},{}\n",
            cell.township.township,
            cell.township.township_dir,
            cell.township.range,
            cell.township.range_dir,
            cell.section,
            cell.quarter,
            cell.acres,
            cell.lon,
            cell.lat,
            cell_keys[i],
            soil.name.replace(',', ";"),
            soil.share
        ));
    }
    std::fs::write(model.join("morton-patches.csv"), &table)
        .expect("the model's data folder can be written");
    std::fs::write(model.join("morton-plss.csv"), &key_table).expect("written");
    let sha_of = |file: &str| {
        work.kept
            .iter()
            .find(|k| k.file == file)
            .map(|k| k.sha256.clone())
            .unwrap_or_default()
    };
    let patches_dictionary = format!(
        "description = {}\nsource = {}\nurl = {}\nretrieved = {}\nformat = \"csv\"\nlicense = \"Public domain (works of the U.S. Geological Survey, the USDA Natural Resources Conservation Service and the Bureau of Land Management)\"\n\n\
         [derived]\nby = \"crates/logos-geo/examples/dustbowl_morton.rs\"\nrows = {}\noutput_sha256 = {}\n\n\
         [[derived.sources]]\nfile = \"plss-sections-morton.geojson\"\nsha256 = {}\n\n\
         [[derived.sources]]\nfile = \"elevation-3dep-window.tif\"\nsha256 = {}\n\n\
         [[derived.sources]]\nfile = \"ssurgo-mapunit-polygons.json\"\nsha256 = {}\n\n\
         [[derived.sources]]\nfile = \"ssurgo-components.json\"\nsha256 = {}\n\n\
         [[derived.sources]]\nfile = \"ssurgo-horizons.json\"\nsha256 = {}\n",
        toml_string(
            "The model's patches: a 12-mile square of Morton County, Kansas (townships 32 and 33 south, ranges 41 and 42 west of the sixth principal meridian), one row for each quarter-quarter section (a patch of 40 acres, 1/4 mile on a side). pxcor counts quarter-quarters from the west and pycor from the south. Each patch's place is its section's outline cut evenly in sixteen; its elevation is the mean over the quarter-quarter; its soil is the largest component with horizons of the soil map unit at its middle (a map unit holds several soils; the others are left out). A soil with no horizons in the survey (water, pits) is written as ground that doesn't blow: 100 percent clay. Where the survey gives a horizon no value, 20 cm of depth, 1.4 g/cm3, an available water capacity of 0.15, or 0 percent is written; a surface horizon with no texture is passed over for the first horizon that has one. morton-plss.csv names each patch's township, range, section, quarter, map unit and soil."
        ),
        toml_string(&format!(
            "{} {} {}",
            us::BLM_PLSS.notice,
            us::USGS_3DEP.notice,
            us::NRCS_SDA.notice
        )),
        toml_string(
            "https://gis.blm.gov/arcgis/rest/services/Cadastral/BLM_Natl_PLSS_CadNSDI/MapServer ; https://elevation.nationalmap.gov/arcgis/rest/services/3DEPElevation/ImageServer ; https://sdmdataaccess.sc.egov.usda.gov/Tabular/post.rest"
        ),
        toml_string(&today),
        grid.cells.len(),
        toml_string(&sha256_hex(table.as_bytes())),
        toml_string(&sha_of("plss-sections-morton.geojson")),
        toml_string(&sha_of("elevation-3dep-window.tif")),
        toml_string(&sha_of("ssurgo-mapunit-polygons.json")),
        toml_string(&sha_of("ssurgo-components.json")),
        toml_string(&sha_of("ssurgo-horizons.json")),
    ) + &columns(&[
        (
            "pxcor",
            "integer",
            "",
            "The patch's column, from the west, 0 to 47.",
        ),
        (
            "pycor",
            "integer",
            "",
            "The patch's row, from the south, 0 to 47.",
        ),
        (
            "elevation_m",
            "number",
            "m",
            "Mean elevation of the quarter-quarter section (USGS 3DEP, NAVD88).",
        ),
        (
            "section_id",
            "integer",
            "",
            "The patch's section: township, range and section as one number, 324107 being section 7 of T32S R41W.",
        ),
        (
            "quarter_id",
            "integer",
            "",
            "The patch's quarter section's number in the window, from 0 at the north-west, row by row; four patches share one.",
        ),
        (
            "weg",
            "number",
            "",
            "The soil's wind erodibility group, 1 (most erodible) to 8; group 4L is written 4.5 (SSURGO component.weg).",
        ),
        (
            "wei",
            "number",
            "tons/acre/year",
            "The soil's wind erodibility index (SSURGO component.wei).",
        ),
        (
            "capability",
            "integer",
            "",
            "Land capability class without irrigation, 1 to 8; 1 to 4 are fit for crops (SSURGO component.nirrcapcl; 8 where the survey gives none).",
        ),
        (
            "depth_cm",
            "number",
            "cm",
            "Thickness of the surface horizon: what the model's topsoil of 1 is.",
        ),
        (
            "density_g_cm3",
            "number",
            "g/cm3",
            "Bulk density of the surface horizon at 1/3 bar (SSURGO chorizon.dbthirdbar_r).",
        ),
        (
            "awc",
            "number",
            "cm/cm",
            "Available water capacity of the surface horizon (SSURGO chorizon.awc_r).",
        ),
        (
            "sand",
            "number",
            "%",
            "Sand of the surface horizon, percent by weight of the fraction under 2 mm.",
        ),
        ("silt", "number", "%", "Silt of the surface horizon."),
        ("clay", "number", "%", "Clay of the surface horizon."),
        (
            "om",
            "number",
            "%",
            "Organic matter of the surface horizon.",
        ),
        (
            "caco3",
            "number",
            "%",
            "Calcium carbonate of the surface horizon (0 where the survey gives none).",
        ),
        (
            "sub_sand",
            "number",
            "%",
            "Sand of the horizon below the surface horizon (the surface horizon's where there is none below).",
        ),
        ("sub_silt", "number", "%", "Silt of the horizon below."),
        ("sub_clay", "number", "%", "Clay of the horizon below."),
        (
            "sub_om",
            "number",
            "%",
            "Organic matter of the horizon below.",
        ),
        (
            "sub_caco3",
            "number",
            "%",
            "Calcium carbonate of the horizon below.",
        ),
    ]);
    std::fs::write(
        model.join("morton-patches.dictionary.toml"),
        patches_dictionary,
    )
    .expect("written");
    println!(
        "  wrote morton-patches.csv ({} patches) and morton-plss.csv",
        grid.cells.len()
    );

    // ---- 4. Wind ---------------------------------------------------------------------------
    println!("Wind (NOAA GHCN hourly, Dodge City):");
    let dodge = Place::new("Dodge City", 37.77105, -99.96915);
    let middle = &grid.cells[(grid.height / 2) * grid.width + grid.width / 2];
    let morton = Place::new("the Morton County window", middle.lat, middle.lon);
    let requests: Vec<WindRequest> = [1935, 2017]
        .iter()
        .map(|&year| WindRequest {
            source: WindSource::Ghcnh,
            station: DODGE_CITY.into(),
            place: dodge.clone(),
            years: (year, year),
        })
        .collect();
    let plan = wind_fetch::plan(&requests, transport).expect("a wind plan");
    for item in &plan.items {
        println!("  press: {}", item.press());
    }
    for greyed in &plan.greyed {
        println!("  not fetched: {}", greyed.why);
    }
    let fetched = wind_fetch::fetch(
        &plan.approve(&[WindSource::Ghcnh]),
        transport,
        &Pins::default(),
        &AtomicBool::new(false),
    )
    .expect("the wind files");
    let mut series: Vec<Series> = Vec::new();
    for file in &fetched {
        let source = sources::info(file.item.source);
        work.keep(
            &file.item.file_name,
            &format!("Hourly and special observations at Dodge City Regional Airport, Kansas, {}: every element, of which the wind is read.", file.item.years.0),
            source.name,
            source.license,
            &file.item.url,
            "",
            &file.data,
        );
        let text = String::from_utf8_lossy(&file.data);
        let one = sources::read_ghcnh(&text, dodge.clone(), &file.item.file_name)
            .expect("an hourly file");
        // An hour can hold several reports (specials come when the weather turns): the first
        // of each clock hour is kept, so that every hour counts once.
        let reports = one.records.len();
        let one = one_per_hour(one);
        println!(
            "  {}: {} reports with wind, {} clock hours",
            file.item.years.0,
            reports,
            one.records.len()
        );
        series.push(one);
    }
    let year_at = |year: i32| {
        fetched
            .iter()
            .position(|file| file.item.years.0 == year)
            .unwrap_or_else(|| panic!("no wind file for {year}"))
    };
    let (old_at, modern_at) = (year_at(1935), year_at(2017));
    let (old, modern) = (&series[old_at], &series[modern_at]);
    // The 1930s have no wind record here: the modern year's wind, carried from Dodge City as
    // it is (a raw copy; no station near the window records wind to reshape it by).
    let moved = transfer(
        modern,
        &morton,
        None,
        &Recipe {
            speed: Speed::Raw,
            ..Recipe::default()
        },
        None,
    )
    .expect("a transfer");
    for notice in &moved.notices {
        println!("  notice: {notice}");
    }
    let months_csv = |series: &Series| {
        let mut text = String::from(
            "month,mean_speed_ms,weibull_k,rose_0,rose_45,rose_90,rose_135,rose_180,rose_225,rose_270,rose_315,observations,strong_winds\n",
        );
        // The model reads the months by their place in the file: every one must be there,
        // with its own shape and rose, and nothing is made up for a month that lacks one.
        for (m, month) in series.months(ROSE_FROM).into_iter().enumerate() {
            let month = month.unwrap_or_else(|| panic!("no wind was recorded in month {}", m + 1));
            let rose = month
                .rose
                .unwrap_or_else(|| panic!("month {} has no strong wind with a direction", m + 1));
            let shares: Vec<String> = rose.iter().map(|s| format!("{s:.5}")).collect();
            text.push_str(&format!(
                "{},{:.4},{:.4},{},{},{}\n",
                month.month,
                month.mean_speed,
                month
                    .weibull_k
                    .unwrap_or_else(|| panic!("month {} has too few speeds for a shape", m + 1)),
                shares.join(","),
                month.speeds,
                month.directions
            ));
        }
        text
    };
    let month_columns = columns(&[
        ("month", "integer", "", "The calendar month, 1 to 12."),
        (
            "mean_speed_ms",
            "number",
            "m/s",
            "Mean wind speed 10 m above the ground over the month's observations: the first report of each clock hour that has one.",
        ),
        (
            "weibull_k",
            "number",
            "",
            "The shape of the Weibull distribution with the observations' coefficient of variation (the method of moments); lower is gustier.",
        ),
        (
            "rose_0",
            "number",
            "",
            "The share of the month's strong winds (6.5 m/s and more at 10 m, about RWEQ's 5 m/s at 2 m) from the north; the next seven columns are the shares from 45, 90, ..., 315 degrees.",
        ),
        (
            "observations",
            "integer",
            "",
            "Clock hours with a wind speed.",
        ),
        (
            "strong_winds",
            "integer",
            "",
            "Of those, the strong winds with a direction, which make the rose.",
        ),
    ]);
    let wind_file = months_csv(&moved.series);
    std::fs::write(model.join("morton-wind-months.csv"), &wind_file).expect("written");
    let dictionary = SeriesDictionary {
        description: format!(
            "Each calendar month's wind for the model's window in Morton County, Kansas: Dodge City's wind of 2017 by month, from the first report of each clock hour. {}",
            moved.notices.join(" ")
        ),
        source: sources::info(WindSource::Ghcnh),
        retrieved: today.clone(),
        height: 10.0,
        direction: "the hour's wind direction",
        fetched: std::slice::from_ref(&fetched[modern_at]),
        transfer: Some(&moved.table),
    };
    // The series' own columns are not this file's: its dictionary takes the head and the
    // transfer of the series' dictionary, with the months' columns between.
    let whole = dictionary.to_toml();
    let head = &whole[..whole.find("\n[[column]]").expect("columns")];
    let tail = &whole[whole.find("\n[[fetched]]").expect("fetched")..];
    std::fs::write(
        model.join("morton-wind-months.dictionary.toml"),
        format!("{head}\n{month_columns}{tail}"),
    )
    .expect("written");
    std::fs::write(
        model.join("dodge-city-wind-1935-months.csv"),
        months_csv(old),
    )
    .expect("written");
    let old_dictionary = SeriesDictionary {
        description: "Dodge City's wind of 1935 by calendar month, for comparison with the modern wind the model uses: what part of the Dust Bowl's own wind was recorded in a form that can be read. The record has about four observations a day, not one an hour; the observations column says how many clock hours each month has.".into(),
        source: sources::info(WindSource::Ghcnh),
        retrieved: today.clone(),
        height: 10.0,
        direction: "the hour's wind direction",
        fetched: std::slice::from_ref(&fetched[old_at]),
        transfer: None,
    }
    .to_toml();
    let head = &old_dictionary[..old_dictionary.find("\n[[column]]").expect("columns")];
    let tail = &old_dictionary[old_dictionary.find("\n[[fetched]]").expect("fetched")..];
    std::fs::write(
        model.join("dodge-city-wind-1935-months.dictionary.toml"),
        format!("{head}\n{month_columns}{tail}"),
    )
    .expect("written");
    for (label, one) in [("1935", old), ("2017", modern)] {
        let months = one.months(ROSE_FROM);
        let speeds: Vec<String> = months
            .iter()
            .map(|m| {
                m.as_ref()
                    .map_or("  -  ".to_string(), |m| format!("{:5.2}", m.mean_speed))
            })
            .collect();
        println!("  {label} mean speed by month, m/s: {}", speeds.join(" "));
    }

    // ---- 5. Elkhart's daily rain ----------------------------------------------------------
    println!("Daily weather at Elkhart (NOAA GHCN-Daily):");
    let elkhart_url = format!(
        "https://www.ncei.noaa.gov/access/services/data/v1?dataset=daily-summaries&stations={ELKHART}\
         &startDate=1900-01-01&endDate=1939-12-31&dataTypes=PRCP,TMAX,TMIN&format=csv&units=metric\
         &includeStationName=true"
    );
    let daily = work
        .transport
        .get(&elkhart_url)
        .unwrap_or_else(|e| panic!("Elkhart: {e}"));
    work.keep(
        "ghcnd_elkhart_1900_1939.csv",
        "Daily precipitation and maximum and minimum temperature at Elkhart, Kansas (USC00142432), 1900 to 1939: the weather station in Morton County.",
        sources::GHCN_DAILY.name,
        sources::GHCN_DAILY.license,
        &elkhart_url,
        "",
        &daily,
    );
    let text = String::from_utf8_lossy(&daily);
    let mut lines = text.lines();
    let header = sources::csv_fields(lines.next().unwrap_or(""));
    let at = |name: &str| {
        header
            .iter()
            .position(|h| h == name)
            .unwrap_or_else(|| panic!("no column {name}"))
    };
    let (date_at, rain_at) = (at("DATE"), at("PRCP"));
    // (year, month) -> (days recorded, days with rain, rain in mm)
    let mut months: BTreeMap<(i32, u32), (u32, u32, f64)> = BTreeMap::new();
    for line in lines {
        let fields = sources::csv_fields(line);
        let (Some(date), Some(rain)) = (fields.get(date_at), fields.get(rain_at)) else {
            continue;
        };
        let Ok(mm) = rain.trim().parse::<f64>() else {
            continue;
        };
        let (Ok(year), Ok(month)) = (date[0..4].parse::<i32>(), date[5..7].parse::<u32>()) else {
            continue;
        };
        let entry = months.entry((year, month)).or_default();
        entry.0 += 1;
        entry.1 += u32::from(mm > 0.0);
        entry.2 += mm;
    }
    let mut rain_days = String::from("year,month,rain_days,days_recorded,rain_mm\n");
    let mut kept_months = 0;
    for ((year, month), (recorded, wet, mm)) in &months {
        // A month counts with at least 25 days recorded, scaled to 30 days.
        if *recorded >= 25 {
            let scale = 30.0 / f64::from(*recorded);
            rain_days.push_str(&format!(
                "{year},{month},{:.2},{recorded},{:.1}\n",
                f64::from(*wet) * scale,
                mm * scale
            ));
            kept_months += 1;
        }
    }
    std::fs::write(model.join("rain-days.csv"), &rain_days).expect("written");
    std::fs::write(
        model.join("rain-days.dictionary.toml"),
        format!(
            "description = {}\nsource = {}\nurl = {}\nretrieved = {}\nformat = \"csv\"\nlicense = {}\n\n\
             [derived]\nby = \"crates/logos-geo/examples/dustbowl_morton.rs\"\nrows = {kept_months}\noutput_sha256 = {}\n\n\
             [[derived.sources]]\nfile = \"ghcnd_elkhart_1900_1939.csv\"\nsha256 = {}\n",
            toml_string("Days with rain in each month at Elkhart, Kansas (USC00142432), 1900 to 1939, counted from its daily record: a day counts with any precipitation recorded above 0; a month counts with at least 25 days recorded, and its count and rain are scaled to a month of 30 days. RWEQ's soil wetness takes the days with rain."),
            toml_string(sources::GHCN_DAILY.notice),
            toml_string(&elkhart_url),
            toml_string(&today),
            toml_string(sources::GHCN_DAILY.license),
            toml_string(&sha256_hex(rain_days.as_bytes())),
            toml_string(&sha256_hex(&daily)),
        ) + &columns(&[
            ("year", "integer", "", "Calendar year."),
            ("month", "integer", "", "Calendar month, 1 to 12."),
            ("rain_days", "number", "days", "Days with rain, scaled to a month of 30 days."),
            ("days_recorded", "integer", "days", "Days of the month with a precipitation value."),
            ("rain_mm", "number", "mm", "The month's rain, scaled to a month of 30 days."),
        ]),
    )
    .expect("written");
    println!("  {kept_months} months with at least 25 days recorded");

    // ---- 6. The census tables (read by hand) ----------------------------------------------
    println!("Census of Agriculture county tables (scans; read by hand):");
    let census = UsSource {
        name: "U.S. Census of Agriculture, county tables for Kansas (scans)",
        license: "Public domain (publications of the U.S. Bureau of the Census)",
        license_url: "https://www.nass.usda.gov/publications/agcensus/archive/",
        notice: "U.S. Bureau of the Census, Census of Agriculture. Scans from the USDA Census of Agriculture Historical Archive (Cornell University's mirror), as kept by the Internet Archive.",
        host: "web.archive.org (the Internet Archive's copy; the USDA archive's own links no longer answer)",
        sends: "the file's name",
    };
    for (name, what) in [
        (
            "1935-Kansas-COUNTY_TABLES-1514-Table-01.pdf",
            "Census of Agriculture 1935, Kansas, County Table I: farms, farm acreage and value, 1935 and 1930; farm land according to use, 1934 and 1929. Morton County is on printed page 358.",
        ),
        (
            "1940-Kansas-COUNTY_TABLES-1266-Table-01.pdf",
            "Census of Agriculture 1940, Kansas, County Table I: farms, farm acreage and value, 1940; farm land according to use, 1939, 1934 and 1929. Morton County is on printed page 724.",
        ),
        (
            "1940-Kansas-COUNTY_TABLES-1266-Table-02.pdf",
            "Census of Agriculture 1940, Kansas, County Table II: farms, 1940, 1935 and 1930; farm acreage and value; cropland harvested. Morton County is on printed page 734.",
        ),
    ] {
        let url = format!(
            "https://web.archive.org/web/2025id_/https://agcensus.library.cornell.edu/wp-content/uploads/{name}"
        );
        work.fetch(name, what, &census, &url, None);
    }

    // ---- The dictionary of what was fetched -----------------------------------------------
    let total: u64 = work.kept.iter().map(|k| k.bytes).sum();
    let mut text = format!(
        "# What crates/logos-geo/examples/dustbowl_morton.rs fetched for the Dust Bowl model on a real\n\
         # place (decision Q8): each file's address, the day it was\n\
         # fetched, its license, size and SHA-256. The files are in raw/, and again in cache/ under the\n\
         # hash of their request, from which the program runs again without the network.\n\n\
         retrieved = {}\nfiles = {}\ntotal_bytes = {total}\n",
        toml_string(&today),
        work.kept.len()
    );
    for kept in &work.kept {
        text.push_str(&format!(
            "\n[[file]]\nfile = {}\ndescription = {}\nsource = {}\nlicense = {}\nurl = {}\n",
            toml_string(&kept.file),
            toml_string(&kept.what),
            toml_string(&kept.source),
            toml_string(&kept.license),
            toml_string(&kept.url)
        ));
        if !kept.request.is_empty() {
            text.push_str(&format!("form = {}\n", toml_string(&kept.request)));
        }
        text.push_str(&format!(
            "retrieved = {}\nbytes = {}\nsha256 = {}\n",
            toml_string(&today),
            kept.bytes,
            toml_string(&kept.sha256)
        ));
    }
    write_dictionary(&data, &text);
    println!(
        "{} files, {} in all; dictionary.toml written in {}",
        work.kept.len(),
        human_bytes(total),
        data.display()
    );
}

/// The series with the first record of each clock hour (its time to the hour, `YYYY-MM-DDTHH`).
fn one_per_hour(series: Series) -> Series {
    let mut seen = BTreeSet::new();
    let records = series
        .records
        .into_iter()
        .filter(|record| record.speed.is_some())
        .filter(|record| seen.insert(record.time.chars().take(13).collect::<String>()))
        .collect();
    Series { records, ..series }
}

/// Writes the fetched files' dictionary, keeping the day of an earlier run where the files are
/// the same (a run from the cache is not a new retrieval).
fn write_dictionary(data: &Path, text: &str) {
    let path = data.join("dictionary.toml");
    let hashes = |t: &str| -> Vec<String> {
        t.lines()
            .filter(|l| l.starts_with("sha256 = "))
            .map(str::to_string)
            .collect()
    };
    if let Ok(before) = std::fs::read_to_string(&path)
        && hashes(&before) == hashes(text)
    {
        println!("  the same files as the last run: dictionary.toml left as it was");
        return;
    }
    std::fs::write(&path, text).expect("the dictionary can be written");
}

/// `[[column]]` tables for a dictionary.
fn columns(list: &[(&str, &str, &str, &str)]) -> String {
    let mut text = String::new();
    for (name, kind, unit, description) in list {
        text.push_str(&format!(
            "\n[[column]]\nname = {}\ntype = {}\n",
            toml_string(name),
            toml_string(kind)
        ));
        if !unit.is_empty() {
            text.push_str(&format!("unit = {}\n", toml_string(unit)));
        }
        text.push_str(&format!("description = {}\n", toml_string(description)));
    }
    text
}
