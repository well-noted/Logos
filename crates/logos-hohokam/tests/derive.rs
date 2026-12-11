//! The canal derivation on a valley whose answer is known, and the layer's file format.

use logos_hohokam::asc::GeoGrid;
use logos_hohokam::derive::{self, Params};
use logos_hohokam::geojson::{self, CanalFeature};

const COLS: usize = 160;
const ROWS: usize = 70;
const CELL: f64 = 30.0;
const RIVER_ROW: usize = 57;

/// A river along row 57 falling 2 m per km eastward, a plain rising 1.5 m per 100 m on both
/// sides of it, and the river bed half a meter below its banks, as an ESRI ASCII grid at a made-up origin.
fn valley_asc() -> String {
    let mut out = format!(
        "ncols {COLS}
nrows {ROWS}
xllcorner 400000
yllcorner 3700000
cellsize {CELL}
NODATA_value -9999
"
    );
    for row in 0..ROWS {
        let mut line = Vec::new();
        for col in 0..COLS {
            let x = col as f64 * CELL;
            let river_z = 400.0 - 0.002 * x;
            let away = (row as f64 - RIVER_ROW as f64).abs() * CELL;
            let trench = if row == RIVER_ROW { -0.5 } else { 0.0 };
            line.push(format!("{:.3}", river_z + 0.015 * away + trench));
        }
        out.push_str(&line.join(" "));
        out.push('\n');
    }
    out
}

fn params() -> Params {
    Params {
        river_area_m2: 2.0e5,
        length_m: 3_000.0,
        ..Params::default()
    }
}

#[test]
fn a_canal_leaves_the_river_and_follows_the_terrace_down_the_valley() {
    let geo = GeoGrid::parse(&valley_asc()).unwrap();
    let p = params();
    // an intake on the river, in the west
    let intake = geo.grid.index(RIVER_ROW, 8);
    let d = derive::derive_canal(&geo.grid, &geo.values, None, intake, None, &p)
        .unwrap()
        .expect("a canal");
    assert_eq!(d.cells[0], intake);
    let end = *d.cells.last().unwrap();
    let straight = {
        let (a, b) = (geo.center(intake), geo.center(end));
        ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
    };
    assert!(
        (0.9 * p.length_m..=p.length_m).contains(&straight),
        "straight-line length {straight}"
    );
    // not much longer than the straight line
    assert!(
        d.length_m < 1.4 * straight,
        "sinuosity {}",
        d.length_m / straight
    );
    // it follows the water surface: the ground it crosses stays near the surface, so it is mostly
    // neither cut nor fill
    assert!(
        d.cut_share + d.fill_share < 0.2,
        "cut {} fill {}",
        d.cut_share,
        d.fill_share
    );
    assert!(
        d.confidence > 0.3 && d.confidence <= 0.4,
        "confidence {}",
        d.confidence
    );
    // it never runs down the river
    let river = derive::river_mask(&geo.grid, &geo.values, &p).unwrap();
    assert!(
        d.cells.iter().skip(1).all(|&c| !river[c]),
        "the canal enters the river"
    );
    // it heads east (downstream), because that is where the water surface falls below the ground
    // it commands: its end is east of its start
    assert!(geo.center(end).0 > geo.center(intake).0 + 2_000.0);
}

#[test]
fn a_steeper_design_slope_takes_the_canal_further_up_the_terrace() {
    // The faster the surface falls, the closer to the river's own level the canal runs, so it
    // stays nearer the river; a gentle slope lets it hold height and end further up the terrace.
    let geo = GeoGrid::parse(&valley_asc()).unwrap();
    let intake = geo.grid.index(RIVER_ROW, 8);
    let rows_from_river = |slope: f64| {
        let mut p = params();
        p.design_slope = slope;
        let d = derive::derive_canal(&geo.grid, &geo.values, None, intake, None, &p)
            .unwrap()
            .expect("a canal");
        RIVER_ROW as f64 - geo.grid.row(*d.cells.last().unwrap()) as f64
    };
    // the river falls 0.002. After 2.7 km a canal at 0.0005 has fallen 1.6 m (with its sinuosity)
    // and one at 0.001 has fallen 3.2 m, against the river's 5.4 m: the gentler canal is 3.8 m above
    // the river and the other 2.2 m, which on a plain rising 1.5 m per 100 m is about 8 and 5 rows
    let (gentle, steep) = (rows_from_river(0.0005), rows_from_river(0.001));
    assert!(gentle > steep + 2.0, "{gentle} against {steep}");
}

#[test]
fn forbidden_cells_are_not_crossed() {
    let geo = GeoGrid::parse(&valley_asc()).unwrap();
    let p = params();
    let intake = geo.grid.index(RIVER_ROW, 8);
    let free = derive::derive_canal(&geo.grid, &geo.values, None, intake, None, &p)
        .unwrap()
        .unwrap();
    // wall off the rows around the cells the free canal used from its 21st to its 30th step
    let mut forbid = vec![false; geo.grid.len()];
    for &c in &free.cells[20..30] {
        let row = geo.grid.row(c);
        for r in row.saturating_sub(3)..=(row + 3).min(ROWS - 1) {
            forbid[geo.grid.index(r, geo.grid.col(c))] = true;
        }
    }
    let walled =
        derive::derive_canal(&geo.grid, &geo.values, Some(&forbid), intake, None, &p).unwrap();
    if let Some(w) = walled {
        assert!(
            w.cells.iter().all(|&c| !forbid[c]),
            "the canal crosses a forbidden cell"
        );
    }
}

#[test]
fn the_intake_can_be_found_on_the_river_where_the_valley_floor_begins() {
    let geo = GeoGrid::parse(&valley_asc()).unwrap();
    let p = Params {
        river_area_m2: 2.0e5,
        floor_slope_deg: 6.0,
        ..Params::default()
    };
    let intake = derive::auto_intake(&geo.grid, &geo.values, &p)
        .unwrap()
        .expect("an intake");
    let river = derive::river_mask(&geo.grid, &geo.values, &p).unwrap();
    assert!(river[intake]);
}

#[test]
fn the_layer_is_valid_geojson_with_the_properties_the_model_reads() {
    let geo = GeoGrid::parse(&valley_asc()).unwrap();
    let p = params();
    let intake = geo.grid.index(RIVER_ROW, 8);
    let d = derive::derive_canal(&geo.grid, &geo.values, None, intake, None, &p)
        .unwrap()
        .unwrap();
    let f = derive::feature(|c| geo.center(c), &d, &p, "derived-1", CELL);
    assert_eq!(f.source, "derived");
    let text = geojson::write(&[
        f.clone(),
        CanalFeature {
            name: "a \"quoted\" name".into(),
            ..f.clone()
        },
    ]);
    let v: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
    assert_eq!(v["type"], "FeatureCollection");
    let first = &v["features"][0];
    assert_eq!(first["geometry"]["type"], "LineString");
    for key in [
        "canal_id",
        "name",
        "order",
        "source",
        "confidence",
        "method",
        "length_m",
    ] {
        assert!(
            first["properties"].get(key).is_some(),
            "missing property {key}"
        );
    }
    assert_eq!(v["features"][1]["properties"]["name"], "a \"quoted\" name");
    let coords = first["geometry"]["coordinates"].as_array().unwrap();
    assert!(
        coords.len() >= 2 && coords.len() < d.cells.len(),
        "the line is simplified"
    );
    // the first point is the intake's center, in the grid's projection
    let c0 = geo.center(intake);
    assert!((coords[0][0].as_f64().unwrap() - c0.0).abs() < 1e-3);
    assert!((coords[0][1].as_f64().unwrap() - c0.1).abs() < 1e-3);
}

#[test]
fn the_grid_reader_places_cells_in_the_grids_projection() {
    let geo = GeoGrid::parse(&valley_asc()).unwrap();
    // the top-left cell's center is half a cell inside the north-west corner
    let (x, y) = geo.center(0);
    assert!(
        (x - 400_015.0).abs() < 1e-9
            && (y - (3_700_000.0 + ROWS as f64 * CELL - 15.0)).abs() < 1e-9
    );
    assert_eq!(geo.cell_at(x, y), Some(0));
    assert_eq!(geo.cell_at(399_999.0, y), None);
    // and the bottom-right
    let last = geo.grid.len() - 1;
    let (x, y) = geo.center(last);
    assert_eq!(geo.cell_at(x, y), Some(last));
}
