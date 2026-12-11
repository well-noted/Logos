//! The roads and lakes rasterization on a small area whose answer can be checked by hand: an
//! 8 by 6 grid of 50 m patches in UTM zone 11, an L-shaped road that runs in from the west and
//! turns north, and a lake with an island that the road crosses. The matrices below were worked
//! out by hand (point-to-segment distances rounded to 0.1 m; a patch is lake when its center is
//! inside the outer ring and outside the island). The files come from the same call the import
//! makes (`write_world`), from GeoJSON in longitude and latitude, so the projection, the
//! rasterization, the ASCII grid and the notice are all in the check.

use logos_geo::io::read_ascii_grid;
use logos_geo::place::grid::Resampling;
use logos_geo::place::region::Region;
use logos_geo::place::world::{WorldInputs, write_world};
use logos_geo::{Crs, Envelope};

/// Distance in meters from each patch's center to the road, row 0 the northern row.
const ROAD_DISTANCE: [[f64; 8]; 6] = [
    [150.0, 125.0, 75.0, 25.0, 25.0, 75.0, 125.0, 175.0],
    [100.0, 100.0, 75.0, 25.0, 25.0, 75.0, 125.0, 175.0],
    [50.0, 50.0, 50.0, 25.0, 25.0, 75.0, 125.0, 175.0],
    [0.0, 0.0, 0.0, 0.0, 25.0, 75.0, 125.0, 175.0],
    [50.0, 50.0, 50.0, 50.0, 55.9, 90.1, 134.6, 182.0],
    [100.0, 100.0, 100.0, 100.0, 103.1, 125.0, 160.1, 201.6],
];

/// 1 where the patch's center is in the lake and not on its island.
const LAKE: [[f64; 8]; 6] = [
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
];

const SW: (f64, f64) = (500_000.0, 4_000_000.0);

fn lon_lat(utm: &Crs, x: f64, y: f64) -> [f64; 2] {
    let (lon, lat) = utm.transform(&Crs::wgs84(), x, y).unwrap();
    [lon, lat]
}

#[test]
fn a_small_area_with_a_road_and_a_lake_rasterizes_to_the_hand_worked_numbers() {
    let region = Region::in_utm_grid(11, false, [SW.0, SW.0 + 400.0, SW.1, SW.1 + 300.0]).unwrap();
    let grid = region.patch_grid(50.0).unwrap();
    assert_eq!((grid.width, grid.height), (8, 6));
    let utm = grid.crs().unwrap();
    let p = |x: f64, y: f64| lon_lat(&utm, x, y);

    // The road starts 100 m west of the area, so a patch at the western edge still has it.
    let road = [
        p(499_900.0, 4_000_125.0),
        p(500_200.0, 4_000_125.0),
        p(500_200.0, 4_000_600.0),
    ];
    let roads = serde_json::json!({"type":"FeatureCollection","features":[{
        "type":"Feature","properties":{"highway":"secondary"},
        "geometry":{"type":"LineString","coordinates": road}}]})
    .to_string();
    let outer = [
        p(500_100.0, 4_000_050.0),
        p(500_300.0, 4_000_050.0),
        p(500_300.0, 4_000_250.0),
        p(500_100.0, 4_000_250.0),
        p(500_100.0, 4_000_050.0),
    ];
    let island = [
        p(500_150.0, 4_000_100.0),
        p(500_200.0, 4_000_100.0),
        p(500_200.0, 4_000_200.0),
        p(500_150.0, 4_000_200.0),
        p(500_150.0, 4_000_100.0),
    ];
    let lakes = serde_json::json!({"type":"FeatureCollection","features":[{
        "type":"Feature","properties":{"name":"Pond"},
        "geometry":{"type":"MultiPolygon","coordinates":[[outer, island]]}}]})
    .to_string();

    let dir = std::env::temp_dir().join(format!("logos-geo-golden-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    write_world(
        &dir,
        &WorldInputs {
            grid: &grid,
            elevation: None,
            elevation_method: Resampling::Bilinear,
            land_cover: None,
            waterways_geojson: None,
            rivers_grid: false,
            roads_geojson: Some(&roads),
            lakes_geojson: Some(&lakes),
            fetched: &[],
        },
        None,
    )
    .unwrap();

    let distance = read_ascii_grid(&dir.join("road-distance.asc")).unwrap();
    let mask = read_ascii_grid(&dir.join("lakes.asc")).unwrap();
    assert_eq!((distance.width, distance.height), (8, 6));
    assert_eq!(
        distance.envelope,
        Envelope::new(SW.0, SW.0 + 400.0, SW.1, SW.1 + 300.0)
    );
    for row in 0..6 {
        for col in 0..8 {
            let (d, m) = (
                distance.value(col as i64, row as i64).unwrap(),
                mask.value(col as i64, row as i64).unwrap(),
            );
            assert!(
                (d - ROAD_DISTANCE[row][col]).abs() < 0.05,
                "road distance at row {row}, column {col}: {d} instead of {}",
                ROAD_DISTANCE[row][col]
            );
            assert_eq!(m, LAKE[row][col], "lake at row {row}, column {col}");
        }
    }
    // The island is land, the lake around it is water, and the road crosses the lake at 0 m.
    assert_eq!(mask.value(3, 2), Some(0.0));
    assert_eq!(mask.value(2, 2), Some(1.0));
    assert_eq!(distance.value(2, 3), Some(0.0));
    assert_eq!(mask.value(2, 3), Some(1.0));

    // The files keep their grid's georeference and the notice names both layers once.
    let header = std::fs::read_to_string(dir.join("road-distance.asc")).unwrap();
    assert!(
        header.contains("ncols 8") && header.contains("nrows 6") && header.contains("cellsize 50")
    );
    assert!(header.contains("xllcorner 500000") && header.contains("yllcorner 4000000"));
    assert!(dir.join("road-distance.prj").is_file() && dir.join("lakes.prj").is_file());
    let notice = std::fs::read_to_string(dir.join("ATTRIBUTION.md")).unwrap();
    assert_eq!(notice.matches("## OpenStreetMap roads").count(), 1);
    assert_eq!(notice.matches("## OpenStreetMap lakes").count(), 1);
    assert!(notice.contains("Open Database License"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_world_with_no_road_in_reach_has_no_distance_file_and_no_lake_is_all_zero() {
    let region = Region::in_utm_grid(11, false, [SW.0, SW.0 + 400.0, SW.1, SW.1 + 300.0]).unwrap();
    let grid = region.patch_grid(50.0).unwrap();
    let empty = r#"{"type":"FeatureCollection","features":[]}"#;
    let dir = std::env::temp_dir().join(format!("logos-geo-golden-none-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    write_world(
        &dir,
        &WorldInputs {
            grid: &grid,
            elevation: None,
            elevation_method: Resampling::Bilinear,
            land_cover: None,
            waterways_geojson: None,
            rivers_grid: false,
            roads_geojson: Some(empty),
            lakes_geojson: Some(empty),
            fetched: &[],
        },
        None,
    )
    .unwrap();
    assert!(
        !dir.join("road-distance.asc").exists(),
        "a grid of nothing says nothing"
    );
    let mask = read_ascii_grid(&dir.join("lakes.asc")).unwrap();
    assert!(mask.values.iter().all(|v| *v == 0.0));
    let _ = std::fs::remove_dir_all(&dir);
}
