//! Property tests: invariants of the gis primitives' building blocks on random inputs.
//! Where a claim holds exactly in the code (a minimum or a
//! maximum, a comparison) the test asks for it exactly; where it holds in exact arithmetic,
//! to a stated tolerance.

use logos_geo::{Crs, Envelope, Raster, SamplingMethod, SpatialIndex, Transformation};
use proptest::prelude::*;

/// An envelope with corners in a few kilometers of a point, possibly with no width or height.
fn envelope() -> impl Strategy<Value = Envelope> {
    (
        -5000.0..5000.0f64,
        -5000.0..5000.0f64,
        prop_oneof![Just(0.0), 0.0..3000.0f64],
        prop_oneof![Just(0.0), 0.0..3000.0f64],
    )
        .prop_map(|(x, y, w, h)| Envelope::new(x, x + w, y, y + h))
}

/// An envelope with area.
fn area() -> impl Strategy<Value = Envelope> {
    (
        -5000.0..5000.0f64,
        -5000.0..5000.0f64,
        1.0..3000.0f64,
        1.0..3000.0f64,
    )
        .prop_map(|(x, y, w, h)| Envelope::new(x, x + w, y, y + h))
}

/// The distance from a point to an envelope, 0 inside it.
fn distance_to(e: Envelope, x: f64, y: f64) -> f64 {
    let dx = (e.min_x - x).max(0.0).max(x - e.max_x);
    let dy = (e.min_y - y).max(0.0).max(y - e.max_y);
    (dx * dx + dy * dy).sqrt()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// `gis:envelope-union-of` is the smallest envelope holding both: it contains each one's
    /// corners, it is the same either way round and grouped either way, and an envelope's
    /// union with itself is itself. `intersects` is symmetric, and true whenever one holds a
    /// corner of the other.
    #[test]
    fn envelopes_union_and_meet(a in envelope(), b in envelope(), c in envelope()) {
        let u = a.union(b);
        for e in [a, b] {
            prop_assert!(u.contains(e.min_x, e.min_y) && u.contains(e.max_x, e.max_y));
        }
        prop_assert_eq!(u, b.union(a));
        prop_assert_eq!(u.union(c), a.union(b.union(c)));
        prop_assert_eq!(a.union(a), a);
        prop_assert_eq!(a.intersects(b), b.intersects(a));
        if b.contains(a.min_x, a.min_y) || b.contains(a.max_x, a.max_y) {
            prop_assert!(a.intersects(b));
        }
        prop_assert!(a.intersects(u));
    }

    /// `gis:set-transformation` maps the GIS envelope into the NetLogo one, centered, filling
    /// it along at least one axis; `gis:set-transformation-ds` fills it along both. Going to
    /// NetLogo coordinates and back gives the point again, to rounding.
    #[test]
    fn transformations_fit_and_invert(gis in area(), netlogo in area(), x in -1e4..1e4f64, y in -1e4..1e4f64) {
        let size = |e: Envelope| e.width().max(e.height());
        for (t, both) in [(Transformation::new(gis, netlogo).unwrap(), false), (Transformation::differential(gis, netlogo).unwrap(), true)] {
            let m = t.envelope_to_netlogo(gis);
            let slack = 1e-9 * (size(netlogo) + netlogo.min_x.abs().max(netlogo.min_y.abs()));
            prop_assert!(m.min_x >= netlogo.min_x - slack && m.max_x <= netlogo.max_x + slack);
            prop_assert!(m.min_y >= netlogo.min_y - slack && m.max_y <= netlogo.max_y + slack);
            let fills_x = (m.width() - netlogo.width()).abs() <= slack;
            let fills_y = (m.height() - netlogo.height()).abs() <= slack;
            let fits = if both { fills_x && fills_y } else { fills_x || fills_y };
            prop_assert!(fits, "{m:?} in {netlogo:?}");
            let (cx, cy) = m.center();
            let (nx, ny) = netlogo.center();
            prop_assert!((cx - nx).abs() <= slack && (cy - ny).abs() <= slack);
            let (u, v) = t.to_netlogo(x, y);
            let (bx, by) = t.to_gis(u, v);
            let scale = 1e-9 * (x.abs() + y.abs() + size(gis) + gis.min_x.abs() + gis.min_y.abs());
            prop_assert!((bx - x).abs() <= scale && (by - y).abs() <= scale, "({x}, {y}) came back as ({bx}, {by})");
        }
    }

    /// The spatial index finds exactly the items whose envelopes meet an area, as checking
    /// every item would; and it gives every item once, nearest first, at its distance from the
    /// point to rounding.
    #[test]
    fn the_spatial_index_agrees_with_a_search_of_every_item(items in prop::collection::vec(envelope(), 0..60), query in envelope(), x in -6000.0..6000.0f64, y in -6000.0..6000.0f64) {
        let index = SpatialIndex::new(items.iter().copied());
        let expected: Vec<usize> = (0..items.len()).filter(|&i| items[i].intersects(query)).collect();
        prop_assert_eq!(index.candidates(query), expected);
        let order: Vec<(usize, f64)> = index.by_envelope_distance(x, y).collect();
        prop_assert_eq!(order.len(), items.len());
        let mut seen = vec![false; items.len()];
        let mut last = 0.0;
        for &(i, d) in &order {
            prop_assert!(!seen[i]);
            seen[i] = true;
            prop_assert!(d >= last, "not nearest first");
            last = d;
            let want = distance_to(items[i], x, y);
            prop_assert!((d - want).abs() <= 1e-9 * (want + 1.0), "item {i}: {d} against {want}");
        }
    }

    /// A raster's minimum and maximum bound every value with data; the mean over its whole
    /// envelope is the mean of its values, within those bounds; bilinear sampling inside it
    /// never leaves them (it is a weighted mean); nearest-neighbor sampling just above a cell's
    /// lower left corner gives that cell's value exactly.
    #[test]
    fn raster_samples_stay_within_the_values(width in 1usize..12, height in 1usize..12, env in area(), seed in any::<u64>(), points in prop::collection::vec((0.0..1.0f64, 0.0..1.0f64), 1..20)) {
        let mut state = seed;
        let mut next = || {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        let values: Vec<f64> = (0..width * height).map(|_| -50.0 + 100.0 * next()).collect();
        let raster = Raster::from_values(width, height, env, values.clone()).unwrap();
        let (low, high) = (raster.minimum().unwrap(), raster.maximum().unwrap());
        prop_assert!(values.iter().all(|&v| low <= v && v <= high));
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        let whole = raster.sample_area(env);
        prop_assert!((whole - mean).abs() <= 1e-12 * 100.0 && whole >= low - 1e-12 && whole <= high + 1e-12);
        for (fx, fy) in points {
            let (x, y) = (env.min_x + fx * env.width(), env.min_y + fy * env.height());
            let v = raster.sample(x, y, SamplingMethod::Bilinear);
            if !v.is_nan() {
                prop_assert!(v >= low - 1e-9 && v <= high + 1e-9, "bilinear {v} outside [{low}, {high}]");
            }
        }
        for row in 0..height {
            for col in 0..width {
                // The lower left corner of the cell, nudged a hair inside it.
                let x = env.min_x + raster.cell_width() * (col as f64 + 1e-6);
                let y = env.min_y + raster.cell_height() * ((height - 1 - row) as f64 + 1e-6);
                let v = raster.sample(x, y, SamplingMethod::NearestNeighbor);
                prop_assert_eq!(v.to_bits(), values[row * width + col].to_bits(), "cell ({}, {})", col, row);
            }
        }
    }

    /// Projecting a geographic point to Web Mercator and back gives it again, to a
    /// millionth of a second of arc.
    #[test]
    fn a_projection_and_its_inverse_meet(lon in -179.0..179.0f64, lat in -80.0..80.0f64) {
        let wgs = Crs::wgs84();
        let merc = Crs::from_proj_string("+proj=merc +a=6378137 +b=6378137 +lat_ts=0 +lon_0=0 +x_0=0 +y_0=0 +k=1 +units=m +no_defs").unwrap();
        let (x, y) = wgs.transform(&merc, lon, lat).unwrap();
        let (lon2, lat2) = merc.transform(&wgs, x, y).unwrap();
        prop_assert!((lon2 - lon).abs() <= 3e-10 && (lat2 - lat).abs() <= 3e-10, "({lon}, {lat}) came back as ({lon2}, {lat2})");
    }
}
