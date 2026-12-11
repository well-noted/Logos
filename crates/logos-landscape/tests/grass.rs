//! Conformance level 3: this crate against GRASS GIS 8.5.0, from outputs recorded once by
//! `tools/landscape/grass_refs.py` in `corpus/landscape/grass/`. The tests need no GRASS. Where the
//! folder is not in the tree (a copy may leave it out) each test says so and passes.
//!
//! What agrees how closely, and why, is in each test. In short: `r.slope.aspect`, `r.relief` and
//! `r.fill.dir` agree to rounding or exactly; `r.watershed`'s multiple flow directions agree to
//! rounding wherever no flat lies upstream; its single flow direction is a different method (a
//! least-cost search, not steepest descent) and agrees closely, not exactly; `r.cost` agrees to
//! rounding; `r.viewshed` agrees except at the edge of what is visible; `r.walk` is another walking
//! rule and agrees in pattern, as does `r.sim.water`, which moves water by random walkers; a year
//! of `r.landscape.evol` agrees in every cell to the 32-bit precision the add-on works in; the
//! LandDyn script's year agrees the same way, limiter included.

// A cell's index reads several grids at once here.
#![allow(clippy::needless_range_loop)]

mod common;

use common::{all_cases, blank, corpus, evol_text, terrain_text};
use logos_landscape::corpus::{
    EROSION_RUNS, LANDDYN_RUNS, SUNS, all_cost_cases, catchment_probes, erosion_case, filled,
    landdyn_flow_share, millimeters, views, walk_sources, water_run,
};
use logos_landscape::erosion::{self, Erosion, Exponent, LandDyn, Law, Options};
use logos_landscape::hydro::{self, Method, NO_FLOW};
use logos_landscape::synthetic::Case;
use logos_landscape::terrain::{self, Curvature, Partial};
use logos_landscape::walkers::{Settings, SplitMix, Walkers};
use logos_landscape::water::{self, Water};
use logos_landscape::{Error, Field, Grid, HEADINGS, ascii, cost, view};

const NODATA: f64 = -9999.0;

/// A recorded GRASS map of a case, or `None` when the case has no such map.
fn grass(case: &str, map: &str) -> Option<Vec<f64>> {
    let path = corpus().join("grass").join(case).join(format!("{map}.asc"));
    let text = std::fs::read_to_string(path).ok()?;
    Some(ascii::read(&text).expect("a recorded map reads").values)
}

/// Whether the references are in this tree; says so when they are not.
fn recorded() -> bool {
    let there = corpus().join("grass/record.json").is_file();
    if !there {
        println!(
            "skipped: corpus/landscape/grass/ (the recorded GRASS outputs) is not in this tree"
        );
    }
    there
}

fn run(
    grid: &Grid,
    z: &[f64],
    f: impl Fn(&Grid, &[f64], &mut [f64]) -> Result<(), Error>,
) -> Vec<f64> {
    let mut out = blank(grid);
    f(grid, z, &mut out).expect("the primitive runs");
    out
}

/// GRASS ran on a world that wraps as a grid with a ring of wrapped cells around it; this
/// takes the ring off again.
fn inner(case: &Case, values: Vec<f64>) -> Vec<f64> {
    let grid = &case.grid;
    let (px, py) = (usize::from(grid.wrap_x), usize::from(grid.wrap_y));
    if px + py == 0 {
        return values;
    }
    let cols = grid.width() + 2 * px;
    let mut out = Vec::with_capacity(grid.len());
    for row in 0..grid.height() {
        for col in 0..grid.width() {
            out.push(values[(row + py) * cols + col + px]);
        }
    }
    out
}

/// Fails unless the two results have data in the same cells and differ by at most `tolerance`
/// there (`turn`: as angles, so 359.9 and 0 are close). Gives the largest difference.
fn assert_close(
    case: &str,
    what: &str,
    ours: &[f64],
    theirs: &[f64],
    tolerance: f64,
    turn: bool,
) -> f64 {
    assert_eq!(ours.len(), theirs.len(), "{case} {what}: sizes");
    let mut worst = 0.0f64;
    for i in 0..ours.len() {
        assert_eq!(
            ours[i] == NODATA,
            theirs[i] == NODATA,
            "{case} {what}: cell {i} is {} here and {} in GRASS",
            ours[i],
            theirs[i]
        );
        let mut d = (ours[i] - theirs[i]).abs();
        if turn && d > 180.0 {
            d = 360.0 - d;
        }
        assert!(
            d <= tolerance,
            "{case} {what}: cell {i} is {} here and {} in GRASS",
            ours[i],
            theirs[i]
        );
        worst = worst.max(d);
    }
    worst
}

/// `r.slope.aspect`: slope to 1e-11 degrees, aspect (its `-n` flag gives headings) to 1e-9
/// degrees and both curvatures to 1e-13 per meter, on every test grid, with the same cells
/// left without a result. The worlds that wrap are compared through a ring of wrapped cells.
///
/// One stated difference: GRASS gives a curvature of 0 where the gradient is 0.001 or less (a
/// probe with planes of 0.00100 and 0.00101 showed the step), and this crate only where the
/// cell is exactly flat. Those cells are left out of the curvature comparison.
#[test]
fn slope_aspect_and_curvature_match_r_slope_aspect() {
    if !recorded() {
        return;
    }
    let mut compared = 0;
    for case in all_cases() {
        for (suffix, estimates) in [("", false), ("_e", true)] {
            let Some(slope) = grass(case.name, &format!("slope{suffix}")) else {
                continue;
            };
            let map = |name: &str| {
                inner(
                    &case,
                    grass(case.name, &format!("{name}{suffix}"))
                        .expect("the suite's maps are all there"),
                )
            };
            let mut grid = case.grid.clone();
            grid.edge_estimates = estimates;
            let z = &case.elevation;
            let name = format!("{}{suffix}", case.name);
            let a = assert_close(
                &name,
                "slope",
                &run(&grid, z, terrain::slope),
                &inner(&case, slope),
                1e-11,
                false,
            );
            let b = assert_close(
                &name,
                "aspect",
                &run(&grid, z, terrain::aspect),
                &map("aspect"),
                1e-9,
                true,
            );
            // Leave GRASS's near-flat zeros out of the curvatures.
            let zx = run(&grid, z, |g, z, o| terrain::partial(g, z, Partial::X, o));
            let zy = run(&grid, z, |g, z, o| terrain::partial(g, z, Partial::Y, o));
            let mut worst = 0.0f64;
            let mut left_out = 0;
            for (kind, grass_name) in [
                (Curvature::Profile, "pcurv"),
                (Curvature::Tangential, "tcurv"),
            ] {
                let mut ours = run(&grid, z, |g, z, o| terrain::curvature(g, z, kind, o));
                let mut theirs = map(grass_name);
                for i in 0..grid.len() {
                    if theirs[i] == 0.0 && ours[i] != NODATA && zx[i].hypot(zy[i]) < 0.001_01 {
                        ours[i] = 0.0;
                        theirs[i] = 0.0;
                        left_out += 1;
                    }
                }
                worst = worst.max(assert_close(
                    &name, grass_name, &ours, &theirs, 1e-13, false,
                ));
            }
            assert!(left_out <= 6, "{name}: {left_out} near-flat cells");
            println!(
                "{name:16} slope {a:.1e}  aspect {b:.1e}  curvature {worst:.1e}  (largest differences)"
            );
            compared += 1;
        }
    }
    assert_eq!(
        compared, 12,
        "ten grids, two of them also with edge estimates"
    );
}

/// `r.slope.aspect`'s `dx`, `dy`, `dxx`, `dyy` and `dxy` are this crate's partial derivatives
/// with the sign turned (GRASS's are of the surface seen from below), to 1e-13.
#[test]
fn partial_derivatives_match_r_slope_aspect() {
    if !recorded() {
        return;
    }
    let mut compared = 0;
    for case in all_cases() {
        for (map, which) in [
            ("dx", Partial::X),
            ("dy", Partial::Y),
            ("dxx", Partial::Xx),
            ("dyy", Partial::Yy),
            ("dxy", Partial::Xy),
        ] {
            let Some(theirs) = grass(case.name, map) else {
                continue;
            };
            let ours: Vec<f64> = run(&case.grid, &case.elevation, |g, z, o| {
                terrain::partial(g, z, which, o)
            })
            .iter()
            .map(|&v| if v == NODATA { v } else { -v })
            .collect();
            assert_close(case.name, map, &ours, &theirs, 1e-13, false);
            compared += 1;
        }
    }
    assert_eq!(compared, 10);
}

/// `r.relief` writes whole numbers: this crate's hillshade cut down to a whole number is
/// GRASS's value in every cell, for three positions of the sun. GRASS lets a cell that faces
/// away from the sun go below 0; this crate stops at 0, as the specification says.
#[test]
fn hillshade_matches_r_relief() {
    if !recorded() {
        return;
    }
    let mut compared = 0;
    for case in all_cases() {
        for (altitude, azimuth) in SUNS {
            let Some(theirs) = grass(case.name, &format!("relief_{altitude}_{azimuth}")) else {
                continue;
            };
            let ours: Vec<f64> = run(&case.grid, &case.elevation, |g, z, o| {
                terrain::hillshade(g, z, azimuth, altitude, o)
            })
            .iter()
            .map(|&v| if v == NODATA { v } else { v.floor() })
            .collect();
            let theirs: Vec<f64> = theirs
                .iter()
                .map(|&v| if v == NODATA { v } else { v.max(0.0) })
                .collect();
            assert_close(case.name, "hillshade", &ours, &theirs, 0.0, false);
            compared += 1;
        }
    }
    assert_eq!(compared, 12, "four grids, three suns");
}

/// `r.fill.dir` (Jenson and Domingue 1988), run on its own output until nothing changes, gives
/// this crate's filled surface exactly, cell for cell. `r.terraflow`, where it ran, gives it to
/// the precision of the 32-bit numbers it writes.
#[test]
fn filling_matches_r_fill_dir() {
    if !recorded() {
        return;
    }
    let (mut compared, mut terraflow) = (0, 0);
    for case in all_cases() {
        let Some(theirs) = grass(case.name, "fill_dir") else {
            continue;
        };
        let ours = filled(&case);
        assert_close(case.name, "filled", &ours, &theirs, 0.0, false);
        compared += 1;
        if let Some(theirs) = grass(case.name, "terraflow_filled") {
            assert_close(
                case.name,
                "filled (r.terraflow)",
                &ours,
                &theirs,
                1e-5,
                false,
            );
            terraflow += 1;
        }
    }
    assert_eq!((compared, terraflow), (4, 2));
}

/// `r.fill.dir`'s directions on the filled surface are steepest descent, as this crate's: at
/// every cell with one steepest neighbor the two are the same direction, and every outlet of
/// this crate (a cell on the edge or beside a cell without data) points out of the map in
/// GRASS. Cells on flats and cells with two equally steep neighbors are decided by different
/// rules and are not compared.
#[test]
fn d8_directions_match_r_fill_dir() {
    if !recorded() {
        return;
    }
    let mut compared = 0;
    for case in all_cases() {
        let Some(theirs) = grass(case.name, "fill_dir_direction") else {
            continue;
        };
        let grid = &case.grid;
        let surface = filled(&case);
        let outlets = grid.outlet_mask(&surface);
        let ours = run(grid, &surface, hydro::flow_direction);
        for i in (0..grid.len()).filter(|&i| surface[i] != NODATA) {
            // GRASS counts degrees counterclockwise from east, 360 for east.
            let heading = (450.0 - theirs[i]) % 360.0;
            let k = HEADINGS
                .iter()
                .position(|&h| h == heading)
                .expect("a multiple of 45");
            if outlets[i] {
                assert_eq!(ours[i], NO_FLOW);
                assert!(
                    grid.neighbor(i, k).is_none_or(|n| surface[n] == NODATA),
                    "{}: GRASS keeps the outlet {i} inside",
                    case.name
                );
            } else if one_steepest(grid, &surface, i) {
                assert_eq!(ours[i], heading, "{} cell {i}", case.name);
                compared += 1;
            }
        }
    }
    assert_eq!(compared, 283 + 247 + 252 + 9306);
}

/// Whether cell `i` has a lower neighbor and no second neighbor as steep as the steepest.
fn one_steepest(grid: &Grid, z: &[f64], i: usize) -> bool {
    let descents: Vec<f64> = (0..8)
        .filter_map(|k| {
            let n = grid.neighbor(i, k)?;
            (z[n] != NODATA).then(|| (z[i] - z[n]) / grid.step_length(k))
        })
        .collect();
    let steepest = descents.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    steepest > 0.0
        && descents
            .iter()
            .filter(|&&d| (d - steepest).abs() <= 1e-12 * steepest)
            .count()
            == 1
}

/// A case's filled surface in whole millimeters, in a world whose cell size is in millimeters
/// too: what `r.watershed` works on (see [`millimeters`]). Descents are then exact.
fn in_millimeters(case: &Case) -> (Grid, Vec<f64>) {
    let grid = Grid::new(
        case.grid.width(),
        case.grid.height(),
        case.grid.cell_size() * 1000.0,
    )
    .unwrap();
    let z = millimeters(case)
        .iter()
        .map(|&z| if z == NODATA { z } else { (z * 1000.0).round() })
        .collect();
    (grid, z)
}

/// The cells water could reach from the cells of `from` by any path that never rises: where a
/// different rule for flats (or ties) may change the accumulation.
fn below(grid: &Grid, z: &[f64], from: &[bool]) -> Vec<bool> {
    let outlets = grid.outlet_mask(z);
    let mut reached = from.to_vec();
    let mut stack: Vec<usize> = (0..grid.len()).filter(|&i| reached[i]).collect();
    while let Some(i) = stack.pop() {
        if outlets[i] {
            continue;
        }
        for k in 0..8 {
            if let Some(n) = grid.neighbor(i, k)
                && z[n] != NODATA
                && z[n] <= z[i]
                && !reached[n]
            {
                reached[n] = true;
                stack.push(n);
            }
        }
    }
    reached
}

/// `r.watershed` on this crate's filled surface.
///
/// **Multiple flow directions** (its default, convergence 5, against `["mfd" 5]`): the same
/// accumulation to 1e-9 of its value at every cell that no flat can feed. On flats the two
/// route differently (GRASS by its least-cost search, this crate after Garbrecht and Martz), so
/// cells below a flat are only counted, not required.
///
/// **Single flow direction** (`-s`, against `"d8"`): `r.watershed` drains each cell toward the
/// neighbor its least-cost search came from, which is usually but not always the steepest
/// descent. Required: the same direction at 96% or more of the cells with one steepest
/// neighbor, and the same accumulation in a share of the cells set per grid just under what
/// was measured (the lowest is the grid that is nearly all flat).
///
/// **Both**: what leaves over the edge adds up to every cell; and `r.watershed` on the surface
/// before filling, which finds its own way through the hollows, puts the water out at the same
/// edge cells to within 1% of the cells.
#[test]
fn accumulation_matches_r_watershed() {
    if !recorded() {
        return;
    }
    let floors = [
        ("valley", 1.0),
        ("hill", 0.95),
        ("pit", 0.85),
        ("flat", 0.6),
        ("rough", 0.8),
        ("holes", 0.85),
        ("terrain100", 0.94),
    ];
    let mut compared = 0;
    for case in all_cases() {
        let Some(their_d8) = grass(case.name, "acc_sfd") else {
            continue;
        };
        let their_mfd = grass(case.name, "acc_mfd").unwrap();
        let (grid, z) = in_millimeters(&case);
        let data: Vec<usize> = (0..grid.len()).filter(|&i| z[i] != NODATA).collect();
        let outlets = grid.outlet_mask(&z);
        let ours_d8 = run(&grid, &z, |g, z, o| {
            hydro::flow_accumulation(g, z, Method::D8, o)
        });
        let ours_mfd = run(&grid, &z, |g, z, o| {
            hydro::flow_accumulation(g, z, Method::Mfd(5.0), o)
        });
        let dirs = run(&grid, &z, hydro::flow_direction);
        for i in 0..grid.len() {
            assert_eq!(ours_d8[i] == NODATA, their_d8[i] == NODATA);
            assert_eq!(ours_mfd[i] == NODATA, their_mfd[i] == NODATA);
        }

        // Multiple flow directions, away from flats.
        let flat: Vec<bool> = (0..grid.len())
            .map(|i| {
                z[i] != NODATA
                    && !outlets[i]
                    && (0..8).all(|k| {
                        grid.neighbor(i, k)
                            .is_none_or(|n| z[n] == NODATA || z[n] >= z[i])
                    })
            })
            .collect();
        let fed_by_flat = below(&grid, &z, &flat);
        let clear: Vec<usize> = data.iter().copied().filter(|&i| !fed_by_flat[i]).collect();
        for &i in &clear {
            assert!(
                (ours_mfd[i] - their_mfd[i]).abs() <= 1e-9 * their_mfd[i],
                "{} cell {i}: {} here and {} in GRASS",
                case.name,
                ours_mfd[i],
                their_mfd[i]
            );
        }
        let close = data
            .iter()
            .filter(|&&i| (ours_mfd[i] - their_mfd[i]).abs() <= 1e-9 * their_mfd[i])
            .count();

        // Single flow direction.
        let their_dirs = grass(case.name, "drain_sfd").unwrap();
        let single: Vec<usize> = data
            .iter()
            .copied()
            .filter(|&i| !outlets[i] && one_steepest(&grid, &z, i))
            .collect();
        let same_direction = single
            .iter()
            .filter(|&&i| dirs[i] == (450.0 - 45.0 * their_dirs[i].abs()) % 360.0)
            .count();
        assert!(
            same_direction as f64 >= 0.96 * single.len() as f64,
            "{}: {same_direction} of {}",
            case.name,
            single.len()
        );
        let equal = data.iter().filter(|&&i| ours_d8[i] == their_d8[i]).count();
        let floor = floors
            .iter()
            .find(|(name, _)| *name == case.name)
            .expect("a floor for each grid")
            .1;
        assert!(
            equal as f64 >= floor * data.len() as f64,
            "{}: {equal} of {}",
            case.name,
            data.len()
        );

        // What leaves over the edge.
        let leaving =
            |acc: &[f64]| -> f64 { data.iter().filter(|&&i| outlets[i]).map(|&i| acc[i]).sum() };
        let cells = data.len() as f64;
        assert_eq!(leaving(&ours_d8), cells);
        assert_eq!(leaving(&their_d8), cells);
        assert!((leaving(&ours_mfd) - cells).abs() < 1e-9 * cells);
        assert!((leaving(&their_mfd) - cells).abs() < 1e-6 * cells);
        let raw = grass(case.name, "acc_raw_sfd").unwrap();
        let moved: f64 = data
            .iter()
            .filter(|&&i| outlets[i])
            .map(|&i| (ours_d8[i] - raw[i]).abs())
            .sum();
        assert!(
            moved <= 0.01 * cells,
            "{}: {moved} cells leave elsewhere",
            case.name
        );

        println!(
            "{:11} mfd: {} of {} cells clear of flats, all within 1e-9; {close} of all within 1e-9 | d8: {equal} of {} equal, direction {same_direction} of {} | raw surface: {moved} cells leave elsewhere",
            case.name,
            clear.len(),
            data.len(),
            data.len(),
            single.len()
        );
        compared += 1;
    }
    assert_eq!(compared, 7);
}

/// `r.water.outlet` on `r.watershed`'s single-direction drainage, against `landscape:catchment`
/// on the same surface. GRASS's drainage map lets edge cells drain inward, though its
/// accumulation doesn't count them, so edge cells are taken out of its basins first. At the
/// outlet that gathers the most, the two catchments share 90% or more of their cells
/// (intersection over union); at the busiest cell inside, 95% or more on the grids where that
/// cell is not on a flat's route.
#[test]
fn catchments_match_r_water_outlet() {
    if !recorded() {
        return;
    }
    let mut compared = 0;
    for case in all_cases() {
        if grass(case.name, "basin_0").is_none() {
            continue;
        }
        let (grid, z) = in_millimeters(&case);
        let outlets = grid.outlet_mask(&z);
        for (n, (row, col)) in catchment_probes(&case).into_iter().enumerate() {
            let cell = grid.index(row, col);
            let ours = hydro::catchment(&grid, &z, cell).unwrap();
            let theirs: Vec<usize> = grass(case.name, &format!("basin_{n}"))
                .unwrap()
                .iter()
                .enumerate()
                .filter(|&(i, &v)| v != NODATA && (!outlets[i] || i == cell))
                .map(|(i, _)| i)
                .collect();
            let shared = ours.iter().filter(|i| theirs.contains(i)).count();
            let overlap = shared as f64 / (ours.len() + theirs.len() - shared) as f64;
            println!(
                "{:11} catchment of row {row} column {col}: {} cells here, {} in GRASS, {shared} shared ({overlap:.3})",
                case.name,
                ours.len(),
                theirs.len()
            );
            if outlets[cell] {
                assert!(overlap >= 0.9, "{}: {overlap}", case.name);
                compared += 1;
            } else if ["valley", "hill", "pit", "terrain100"].contains(&case.name) {
                assert!(overlap >= 0.95, "{}: {overlap}", case.name);
                compared += 1;
            }
        }
    }
    assert_eq!(compared, 11);
}

/// `r.watershed`'s topographic index against `landscape:wetness-index` from this crate's
/// multiple-flow accumulation and Horn slope. GRASS takes the slope along its flow paths, so
/// the values differ; the pattern is the same: on the terrain, a correlation of 0.9 or more
/// over the cells both give a value.
#[test]
fn the_wetness_index_follows_r_watersheds() {
    if !recorded() {
        return;
    }
    let case = all_cases()
        .into_iter()
        .find(|case| case.name == "terrain100")
        .unwrap();
    let grid = &case.grid;
    let surface = millimeters(&case);
    let theirs = grass("terrain100", "tci").unwrap();
    let accumulation = run(grid, &surface, |g, z, o| {
        hydro::flow_accumulation(g, z, Method::Mfd(5.0), o)
    });
    let slope = run(grid, &surface, terrain::slope);
    let mut ours = blank(grid);
    terrain::wetness_index(grid, &accumulation, &slope, &mut ours).unwrap();
    let pairs: Vec<(f64, f64)> = (0..grid.len())
        .filter(|&i| ours[i] != NODATA && theirs[i] != NODATA)
        .map(|i| (ours[i], theirs[i]))
        .collect();
    assert!(pairs.len() > 9000, "{} cells", pairs.len());
    let n = pairs.len() as f64;
    let (mean_a, mean_b) = (
        pairs.iter().map(|p| p.0).sum::<f64>() / n,
        pairs.iter().map(|p| p.1).sum::<f64>() / n,
    );
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (a, b) in &pairs {
        ab += (a - mean_a) * (b - mean_b);
        aa += (a - mean_a) * (a - mean_a);
        bb += (b - mean_b) * (b - mean_b);
    }
    let correlation = ab / (aa * bb).sqrt();
    println!(
        "wetness index against r.watershed's tci on the terrain: correlation {correlation:.3} over {} cells",
        pairs.len()
    );
    assert!(correlation >= 0.9, "{correlation}");
}

/// `r.cost` (without its knight's moves): the same accumulated cost to 1e-12 of its value on
/// every cell of four cost surfaces, with the same cells left unreached. `r.cost` counts a
/// step's length in cells and this crate in meters, so its values are multiplied by the cell
/// size. Among the surfaces: one with cells that cost nothing, and one with a wall and a line
/// of cells without a cost that can only be passed corner to corner (both pass there).
#[test]
fn cost_distance_matches_r_cost() {
    if !recorded() {
        return;
    }
    let mut compared = 0;
    for case in all_cost_cases(&terrain_text()) {
        let theirs = grass(case.name, "cost").expect("each cost surface was run");
        let mut ours = blank(&case.grid);
        cost::cost_distance(&case.grid, &case.cost, &case.sources, &mut ours).unwrap();
        let mut worst = 0.0f64;
        for i in 0..case.grid.len() {
            assert_eq!(
                ours[i] == NODATA,
                theirs[i] == NODATA,
                "{} cell {i}",
                case.name
            );
            if ours[i] != NODATA {
                let expected = theirs[i] * case.grid.cell_size();
                let apart = (ours[i] - expected).abs();
                assert!(
                    apart <= 1e-12 * expected,
                    "{} cell {i}: {} and {expected}",
                    case.name,
                    ours[i]
                );
                if expected > 0.0 {
                    worst = worst.max(apart / expected);
                }
            }
        }
        println!(
            "{:16} cost distance against r.cost: largest relative difference {worst:.1e}",
            case.name
        );
        compared += 1;
    }
    assert_eq!(compared, 4);
}

/// `r.walk` with no friction, against `landscape:walking-time`. `r.walk` uses another walking
/// rule (Naismith's, as Langmuir extended it), so only the pattern is compared: a correlation
/// of 0.9 or more, and every cell's time within a factor of 2 of GRASS's.
#[test]
fn walking_time_follows_r_walk() {
    if !recorded() {
        return;
    }
    let mut compared = 0;
    for case in all_cases() {
        let grid = &case.grid;
        let sources: Vec<usize> = walk_sources(case.name)
            .iter()
            .map(|&(row, col)| grid.index(row, col))
            .collect();
        if sources.is_empty() {
            continue;
        }
        let theirs = grass(case.name, "walk").expect("the walk was run");
        let mut ours = blank(grid);
        cost::walking_time(grid, &case.elevation, &sources, &mut ours).unwrap();
        let pairs: Vec<(f64, f64)> = (0..grid.len())
            .filter(|&i| ours[i] != NODATA && theirs[i] != NODATA)
            .map(|i| (ours[i], theirs[i]))
            .collect();
        assert_eq!(pairs.len(), grid.len());
        let n = pairs.len() as f64;
        let (mean_a, mean_b) = (
            pairs.iter().map(|p| p.0).sum::<f64>() / n,
            pairs.iter().map(|p| p.1).sum::<f64>() / n,
        );
        let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
        for (a, b) in &pairs {
            ab += (a - mean_a) * (b - mean_b);
            aa += (a - mean_a) * (a - mean_a);
            bb += (b - mean_b) * (b - mean_b);
            assert!(
                *b == 0.0 || (a / b > 0.5 && a / b < 2.0),
                "{}: {a} s here, {b} s in GRASS",
                case.name
            );
        }
        let correlation = ab / (aa * bb).sqrt();
        println!(
            "{:11} walking time against r.walk: correlation {correlation:.3}, mean {mean_a:.0} s here and {mean_b:.0} s in GRASS",
            case.name
        );
        assert!(correlation >= 0.9, "{}: {correlation}", case.name);
        compared += 1;
    }
    assert_eq!(compared, 2);
}

/// `r.viewshed` (no curvature, its `-b` output) against `landscape:viewshed` for eight
/// viewsheds on five grids: the same answer in 97.5% or more of the cells of each small grid
/// and 99.8% or more of the terrain's, and every cell the two disagree on is at the edge of
/// what is visible: raising or lowering the target there by 1.5 m or less (0.25 m on the
/// terrain) changes this crate's answer. GRASS models the ground between cell centers
/// differently, which is where such cells come from.
#[test]
fn viewsheds_match_r_viewshed() {
    if !recorded() {
        return;
    }
    let mut compared = 0;
    for case in all_cases() {
        let grid = &case.grid;
        let z = &case.elevation;
        let terrain = case.name == "terrain100";
        for (n, (row, col, eye, target, radius)) in views(case.name).into_iter().enumerate() {
            let theirs = grass(case.name, &format!("view_{n}")).expect("the viewshed was run");
            let from = grid.index(row, col);
            let limit = if radius < 0.0 { f64::INFINITY } else { radius };
            let ours = view::viewshed(grid, z, from, eye, target, limit).unwrap();
            let mut agree = 0;
            let mut cells = 0;
            let mut widest = 0.0f64;
            for i in 0..grid.len() {
                let seen = ours.binary_search(&i).is_ok();
                if theirs[i] == NODATA {
                    assert!(grid.is_missing(z[i]) && !seen, "{} cell {i}", case.name);
                    continue;
                }
                cells += 1;
                if seen == (theirs[i] == 1.0) {
                    agree += 1;
                    continue;
                }
                // How far the target must rise (or sink) for this crate's answer to change.
                let direction = if seen { -1.0 } else { 1.0 };
                let (mut low, mut high) = (0.0, 50.0);
                for _ in 0..30 {
                    let middle = (low + high) / 2.0;
                    if view::visible(grid, z, from, i, eye, target + direction * middle).unwrap()
                        == seen
                    {
                        low = middle;
                    } else {
                        high = middle;
                    }
                }
                widest = widest.max(high);
            }
            let share = agree as f64 / cells as f64;
            println!(
                "{:11} viewshed from row {row} column {col}: {} cells seen, {agree} of {cells} as in GRASS ({:.2}%), the others within {widest:.2} m of the edge",
                case.name,
                ours.len(),
                100.0 * share
            );
            assert!(
                share >= if terrain { 0.998 } else { 0.975 },
                "{}: {share}",
                case.name
            );
            assert!(
                widest <= if terrain { 0.25 } else { 1.5 },
                "{}: {widest}",
                case.name
            );
            compared += 1;
        }
    }
    assert_eq!(compared, 8);
}

/// The correlation of two lists of numbers (Pearson's).
fn correlation(pairs: &[(f64, f64)]) -> f64 {
    let n = pairs.len() as f64;
    let mean_a = pairs.iter().map(|p| p.0).sum::<f64>() / n;
    let mean_b = pairs.iter().map(|p| p.1).sum::<f64>() / n;
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (a, b) in pairs {
        ab += (a - mean_a) * (b - mean_b);
        aa += (a - mean_a) * (a - mean_a);
        bb += (b - mean_b) * (b - mean_b);
    }
    ab / (aa * bb).sqrt()
}

/// `r.sim.water` (random walkers, Mitasova et al. 2004) against `landscape:water-step` after
/// the same minutes of the same rain with the same roughness. The two are different methods,
/// one with random numbers, so only the pattern is compared, over the cells that are not
/// outlets (this crate's outlets end each step dry): the logarithms of the two depths, and of
/// the two discharges, correlate (0.88 or more for depth, 0.84 or more for discharge), and the
/// mean depths are within a factor of 1.5.
#[test]
fn the_water_step_follows_r_sim_water() {
    if !recorded() {
        return;
    }
    let mut compared = 0;
    for case in all_cases() {
        let Some((rain, manning, minutes)) = water_run(case.name) else {
            continue;
        };
        let grid = &case.grid;
        let z = &case.elevation;
        let their_depth = grass(case.name, "water_depth").expect("the run was recorded");
        let their_flow = grass(case.name, "water_discharge").expect("the run was recorded");
        let mut depth = blank(grid);
        let mut water = Water::new();
        let mut clock = 0.0;
        while clock < minutes * 60.0 {
            let dt = water::stable_dt(grid, &depth, 5.0)
                .unwrap()
                .min(minutes * 60.0 - clock);
            water
                .step(grid, z, &mut depth, rain, 0.0, manning, dt)
                .unwrap();
            clock += dt;
        }
        let mut flow = blank(grid);
        water.discharge(grid, &mut flow).unwrap();
        let outlets = grid.outlet_mask(z);
        let inner: Vec<usize> = (0..grid.len())
            .filter(|&i| !outlets[i] && z[i] != NODATA)
            .collect();
        let logs = |ours: &[f64], theirs: &[f64]| -> Vec<(f64, f64)> {
            inner
                .iter()
                .filter(|&&i| ours[i] > 0.0 && theirs[i] > 0.0 && theirs[i] != NODATA)
                .map(|&i| (ours[i].ln(), theirs[i].ln()))
                .collect()
        };
        let depths = logs(&depth, &their_depth);
        let flows = logs(&flow, &their_flow);
        let (by_depth, by_flow) = (correlation(&depths), correlation(&flows));
        let mean =
            |values: &[f64]| inner.iter().map(|&i| values[i]).sum::<f64>() / inner.len() as f64;
        println!(
            "{:11} water after {minutes} min: depth correlation {by_depth:.3} over {} cells (mean {:.4} m here, {:.4} m in GRASS); discharge correlation {by_flow:.3} over {} cells (mean {:.4} m3/s here, {:.4} in GRASS)",
            case.name,
            depths.len(),
            mean(&depth),
            mean(&their_depth),
            flows.len(),
            mean(&flow),
            mean(&their_flow)
        );
        // Measured: 0.960 and 0.943 on the valley, 0.905 and 0.868 on the terrain, where the
        // water stands in hollows after 30 minutes and GRASS's discharge there differs most.
        let (depth_floor, flow_floor) = if case.name == "valley" {
            (0.93, 0.9)
        } else {
            (0.88, 0.84)
        };
        assert!(by_depth >= depth_floor, "{}: depth {by_depth}", case.name);
        assert!(by_flow >= flow_floor, "{}: discharge {by_flow}", case.name);
        let ratio = mean(&depth) / mean(&their_depth);
        assert!(
            ratio > 0.67 && ratio < 1.5,
            "{}: mean depth ratio {ratio}",
            case.name
        );
        compared += 1;
    }
    assert_eq!(compared, 2);
}

/// `r.sim.water` against the walker method (`landscape:water-step` with `["walkers"]`), which
/// is written in its style: the same minutes of the same rain on the valley, three seeds of
/// ours averaged. Both are random, and ours steps in real time where GRASS's counts walkers
/// for the steady state, so the pattern is compared, as for the default step: the logarithms
/// of the depths correlate (0.9 or more) and the mean depths are within a factor of 1.5.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "hundreds of thousands of walker steps: run in release"
)]
fn the_walkers_follow_r_sim_water() {
    if !recorded() {
        return;
    }
    let case = all_cases()
        .into_iter()
        .find(|case| case.name == "valley")
        .unwrap();
    let (rain, manning, minutes) = water_run(case.name).expect("the valley has a run");
    let grid = &case.grid;
    let z = &case.elevation;
    let theirs = grass(case.name, "water_depth").expect("the run was recorded");
    let steps = (minutes * 60.0 / 5.0) as usize;
    let mut average = blank(grid);
    for seed in [1, 2, 3] {
        let mut depth = blank(grid);
        let mut walkers = Walkers::new();
        let mut random = SplitMix(seed);
        for _ in 0..steps {
            walkers
                .step(
                    grid,
                    z,
                    &mut depth,
                    rain,
                    0.0,
                    manning,
                    5.0,
                    &Settings::default(),
                    &mut random,
                )
                .unwrap();
        }
        for i in 0..grid.len() {
            average[i] += depth[i] / 3.0;
        }
    }
    let outlets = grid.outlet_mask(z);
    let inner: Vec<usize> = (0..grid.len()).filter(|&i| !outlets[i]).collect();
    let pairs: Vec<(f64, f64)> = inner
        .iter()
        .filter(|&&i| average[i] > 0.0 && theirs[i] > 0.0)
        .map(|&i| (average[i].ln(), theirs[i].ln()))
        .collect();
    let by_depth = correlation(&pairs);
    let mean = |values: &[f64]| inner.iter().map(|&i| values[i]).sum::<f64>() / inner.len() as f64;
    println!(
        "valley, walkers after {minutes} min: depth correlation with r.sim.water {by_depth:.3} over {} cells (mean {:.4} m here, {:.4} m in GRASS)",
        pairs.len(),
        mean(&average),
        mean(&theirs)
    );
    assert!(by_depth >= 0.9, "{by_depth}");
    let ratio = mean(&average) / mean(&theirs);
    assert!(ratio > 0.67 && ratio < 1.5, "mean depth ratio {ratio}");
}

/// The settings of the MedLand-GRASS example's recording, with one of the add-on's three transport equations.
fn recorded_erosion<'a>(equation: &str, cover: &'a [f64]) -> Erosion<'a> {
    let law = match equation {
        "StreamPower" => Law::StreamPower {
            rain: 100.0,
            storm_seconds: 24.0 * 3600.0,
            manning: Field::Even(0.03),
            m: Exponent::M,
            n: Exponent::N,
        },
        "ShearStress" => Law::ShearStress {
            rain: 100.0,
            storm_seconds: 24.0 * 3600.0,
            n: Exponent::N,
        },
        "USPED" => Law::Usped {
            r: Field::Even(720.0),
            m: Exponent::M,
            n: Exponent::N,
        },
        other => panic!("no equation {other}"),
    };
    Erosion {
        law,
        k: Field::Even(0.3),
        c: Field::Varied(cover),
        p: Field::Even(1.0),
        density: Field::Even(1218.4),
        storms: 20.0,
        peak: 0.05,
    }
}

/// `r.landscape.evol` (the GRASS add-on, with the maps its `-k` flag keeps) on the 30 × 30
/// terrain of the MedLand-GRASS example's recording, for each of its three transport equations and for a
/// bedrock with no soil on a quarter of the cells and a centimeter on another quarter.
///
/// - The flow accumulation the add-on gets from `r.watershed` is `["least-cost" 5]` here, to
///   1e-9 of its value in every cell (this terrain has hollows, and no level ground).
/// - The transport capacity (the length of the add-on's two flux components) agrees to 1e-6 of
///   its value, and the change in elevation to 1e-6 of the largest change. The add-on keeps its
///   slope, its aspect and its divergences as 32-bit numbers, which is where the last digits
///   go.
/// - The new elevation and the soil depth agree to the same measure, with the same cells left
///   as they were (the two outer rings) and erosion stopped at the bedrock. On bare rock the
///   add-on's output is not what its manual says: the manual keeps what is laid down there, the
///   add-on leaves the cell as it was (all 53 such cells of the thin-soil run). The step's
///   default follows the add-on as it runs.
#[test]
fn a_year_of_erosion_matches_r_landscape_evol() {
    if !recorded() {
        return;
    }
    let case = erosion_case(&evol_text());
    let grid = &case.grid;
    let z = &case.elevation;
    let cover = (case.cover)(1);
    for (name, equation, bedrock_file) in EROSION_RUNS {
        let map = |what: &str| {
            grass("evol30", &format!("evol_{name}_{what}")).expect("the run was recorded")
        };
        let bedrock = if bedrock_file.contains("thin") {
            &case.thin_bedrock
        } else {
            &case.bedrock
        };
        let erosion = recorded_erosion(equation, &cover);
        // The flow accumulation.
        let accumulation = run(grid, z, |g, z, o| {
            hydro::flow_accumulation(g, z, Method::LeastCost(5.0), o)
        });
        let theirs = map("flowacc");
        for i in 0..grid.len() {
            assert!(
                (accumulation[i] - theirs[i]).abs() <= 1e-9 * theirs[i],
                "{name} cell {i}: accumulation {} here and {} in GRASS",
                accumulation[i],
                theirs[i]
            );
        }
        // The transport capacity.
        let mut capacity = blank(grid);
        erosion::transport_capacity(
            grid,
            z,
            &accumulation,
            erosion.k,
            erosion.c,
            erosion.p,
            &erosion.law,
            &mut capacity,
        )
        .unwrap();
        let (east, north) = (map("qsx"), map("qsy"));
        let mut worst_capacity = 0.0f64;
        let largest = (0..grid.len())
            .filter(|&i| east[i] != NODATA)
            .map(|i| east[i].hypot(north[i]))
            .fold(0.0, f64::max);
        for i in 0..grid.len() {
            assert_eq!(capacity[i] == NODATA, east[i] == NODATA, "{name} cell {i}");
            if capacity[i] != NODATA {
                let theirs = east[i].hypot(north[i]);
                let apart = (capacity[i] - theirs).abs();
                // The recorded maps hold 17 decimals, which is all that is left of the
                // smallest capacities.
                assert!(
                    apart <= 1e-6 * theirs + 1e-16,
                    "{name} cell {i}: capacity {} here and {theirs} in GRASS",
                    capacity[i]
                );
                worst_capacity = worst_capacity.max(apart / largest);
            }
        }
        // The year.
        let mut elevation = z.clone();
        let mut change = blank(grid);
        let options = Options::default();
        let moved = erosion::erosion_step(
            grid,
            &mut elevation,
            bedrock,
            &erosion,
            &options,
            Some(&mut change),
        )
        .unwrap();
        let (their_change, their_elevation, their_soil) =
            (map("change"), map("elevation"), map("soildepth"));
        let scale = their_change
            .iter()
            .filter(|&&v| v != NODATA)
            .fold(0.0f64, |a, &v| a.max(v.abs()));
        let (mut worst, mut fixed, mut capped, mut on_rock) = (0.0f64, 0, 0, 0);
        for i in 0..grid.len() {
            let apart = (elevation[i] - their_elevation[i]).abs();
            assert!(
                apart <= 1e-6 * scale,
                "{name} cell {i}: elevation {} here and {} in GRASS",
                elevation[i],
                their_elevation[i]
            );
            worst = worst.max(apart / scale);
            let soil = elevation[i] - bedrock[i];
            assert!(
                (soil - their_soil[i]).abs() <= 1e-6 * scale,
                "{name} cell {i}: soil {soil} here and {} in GRASS",
                their_soil[i]
            );
            if their_change[i] == NODATA {
                assert_eq!(change[i], 0.0, "{name} cell {i} stays as it was");
                assert_eq!(their_elevation[i], z[i]);
                fixed += 1;
            } else if z[i] - bedrock[i] < 0.1 {
                // The thin soils: what the transport law asks for is in the add-on's change
                // map; what happened is in its elevation.
                let happened = their_elevation[i] - z[i];
                if z[i] == bedrock[i] {
                    assert_eq!(happened, 0.0, "{name} cell {i}: bare rock stays as it is");
                    on_rock += usize::from(their_change[i] > 0.0);
                } else if -their_change[i] > z[i] - bedrock[i] {
                    assert!(
                        (happened + (z[i] - bedrock[i])).abs() <= 1e-9,
                        "{name} cell {i}: erosion stops at the rock"
                    );
                    capped += 1;
                } else {
                    assert!(
                        (happened - their_change[i]).abs() <= 1e-9,
                        "{name} cell {i}"
                    );
                }
            }
        }
        assert_eq!(fixed, 900 - 26 * 26);
        if name == "thin" {
            assert_eq!(
                (capped, on_rock),
                (3, 53),
                "cells stopped at the rock, bare cells that would have gained"
            );
        }
        println!(
            "evol30 {name:6} ({equation}): accumulation equal in 900 cells; capacity within {worst_capacity:.1e} and elevation within {worst:.1e} of the largest; {:.2} m3 eroded, {:.2} m3 laid down{}",
            moved.eroded,
            moved.deposited,
            if name == "thin" {
                format!(
                    "; {capped} cells stopped at the rock, {on_rock} bare cells kept as they were though sediment was due"
                )
            } else {
                String::new()
            }
        );
    }
}

/// The MedLand-GRASS example's recording itself (`examples/medland-grass/tests/fixture`, its yearly output
/// grids unpacked into `corpus/landscape/stage1/`): five years of `r.landscape.evol` on the
/// 30 × 30 terrain, the cover changing every year and each year starting from the last year's
/// recorded elevation. Each year is compared on its own, twice:
///
/// - from the recorded elevations as GRASS read them, as 32-bit numbers: the new elevation and
///   the change agree within 5e-8 m in every cell (the largest change in a year is 0.14 m);
/// - from the recorded elevations as written: within 1e-5 m, one step of a 32-bit number at
///   these elevations (7.6e-6 m), and the change within 1e-6 m.
///
/// The options rounds to millimeters, as `r.watershed` does.
#[test]
fn five_recorded_years_match_year_by_year() {
    let folder = corpus().join("stage1");
    if !folder.is_dir() {
        println!(
            "skipped: corpus/landscape/stage1/ (the recording's grids) is not in this tree"
        );
        return;
    }
    let read = |name: String| -> Vec<f64> {
        let text = std::fs::read_to_string(folder.join(&name))
            .unwrap_or_else(|_| panic!("{name} is there"));
        ascii::read(&text).expect("a recorded grid reads").values
    };
    let case = erosion_case(&evol_text());
    let grid = &case.grid;
    let options = Options {
        millimeters: true,
        ..Options::default()
    };
    let mut start = case.elevation.clone();
    for year in 1..=5 {
        let cover = (case.cover)(year);
        let erosion = recorded_erosion("StreamPower", &cover);
        let their_elevation = read(format!("{:04}_elev.asc", year - 1));
        let their_change = read(format!("{:04}_ed.asc", year - 1));
        let their_soil = read(format!("{:04}_soil.asc", year - 1));
        let mut worst = [0.0f64; 2];
        for (which, single) in [true, false].into_iter().enumerate() {
            let mut elevation: Vec<f64> = if single {
                start.iter().map(|&z| f64::from(z as f32)).collect()
            } else {
                start.clone()
            };
            let mut change = blank(grid);
            erosion::erosion_step(
                grid,
                &mut elevation,
                &case.bedrock,
                &erosion,
                &options,
                Some(&mut change),
            )
            .unwrap();
            let (near, near_change) = if single { (5e-8, 5e-8) } else { (1e-5, 1e-6) };
            for i in 0..grid.len() {
                let apart = (elevation[i] - their_elevation[i]).abs();
                assert!(
                    apart <= near,
                    "year {year} cell {i}: {} here and {} in GRASS",
                    elevation[i],
                    their_elevation[i]
                );
                worst[which] = worst[which].max(apart);
                // 1.5 m of soil at the start: the recording's soil depth is its elevation
                // less the bedrock, to the 32-bit step of the elevation.
                assert!((elevation[i] - case.bedrock[i] - their_soil[i]).abs() <= 2e-5);
                if their_change[i].is_nan() {
                    assert_eq!(change[i], 0.0, "year {year} cell {i} stays as it was");
                } else {
                    assert!(
                        (change[i] - their_change[i]).abs() <= near_change,
                        "year {year} cell {i}: change {} here and {} in GRASS",
                        change[i],
                        their_change[i]
                    );
                }
            }
        }
        println!(
            "year {year}: elevation within {:.1e} m of the recording from 32-bit inputs, {:.1e} m from the inputs as written",
            worst[0], worst[1]
        );
        start = their_elevation;
    }
}

/// The LandDyn script (the MedLand project's GRASS 6 `r.landscape.evol`, run in the MedLand
/// reconstruction's version with its `-k` flag) on the 30 × 30 terrain: the reconstruction's
/// main case (K 0.42, cutoffs 0.09, 0.65 and 2.2), a case whose cutoffs put cells in all four
/// zones, and that case on thin soil.
///
/// - The flow accumulation, weighted by the script's flow shares (9% under woodland, 97% on
///   farmed land), is `["least-cost" 5]` to 1e-9 in every cell.
/// - The change before the limiter (each cell's own process) agrees to 1e-6 of the largest
///   change, and the change after the soft-knee limiter likewise: the same cells are rescaled,
///   by the same amounts.
/// - The new elevation agrees to the same measure, with the two outer rings unchanged, erosion
///   stopped at the bedrock and bare cells left as they are.
///
/// The script keeps its slope, aspect and divergences as 32-bit numbers and writes the limited
/// change as one, so the agreement is to that precision.
#[test]
fn a_year_of_landdyn_matches_the_script() {
    if !recorded() {
        return;
    }
    let case = erosion_case(&evol_text());
    let grid = &case.grid;
    let z = &case.elevation;
    let cover = (case.cover)(1);
    let shares = landdyn_flow_share(&cover);
    let options = Options {
        flow_share: Field::Varied(&shares),
        ..Options::default()
    };
    for (name, cutoffs, bedrock_file) in LANDDYN_RUNS {
        let map = |what: &str| {
            grass("evol30", &format!("landdyn_{name}_{what}")).expect("the run was recorded")
        };
        let bedrock = if bedrock_file.contains("thin") {
            &case.thin_bedrock
        } else {
            &case.bedrock
        };
        let settings = LandDyn {
            c: Field::Varied(&cover),
            cutoffs,
            ..LandDyn::default()
        };
        // The flow accumulation.
        let ours = run(grid, z, |g, z, o| {
            let weights: Vec<f64> = shares.iter().map(|s| s / 100.0).collect();
            hydro::flow_accumulation_weighted(g, z, Method::LeastCost(5.0), &weights, o)
        });
        let theirs = map("flowacc");
        let mut zones = [0; 4];
        for i in 0..grid.len() {
            assert!(
                (ours[i] - theirs[i]).abs() <= 1e-9 * theirs[i],
                "{name} cell {i}: accumulation {} here and {} in the script",
                ours[i],
                theirs[i]
            );
            zones[cutoffs.iter().filter(|&&c| ours[i] >= c).count()] += 1;
        }
        // Before the limiter.
        let unlimited = LandDyn {
            limiter: false,
            ..settings
        };
        let free = vec![NODATA; grid.len()];
        let mut elevation = z.clone();
        let mut change = blank(grid);
        erosion::landdyn_step(
            grid,
            &mut elevation,
            &free,
            &unlimited,
            &options,
            Some(&mut change),
        )
        .unwrap();
        let their_raw = map("unlimited");
        let scale = their_raw
            .iter()
            .filter(|&&v| v != NODATA)
            .fold(0.0f64, |a, &v| a.max(v.abs()));
        let mut worst_raw = 0.0f64;
        for i in 0..grid.len() {
            if their_raw[i] == NODATA {
                assert_eq!(change[i], 0.0, "{name} cell {i} has no change");
            } else {
                let apart = (change[i] - their_raw[i]).abs();
                assert!(
                    apart <= 1e-6 * scale,
                    "{name} cell {i}: unlimited change {} here and {} in the script",
                    change[i],
                    their_raw[i]
                );
                worst_raw = worst_raw.max(apart / scale);
            }
        }
        // The year, with the limiter and the soil.
        let mut elevation = z.clone();
        let moved = erosion::landdyn_step(
            grid,
            &mut elevation,
            bedrock,
            &settings,
            &options,
            Some(&mut change),
        )
        .unwrap();
        let (their_change, their_elevation) = (map("change"), map("elevation"));
        let limited = their_change
            .iter()
            .filter(|&&v| v != NODATA)
            .fold(0.0f64, |a, &v| a.max(v.abs()));
        let (mut worst, mut rescaled, mut held) = (0.0f64, 0, 0);
        for i in 0..grid.len() {
            let apart = (elevation[i] - their_elevation[i]).abs();
            assert!(
                apart <= 1e-6 * limited,
                "{name} cell {i}: elevation {} here and {} in the script",
                elevation[i],
                their_elevation[i]
            );
            worst = worst.max(apart / limited);
            if their_change[i] != NODATA {
                rescaled += usize::from((their_change[i] - their_raw[i]).abs() > 1e-9);
                held += usize::from((their_elevation[i] - z[i] - their_change[i]).abs() > 1e-9);
            }
        }
        // The limiter brought the largest change down, and rescaled about a quarter of the
        // cells.
        assert!(limited < 0.5 * scale, "{name}: {limited} of {scale}");
        assert!(
            rescaled > 150 && rescaled < 180,
            "{name}: {rescaled} cells rescaled"
        );
        assert_eq!(
            held > 0,
            bedrock_file.contains("thin"),
            "{name}: {held} cells held by the soil"
        );
        println!(
            "evol30 landdyn {name:5}: zones {zones:?} (creep, sheetwash, rills, channels); unlimited change within {worst_raw:.1e} and elevation within {worst:.1e} of the largest; limiter {scale:.3} -> {limited:.3} m over {rescaled} cells; {:.2} m3 eroded, {:.2} m3 laid down",
            moved.eroded, moved.deposited
        );
    }
}
