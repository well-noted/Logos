//! Sources for places in the United States: elevation from the U.S. Geological Survey's 3D
//! Elevation Program, soils from the
//! Natural Resources Conservation Service's Soil Data Access, and the Public Land Survey grid
//! from the Bureau of Land Management. All three are works of the U.S. government.
//!
//! Each source here is the address of a request and the reading of what comes back. Fetching
//! is the caller's, over [`crate::place::fetch::Transport`]; nothing here opens a connection.
//!
//! The request forms were checked against the live services:
//!
//! - **3DEP**: the image service's `exportImage`, which gives a window of the seamless
//!   elevation as one small GeoTIFF of 32-bit meters (NAVD88), at most 8,000 cells on a side.
//!   A whole 1-degree tile of the 1/3 arc-second layer is over 300 MB; a window is a few.
//! - **Soil Data Access**: a form post of one SQL query to `Tabular/post.rest`, answered as
//!   JSON whose `Table` is a list of rows of strings, the first row the column names. The
//!   format name's plus sign has to arrive as `%2B`. At most 100,000 rows come back.
//! - **PLSS**: the CadNSDI map service's section layer (2), queried by an envelope, answered
//!   as GeoJSON. It gives at most 2,000 features a request.
//!
//! **The survey grid.** In the Public Land Survey a township is 6 miles square, of 36 sections
//! a mile square, numbered from the north-east corner back and forth (1 to 6 westward, 7 to 12
//! eastward below them, and so on); a section has four quarter sections and sixteen
//! quarter-quarters of 40 acres. [`SurveyGrid`] lays a block of townships out as a grid of
//! quarter-quarters, four to a section's side, and gives each cell its place on the ground by
//! cutting its section's own outline evenly: the grid is the survey's, so where the survey is
//! not quite square the cells are not quite 40 acres, and say so ([`Cell::acres`]).

use geo::{Contains, Coord, LineString, MultiPolygon, Point, Polygon};

use crate::place::fetch::url_encode;
use crate::{Envelope, Error, Result};

/// What the user is told about a source before anything is fetched, and what goes into the
/// attribution.
#[derive(Clone, Copy, Debug)]
pub struct UsSource {
    pub name: &'static str,
    pub license: &'static str,
    pub license_url: &'static str,
    /// The credit the source asks for.
    pub notice: &'static str,
    pub host: &'static str,
    /// What a request sends.
    pub sends: &'static str,
}

pub const USGS_3DEP: UsSource = UsSource {
    name: "USGS 3D Elevation Program",
    license: "Public domain (a work of the U.S. Geological Survey)",
    license_url: "https://www.usgs.gov/information-policies-and-instructions/copyrights-and-credits",
    notice: "Elevation courtesy of the U.S. Geological Survey, 3D Elevation Program.",
    host: "elevation.nationalmap.gov (the USGS image service, no account)",
    sends: "the area's bounding box and the size of the image, from your computer's address",
};

pub const NRCS_SDA: UsSource = UsSource {
    name: "NRCS Soil Data Access (SSURGO)",
    license: "Public domain (a work of the USDA Natural Resources Conservation Service)",
    license_url: "https://sdmdataaccess.sc.egov.usda.gov/",
    notice: "Soil Survey Staff, Natural Resources Conservation Service, United States \
Department of Agriculture. Soil Survey Geographic (SSURGO) Database. Available online at \
https://sdmdataaccess.sc.egov.usda.gov.",
    host: "sdmdataaccess.sc.egov.usda.gov (the NRCS query service, no account)",
    sends: "the area's bounding box in a query, from your computer's address",
};

pub const BLM_PLSS: UsSource = UsSource {
    name: "BLM National Public Land Survey System (CadNSDI)",
    license: "Public (a work of the Bureau of Land Management), provided as is",
    license_url: "https://gis.blm.gov/arcgis/rest/services/Cadastral/BLM_Natl_PLSS_CadNSDI/MapServer",
    notice: "Public Land Survey System data from the Bureau of Land Management, which provides \
it as is and says it might contain errors or omissions; it is not a legal survey.",
    host: "gis.blm.gov (the BLM map service, no account)",
    sends: "the area's bounding box, from your computer's address",
};

// ---- 3DEP -------------------------------------------------------------------------------------

/// The most cells on a side the image service gives.
pub const DEP3_MOST: u32 = 8000;

/// The address of a window of elevation over `bbox` (degrees of longitude and latitude,
/// WGS 84), as a GeoTIFF `width` by `height` cells in the same coordinates, 32-bit meters,
/// resampled bilinearly from the finest elevation the program has there.
pub fn dep3_window_url(bbox: Envelope, width: u32, height: u32) -> Result<String> {
    if width == 0 || height == 0 || width > DEP3_MOST || height > DEP3_MOST {
        return Err(Error::Invalid(format!(
            "an elevation window is 1 to {DEP3_MOST} cells on a side, not {width} by {height}"
        )));
    }
    Ok(format!(
        "https://elevation.nationalmap.gov/arcgis/rest/services/3DEPElevation/ImageServer/exportImage\
         ?bbox={},{},{},{}&bboxSR=4326&imageSR=4326&size={width},{height}&format=tiff\
         &pixelType=F32&interpolation=RSP_BilinearInterpolation&f=image",
        bbox.min_x, bbox.min_y, bbox.max_x, bbox.max_y
    ))
}

// ---- Soil Data Access -------------------------------------------------------------------------

pub const SDA_ENDPOINT: &str = "https://sdmdataaccess.sc.egov.usda.gov/Tabular/post.rest";

/// The form of a query to Soil Data Access.
pub fn sda_form(sql: &str) -> String {
    format!("query={}&format=JSON%2BCOLUMNNAME", url_encode(sql))
}

/// The query for the soil map unit polygons that touch `bbox` (WGS 84), each with its map unit
/// key and its whole outline as text (not cut to the box).
pub fn sda_polygons_sql(bbox: Envelope) -> String {
    format!(
        "SELECT mupolygonkey, mukey, mupolygongeo.STAsText() AS wkt FROM mupolygon WHERE \
         mupolygonkey IN (SELECT * FROM SDA_Get_Mupolygonkey_from_intersection_with_WktWgs84(\
         'polygon(({w} {s}, {e} {s}, {e} {n}, {w} {n}, {w} {s}))'))",
        w = bbox.min_x,
        s = bbox.min_y,
        e = bbox.max_x,
        n = bbox.max_y
    )
}

fn key_list(mukeys: &[u64]) -> String {
    let keys: Vec<String> = mukeys.iter().map(u64::to_string).collect();
    keys.join(",")
}

/// The query for the soils (components) of map units: each one's share of its map unit, wind
/// erodibility group and index, and land capability class without irrigation.
pub fn sda_components_sql(mukeys: &[u64]) -> String {
    format!(
        "SELECT mukey, cokey, compname, comppct_r, majcompflag, weg, wei, nirrcapcl FROM \
         component WHERE mukey IN ({}) ORDER BY mukey, comppct_r DESC, cokey",
        key_list(mukeys)
    )
}

/// The query for the horizons of those soils, from the surface down.
pub fn sda_horizons_sql(mukeys: &[u64]) -> String {
    format!(
        "SELECT c.cokey, h.hzname, h.hzdept_r, h.hzdepb_r, h.sandtotal_r, h.silttotal_r, \
         h.claytotal_r, h.om_r, h.caco3_r, h.dbthirdbar_r, h.awc_r FROM component c INNER JOIN \
         chorizon h ON h.cokey = c.cokey WHERE c.mukey IN ({}) ORDER BY c.cokey, h.hzdept_r",
        key_list(mukeys)
    )
}

/// An answer of Soil Data Access as its rows, each a value by column name. An empty answer
/// (`{}`) is no rows.
pub fn read_sda_table(json: &[u8], what: &str) -> Result<Vec<SdaRow>> {
    let format = |message: String| Error::Format {
        path: what.to_string(),
        message,
    };
    let value: serde_json::Value =
        serde_json::from_slice(json).map_err(|e| format(format!("not JSON: {e}")))?;
    let Some(table) = value.get("Table") else {
        return if value.as_object().is_some_and(serde_json::Map::is_empty) {
            Ok(Vec::new())
        } else {
            Err(format(format!(
                "no Table in the answer: {}",
                String::from_utf8_lossy(&json[..json.len().min(300)])
            )))
        };
    };
    let rows = table
        .as_array()
        .ok_or_else(|| format("Table is not a list".into()))?;
    let cells = |row: &serde_json::Value| -> Option<Vec<Option<String>>> {
        Some(
            row.as_array()?
                .iter()
                .map(|cell| cell.as_str().map(|text| text.trim().to_string()))
                .collect(),
        )
    };
    let mut rows = rows.iter();
    let names: Vec<String> = rows
        .next()
        .and_then(cells)
        .ok_or_else(|| format("Table has no row of column names".into()))?
        .into_iter()
        .map(|name| name.unwrap_or_default())
        .collect();
    let mut out = Vec::new();
    for row in rows {
        let values = cells(row).ok_or_else(|| format("a row is not a list".into()))?;
        if values.len() != names.len() {
            return Err(format(format!(
                "a row has {} values for {} columns",
                values.len(),
                names.len()
            )));
        }
        out.push(SdaRow {
            names: names.clone(),
            values,
        });
    }
    Ok(out)
}

/// One row of an answer.
#[derive(Clone, Debug, PartialEq)]
pub struct SdaRow {
    names: Vec<String>,
    values: Vec<Option<String>>,
}

impl SdaRow {
    /// The value in a column; `None` where the survey has none (or no such column).
    pub fn text(&self, column: &str) -> Option<&str> {
        let at = self.names.iter().position(|name| name == column)?;
        self.values[at].as_deref().filter(|text| !text.is_empty())
    }

    /// The value in a column as a number.
    pub fn number(&self, column: &str) -> Option<f64> {
        self.text(column)?
            .parse()
            .ok()
            .filter(|v: &f64| v.is_finite())
    }
}

/// The outline a query gave as text: `POLYGON ((x y, ...), (hole...))` or
/// `MULTIPOLYGON (((...)), ((...)))`, in longitude and latitude.
pub fn read_wkt_polygons(wkt: &str) -> Result<MultiPolygon<f64>> {
    let bad = |why: &str| {
        Error::Invalid(format!(
            "not a polygon's text ({why}): {}",
            &wkt[..wkt.len().min(60)]
        ))
    };
    let text = wkt.trim();
    let upper = text.to_ascii_uppercase();
    let (multi, body) = if let Some(rest) = upper.strip_prefix("MULTIPOLYGON") {
        (true, &text[text.len() - rest.len()..])
    } else if let Some(rest) = upper.strip_prefix("POLYGON") {
        (false, &text[text.len() - rest.len()..])
    } else {
        return Err(bad("it is neither POLYGON nor MULTIPOLYGON"));
    };
    // Rings are the innermost parentheses; a polygon ends where the depth falls back to the
    // polygons' level.
    let polygon_depth = if multi { 2 } else { 1 };
    let mut polygons: Vec<Polygon<f64>> = Vec::new();
    let mut rings: Vec<LineString<f64>> = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    for (at, c) in body.char_indices() {
        match c {
            '(' => {
                depth += 1;
                start = at + 1;
            }
            ')' => {
                if depth == polygon_depth + 1 {
                    let mut coords = Vec::new();
                    for pair in body[start..at].split(',') {
                        let mut numbers = pair.split_whitespace().map(str::parse::<f64>);
                        match (numbers.next(), numbers.next()) {
                            (Some(Ok(x)), Some(Ok(y))) => coords.push(Coord { x, y }),
                            _ => return Err(bad("a point is not two numbers")),
                        }
                    }
                    rings.push(LineString::from(coords));
                } else if depth == polygon_depth {
                    if rings.is_empty() {
                        return Err(bad("a polygon has no ring"));
                    }
                    let outer = rings.remove(0);
                    polygons.push(Polygon::new(outer, std::mem::take(&mut rings)));
                }
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| bad("its parentheses don't match"))?;
            }
            _ => {}
        }
    }
    if depth != 0 || polygons.is_empty() {
        return Err(bad("its parentheses don't match"));
    }
    Ok(MultiPolygon::new(polygons))
}

// ---- The Public Land Survey --------------------------------------------------------------------

/// The most sections a request gives.
pub const PLSS_MOST: usize = 2000;

/// The address of the survey's sections that touch `bbox` (WGS 84), as GeoJSON.
pub fn plss_sections_url(bbox: Envelope) -> String {
    format!(
        "https://gis.blm.gov/arcgis/rest/services/Cadastral/BLM_Natl_PLSS_CadNSDI/MapServer/2/query\
         ?geometry={},{},{},{}&geometryType=esriGeometryEnvelope&inSR=4326\
         &spatialRel=esriSpatialRelIntersects&where=1%3D1\
         &outFields=PLSSID,FRSTDIVID,FRSTDIVNO,FRSTDIVTYP&outSR=4326&f=geojson",
        bbox.min_x, bbox.min_y, bbox.max_x, bbox.max_y
    )
}

/// A township by its state, its principal meridian and its number and direction from the
/// survey's base line and meridian: `T33S R41W` of the sixth principal meridian in Kansas. The
/// state is part of it: the same numbers name another township across a state line (Colorado
/// counts its ranges afresh from Kansas's west edge).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Township {
    /// The state's two letters.
    pub state: [char; 2],
    /// The principal meridian's number in the survey's list (6 for the sixth).
    pub meridian: u32,
    pub township: u32,
    pub township_dir: char,
    pub range: u32,
    pub range_dir: char,
}

impl Township {
    /// From the survey's identifier of a township, `KS060330S0410W0`: the state, the principal
    /// meridian's number, the township's number with a fraction digit and direction, and the
    /// range's likewise. Fractional townships (a fraction digit other than 0) are not read.
    pub fn from_plssid(id: &str) -> Option<Township> {
        let id = id.trim();
        if id.len() < 15 || !id.is_ascii() {
            return None;
        }
        let mut letters = id.chars();
        let state = [letters.next()?, letters.next()?];
        let meridian: u32 = id[2..4].parse().ok()?;
        let part = &id[4..];
        let township: u32 = part[0..3].parse().ok()?;
        let township_dir = part[4..5].chars().next()?;
        let range: u32 = part[5..8].parse().ok()?;
        let range_dir = part[9..10].chars().next()?;
        if &part[3..4] != "0" || &part[8..9] != "0" {
            return None;
        }
        if !matches!(township_dir, 'N' | 'S') || !matches!(range_dir, 'E' | 'W') {
            return None;
        }
        Some(Township {
            state,
            meridian,
            township,
            township_dir,
            range,
            range_dir,
        })
    }

    /// `T33S R41W (KS, meridian 6)`.
    pub fn label(&self) -> String {
        format!(
            "T{}{} R{}{} ({}{}, meridian {})",
            self.township,
            self.township_dir,
            self.range,
            self.range_dir,
            self.state[0],
            self.state[1],
            self.meridian
        )
    }
}

/// A section of the survey.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub township: Township,
    /// 1 to 36.
    pub number: u32,
    /// Its outline, longitude and latitude.
    pub outline: Polygon<f64>,
}

/// The sections of an answer to [`plss_sections_url`]. Features that are not whole numbered
/// sections of whole townships (lots, fractional townships) are left out.
pub fn read_plss_sections(geojson: &[u8], what: &str) -> Result<Vec<Section>> {
    let format = |message: String| Error::Format {
        path: what.to_string(),
        message,
    };
    let value: serde_json::Value =
        serde_json::from_slice(geojson).map_err(|e| format(format!("not JSON: {e}")))?;
    let features = value
        .get("features")
        .and_then(|f| f.as_array())
        .ok_or_else(|| format("no features in the answer".into()))?;
    if value
        .get("exceededTransferLimit")
        .and_then(serde_json::Value::as_bool)
        == Some(true)
        || value
            .get("properties")
            .and_then(|p| p.get("exceededTransferLimit"))
            .and_then(serde_json::Value::as_bool)
            == Some(true)
    {
        return Err(format(format!(
            "the service cut the answer short at its limit of {PLSS_MOST} sections: ask for a \
             smaller area"
        )));
    }
    let mut sections = Vec::new();
    for feature in features {
        let properties = &feature["properties"];
        let Some(township) = properties["PLSSID"]
            .as_str()
            .and_then(Township::from_plssid)
        else {
            continue;
        };
        if properties["FRSTDIVTYP"]
            .as_str()
            .is_some_and(|kind| kind != "SN")
        {
            continue;
        }
        let Some(number) = properties["FRSTDIVNO"]
            .as_str()
            .and_then(|n| n.trim().parse::<u32>().ok())
            .filter(|n| (1..=36).contains(n))
        else {
            continue;
        };
        let geometry = &feature["geometry"];
        let ring = match geometry["type"].as_str() {
            Some("Polygon") => geometry["coordinates"].get(0),
            Some("MultiPolygon") => geometry["coordinates"].get(0).and_then(|p| p.get(0)),
            _ => None,
        };
        let Some(ring) = ring.and_then(|r| r.as_array()) else {
            continue;
        };
        let coords: Vec<Coord<f64>> = ring
            .iter()
            .filter_map(|point| {
                Some(Coord {
                    x: point.get(0)?.as_f64()?,
                    y: point.get(1)?.as_f64()?,
                })
            })
            .collect();
        if coords.len() < 4 {
            continue;
        }
        sections.push(Section {
            township,
            number,
            outline: Polygon::new(LineString::from(coords), Vec::new()),
        });
    }
    Ok(sections)
}

impl Section {
    /// Where the section sits in its township, as columns from the west and rows from the
    /// north, 0 to 5: sections are numbered from the north-east corner, westward along the
    /// first row, eastward along the second, and so on.
    pub fn place_in_township(&self) -> (usize, usize) {
        let row = ((self.number - 1) / 6) as usize;
        let along = ((self.number - 1) % 6) as usize;
        let col = if row.is_multiple_of(2) {
            5 - along
        } else {
            along
        };
        (col, row)
    }

    /// The section's four corners: north-west, north-east, south-east, south-west. Each is the
    /// point of its outline nearest that corner of the box around it.
    pub fn corners(&self) -> [Coord<f64>; 4] {
        let around = Envelope::of(&self.outline);
        let nearest = |x: f64, y: f64| {
            let mut best = self.outline.exterior().0[0];
            let mut least = f64::INFINITY;
            for &point in &self.outline.exterior().0 {
                // A degree of longitude is shorter than one of latitude: weigh them alike.
                let dx = (point.x - x) * logos_landscape::strict::cos(point.y.to_radians());
                let d = dx * dx + (point.y - y) * (point.y - y);
                if d < least {
                    (best, least) = (point, d);
                }
            }
            best
        };
        [
            nearest(around.min_x, around.max_y),
            nearest(around.max_x, around.max_y),
            nearest(around.max_x, around.min_y),
            nearest(around.min_x, around.min_y),
        ]
    }

    /// The middle of one of the section's sixteen quarter-quarters, `col` from the west and
    /// `row` from the north (0 to 3), by cutting the section evenly between its corners.
    pub fn quarter_quarter(&self, col: usize, row: usize) -> Coord<f64> {
        let [nw, ne, se, sw] = self.corners();
        let (u, v) = ((col as f64 + 0.5) / 4.0, (row as f64 + 0.5) / 4.0);
        let along = |a: Coord<f64>, b: Coord<f64>, t: f64| Coord {
            x: a.x + (b.x - a.x) * t,
            y: a.y + (b.y - a.y) * t,
        };
        along(along(nw, ne, u), along(sw, se, u), v)
    }

    /// The section's area in acres, from its outline (on a sphere's local plane: good to a
    /// part in a thousand for a square mile).
    pub fn acres(&self) -> f64 {
        let ring = &self.outline.exterior().0;
        let latitude = ring.iter().map(|c| c.y).sum::<f64>() / ring.len() as f64;
        let (east, north) = (
            111_320.0 * logos_landscape::strict::cos(latitude.to_radians()),
            110_574.0,
        );
        let mut twice = 0.0;
        for pair in ring.windows(2) {
            twice +=
                (pair[0].x * east) * (pair[1].y * north) - (pair[1].x * east) * (pair[0].y * north);
        }
        (twice / 2.0).abs() / 4_046.856_422_4
    }
}

/// A cell of a [`SurveyGrid`]: a quarter-quarter section.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    /// Its column from the west and row from the north in the grid.
    pub col: usize,
    pub row: usize,
    pub township: Township,
    /// Its section's number, 1 to 36.
    pub section: u32,
    /// Its quarter section: `NE`, `NW`, `SE` or `SW`.
    pub quarter: &'static str,
    /// The number of its quarter section in the grid, from 0, row by row from the north-west.
    pub quarter_id: usize,
    /// Its middle: longitude and latitude.
    pub lon: f64,
    pub lat: f64,
    /// A sixteenth of its section's area, acres: 40 where the survey is regular.
    pub acres: f64,
}

/// A block of townships laid out as a grid of quarter-quarter sections.
#[derive(Clone, Debug, PartialEq)]
pub struct SurveyGrid {
    /// Cells across and down: 24 for each township.
    pub width: usize,
    pub height: usize,
    /// Row by row from the north-west cell.
    pub cells: Vec<Cell>,
}

impl SurveyGrid {
    /// The grid of the townships `townships` (a full rectangle of them: every township from
    /// the least to the greatest number and range among them), from the sections that cover
    /// them. Every one of their sections must be among `sections`; a missing or twice-given
    /// section is refused by name.
    pub fn new(townships: &[Township], sections: &[Section]) -> Result<SurveyGrid> {
        let Some(first) = townships.first() else {
            return Err(Error::Invalid("a survey grid needs a township".into()));
        };
        if townships.iter().any(|t| {
            t.township_dir != first.township_dir
                || t.range_dir != first.range_dir
                || t.state != first.state
                || t.meridian != first.meridian
        }) {
            return Err(Error::Invalid(
                "a survey grid's townships are all of one state and meridian, on one side of                  the base line and of the meridian"
                    .into(),
            ));
        }
        let (t_min, t_max) = (
            townships.iter().map(|t| t.township).min().unwrap_or(0),
            townships.iter().map(|t| t.township).max().unwrap_or(0),
        );
        let (r_min, r_max) = (
            townships.iter().map(|t| t.range).min().unwrap_or(0),
            townships.iter().map(|t| t.range).max().unwrap_or(0),
        );
        let across = (r_max - r_min + 1) as usize;
        let down = (t_max - t_min + 1) as usize;
        if townships.len() != across * down {
            return Err(Error::Invalid(format!(
                "a survey grid is a full rectangle of townships: {across} by {down} needs {}, \
                 and {} were named",
                across * down,
                townships.len()
            )));
        }
        // A township's column from the west and row from the north: numbers rise away from
        // the base line and the meridian.
        let block = |t: &Township| {
            let col = if t.range_dir == 'W' {
                r_max - t.range
            } else {
                t.range - r_min
            } as usize;
            let row = if t.township_dir == 'S' {
                t.township - t_min
            } else {
                t_max - t.township
            } as usize;
            (col, row)
        };
        let (width, height) = (across * 24, down * 24);
        let mut cells: Vec<Option<Cell>> = vec![None; width * height];
        for section in sections {
            if !townships.contains(&section.township) {
                continue;
            }
            let (block_col, block_row) = block(&section.township);
            let (section_col, section_row) = section.place_in_township();
            let acres = section.acres() / 16.0;
            for row in 0..4 {
                for col in 0..4 {
                    let grid_col = block_col * 24 + section_col * 4 + col;
                    let grid_row = block_row * 24 + section_row * 4 + row;
                    let at = grid_row * width + grid_col;
                    if cells[at].is_some() {
                        return Err(Error::Invalid(format!(
                            "section {} of {} is given twice",
                            section.number,
                            section.township.label()
                        )));
                    }
                    let middle = section.quarter_quarter(col, row);
                    cells[at] = Some(Cell {
                        col: grid_col,
                        row: grid_row,
                        township: section.township,
                        section: section.number,
                        quarter: match (col < 2, row < 2) {
                            (true, true) => "NW",
                            (false, true) => "NE",
                            (true, false) => "SW",
                            (false, false) => "SE",
                        },
                        quarter_id: (grid_row / 2) * (width / 2) + grid_col / 2,
                        lon: middle.x,
                        lat: middle.y,
                        acres,
                    });
                }
            }
        }
        if let Some(missing) = cells.iter().position(Option::is_none) {
            let (col, row) = (missing % width, missing / width);
            return Err(Error::Invalid(format!(
                "the sections don't cover the townships: no section for the cell in column \
                 {col}, row {row} (a section of the township {} across and {} down is missing)",
                col / 24,
                row / 24
            )));
        }
        Ok(SurveyGrid {
            width,
            height,
            cells: cells.into_iter().flatten().collect(),
        })
    }

    /// The box around the cells' middles, with a margin of `margin` degrees.
    pub fn bbox(&self, margin: f64) -> Envelope {
        let mut around = Envelope::empty();
        for cell in &self.cells {
            around.expand(cell.lon, cell.lat);
        }
        Envelope::new(
            around.min_x - margin,
            around.max_x + margin,
            around.min_y - margin,
            around.max_y + margin,
        )
    }
}

/// The index of the first of `outlines` that holds the point, for giving each cell the soil
/// map unit its middle lies in.
pub fn outline_at(outlines: &[MultiPolygon<f64>], lon: f64, lat: f64) -> Option<usize> {
    let point = Point::new(lon, lat);
    outlines.iter().position(|outline| outline.contains(&point))
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// A township's 36 sections as exact squares of 0.02 degrees, its north-west corner at
    /// (`west`, `north`).
    fn square_sections(t: Township, west: f64, north: f64) -> Vec<Section> {
        (1..=36u32)
            .map(|number| {
                let probe = Section {
                    township: t,
                    number,
                    outline: Polygon::new(LineString::from(Vec::<Coord<f64>>::new()), Vec::new()),
                };
                let (col, row) = probe.place_in_township();
                let (w, n) = (west + 0.02 * col as f64, north - 0.02 * row as f64);
                let ring = vec![
                    Coord { x: w, y: n },
                    Coord { x: w + 0.01, y: n },
                    Coord { x: w + 0.02, y: n },
                    Coord {
                        x: w + 0.02,
                        y: n - 0.02,
                    },
                    Coord { x: w, y: n - 0.02 },
                    Coord { x: w, y: n },
                ];
                Section {
                    township: t,
                    number,
                    outline: Polygon::new(LineString::from(ring), Vec::new()),
                }
            })
            .collect()
    }

    #[test]
    fn the_requests_are_the_services_forms() {
        let bbox = Envelope::new(-101.9, -101.8, 37.0, 37.1);
        assert_eq!(
            dep3_window_url(bbox, 667, 500).unwrap(),
            "https://elevation.nationalmap.gov/arcgis/rest/services/3DEPElevation/ImageServer/exportImage\
             ?bbox=-101.9,37,-101.8,37.1&bboxSR=4326&imageSR=4326&size=667,500&format=tiff\
             &pixelType=F32&interpolation=RSP_BilinearInterpolation&f=image"
        );
        assert!(dep3_window_url(bbox, 9000, 10).is_err());
        assert!(dep3_window_url(bbox, 0, 10).is_err());
        assert!(
            plss_sections_url(bbox).contains("/MapServer/2/query?geometry=-101.9,37,-101.8,37.1&")
        );
        assert!(plss_sections_url(bbox).ends_with("&outSR=4326&f=geojson"));
        // The format's plus sign arrives as %2B, and the query is encoded.
        let form = sda_form("SELECT 1 FROM a WHERE b = 'c'");
        assert_eq!(
            form,
            "query=SELECT%201%20FROM%20a%20WHERE%20b%20%3D%20%27c%27&format=JSON%2BCOLUMNNAME"
        );
        let sql = sda_polygons_sql(bbox);
        assert!(
            sql.contains("'polygon((-101.9 37, -101.8 37, -101.8 37.1, -101.9 37.1, -101.9 37))'")
        );
        assert!(
            sda_components_sql(&[12, 7])
                .contains("WHERE mukey IN (12,7) ORDER BY mukey, comppct_r DESC")
        );
        assert!(sda_horizons_sql(&[12]).contains("c.mukey IN (12) ORDER BY c.cokey, h.hzdept_r"));
    }

    #[test]
    fn a_soil_answer_reads_as_rows_by_column() {
        let json = br#"{"Table":[["mukey","compname","comppct_r","majcompflag","weg","wei"],
            ["1382580","Atchison","90","Yes","4L","86"],
            ["1382580","Otero","10","No ","3",null]]}"#;
        let rows = read_sda_table(json, "components").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].text("compname"), Some("Atchison"));
        assert_eq!(rows[0].number("comppct_r"), Some(90.0));
        assert_eq!(rows[0].text("weg"), Some("4L"));
        assert_eq!(rows[0].number("weg"), None);
        // A flag's trailing space is trimmed; a null and a missing column are none.
        assert_eq!(rows[1].text("majcompflag"), Some("No"));
        assert_eq!(rows[1].number("wei"), None);
        assert_eq!(rows[1].text("taxorder"), None);
        assert!(read_sda_table(b"{}", "empty").unwrap().is_empty());
        assert!(read_sda_table(b"{\"error\":\"bad\"}", "refused").is_err());
        assert!(read_sda_table(b"<html>", "not json").is_err());
        assert!(read_sda_table(br#"{"Table":[["a","b"],["1"]]}"#, "short").is_err());
    }

    #[test]
    fn outlines_read_from_their_text() {
        let one =
            read_wkt_polygons("POLYGON ((0 0, 4 0, 4 4, 0 4, 0 0), (1 1, 2 1, 2 2, 1 2, 1 1))")
                .unwrap();
        assert_eq!(one.0.len(), 1);
        assert_eq!(one.0[0].interiors().len(), 1);
        assert!(one.contains(&Point::new(3.0, 3.0)));
        // In the hole is outside.
        assert!(!one.contains(&Point::new(1.5, 1.5)));
        let two = read_wkt_polygons(
            "multipolygon(((0 0,1 0,1 1,0 1,0 0)),((5 5,6 5,6 6,5 6,5 5),(5.2 5.2,5.4 5.2,5.4 5.4,5.2 5.4,5.2 5.2)))",
        )
        .unwrap();
        assert_eq!(two.0.len(), 2);
        assert_eq!(two.0[1].interiors().len(), 1);
        assert!(two.contains(&Point::new(5.8, 5.8)) && !two.contains(&Point::new(3.0, 3.0)));
        assert_eq!(outline_at(&[one, two], 5.8, 5.8), Some(1));
        assert!(read_wkt_polygons("POINT (1 2)").is_err());
        assert!(read_wkt_polygons("POLYGON ((0 0, 1 x, 1 1))").is_err());
        assert!(read_wkt_polygons("POLYGON ((0 0, 1 0, 1 1)").is_err());
    }

    #[test]
    fn townships_and_sections_read_from_the_survey() {
        let t = Township::from_plssid("KS060330S0410W0").unwrap();
        assert_eq!(t, township(33, 41));
        assert_eq!(t.label(), "T33S R41W (KS, meridian 6)");
        // The same numbers across the state line are another township.
        let colorado = Township::from_plssid("CO060330S0410W0").unwrap();
        assert_ne!(colorado, t);
        assert_eq!((colorado.township, colorado.range), (33, 41));
        // A fractional township and a short identifier are not read.
        assert_eq!(Township::from_plssid("KS060332S0410W0"), None);
        assert_eq!(Township::from_plssid("KS06"), None);
        let geojson = br#"{"type":"FeatureCollection","features":[
          {"type":"Feature","properties":{"PLSSID":"KS060330S0410W0","FRSTDIVNO":"7","FRSTDIVTYP":"SN"},
           "geometry":{"type":"Polygon","coordinates":[[[-101.9,37.2],[-101.88,37.2],[-101.88,37.18],[-101.9,37.18],[-101.9,37.2]]]}},
          {"type":"Feature","properties":{"PLSSID":"KS060330S0410W0","FRSTDIVNO":"L1","FRSTDIVTYP":"LT"},
           "geometry":{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,1],[0,0]]]}},
          {"type":"Feature","properties":{"PLSSID":"KS060332S0410W0","FRSTDIVNO":"8","FRSTDIVTYP":"SN"},
           "geometry":{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,1],[0,0]]]}}]}"#;
        let sections = read_plss_sections(geojson, "sections").unwrap();
        assert_eq!(sections.len(), 1);
        assert_eq!((sections[0].township, sections[0].number), (t, 7));
        let cut = br#"{"type":"FeatureCollection","exceededTransferLimit":true,"features":[]}"#;
        assert!(
            read_plss_sections(cut, "sections")
                .unwrap_err()
                .to_string()
                .contains("smaller area")
        );
        assert!(read_plss_sections(b"{}", "sections").is_err());
    }

    #[test]
    fn sections_are_numbered_back_and_forth_from_the_north_east() {
        let at = |number: u32| {
            Section {
                township: township(33, 41),
                number,
                outline: Polygon::new(LineString::from(Vec::<Coord<f64>>::new()), Vec::new()),
            }
            .place_in_township()
        };
        assert_eq!(at(1), (5, 0));
        assert_eq!(at(6), (0, 0));
        assert_eq!(at(7), (0, 1));
        assert_eq!(at(12), (5, 1));
        assert_eq!(at(13), (5, 2));
        assert_eq!(at(31), (0, 5));
        assert_eq!(at(36), (5, 5));
    }

    #[test]
    fn a_block_of_townships_becomes_a_grid_of_quarter_quarters() {
        // Two townships side by side: R42W to the west of R41W.
        let (west, east) = (township(33, 42), township(33, 41));
        let mut sections = square_sections(west, -102.0, 37.3);
        sections.extend(square_sections(east, -101.88, 37.3));
        let grid = SurveyGrid::new(&[east, west], &sections).unwrap();
        assert_eq!((grid.width, grid.height, grid.cells.len()), (48, 24, 1152));
        // The north-west cell is the north-west quarter-quarter of section 6 of the west
        // township; its middle is an eighth of a section in from the corner.
        let first = &grid.cells[0];
        assert_eq!(
            (first.township, first.section, first.quarter),
            (west, 6, "NW")
        );
        assert!((first.lon - (-102.0 + 0.0025)).abs() < 1e-12);
        assert!((first.lat - (37.3 - 0.0025)).abs() < 1e-12);
        assert_eq!(first.quarter_id, 0);
        // The north-east cell is in section 1 of the east township.
        let last_of_row = &grid.cells[47];
        assert_eq!(
            (
                last_of_row.township,
                last_of_row.section,
                last_of_row.quarter
            ),
            (east, 1, "NE")
        );
        assert_eq!(last_of_row.quarter_id, 23);
        // The cell at column 26, row 5 is in the east township's section 7 (second row,
        // westmost), its north-east quarter; the cell south-east of it is in the south-east one.
        let cell = &grid.cells[5 * 48 + 26];
        assert_eq!((cell.col, cell.row), (26, 5));
        assert_eq!((cell.township, cell.section, cell.quarter), (east, 7, "NE"));
        let cell = &grid.cells[7 * 48 + 27];
        assert_eq!((cell.section, cell.quarter), (7, "SE"));
        // Four cells to a quarter section, 2 by 2, and 288 quarter sections in all.
        let mut counts = vec![0; 288];
        for cell in &grid.cells {
            counts[cell.quarter_id] += 1;
            let (c, r) = (cell.col / 2, cell.row / 2);
            assert_eq!(cell.quarter_id, r * 24 + c);
        }
        assert!(counts.iter().all(|&n| n == 4));
        // Cells run west to east and north to south.
        for row in 0..24 {
            for col in 1..48 {
                assert!(grid.cells[row * 48 + col].lon > grid.cells[row * 48 + col - 1].lon);
            }
        }
        for row in 1..24 {
            assert!(grid.cells[row * 48].lat < grid.cells[(row - 1) * 48].lat);
        }
        // A sixteenth of a section 0.02 degrees square at 37 N is about 60 acres.
        assert!((first.acres - 60.6).abs() < 1.0, "{}", first.acres);
        let around = grid.bbox(0.01);
        assert!(around.min_x < -102.0 && around.max_x > -101.76);
        // A missing section, a section twice and a ragged block are refused.
        let short: Vec<Section> = sections
            .iter()
            .filter(|s| !(s.township == east && s.number == 20))
            .cloned()
            .collect();
        assert!(
            SurveyGrid::new(&[east, west], &short)
                .unwrap_err()
                .to_string()
                .contains("no section")
        );
        let mut twice = sections.clone();
        twice.push(sections[3].clone());
        assert!(
            SurveyGrid::new(&[east, west], &twice)
                .unwrap_err()
                .to_string()
                .contains("twice")
        );
        assert!(SurveyGrid::new(&[east, west, township(34, 41)], &sections).is_err());
        assert!(SurveyGrid::new(&[], &sections).is_err());
    }

    #[test]
    fn a_sections_corners_and_area_come_from_its_outline() {
        // A section a little out of square, with extra points along its sides.
        let ring = vec![
            Coord {
                x: -101.900,
                y: 37.2000,
            },
            Coord {
                x: -101.891,
                y: 37.2001,
            },
            Coord {
                x: -101.8818,
                y: 37.2002,
            },
            Coord {
                x: -101.8817,
                y: 37.1930,
            },
            Coord {
                x: -101.8816,
                y: 37.1857,
            },
            Coord {
                x: -101.8999,
                y: 37.1855,
            },
            Coord {
                x: -101.900,
                y: 37.2000,
            },
        ];
        let section = Section {
            township: township(33, 41),
            number: 20,
            outline: Polygon::new(LineString::from(ring), Vec::new()),
        };
        let [nw, ne, se, sw] = section.corners();
        assert_eq!((nw.x, nw.y), (-101.900, 37.2000));
        assert_eq!((ne.x, ne.y), (-101.8818, 37.2002));
        assert_eq!((se.x, se.y), (-101.8816, 37.1857));
        assert_eq!((sw.x, sw.y), (-101.8999, 37.1855));
        // A mile square is 640 acres.
        assert!((section.acres() - 640.0).abs() < 8.0, "{}", section.acres());
        // The sixteen middles lie inside the section, in order.
        for row in 0..4 {
            for col in 0..4 {
                let middle = section.quarter_quarter(col, row);
                assert!(section.outline.contains(&Point::new(middle.x, middle.y)));
                if col > 0 {
                    assert!(middle.x > section.quarter_quarter(col - 1, row).x);
                }
                if row > 0 {
                    assert!(middle.y < section.quarter_quarter(col, row - 1).y);
                }
            }
        }
    }
}
