//! Slope, aspect, curvature, hillshade and the wetness index on surfaces whose answers are
//! known.

// A cell's index reads several grids at once here.
#![allow(clippy::needless_range_loop)]

mod common;

use common::{assert_no_nan, assert_same_bits, blank, rolled};
use logos_landscape::synthetic::{self, CONE_FALL, PLANE_EAST, PLANE_NORTH};
use logos_landscape::terrain::{self, Curvature, Partial};
use logos_landscape::{Error, Grid};

const NODATA: f64 = -9999.0;

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

fn interior(grid: &Grid, index: usize) -> bool {
    let (row, col) = (grid.row(index), grid.col(index));
    row > 0 && col > 0 && row + 1 < grid.height() && col + 1 < grid.width()
}

#[test]
fn a_plane_has_one_slope_and_one_aspect() {
    let case = synthetic::case("plane");
    let grid = &case.grid;
    let mut slope = blank(grid);
    let mut aspect = blank(grid);
    terrain::slope(grid, &case.elevation, &mut slope).unwrap();
    terrain::aspect(grid, &case.elevation, &mut aspect).unwrap();
    let steepness = (PLANE_EAST * PLANE_EAST + PLANE_NORTH * PLANE_NORTH).sqrt();
    let expected_slope = steepness.atan().to_degrees();
    // Downhill is west of north: the plane rises to the east and falls to the north.
    let expected_aspect = (-PLANE_EAST).atan2(-PLANE_NORTH).to_degrees() + 360.0;
    assert!(close(expected_aspect, 327.53, 0.01));
    for i in 0..grid.len() {
        if interior(grid, i) {
            assert!(
                close(slope[i], expected_slope, 1e-10),
                "slope at {i}: {}",
                slope[i]
            );
            assert!(
                close(aspect[i], expected_aspect, 1e-9),
                "aspect at {i}: {}",
                aspect[i]
            );
        } else {
            assert_eq!((slope[i], aspect[i]), (NODATA, NODATA), "the edge cell {i}");
        }
    }
    // With edge estimates every cell has a value, and a plane's edge cells read as less steep
    // (a neighbor past the edge counts as the center value).
    let mut estimating = grid.clone();
    estimating.edge_estimates = true;
    terrain::slope(&estimating, &case.elevation, &mut slope).unwrap();
    for i in 0..grid.len() {
        if interior(grid, i) {
            assert!(close(slope[i], expected_slope, 1e-10));
        } else {
            assert!(
                slope[i] > 0.0 && slope[i] < expected_slope,
                "the edge cell {i}"
            );
        }
    }
}

#[test]
fn the_four_directions_are_netlogo_headings() {
    // A surface that falls toward each side in turn: the aspect is that side's heading.
    let grid = Grid::new(3, 3, 5.0).unwrap();
    let falls = |east: f64, north: f64| -> f64 {
        let z: Vec<f64> = (0..9)
            .map(|i| {
                let (row, col) = ((i / 3) as f64, (i % 3) as f64);
                -(east * col - north * row)
            })
            .collect();
        let mut out = blank(&grid);
        terrain::aspect(&grid, &z, &mut out).unwrap();
        out[4]
    };
    assert_eq!(falls(0.0, 1.0), 0.0);
    assert_eq!(falls(1.0, 0.0), 90.0);
    assert_eq!(falls(0.0, -1.0), 180.0);
    assert_eq!(falls(-1.0, 0.0), 270.0);
    assert_eq!(falls(1.0, 1.0), 45.0);
    assert_eq!(falls(-1.0, 1.0), 315.0);
    // Due north is 0 and never -0 or 360.
    assert_eq!(falls(0.0, 1.0).to_bits(), 0.0f64.to_bits());
    // A level surface has no aspect, a slope of 0 and no curvature.
    let level = vec![7.0; 9];
    let mut out = blank(&grid);
    terrain::aspect(&grid, &level, &mut out).unwrap();
    assert_eq!(out[4], NODATA);
    terrain::slope(&grid, &level, &mut out).unwrap();
    assert_eq!(out[4], 0.0);
    for kind in [Curvature::Profile, Curvature::Plan, Curvature::Tangential] {
        terrain::curvature(&grid, &level, kind, &mut out).unwrap();
        assert_eq!(out[4], 0.0);
    }
}

#[test]
fn a_cone_slopes_evenly_away_from_its_apex() {
    let case = synthetic::case("cone");
    let grid = &case.grid;
    let mut slope = blank(grid);
    let mut aspect = blank(grid);
    terrain::slope(grid, &case.elevation, &mut slope).unwrap();
    terrain::aspect(grid, &case.elevation, &mut aspect).unwrap();
    let expected = CONE_FALL.atan().to_degrees();
    let mut checked = 0;
    for i in 0..grid.len() {
        if !interior(grid, i) {
            continue;
        }
        let x = (grid.col(i) as f64 + 0.5) * 10.0 - 120.0;
        let y = (grid.height() as f64 - grid.row(i) as f64 - 0.5) * 10.0 - 90.0;
        if x.hypot(y) < 40.0 {
            continue;
        }
        checked += 1;
        assert!(close(slope[i], expected, 0.5), "slope at {i}: {}", slope[i]);
        let away = (x.atan2(y).to_degrees() + 360.0) % 360.0;
        let turn = (aspect[i] - away + 540.0) % 360.0 - 180.0;
        assert!(turn.abs() < 1.0, "aspect at {i}: {} for {away}", aspect[i]);
    }
    assert!(checked > 200);
}

/// The surface `x²/100 + 2y²/100 + xy/100` on a 7 × 7 grid of 10 m cells centered on the
/// origin: a bowl, so every curvature is negative.
fn bowl() -> (Grid, Vec<f64>) {
    let grid = Grid::new(7, 7, 10.0).unwrap();
    let mut z = Vec::new();
    for row in 0..7 {
        for col in 0..7 {
            let (x, y) = ((col as f64 - 3.0) * 10.0, (3.0 - row as f64) * 10.0);
            z.push(x * x / 100.0 + 2.0 * y * y / 100.0 + x * y / 100.0);
        }
    }
    (grid, z)
}

#[test]
fn a_quadratic_surface_gives_its_derivatives_and_curvatures() {
    let (grid, z) = bowl();
    let mut out = blank(&grid);
    // The derivatives of a quadratic are exact: zx = 2x/100 + y/100 and so on.
    for (which, f) in [
        (
            Partial::X,
            (|x, y| 0.02 * x + 0.01 * y) as fn(f64, f64) -> f64,
        ),
        (Partial::Y, |x, y| 0.04 * y + 0.01 * x),
        (Partial::Xx, |_, _| 0.02),
        (Partial::Yy, |_, _| 0.04),
        (Partial::Xy, |_, _| 0.01),
    ] {
        terrain::partial(&grid, &z, which, &mut out).unwrap();
        for i in (0..49).filter(|&i| interior(&grid, i)) {
            let (x, y) = (
                (grid.col(i) as f64 - 3.0) * 10.0,
                (3.0 - grid.row(i) as f64) * 10.0,
            );
            assert!(
                close(out[i], f(x, y), 1e-14),
                "{which:?} at {i}: {}",
                out[i]
            );
        }
    }
    // The curvatures from the formulas, cell by cell.
    let mut profile = blank(&grid);
    let mut plan = blank(&grid);
    let mut tangential = blank(&grid);
    terrain::curvature(&grid, &z, Curvature::Profile, &mut profile).unwrap();
    terrain::curvature(&grid, &z, Curvature::Plan, &mut plan).unwrap();
    terrain::curvature(&grid, &z, Curvature::Tangential, &mut tangential).unwrap();
    for i in (0..49).filter(|&i| interior(&grid, i)) {
        let (x, y) = (
            (grid.col(i) as f64 - 3.0) * 10.0,
            (3.0 - grid.row(i) as f64) * 10.0,
        );
        let (zx, zy) = (0.02 * x + 0.01 * y, 0.04 * y + 0.01 * x);
        let p = zx * zx + zy * zy;
        if p == 0.0 {
            assert_eq!((profile[i], plan[i], tangential[i]), (0.0, 0.0, 0.0));
            continue;
        }
        let q = p + 1.0;
        let along = 0.02 * zx * zx + 2.0 * 0.01 * zx * zy + 0.04 * zy * zy;
        let across = 0.02 * zy * zy - 2.0 * 0.01 * zx * zy + 0.04 * zx * zx;
        assert!(close(profile[i], -along / (p * q.powf(1.5)), 1e-14));
        assert!(close(plan[i], -across / p.powf(1.5), 1e-13));
        assert!(close(tangential[i], -across / (p * q.sqrt()), 1e-14));
        assert!(
            profile[i] < 0.0 && plan[i] < 0.0 && tangential[i] < 0.0,
            "a bowl is concave"
        );
    }
    // Two cells as GRASS 8.5.0's r.slope.aspect printed them for this grid (pcurvature and
    // tcurvature at the cell west of the center, and at the top-left inner cell).
    let west = grid.index(3, 2);
    assert!(close(profile[west], -0.029_741_716_508_907_67, 1e-16));
    assert!(close(tangential[west], -0.027_325_202_042_558_92, 1e-16));
    let corner = grid.index(1, 1);
    assert!(close(profile[corner], -0.019_317_811_536_651_81, 1e-16));
    assert!(close(tangential[corner], -0.023_664_319_132_398_46, 1e-16));
}

#[test]
fn a_hill_is_convex_at_the_top_and_concave_at_the_foot() {
    let case = synthetic::case("hill");
    let grid = &case.grid;
    let top = grid.index(9, 11);
    let mut out = blank(grid);
    terrain::slope(grid, &case.elevation, &mut out).unwrap();
    assert_eq!(out[top], 0.0);
    terrain::aspect(grid, &case.elevation, &mut out).unwrap();
    assert_eq!(out[top], NODATA);
    for kind in [Curvature::Profile, Curvature::Plan, Curvature::Tangential] {
        terrain::curvature(grid, &case.elevation, kind, &mut out).unwrap();
        assert_eq!(out[top], 0.0, "{kind:?} where the gradient is zero");
        // One cell from the top (10 m, well inside the hill's 50 m width) the hill is convex.
        assert!(
            out[top + 1] > 0.0,
            "{kind:?} beside the top: {}",
            out[top + 1]
        );
    }
    // 80 m from the top, beyond the inflection at 50 m, the profile is concave, and the
    // contours still bend around the hill.
    let foot = grid.index(9, 19);
    terrain::curvature(grid, &case.elevation, Curvature::Profile, &mut out).unwrap();
    assert!(out[foot] < 0.0);
    terrain::curvature(grid, &case.elevation, Curvature::Plan, &mut out).unwrap();
    assert!(out[foot] > 0.0);
    // The contour through the foot is a circle of radius 80 m.
    assert!(
        close(out[foot], 1.0 / 80.0, 1e-3),
        "plan curvature {}",
        out[foot]
    );
    assert!(Curvature::from_name("plan") == Ok(Curvature::Plan));
    assert!(matches!(
        Curvature::from_name("mean"),
        Err(Error::Argument(_))
    ));
}

#[test]
fn hillshade_is_the_cosine_to_the_sun() {
    // The plane of the GRASS probe: it rises 0.1 per meter to the east and 0.05 to the north.
    let grid = Grid::new(7, 7, 10.0).unwrap();
    let z: Vec<f64> = (0..49)
        .map(|i| (i % 7) as f64 * 10.0 * 0.1 + (6 - i / 7) as f64 * 10.0 * 0.05)
        .collect();
    let mut out = blank(&grid);
    // r.relief gave 148, 185 and 206 for these suns (GRASS 8.5.0): whole numbers, cut down.
    for (altitude, azimuth, grass) in [
        (30.0, 270.0, 148.0),
        (45.0, 315.0, 185.0),
        (60.0, 90.0, 206.0),
    ] {
        terrain::hillshade(&grid, &z, azimuth, altitude, &mut out).unwrap();
        let zenith = (90.0f64 - altitude).to_radians();
        let az = azimuth.to_radians();
        let expected = 255.0
            * (zenith.cos() - zenith.sin() * az.sin() * 0.1 - zenith.sin() * az.cos() * 0.05)
            / (1.0f64 + 0.01 + 0.0025).sqrt();
        assert!(close(out[24], expected, 1e-9), "{} for {expected}", out[24]);
        assert_eq!(out[24].floor(), grass);
        assert_eq!(out[0], NODATA);
    }
    // The sun overhead lights level ground fully; a slope facing away from a low sun is dark.
    let level = vec![3.0; 49];
    terrain::hillshade(&grid, &level, 123.0, 90.0, &mut out).unwrap();
    assert!(close(out[24], 255.0, 1e-12));
    let steep: Vec<f64> = (0..49).map(|i| (i % 7) as f64 * 10.0 * 3.0).collect();
    terrain::hillshade(&grid, &steep, 90.0, 10.0, &mut out).unwrap();
    assert_eq!(out[24], 0.0, "it faces west and the sun is low in the east");
    assert!(matches!(
        terrain::hillshade(&grid, &level, 0.0, 91.0, &mut out),
        Err(Error::Argument(_))
    ));
    assert!(terrain::hillshade(&grid, &level, f64::NAN, 45.0, &mut out).is_err());
}

#[test]
fn the_wetness_index_is_ln_of_area_over_tangent() {
    let grid = Grid::new(4, 1, 10.0).unwrap();
    let accumulation = [1.0, 250.0, 3.0, 0.0];
    let slope = [45.0, 2.0, 0.0, 5.0];
    let mut out = blank(&grid);
    terrain::wetness_index(&grid, &accumulation, &slope, &mut out).unwrap();
    // One cell of 10 m at 45 degrees: ln(10 / 1).
    assert!(close(out[0], 10.0f64.ln(), 1e-14));
    assert!(close(
        out[1],
        (2500.0 / 2.0f64.to_radians().tan()).ln(),
        1e-12
    ));
    assert_eq!(out[2], NODATA, "level ground has no finite index");
    assert_eq!(out[3], NODATA, "no area");
    let missing = [NODATA, f64::NAN, 1.0, 1.0];
    terrain::wetness_index(&grid, &missing, &[10.0, 10.0, NODATA, 90.0], &mut out).unwrap();
    assert_eq!(out, [NODATA; 4]);
    assert!(matches!(
        terrain::wetness_index(&grid, &accumulation[..3], &slope, &mut out),
        Err(Error::Size {
            expected: 4,
            found: 3,
            ..
        })
    ));
}

#[test]
fn cells_without_data_give_nodata_and_never_nan() {
    let case = synthetic::case("holes");
    let grid = &case.grid;
    let missing: Vec<bool> = case.elevation.iter().map(|&z| grid.is_missing(z)).collect();
    assert_eq!(missing.iter().filter(|&&m| m).count(), 18 + 6 + 1);
    let beside_gap = |i: usize| (0..8).any(|k| grid.neighbor(i, k).is_none_or(|n| missing[n]));
    let mut estimating = grid.clone();
    estimating.edge_estimates = true;
    type Run = fn(&Grid, &[f64], &mut [f64]) -> Result<(), Error>;
    let runs: [(&str, Run); 6] = [
        ("slope", terrain::slope),
        ("aspect", terrain::aspect),
        ("profile", |g, z, o| {
            terrain::curvature(g, z, Curvature::Profile, o)
        }),
        ("plan", |g, z, o| {
            terrain::curvature(g, z, Curvature::Plan, o)
        }),
        ("tangential", |g, z, o| {
            terrain::curvature(g, z, Curvature::Tangential, o)
        }),
        ("hillshade", |g, z, o| {
            terrain::hillshade(g, z, 315.0, 45.0, o)
        }),
    ];
    for (name, run) in runs {
        let mut out = blank(grid);
        run(grid, &case.elevation, &mut out).unwrap();
        assert_no_nan(&out, name);
        for i in 0..grid.len() {
            assert_eq!(
                out[i] == NODATA,
                missing[i] || beside_gap(i),
                "{name} at {i}"
            );
        }
        run(&estimating, &case.elevation, &mut out).unwrap();
        assert_no_nan(&out, name);
        for i in 0..grid.len() {
            assert_eq!(out[i] == NODATA, missing[i], "{name} with estimates at {i}");
        }
    }
    // An infinity counts as missing, and sums too large for a number give NODATA, not NaN.
    let plain = Grid::new(3, 3, 1.0).unwrap();
    let mut z = vec![1.0; 9];
    z[0] = f64::INFINITY;
    let mut out = blank(&plain);
    terrain::slope(&plain, &z, &mut out).unwrap();
    assert_eq!(out[4], NODATA);
    let huge = [1e308, 1e308, 1e308, 0.0, 0.0, 0.0, -1e308, -1e308, -1e308];
    for kind in [Curvature::Profile, Curvature::Plan, Curvature::Tangential] {
        terrain::curvature(&plain, &huge, kind, &mut out).unwrap();
        assert_no_nan(&out, "huge elevations");
    }
    terrain::slope(&plain, &huge, &mut out).unwrap();
    assert_no_nan(&out, "huge elevations");
    // Another NODATA value: -9999 is then an elevation like any other.
    let mut other = Grid::new(3, 3, 1.0).unwrap();
    other.nodata = -1.0;
    let mut z = vec![-9999.0; 9];
    z[0] = -1.0;
    let mut out = blank(&other);
    terrain::slope(&other, &z, &mut out).unwrap();
    assert_eq!(
        out[4], -1.0,
        "the corner is missing, so the center has no slope"
    );
    z[0] = 5.0;
    terrain::slope(&other, &z, &mut out).unwrap();
    assert!(out[4] > 0.0);
}

#[test]
fn a_wrapping_world_has_no_edge_and_no_origin() {
    for name in ["waves-wrap-x", "waves-torus"] {
        let case = synthetic::case(name);
        let grid = &case.grid;
        let (down, right) = if grid.wrap_y { (5, 7) } else { (0, 7) };
        let moved = rolled(grid, &case.elevation, down, right);
        type Run = fn(&Grid, &[f64], &mut [f64]) -> Result<(), Error>;
        let runs: [(&str, Run); 4] = [
            ("slope", terrain::slope),
            ("aspect", terrain::aspect),
            ("profile", |g, z, o| {
                terrain::curvature(g, z, Curvature::Profile, o)
            }),
            ("hillshade", |g, z, o| {
                terrain::hillshade(g, z, 200.0, 35.0, o)
            }),
        ];
        for (what, run) in runs {
            let mut here = blank(grid);
            let mut there = blank(grid);
            run(grid, &case.elevation, &mut here).unwrap();
            run(grid, &moved, &mut there).unwrap();
            // The same surface from a shifted origin gives the same values, shifted.
            assert_same_bits(&rolled(grid, &here, down, right), &there, what);
            let gaps = here.iter().filter(|&&v| v == NODATA).count();
            let expected = if grid.wrap_y { 0 } else { 2 * grid.width() };
            assert_eq!(gaps, expected, "{name} {what}: cells without a result");
        }
    }
}

#[test]
fn sizes_are_checked() {
    let grid = Grid::new(3, 3, 1.0).unwrap();
    let mut out = blank(&grid);
    let mut short = vec![0.0; 8];
    assert!(terrain::slope(&grid, &[0.0; 8], &mut out).is_err());
    assert!(terrain::slope(&grid, &[0.0; 9], &mut short).is_err());
    let message = terrain::aspect(&grid, &[0.0; 4], &mut out)
        .unwrap_err()
        .to_string();
    assert_eq!(
        message,
        "the elevation has 4 values, but the world has 9 patches"
    );
}
