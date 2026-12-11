//! A candidate canal from the terrain: the model's canal layer for a region that has no traced
//! one.
//!
//! **What it does.** From a river intake it finds the least-cost route down the gradient to a
//! point a chosen distance away, over a surface that charges for ground the canal would have to
//! cut through (above its water surface) or build up (far below it). The water surface falls at a
//! design slope from the intake's level. It is a candidate for the modern surface, not a
//! reconstruction: it knows nothing of where anyone dug.
//!
//! **Primitives.** `landscape:flow-accumulation` finds the river and the valley floor,
//! `landscape:slope` where the floor begins, `landscape:cost-distance` and `landscape:cost-path`
//! the route (the landscape crate's functions of the same names).

use crate::geojson::CanalFeature;
use logos_landscape::hydro::{self, FlowDirections, Method};
use logos_landscape::{Error, Grid, cost, terrain};

/// The settings of the derivation. Every length is in meters; none is in patches.
#[derive(Clone, Debug)]
pub struct Params {
    /// Upslope area, in square meters, from which a cell is part of the river.
    pub river_area_m2: f64,
    /// A valley floor begins where the slope falls below this, in degrees.
    pub floor_slope_deg: f64,
    /// How fast the canal's water surface falls, in meters per meter. About 0.001 for the Hohokam
    /// canals.
    pub design_slope: f64,
    /// How much longer than the straight line a canal is, for working out its water surface.
    pub sinuosity: f64,
    /// The straight-line distance from the intake to the end of the canal, in meters.
    pub length_m: f64,
    /// Ground within this many meters of the water surface costs nothing extra.
    pub tolerance_m: f64,
    /// Extra cost per meter of ground above the water surface (a cut).
    pub cut_cost: f64,
    /// Extra cost per meter of ground below the water surface (a fill).
    pub fill_cost: f64,
    /// A stretch is "on cut or fill" where the ground is this far from the water surface.
    pub problem_m: f64,
}

impl Default for Params {
    fn default() -> Params {
        Params {
            river_area_m2: 5.0e6,
            floor_slope_deg: 1.0,
            design_slope: 0.001,
            sinuosity: 1.2,
            length_m: 20_000.0,
            tolerance_m: 0.5,
            cut_cost: 4.0,
            fill_cost: 1.0,
            problem_m: 3.0,
        }
    }
}

/// A derived canal.
#[derive(Clone, Debug)]
pub struct Derived {
    /// The cells from the intake to the end.
    pub cells: Vec<usize>,
    pub length_m: f64,
    /// The share of the length where the ground is more than `problem_m` above the water surface.
    pub cut_share: f64,
    /// The share where it is more than `problem_m` below.
    pub fill_share: f64,
    /// 0 to 0.4: a derived canal is never as sure as a traced one.
    pub confidence: f64,
}

/// The river cells: those whose upslope area reaches `river_area_m2`.
pub fn river_mask(grid: &Grid, elevation: &[f64], params: &Params) -> Result<Vec<bool>, Error> {
    let mut acc = vec![0.0; grid.len()];
    hydro::flow_accumulation(grid, elevation, Method::D8, &mut acc)?;
    let cell_area = grid.cell_size() * grid.cell_size();
    Ok(acc
        .iter()
        .map(|&a| !grid.is_missing(a) && a * cell_area >= params.river_area_m2)
        .collect())
}

/// An intake on the main river: its stem followed downstream from where it first counts as a
/// river, to the first cell on a valley floor (slope below `floor_slope_deg`).
pub fn auto_intake(
    grid: &Grid,
    elevation: &[f64],
    params: &Params,
) -> Result<Option<usize>, Error> {
    let mut acc = vec![0.0; grid.len()];
    hydro::flow_accumulation(grid, elevation, Method::D8, &mut acc)?;
    let mut slope = vec![0.0; grid.len()];
    terrain::slope(grid, elevation, &mut slope)?;
    let flow = FlowDirections::new(grid, elevation)?;
    let cell_area = grid.cell_size() * grid.cell_size();
    let threshold = params.river_area_m2 / cell_area;
    // the outlet of the biggest river: the cell of greatest accumulation
    let Some(mut at) = (0..grid.len())
        .filter(|&c| !grid.is_missing(acc[c]))
        .max_by(|&a, &b| acc[a].total_cmp(&acc[b]))
    else {
        return Ok(None);
    };
    // walk upstream along the largest donor until the river stops counting as one
    let mut stem = vec![at];
    loop {
        let mut best: Option<usize> = None;
        for k in 0..8 {
            let Some(n) = grid.neighbor(at, k) else {
                continue;
            };
            let drains_here = flow.direction(n).and_then(|d| grid.neighbor(n, d)) == Some(at);
            if drains_here && acc[n] >= threshold && best.is_none_or(|b| acc[n] > acc[b]) {
                best = Some(n);
            }
        }
        match best {
            Some(n) => {
                stem.push(n);
                at = n;
            }
            None => break,
        }
    }
    stem.reverse(); // upstream first
    Ok(stem
        .into_iter()
        .find(|&c| !grid.is_missing(slope[c]) && slope[c] < params.floor_slope_deg))
}

/// The least-cost canal from `intake` to about `params.length_m` away (or to `to`, if given),
/// over `elevation`. `forbid` marks cells a canal can't cross (open water, buildings).
pub fn derive_canal(
    grid: &Grid,
    elevation: &[f64],
    forbid: Option<&[bool]>,
    intake: usize,
    to: Option<usize>,
    params: &Params,
) -> Result<Option<Derived>, Error> {
    grid.check("the elevation", elevation)?;
    let river = river_mask(grid, elevation, params)?;
    let z0 = elevation[intake];
    let (ir, ic) = (grid.row(intake) as f64, grid.col(intake) as f64);
    let cs = grid.cell_size();
    let straight = |c: usize| {
        ((grid.row(c) as f64 - ir).powi(2) + (grid.col(c) as f64 - ic).powi(2)).sqrt() * cs
    };
    let surface = |c: usize| z0 - params.design_slope * params.sinuosity * straight(c);
    let mut cost_grid = vec![grid.nodata; grid.len()];
    for c in 0..grid.len() {
        let z = elevation[c];
        if grid.is_missing(z) || forbid.is_some_and(|f| f[c]) {
            continue;
        }
        if river[c] && c != intake {
            continue; // a canal does not run down the river it takes from
        }
        let off = z - surface(c);
        let cut = (off - params.tolerance_m).max(0.0);
        let fill = (-off - params.tolerance_m).max(0.0);
        cost_grid[c] = 1.0 + params.cut_cost * cut + params.fill_cost * fill;
    }
    if grid.is_missing(cost_grid[intake]) {
        cost_grid[intake] = 1.0;
    }
    let mut dist = vec![0.0; grid.len()];
    cost::cost_distance(grid, &cost_grid, &[intake], &mut dist)?;
    let end = match to {
        Some(c) => c,
        None => {
            // the reachable cell about `length_m` away, with ground at the water surface (a canal ends
            // where it can still water the ground around it), of least cost
            let lo = 0.9 * params.length_m;
            let mut best: Option<usize> = None;
            for c in 0..grid.len() {
                if grid.is_missing(dist[c]) {
                    continue;
                }
                let d = straight(c);
                if d < lo
                    || d > params.length_m
                    || (elevation[c] - surface(c)) > params.tolerance_m
                    || (surface(c) - elevation[c]) > 3.0 * params.tolerance_m
                {
                    continue;
                }
                if best.is_none_or(|b| dist[c] < dist[b]) {
                    best = Some(c);
                }
            }
            match best {
                Some(c) => c,
                None => return Ok(None),
            }
        }
    };
    if grid.is_missing(dist[end]) {
        return Ok(None);
    }
    let mut cells = cost::cost_path(grid, &dist, end)?;
    cells.reverse(); // intake first
    if cells.first() != Some(&intake) {
        return Ok(None);
    }
    let (mut length, mut cut_len, mut fill_len) = (0.0, 0.0, 0.0);
    for w in cells.windows(2) {
        let (a, b) = (w[0], w[1]);
        let step = (((grid.row(a) as f64 - grid.row(b) as f64).powi(2)
            + (grid.col(a) as f64 - grid.col(b) as f64).powi(2))
        .sqrt())
            * cs;
        length += step;
        let off = elevation[b] - surface(b);
        if off > params.problem_m {
            cut_len += step;
        } else if off < -params.problem_m {
            fill_len += step;
        }
    }
    let (cut_share, fill_share) = if length > 0.0 {
        (cut_len / length, fill_len / length)
    } else {
        (0.0, 0.0)
    };
    let confidence = 0.4 * (1.0 - (cut_share + fill_share)).clamp(0.0, 1.0);
    Ok(Some(Derived {
        cells,
        length_m: length,
        cut_share,
        fill_share,
        confidence,
    }))
}

/// Douglas-Peucker: the line with points within `tolerance` of the simplified line dropped.
pub fn simplify(line: &[(f64, f64)], tolerance: f64) -> Vec<(f64, f64)> {
    if line.len() < 3 {
        return line.to_vec();
    }
    let (a, b) = (line[0], line[line.len() - 1]);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let norm = (dx * dx + dy * dy).sqrt();
    let mut far = (0, 0.0);
    for (i, p) in line.iter().enumerate().skip(1).take(line.len() - 2) {
        let d = if norm == 0.0 {
            ((p.0 - a.0).powi(2) + (p.1 - a.1).powi(2)).sqrt()
        } else {
            ((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs() / norm
        };
        if d > far.1 {
            far = (i, d);
        }
    }
    if far.1 <= tolerance {
        return vec![a, b];
    }
    let mut left = simplify(&line[..=far.0], tolerance);
    let right = simplify(&line[far.0..], tolerance);
    left.pop();
    left.extend(right);
    left
}

/// The derived canal as a layer feature, with its method recorded.
pub fn feature(
    geo_center: impl Fn(usize) -> (f64, f64),
    derived: &Derived,
    params: &Params,
    id: &str,
    cell_size: f64,
) -> CanalFeature {
    let line: Vec<(f64, f64)> = derived.cells.iter().map(|&c| geo_center(c)).collect();
    CanalFeature {
        canal_id: id.to_string(),
        name: format!("Derived canal {id}"),
        order: "main".to_string(),
        source: "derived".to_string(),
        confidence: derived.confidence,
        method: format!(
            "Least-cost path (landscape cost-distance and cost-path) from the intake over the modern elevation surface; \
             water surface falling {} m per m (times sinuosity {}), cost per meter 1 + {} per m of cut + {} per m of fill \
             beyond {} m; {:.0}% of its length on cut and {:.0}% on fill beyond {} m. A candidate for the modern surface, \
             not a reconstruction. Line simplified to {} m.",
            params.design_slope,
            params.sinuosity,
            params.cut_cost,
            params.fill_cost,
            params.tolerance_m,
            derived.cut_share * 100.0,
            derived.fill_share * 100.0,
            params.problem_m,
            cell_size / 2.0
        ),
        line: simplify(&line, cell_size / 2.0),
    }
}
