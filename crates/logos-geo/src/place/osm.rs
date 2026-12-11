//! OpenStreetMap roads and lakes for a world: the Overpass queries, reading their answers,
//! the distance-to-road raster and the lake mask.
//!
//! Nothing here touches the network. The queries are text; [`crate::place::fetch`] sends them.
//!
//! - **Roads** are ways tagged `highway` with a value in [`ROAD_HIGHWAYS`]: the roads a vehicle
//!   can use, down to tracks (forest roads), and not footpaths, cycleways, steps or roads that
//!   are only proposed or under construction. The query reaches [`ROAD_BUFFER_DEGREES`] beyond
//!   the area, so a patch near the edge still gets the distance to a road just outside it.
//! - **Lakes** are ways and multipolygon relations tagged `natural=water` or
//!   `landuse=reservoir`: lakes, ponds, reservoirs and river banks, as polygons with their
//!   islands as holes. A relation whose outer ways don't join into closed rings is dropped.
//! - The **distance raster** holds, for each patch, the straight-line distance in meters from
//!   the patch's center to the nearest road line (0 on a patch a road crosses at its center).
//!   It is exact for the road lines as drawn, not for the patches the roads touch.
//! - The **lake mask** is 1 on each patch whose center is inside a lake polygon (and not
//!   inside one of its islands), else 0.

use rstar::{AABB, PointDistance, RTree, RTreeObject};

use crate::place::region::PatchGrid;
use crate::place::world::Line;
use crate::{Envelope, Error, Raster, Result};

/// The `highway` values that count as roads.
pub const ROAD_HIGHWAYS: &str = "motorway|motorway_link|trunk|trunk_link|primary|primary_link|\
secondary|secondary_link|tertiary|tertiary_link|unclassified|residential|living_street|service|track";

/// How far beyond the area the road query reaches, in degrees (about 5.5 km of latitude).
pub const ROAD_BUFFER_DEGREES: f64 = 0.05;

/// The area's bounding box widened by [`ROAD_BUFFER_DEGREES`], kept on the globe.
pub fn roads_bbox(bbox: Envelope) -> Envelope {
    Envelope::new(
        (bbox.min_x - ROAD_BUFFER_DEGREES).max(-180.0),
        (bbox.max_x + ROAD_BUFFER_DEGREES).min(180.0),
        (bbox.min_y - ROAD_BUFFER_DEGREES).max(-90.0),
        (bbox.max_y + ROAD_BUFFER_DEGREES).min(90.0),
    )
}

/// The Overpass query for the area's road lines (see the module's text for what counts).
pub fn roads_query(bbox: Envelope) -> String {
    let b = roads_bbox(bbox);
    format!(
        "[out:json][timeout:120];way[\"highway\"~\"^({ROAD_HIGHWAYS})$\"]({:.6},{:.6},{:.6},{:.6});out geom;",
        b.min_y, b.min_x, b.max_y, b.max_x
    )
}

/// The Overpass query for the area's water bodies: ways and relations.
pub fn lakes_query(bbox: Envelope) -> String {
    let b = format!(
        "({:.6},{:.6},{:.6},{:.6})",
        bbox.min_y, bbox.min_x, bbox.max_y, bbox.max_x
    );
    format!(
        "[out:json][timeout:120];(way[\"natural\"=\"water\"]{b};relation[\"natural\"=\"water\"]{b};\
way[\"landuse\"=\"reservoir\"]{b};relation[\"landuse\"=\"reservoir\"]{b};);out geom;"
    )
}

fn elements(json: &[u8]) -> Result<Vec<serde_json::Value>> {
    let v: serde_json::Value = serde_json::from_slice(json)
        .map_err(|e| Error::Invalid(format!("the Overpass answer isn't JSON: {e}")))?;
    v.get("elements")
        .and_then(|e| e.as_array())
        .cloned()
        .ok_or_else(|| Error::Invalid("the Overpass answer has no elements".into()))
}

fn points(geometry: Option<&serde_json::Value>) -> Vec<(f64, f64)> {
    geometry
        .and_then(|g| g.as_array())
        .map(|g| {
            g.iter()
                .filter_map(|p| Some((p.get("lon")?.as_f64()?, p.get("lat")?.as_f64()?)))
                .collect()
        })
        .unwrap_or_default()
}

fn tag<'a>(el: &'a serde_json::Value, key: &str) -> &'a str {
    el.get("tags")
        .and_then(|t| t.get(key))
        .and_then(|s| s.as_str())
        .unwrap_or("")
}

/// An Overpass `out geom` answer for [`roads_query`] as GeoJSON lines in longitude and
/// latitude, one feature per way, with `highway`, `name`, `ref` (the road's number) and the
/// way's `osm_id`.
pub fn roads_to_geojson(json: &[u8]) -> Result<String> {
    let mut features = Vec::new();
    for el in elements(json)? {
        if el.get("type").and_then(|t| t.as_str()) != Some("way") {
            continue;
        }
        let pts = points(el.get("geometry"));
        if pts.len() < 2 {
            continue;
        }
        features.push(serde_json::json!({
            "type": "Feature",
            "properties": {
                "highway": tag(&el, "highway"),
                "name": tag(&el, "name"),
                "ref": tag(&el, "ref"),
                "osm_id": el.get("id").cloned().unwrap_or(serde_json::Value::Null),
            },
            "geometry": { "type": "LineString", "coordinates": pts.iter().map(|&(x, y)| [x, y]).collect::<Vec<_>>() },
        }));
    }
    to_text(features)
}

fn to_text(features: Vec<serde_json::Value>) -> Result<String> {
    serde_json::to_string(&serde_json::json!({ "type": "FeatureCollection", "features": features }))
        .map_err(|e| Error::Invalid(e.to_string()))
}

/// One polygon: the outer ring first, then its islands. Rings are closed.
pub type Polygon = Vec<Vec<(f64, f64)>>;

/// An Overpass `out geom` answer for [`lakes_query`] as GeoJSON `MultiPolygon` features in
/// longitude and latitude, one per way or relation, with `kind` (`water` or `reservoir`),
/// `water` (OpenStreetMap's own sub-tag: lake, pond, river...), `name` and `osm_id`.
pub fn lakes_to_geojson(json: &[u8]) -> Result<String> {
    let mut features = Vec::new();
    for el in elements(json)? {
        let kind = if tag(&el, "natural") == "water" {
            "water"
        } else if tag(&el, "landuse") == "reservoir" {
            "reservoir"
        } else {
            continue;
        };
        let polygons: Vec<Polygon> = match el.get("type").and_then(|t| t.as_str()) {
            Some("way") => {
                let ring = points(el.get("geometry"));
                if ring.len() >= 4 && ring.first() == ring.last() {
                    vec![vec![ring]]
                } else {
                    Vec::new()
                }
            }
            Some("relation") => {
                let (mut outer, mut inner) = (Vec::new(), Vec::new());
                for m in el
                    .get("members")
                    .and_then(|m| m.as_array())
                    .into_iter()
                    .flatten()
                {
                    if m.get("type").and_then(|t| t.as_str()) != Some("way") {
                        continue;
                    }
                    let pts = points(m.get("geometry"));
                    if pts.len() < 2 {
                        continue;
                    }
                    match m.get("role").and_then(|r| r.as_str()) {
                        Some("inner") => inner.push(pts),
                        _ => outer.push(pts),
                    }
                }
                assemble(join_rings(outer), join_rings(inner))
            }
            _ => continue,
        };
        if polygons.is_empty() {
            continue;
        }
        let coords: Vec<_> = polygons
            .iter()
            .map(|p| {
                p.iter()
                    .map(|r| r.iter().map(|&(x, y)| [x, y]).collect::<Vec<_>>())
                    .collect::<Vec<_>>()
            })
            .collect();
        features.push(serde_json::json!({
            "type": "Feature",
            "properties": {
                "kind": kind,
                "water": tag(&el, "water"),
                "name": tag(&el, "name"),
                "osm_id": el.get("id").cloned().unwrap_or(serde_json::Value::Null),
            },
            "geometry": { "type": "MultiPolygon", "coordinates": coords },
        }));
    }
    to_text(features)
}

/// Joins ways end to end into closed rings. A way is flipped when its end meets the ring's
/// end; a chain that never closes is dropped.
pub fn join_rings(mut ways: Vec<Vec<(f64, f64)>>) -> Vec<Vec<(f64, f64)>> {
    let mut rings = Vec::new();
    while let Some(mut ring) = ways.pop() {
        loop {
            if ring.len() >= 4 && ring.first() == ring.last() {
                rings.push(ring);
                break;
            }
            let end = *ring.last().expect("a way has points");
            let next = ways
                .iter()
                .position(|w| w.first() == Some(&end) || w.last() == Some(&end));
            match next {
                Some(i) => {
                    let mut w = ways.remove(i);
                    if w.first() != Some(&end) {
                        w.reverse();
                    }
                    ring.extend(w.into_iter().skip(1));
                }
                None => break,
            }
        }
    }
    rings
}

/// Each island goes to the first outer ring that contains its first point.
fn assemble(outer: Vec<Vec<(f64, f64)>>, inner: Vec<Vec<(f64, f64)>>) -> Vec<Polygon> {
    let mut polygons: Vec<Polygon> = outer.into_iter().map(|r| vec![r]).collect();
    for hole in inner {
        let p = hole[0];
        if let Some(poly) = polygons.iter_mut().find(|poly| in_ring(&poly[0], p.0, p.1)) {
            poly.push(hole);
        }
    }
    polygons
}

/// Even-odd ray test of a point against one closed ring.
pub fn in_ring(ring: &[(f64, f64)], x: f64, y: f64) -> bool {
    let mut inside = false;
    for w in ring.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if (y0 > y) != (y1 > y) && x < (x1 - x0) * (y - y0) / (y1 - y0) + x0 {
            inside = !inside;
        }
    }
    inside
}

/// Lake GeoJSON in longitude and latitude to polygons in the grid's UTM meters, and the same
/// as GeoJSON with coordinates rounded to 1 cm. A polygon wholly outside the grid's envelope
/// is left out; one that reaches beyond it is kept whole.
pub fn project_lakes(geojson: &str, grid: &PatchGrid) -> Result<(String, Vec<Polygon>)> {
    let v: serde_json::Value =
        serde_json::from_str(geojson).map_err(|e| Error::Invalid(e.to_string()))?;
    let wgs = crate::Crs::wgs84();
    let utm = grid.crs()?;
    let e = grid.envelope;
    let (mut features, mut all) = (Vec::new(), Vec::new());
    for f in v["features"].as_array().into_iter().flatten() {
        let mut kept: Vec<Polygon> = Vec::new();
        for poly in f["geometry"]["coordinates"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let mut projected: Polygon = Vec::new();
            for ring in poly.as_array().into_iter().flatten() {
                let mut r = Vec::new();
                for c in ring.as_array().into_iter().flatten() {
                    if let (Some(x), Some(y)) = (c[0].as_f64(), c[1].as_f64()) {
                        r.push(wgs.transform(&utm, x, y)?);
                    }
                }
                if r.len() >= 4 {
                    projected.push(r);
                }
            }
            let Some(outer) = projected.first() else {
                continue;
            };
            let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
            for &(x, y) in outer {
                (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
            }
            if x1 < e.min_x || x0 > e.max_x || y1 < e.min_y || y0 > e.max_y {
                continue;
            }
            kept.push(projected);
        }
        if kept.is_empty() {
            continue;
        }
        let round = |v: f64| (v * 100.0).round() / 100.0;
        let coords: Vec<_> = kept
            .iter()
            .map(|p| {
                p.iter()
                    .map(|r| {
                        r.iter()
                            .map(|&(x, y)| [round(x), round(y)])
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        features.push(serde_json::json!({
            "type": "Feature",
            "properties": f["properties"],
            "geometry": { "type": "MultiPolygon", "coordinates": coords },
        }));
        all.extend(kept);
    }
    Ok((to_text(features)?, all))
}

/// Road lines in longitude and latitude to lines in the grid's UTM meters, not clipped (the
/// distance to a road just outside the area counts).
pub fn project_lines(geojson: &str, grid: &PatchGrid) -> Result<Vec<Line>> {
    let v: serde_json::Value =
        serde_json::from_str(geojson).map_err(|e| Error::Invalid(e.to_string()))?;
    let wgs = crate::Crs::wgs84();
    let utm = grid.crs()?;
    let mut out = Vec::new();
    for f in v["features"].as_array().into_iter().flatten() {
        let mut pts = Vec::new();
        for c in f["geometry"]["coordinates"]
            .as_array()
            .into_iter()
            .flatten()
        {
            if let (Some(x), Some(y)) = (c[0].as_f64(), c[1].as_f64()) {
                pts.push(wgs.transform(&utm, x, y)?);
            }
        }
        if pts.len() >= 2 {
            out.push(pts);
        }
    }
    Ok(out)
}

struct Segment {
    a: (f64, f64),
    b: (f64, f64),
}

impl RTreeObject for Segment {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners([self.a.0, self.a.1], [self.b.0, self.b.1])
    }
}

impl PointDistance for Segment {
    fn distance_2(&self, p: &[f64; 2]) -> f64 {
        let (dx, dy) = (self.b.0 - self.a.0, self.b.1 - self.a.1);
        let len2 = dx * dx + dy * dy;
        let t = if len2 == 0.0 {
            0.0
        } else {
            (((p[0] - self.a.0) * dx + (p[1] - self.a.1) * dy) / len2).clamp(0.0, 1.0)
        };
        let (qx, qy) = (self.a.0 + t * dx, self.a.1 + t * dy);
        (p[0] - qx).powi(2) + (p[1] - qy).powi(2)
    }
}

/// The distance in meters from each patch's center to the nearest road line, rounded to
/// 0.1 m. With no road line at all every patch is NODATA (NaN).
pub fn road_distance(lines: &[Line], grid: &PatchGrid) -> Result<Raster> {
    let (w, h) = (grid.width as usize, grid.height as usize);
    let mut r = Raster::filled(w, h, grid.envelope, f64::NAN)?;
    r.crs = Some(grid.crs()?);
    let segments: Vec<Segment> = lines
        .iter()
        .flat_map(|l| l.windows(2).map(|s| Segment { a: s[0], b: s[1] }))
        .collect();
    if segments.is_empty() {
        return Ok(r);
    }
    let tree = RTree::bulk_load(segments);
    let (ps, e) = (grid.patch_size_m, grid.envelope);
    for row in 0..h {
        for col in 0..w {
            let p = [
                e.min_x + (col as f64 + 0.5) * ps,
                e.max_y - (row as f64 + 0.5) * ps,
            ];
            if let Some(s) = tree.nearest_neighbor(&p) {
                r.values[row * w + col] = (s.distance_2(&p).sqrt() * 10.0).round() / 10.0;
            }
        }
    }
    Ok(r)
}

/// 1 on each patch whose center is inside a lake polygon and outside its islands, else 0.
pub fn lake_mask(polygons: &[Polygon], grid: &PatchGrid) -> Result<Raster> {
    let (w, h) = (grid.width as usize, grid.height as usize);
    let mut r = Raster::filled(w, h, grid.envelope, 0.0)?;
    r.crs = Some(grid.crs()?);
    let (ps, e) = (grid.patch_size_m, grid.envelope);
    for poly in polygons {
        let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for &(x, y) in &poly[0] {
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
        }
        let c0 = (((x0 - e.min_x) / ps).floor() as i64).max(0);
        let c1 = (((x1 - e.min_x) / ps).ceil() as i64).min(w as i64 - 1);
        let r0 = (((e.max_y - y1) / ps).floor() as i64).max(0);
        let r1 = (((e.max_y - y0) / ps).ceil() as i64).min(h as i64 - 1);
        for row in r0..=r1 {
            for col in c0..=c1 {
                let x = e.min_x + (col as f64 + 0.5) * ps;
                let y = e.max_y - (row as f64 + 0.5) * ps;
                // Even-odd over the outer ring and its islands: a point in an island is out.
                let n = poly.iter().filter(|ring| in_ring(ring, x, y)).count();
                if n % 2 == 1 {
                    r.values[row as usize * w + col as usize] = 1.0;
                }
            }
        }
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 10 by 10 grid of 100 m patches with its southwest corner at (500000, 4000000).
    fn grid() -> PatchGrid {
        let e = Envelope::new(500_000.0, 501_000.0, 4_000_000.0, 4_001_000.0);
        PatchGrid {
            zone: 11,
            south: false,
            patch_size_m: 100.0,
            width: 10,
            height: 10,
            envelope: e,
            outline: vec![
                (e.min_x, e.min_y),
                (e.max_x, e.min_y),
                (e.max_x, e.max_y),
                (e.min_x, e.max_y),
                (e.min_x, e.min_y),
            ],
        }
    }

    #[test]
    fn the_road_query_names_the_values_and_reaches_beyond_the_area() {
        let q = roads_query(Envelope::new(-114.0, -113.0, 48.0, 49.0));
        assert!(q.contains("^(motorway|"));
        assert!(q.contains("|track)$"));
        assert!(!q.contains("footway"));
        // South, west, north, east, each 0.05 degrees out.
        assert!(
            q.contains("(47.950000,-114.050000,49.050000,-112.950000)"),
            "{q}"
        );
        let q = lakes_query(Envelope::new(-114.0, -113.0, 48.0, 49.0));
        assert_eq!(
            q.matches("(48.000000,-114.000000,49.000000,-113.000000)")
                .count(),
            4
        );
        assert!(q.contains("relation[\"natural\"=\"water\"]"));
    }

    #[test]
    fn the_road_buffer_stays_on_the_globe() {
        let b = roads_bbox(Envelope::new(-179.99, 179.99, -89.99, 89.99));
        assert_eq!(
            (b.min_x, b.max_x, b.min_y, b.max_y),
            (-180.0, 180.0, -90.0, 90.0)
        );
    }

    // Hand-worked: a road along y = 4000500 from x = 500000 to 501000 runs through the middle
    // of the grid, between rows 4 and 5 (patch centers at y = 4000550 and 4000450 for those
    // rows), so each patch center is 50 m from it in rows 4 and 5, 150 m in rows 3 and 6, and
    // row 0 (center y = 4000950) is 450 m away, row 9 (center y = 4000050) is 450 m away.
    #[test]
    fn distance_to_a_road_is_measured_from_patch_centers() {
        let g = grid();
        let road = vec![vec![(500_000.0, 4_000_500.0), (501_000.0, 4_000_500.0)]];
        let d = road_distance(&road, &g).unwrap();
        for col in 0..10 {
            assert_eq!(d.values[col], 450.0, "row 0");
            assert_eq!(d.values[3 * 10 + col], 150.0);
            assert_eq!(d.values[4 * 10 + col], 50.0);
            assert_eq!(d.values[5 * 10 + col], 50.0);
            assert_eq!(d.values[6 * 10 + col], 150.0);
            assert_eq!(d.values[9 * 10 + col], 450.0);
        }
    }

    // Hand-worked: the road ends at x = 500200. Patch (col 9, row 4) has its center at
    // (500950, 4000550): 750 m east of the end and 50 m north, so sqrt(750^2 + 50^2)
    // = 751.664... which rounds to 751.7.
    #[test]
    fn beyond_the_end_of_a_road_the_distance_is_to_its_end_point() {
        let g = grid();
        let road = vec![vec![(500_000.0, 4_000_500.0), (500_200.0, 4_000_500.0)]];
        let d = road_distance(&road, &g).unwrap();
        assert_eq!(d.values[4 * 10 + 9], 751.7);
        // Col 1's center is at x = 500150, still over the road: 50 m.
        assert_eq!(d.values[4 * 10 + 1], 50.0);
    }

    #[test]
    fn a_road_outside_the_grid_still_counts() {
        let g = grid();
        // 300 m south of the grid's south edge: row 9's centers are 350 m away.
        let road = vec![vec![(499_000.0, 3_999_700.0), (502_000.0, 3_999_700.0)]];
        let d = road_distance(&road, &g).unwrap();
        assert_eq!(d.values[9 * 10 + 5], 350.0);
        assert_eq!(d.values[5], 1250.0);
    }

    #[test]
    fn no_roads_means_no_data() {
        let d = road_distance(&[], &grid()).unwrap();
        assert!(d.values.iter().all(|v| v.is_nan()));
    }

    fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<(f64, f64)> {
        vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)]
    }

    // Hand-worked: a lake from x 500200 to 500600 and y 4000300 to 4000700 covers patch
    // centers at x = 500250..500550 (cols 2 to 5) and y = 4000350..4000650 (rows 3 to 6):
    // 4 by 4 = 16 patches. An island from x 500300 to 500400 and y 4000400 to 4000500 holds
    // the centers (500350, 4000450): col 3, row 5: one patch.
    #[test]
    fn a_lake_mask_counts_patch_centers_and_leaves_islands_out() {
        let g = grid();
        let lake = vec![
            square(500_200.0, 4_000_300.0, 500_600.0, 4_000_700.0),
            square(500_300.0, 4_000_400.0, 500_400.0, 4_000_500.0),
        ];
        let m = lake_mask(&[lake], &g).unwrap();
        let wet: f64 = m.values.iter().sum();
        assert_eq!(wet, 15.0);
        assert_eq!(m.values[5 * 10 + 3], 0.0, "the island");
        assert_eq!(m.values[3 * 10 + 2], 1.0);
        assert_eq!(m.values[6 * 10 + 5], 1.0);
        assert_eq!(m.values[2 * 10 + 2], 0.0);
    }

    #[test]
    fn a_lake_beyond_the_grid_is_clipped_by_the_mask() {
        let g = grid();
        let lake = vec![square(500_800.0, 4_000_800.0, 503_000.0, 4_003_000.0)];
        let m = lake_mask(&[lake], &g).unwrap();
        // Centers x = 500850, 500950 and y = 4000950, 4000850: 2 by 2.
        assert_eq!(m.values.iter().sum::<f64>(), 4.0);
    }

    #[test]
    fn ways_join_into_a_ring_whatever_their_direction() {
        // A square cut in three ways, the second one drawn backward.
        let a = vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)];
        let b = vec![(0.0, 1.0), (1.0, 1.0)];
        let c = vec![(0.0, 1.0), (0.0, 0.0)];
        let rings = join_rings(vec![a, b, c]);
        assert_eq!(rings.len(), 1);
        assert_eq!(rings[0].len(), 5);
        assert_eq!(rings[0].first(), rings[0].last());
        // A chain that doesn't close is dropped.
        assert!(join_rings(vec![vec![(0.0, 0.0), (1.0, 0.0)]]).is_empty());
    }

    #[test]
    fn roads_and_lakes_are_read_from_an_overpass_answer() {
        let roads = serde_json::json!({"elements":[
            {"type":"way","id":7,"tags":{"highway":"primary","name":"US 2","ref":"US 2"},
             "geometry":[{"lat":48.0,"lon":-114.0},{"lat":48.1,"lon":-114.0}]},
            {"type":"node","id":8},
            {"type":"way","id":9,"tags":{"highway":"track"},"geometry":[{"lat":48.0,"lon":-114.0}]}
        ]});
        let text = roads_to_geojson(roads.to_string().as_bytes()).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let f = v["features"].as_array().unwrap();
        assert_eq!(f.len(), 1, "the node and the one-point way are left out");
        assert_eq!(f[0]["properties"]["highway"], "primary");
        assert_eq!(f[0]["properties"]["ref"], "US 2");

        let pt = |lat: f64, lon: f64| serde_json::json!({"lat":lat,"lon":lon});
        let lakes = serde_json::json!({"elements":[
            {"type":"way","id":1,"tags":{"natural":"water","water":"lake","name":"Pond"},
             "geometry":[pt(48.0,-114.0),pt(48.0,-113.9),pt(48.1,-113.9),pt(48.0,-114.0)]},
            {"type":"way","id":2,"tags":{"natural":"water"},
             "geometry":[pt(48.0,-114.0),pt(48.0,-113.9)]},
            {"type":"relation","id":3,"tags":{"landuse":"reservoir","name":"Res"},"members":[
              {"type":"way","role":"outer","geometry":[pt(48.0,-114.0),pt(48.0,-113.0),pt(49.0,-113.0)]},
              {"type":"way","role":"outer","geometry":[pt(49.0,-113.0),pt(49.0,-114.0),pt(48.0,-114.0)]},
              {"type":"way","role":"inner","geometry":[pt(48.4,-113.6),pt(48.4,-113.5),pt(48.5,-113.5),pt(48.4,-113.6)]}]}
        ]});
        let text = lakes_to_geojson(lakes.to_string().as_bytes()).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let f = v["features"].as_array().unwrap();
        assert_eq!(f.len(), 2, "the open way is left out");
        assert_eq!(f[0]["properties"]["water"], "lake");
        assert_eq!(f[0]["properties"]["kind"], "water");
        assert_eq!(f[1]["properties"]["kind"], "reservoir");
        let rings = f[1]["geometry"]["coordinates"][0].as_array().unwrap();
        assert_eq!(rings.len(), 2, "the outer ring and its island");
    }

    #[test]
    fn lakes_are_projected_and_a_far_one_is_dropped() {
        let g = grid();
        let wgs = crate::Crs::wgs84();
        let utm = g.crs().unwrap();
        let ll = |x: f64, y: f64| {
            let (lon, lat) = utm.transform(&wgs, x, y).unwrap();
            [lon, lat]
        };
        let ring =
            |x0, y0, x1, y1| vec![ll(x0, y0), ll(x1, y0), ll(x1, y1), ll(x0, y1), ll(x0, y0)];
        let json = serde_json::json!({"type":"FeatureCollection","features":[
            {"type":"Feature","properties":{"name":"near"},
             "geometry":{"type":"MultiPolygon","coordinates":[[ring(500_200.0,4_000_300.0,500_600.0,4_000_700.0)]]}},
            {"type":"Feature","properties":{"name":"far"},
             "geometry":{"type":"MultiPolygon","coordinates":[[ring(520_000.0,4_020_000.0,521_000.0,4_021_000.0)]]}}
        ]});
        let (text, polys) = project_lakes(&json.to_string(), &g).unwrap();
        assert_eq!(polys.len(), 1);
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["features"].as_array().unwrap().len(), 1);
        let first = &polys[0][0][0];
        assert!((first.0 - 500_200.0).abs() < 0.01 && (first.1 - 4_000_300.0).abs() < 0.01);
        assert_eq!(
            lake_mask(&polys, &g).unwrap().values.iter().sum::<f64>(),
            16.0
        );
    }
}
