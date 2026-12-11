//! Where water goes: depression filling, flow directions, flow accumulation, catchments and
//! basins.
//!
//! Water leaves the world from its outlets ([`Grid::outlet_mask`]): under the open boundary every
//! cell on an edge that doesn't wrap or beside a cell without data, and any cell marked as an
//! outlet. An outlet passes nothing on to its neighbors.
//!
//! A world with no outlet at all (the boundary closed, or a world that wraps both ways with
//! data everywhere, and nothing marked) can't be filled, and filling refuses it. Directions,
//! accumulation, catchments and basins still work in such a world, on purpose: the water gathers in the pits, which
//! is an answer a model can use, and only filling has none.
//!
//! - **Filling** is priority-flood (Barnes, Lehman and Mulla 2014) with no epsilon: every cell is
//!   raised to the lowest level at which it can spill to an outlet. Each output value is a copy
//!   of an input value.
//! - **Directions** are D8 (O'Callaghan and Mark 1984): each cell drains to the neighbor with
//!   the steepest descent, `(z - z_neighbor) / step length`; of equally steep neighbors, to the
//!   first in the order of [`crate::NEIGHBORS`]. A cell with no lower neighbor that lies on a
//!   flat with a way out is routed across the flat away from higher ground and toward the way
//!   out (Garbrecht and Martz 1997, in the form of Barnes, Lehman and Mulla 2014, "An efficient
//!   assignment of drainage direction over flat surfaces"). On a filled surface every flat that
//!   an outlet can be reached from has a way out, so every such cell reaches an outlet. On a
//!   surface that isn't filled, pits and flats with no way out keep their water.
//! - **Accumulation** adds up, for each cell, itself and everything that drains through it. With
//!   D8 all of a cell's water follows its direction. With multiple flow directions (Quinn et al.
//!   1991; Holmgren 1994) it is shared among all lower neighbors in proportion to
//!   `(t / t_max)^p`, where `t` is the descent to that neighbor and `t_max` the steepest; a cell
//!   with no lower neighbor follows its D8 direction across the flat. Each cell's sum is taken
//!   over its donors in the order of [`crate::NEIGHBORS`], so the result doesn't depend on the
//!   order the cells are visited in.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use crate::grid::{Error, Grid, HEADINGS};
use crate::strict;

/// The value [`flow_direction`] gives a cell that drains nowhere: a pit, a flat with no way
/// out, or an outlet.
pub const NO_FLOW: f64 = -1.0;

/// A direction code: 0 to 7 index [`crate::NEIGHBORS`].
const NONE: u8 = 8;
const MISSING: u8 = 9;

/// An elevation that orders totally, for the priority queue. Elevations of cells with data are
/// never NaN.
#[derive(Clone, Copy, PartialEq)]
struct Level(f64);

impl Eq for Level {}

impl PartialOrd for Level {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Level {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// `landscape:fill-depressions`: the lowest surface at or above the elevation on which every
/// cell has a path to an outlet that never rises. Cells without data stay NODATA. A cell that
/// no outlet can be reached from (cut off by cells without data under the closed boundary)
/// keeps its elevation.
///
/// Fails with [`Error::NoOutlet`] when there are cells with data but no outlet.
pub fn fill_depressions(grid: &Grid, elevation: &[f64], out: &mut [f64]) -> Result<(), Error> {
    grid.check("the elevation", elevation)?;
    grid.check("the output", out)?;
    let outlets = grid.outlet_mask(elevation);
    let mut closed = vec![false; grid.len()];
    let mut open = BinaryHeap::new();
    let mut any_data = false;
    for i in 0..grid.len() {
        if grid.is_missing(elevation[i]) {
            out[i] = grid.nodata;
            closed[i] = true;
        } else {
            out[i] = elevation[i];
            any_data = true;
            if outlets[i] {
                closed[i] = true;
                open.push(Reverse((Level(elevation[i]), i)));
            }
        }
    }
    if any_data && open.is_empty() {
        return Err(Error::NoOutlet);
    }
    while let Some(Reverse((Level(level), cell))) = open.pop() {
        for k in 0..8 {
            let Some(n) = grid.neighbor(cell, k) else {
                continue;
            };
            if closed[n] {
                continue;
            }
            closed[n] = true;
            if out[n] < level {
                out[n] = level;
            }
            open.push(Reverse((Level(out[n]), n)));
        }
    }
    Ok(())
}

/// The D8 flow directions of a surface, worked out once for the primitives that share them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlowDirections {
    codes: Vec<u8>,
}

impl FlowDirections {
    /// The directions on `elevation`, with flats routed (see the module's description).
    pub fn new(grid: &Grid, elevation: &[f64]) -> Result<FlowDirections, Error> {
        grid.check("the elevation", elevation)?;
        let outlets = grid.outlet_mask(elevation);
        let mut codes = vec![NONE; grid.len()];
        for cell in 0..grid.len() {
            let z = elevation[cell];
            if grid.is_missing(z) {
                codes[cell] = MISSING;
                continue;
            }
            if outlets[cell] {
                continue;
            }
            let mut steepest = 0.0;
            for k in 0..8 {
                let Some(n) = grid.neighbor(cell, k) else {
                    continue;
                };
                if grid.is_missing(elevation[n]) {
                    continue;
                }
                let descent = (z - elevation[n]) / grid.step_length(k);
                if descent > steepest {
                    steepest = descent;
                    codes[cell] = k as u8;
                }
            }
        }
        route_flats(grid, elevation, &outlets, &mut codes);
        Ok(FlowDirections { codes })
    }

    /// The direction of `cell` as an index into [`crate::NEIGHBORS`], or `None` where it
    /// drains nowhere or has no data.
    pub fn direction(&self, cell: usize) -> Option<usize> {
        let code = self.codes[cell];
        (code < NONE).then_some(code as usize)
    }

    /// Whether `cell` has data.
    fn has_data(&self, cell: usize) -> bool {
        self.codes[cell] != MISSING
    }

    /// Writes each cell's direction as a heading (0, 45, ..., 315), [`NO_FLOW`] where it drains
    /// nowhere, and NODATA where it has no data.
    pub fn headings(&self, grid: &Grid, out: &mut [f64]) -> Result<(), Error> {
        grid.check("the output", out)?;
        for (slot, &code) in out.iter_mut().zip(&self.codes) {
            *slot = match code {
                MISSING => grid.nodata,
                NONE => NO_FLOW,
                k => HEADINGS[k as usize],
            };
        }
        Ok(())
    }

    /// The cells that drain to `cell`, itself included, in patch order. Empty where `cell` has
    /// no data.
    pub fn catchment(&self, grid: &Grid, cell: usize) -> Result<Vec<usize>, Error> {
        grid.check_cell("the catchment's patch", cell)?;
        if !self.has_data(cell) {
            return Ok(Vec::new());
        }
        let mut found = vec![cell];
        let mut next = 0;
        while next < found.len() {
            let at = found[next];
            next += 1;
            self.donors(grid, at, |donor| found.push(donor));
        }
        found.sort_unstable();
        Ok(found)
    }

    /// Calls `f` with each neighbor that drains into `cell`, in neighbor order.
    fn donors(&self, grid: &Grid, cell: usize, mut f: impl FnMut(usize)) {
        for k in 0..8 {
            if let Some(n) = grid.neighbor(cell, k) {
                // The neighbor to the north drains here when its direction is south.
                if self.codes[n] as usize == (k + 4) % 8 {
                    f(n);
                }
            }
        }
    }

    /// Numbers the drainage basins: every cell that drains nowhere (an outlet, a pit or a flat
    /// with no way out) gets the next number from 1 in patch order, and every cell gets the
    /// number of the cell its water ends at. NODATA where there is no data.
    pub fn basins(&self, grid: &Grid, out: &mut [f64]) -> Result<(), Error> {
        grid.check("the output", out)?;
        let mut number = 0.0;
        let mut stack = Vec::new();
        for end in 0..grid.len() {
            match self.codes[end] {
                MISSING => out[end] = grid.nodata,
                NONE => {
                    number += 1.0;
                    stack.push(end);
                    while let Some(at) = stack.pop() {
                        out[at] = number;
                        self.donors(grid, at, |donor| stack.push(donor));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Gives a direction to each cell that has no lower neighbor but lies on a flat that drains.
fn route_flats(grid: &Grid, elevation: &[f64], outlets: &[bool], codes: &mut [u8]) {
    let len = grid.len();
    // A cell that holds its water so far: it has data, isn't an outlet and has no direction.
    let stuck = |codes: &[u8], cell: usize| codes[cell] == NONE && !outlets[cell];
    // The edges of the flats: draining cells beside a stuck cell of the same elevation (the
    // ways out), and stuck cells beside higher ground.
    let mut low_edges = Vec::new();
    let mut high_edges = Vec::new();
    for cell in 0..len {
        if codes[cell] == MISSING {
            continue;
        }
        let z = elevation[cell];
        if stuck(codes, cell) {
            let below_higher = (0..8).any(|k| {
                grid.neighbor(cell, k)
                    .is_some_and(|n| codes[n] != MISSING && elevation[n] > z)
            });
            if below_higher {
                high_edges.push(cell);
            }
        } else {
            let way_out = (0..8).any(|k| {
                grid.neighbor(cell, k)
                    .is_some_and(|n| stuck(codes, n) && elevation[n] == z)
            });
            if way_out {
                low_edges.push(cell);
            }
        }
    }
    if low_edges.is_empty() {
        return;
    }
    // Each flat that drains gets a label: all cells of one elevation joined to a way out.
    let mut labels = vec![0u32; len];
    let mut flats = 0u32;
    let mut stack = Vec::new();
    for &edge in &low_edges {
        if labels[edge] != 0 {
            continue;
        }
        flats += 1;
        let z = elevation[edge];
        labels[edge] = flats;
        stack.push(edge);
        while let Some(at) = stack.pop() {
            for k in 0..8 {
                if let Some(n) = grid.neighbor(at, k)
                    && labels[n] == 0
                    && codes[n] != MISSING
                    && elevation[n] == z
                {
                    labels[n] = flats;
                    stack.push(n);
                }
            }
        }
    }
    // First gradient: the distance of each stuck cell from higher ground, in rings.
    let mut mask = vec![0i64; len];
    let mut height = vec![0i64; flats as usize + 1];
    let mut ring: Vec<usize> = high_edges
        .into_iter()
        .filter(|&cell| labels[cell] != 0)
        .collect();
    let mut loops = 0i64;
    let mut next = Vec::new();
    while !ring.is_empty() {
        loops += 1;
        for &cell in &ring {
            if mask[cell] != 0 {
                continue;
            }
            mask[cell] = loops;
            height[labels[cell] as usize] = loops;
            for k in 0..8 {
                if let Some(n) = grid.neighbor(cell, k)
                    && labels[n] == labels[cell]
                    && mask[n] == 0
                    && stuck(codes, n)
                {
                    next.push(n);
                }
            }
        }
        ring.clear();
        std::mem::swap(&mut ring, &mut next);
    }
    // Second gradient: the distance from the ways out, counted double, plus how far the first
    // gradient puts the cell below the flat's farthest ring from higher ground.
    let mut done = vec![false; len];
    let mut ring = low_edges;
    let mut loops = 0i64;
    while !ring.is_empty() {
        loops += 1;
        for &cell in &ring {
            if done[cell] {
                continue;
            }
            done[cell] = true;
            let away = if mask[cell] > 0 {
                height[labels[cell] as usize] - mask[cell]
            } else {
                0
            };
            mask[cell] = away + 2 * loops;
            for k in 0..8 {
                if let Some(n) = grid.neighbor(cell, k)
                    && labels[n] == labels[cell]
                    && !done[n]
                    && stuck(codes, n)
                {
                    next.push(n);
                }
            }
        }
        ring.clear();
        std::mem::swap(&mut ring, &mut next);
    }
    // Each stuck cell of a draining flat goes to its neighbor in the flat with the lowest
    // combined gradient.
    let routed: Vec<(usize, u8)> = (0..len)
        .filter(|&cell| labels[cell] != 0 && stuck(codes, cell))
        .filter_map(|cell| {
            let mut lowest = mask[cell];
            let mut toward = None;
            for k in 0..8 {
                if let Some(n) = grid.neighbor(cell, k)
                    && labels[n] == labels[cell]
                    && done[n]
                    && mask[n] < lowest
                {
                    lowest = mask[n];
                    toward = Some(k as u8);
                }
            }
            toward.map(|k| (cell, k))
        })
        .collect();
    for (cell, k) in routed {
        codes[cell] = k;
    }
}

/// `landscape:flow-direction`: each cell's D8 direction as a heading, [`NO_FLOW`] at pits, flats
/// with no way out and outlets, NODATA where there is no data.
pub fn flow_direction(grid: &Grid, elevation: &[f64], out: &mut [f64]) -> Result<(), Error> {
    grid.check("the output", out)?;
    FlowDirections::new(grid, elevation)?.headings(grid, out)
}

/// How [`flow_accumulation`] shares a cell's water among its neighbors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method {
    /// All of it to the D8 direction.
    D8,
    /// Among all lower neighbors, in proportion to `(t / t_max)^p` with this exponent `p`, a
    /// positive number. 1 spreads the water widely; larger values come closer to D8.
    /// `r.watershed`'s convergence factor plays this role (its default is 5).
    Mfd(f64),
    /// Multiple flow directions on a surface that is not filled, with hollows and flats crossed
    /// by a least-cost search (Ehlschlaeger 1989; Metz, Mitasova and Harmon 2011): what
    /// `r.watershed` does. The exponent is as for [`Method::Mfd`].
    ///
    /// The search starts from every outlet at once, in patch order, and always goes on from
    /// the lowest cell it has reached (of equally low cells, the one reached first), reaching
    /// that cell's neighbors in the order of [`crate::NEIGHBORS`]. Each cell remembers the cell
    /// it was reached from, its way out, which leads down a slope, across a flat, or up out of
    /// a hollow over its lowest rim. A cell then shares its water among the neighbors that are
    /// lower and were searched before it, in proportion to `(t / t_max)^p`; its way out is
    /// always among them, with a weight of 1 (the steepest neighbor's) when it is not lower; and a cell with no
    /// such lower neighbor sends everything along its way out. The outlets keep what reaches
    /// them. A part of the world with no outlet is searched from its lowest cell, which then
    /// keeps that part's water.
    ///
    /// On a surface with no hollows or flats this is [`Method::Mfd`]. On `r.watershed`'s own
    /// terms (elevations in whole millimeters) it gives `r.watershed`'s accumulation to
    /// rounding in every cell of the grids it was compared on (`tests/grass.rs`).
    LeastCost(f64),
}

/// `x^p` for `0 < x <= 1`, the same on every implementation: when `p` is a whole number up to
/// 64, `x` multiplied by itself `p - 1` times from the left; otherwise `exp(p ln x)`.
fn power(x: f64, p: f64) -> f64 {
    if (1.0..=64.0).contains(&p) && p == p.trunc() {
        let mut product = x;
        for _ in 1..p as u32 {
            product *= x;
        }
        product
    } else {
        strict::exp(p * strict::log(x))
    }
}

/// `landscape:flow-accumulation`: the number of cells whose water passes through each cell,
/// the cell itself included.
pub fn flow_accumulation(
    grid: &Grid,
    elevation: &[f64],
    method: Method,
    out: &mut [f64],
) -> Result<(), Error> {
    accumulate(grid, elevation, method, None, out)
}

/// `landscape:flow-accumulation-weighted`: as [`flow_accumulation`], adding up `weight` instead
/// of counting cells. A missing weight counts as 0.
pub fn flow_accumulation_weighted(
    grid: &Grid,
    elevation: &[f64],
    method: Method,
    weight: &[f64],
    out: &mut [f64],
) -> Result<(), Error> {
    grid.check("the weight", weight)?;
    accumulate(grid, elevation, method, Some(weight), out)
}

fn accumulate(
    grid: &Grid,
    elevation: &[f64],
    method: Method,
    weight: Option<&[f64]>,
    out: &mut [f64],
) -> Result<(), Error> {
    grid.check("the output", out)?;
    let flow = FlowDirections::new(grid, elevation)?;
    let len = grid.len();
    // For multiple flow directions, the share of each cell's water that goes to each neighbor.
    let shares = match method {
        Method::D8 => None,
        Method::Mfd(p) | Method::LeastCost(p) => {
            if !(p.is_finite() && p > 0.0) {
                return Err(Error::Argument(format!(
                    "the exponent of the flow method must be a positive number, not {p}"
                )));
            }
            Some(if matches!(method, Method::Mfd(_)) {
                mfd_shares(grid, elevation, &flow, p)
            } else {
                least_cost_shares(grid, elevation, p)
            })
        }
    };
    let share = |cell: usize, k: usize| match &shares {
        Some(shares) => shares[cell * 8 + k],
        None if flow.codes[cell] as usize == k => 1.0,
        None => 0.0,
    };
    // How many donors each cell still waits for.
    let mut waiting = vec![0u32; len];
    for cell in 0..len {
        for k in 0..8 {
            if share(cell, k) > 0.0
                && let Some(n) = grid.neighbor(cell, k)
            {
                waiting[n] += 1;
            }
        }
    }
    let mut ready: VecDeque<usize> = (0..len)
        .filter(|&cell| flow.has_data(cell) && waiting[cell] == 0)
        .collect();
    for (cell, slot) in out.iter_mut().enumerate() {
        if !flow.has_data(cell) {
            *slot = grid.nodata;
        }
    }
    while let Some(cell) = ready.pop_front() {
        let own = match weight {
            None => 1.0,
            Some(weight) if grid.is_missing(weight[cell]) => 0.0,
            Some(weight) => weight[cell],
        };
        let mut sum = own;
        for k in 0..8 {
            if let Some(n) = grid.neighbor(cell, k)
                && flow.has_data(n)
            {
                let part = share(n, (k + 4) % 8);
                if part > 0.0 {
                    sum += part * out[n];
                }
            }
        }
        out[cell] = sum;
        for k in 0..8 {
            if share(cell, k) > 0.0
                && let Some(n) = grid.neighbor(cell, k)
            {
                waiting[n] -= 1;
                if waiting[n] == 0 {
                    ready.push_back(n);
                }
            }
        }
    }
    Ok(())
}

/// Eight shares per cell, in neighbor order, adding up to 1 where the cell drains.
fn mfd_shares(grid: &Grid, elevation: &[f64], flow: &FlowDirections, p: f64) -> Vec<f64> {
    let mut shares = vec![0.0; grid.len() * 8];
    for cell in 0..grid.len() {
        // A cell with no D8 direction keeps its water; an outlet has none either.
        let Some(d8) = flow.direction(cell) else {
            continue;
        };
        let z = elevation[cell];
        let mut descents = [0.0; 8];
        let mut steepest = 0.0;
        for (k, slot) in descents.iter_mut().enumerate() {
            if let Some(n) = grid.neighbor(cell, k)
                && flow.has_data(n)
            {
                let descent = (z - elevation[n]) / grid.step_length(k);
                if descent > 0.0 {
                    *slot = descent;
                    if descent > steepest {
                        steepest = descent;
                    }
                }
            }
        }
        let own = &mut shares[cell * 8..cell * 8 + 8];
        if steepest == 0.0 {
            // On a flat: all of it along the routed direction.
            own[d8] = 1.0;
            continue;
        }
        let mut total = 0.0;
        for k in 0..8 {
            if descents[k] > 0.0 {
                own[k] = power(descents[k] / steepest, p);
                total += own[k];
            }
        }
        for part in own.iter_mut() {
            *part /= total;
        }
    }
    shares
}

/// The shares of [`Method::LeastCost`]: eight per cell, in neighbor order.
fn least_cost_shares(grid: &Grid, elevation: &[f64], p: f64) -> Vec<f64> {
    let len = grid.len();
    let outlets = grid.outlet_mask(elevation);
    let has_data: Vec<bool> = elevation.iter().map(|&z| !grid.is_missing(z)).collect();
    // The search: `rank` is the order cells are gone on from, `way_out` the direction to the
    // cell each was reached from.
    let mut rank = vec![usize::MAX; len];
    let mut way_out = vec![NONE; len];
    let mut reached = vec![false; len];
    let mut open = BinaryHeap::new();
    let mut pushed = 0usize;
    let mut searched = 0usize;
    for cell in 0..len {
        if outlets[cell] {
            reached[cell] = true;
            open.push(Reverse((Level(elevation[cell]), pushed, cell)));
            pushed += 1;
        }
    }
    // The cells with data, lowest first, to start again from where a part has no outlet.
    let mut lowest_first: Vec<usize> = (0..len).filter(|&cell| has_data[cell]).collect();
    lowest_first.sort_by(|&a, &b| elevation[a].total_cmp(&elevation[b]).then(a.cmp(&b)));
    let mut restart = lowest_first.into_iter();
    loop {
        while let Some(Reverse((_, _, cell))) = open.pop() {
            rank[cell] = searched;
            searched += 1;
            for k in 0..8 {
                if let Some(n) = grid.neighbor(cell, k)
                    && has_data[n]
                    && !reached[n]
                {
                    reached[n] = true;
                    way_out[n] = ((k + 4) % 8) as u8;
                    open.push(Reverse((Level(elevation[n]), pushed, n)));
                    pushed += 1;
                }
            }
        }
        match restart.find(|&cell| !reached[cell]) {
            Some(cell) => {
                reached[cell] = true;
                open.push(Reverse((Level(elevation[cell]), pushed, cell)));
                pushed += 1;
            }
            None => break,
        }
    }
    let mut shares = vec![0.0; len * 8];
    for cell in 0..len {
        // Where the search started keeps its water.
        if !has_data[cell] || way_out[cell] == NONE {
            continue;
        }
        let out = way_out[cell] as usize;
        let z = elevation[cell];
        let mut descents = [0.0; 8];
        let mut steepest = 0.0;
        for (k, slot) in descents.iter_mut().enumerate() {
            if let Some(n) = grid.neighbor(cell, k)
                && has_data[n]
                && rank[n] < rank[cell]
            {
                let descent = (z - elevation[n]) / grid.step_length(k);
                if descent > 0.0 {
                    *slot = descent;
                    if descent > steepest {
                        steepest = descent;
                    }
                }
            }
        }
        let own = &mut shares[cell * 8..cell * 8 + 8];
        if steepest == 0.0 {
            own[out] = 1.0;
            continue;
        }
        let mut total = 0.0;
        for k in 0..8 {
            if descents[k] > 0.0 {
                own[k] = power(descents[k] / steepest, p);
            } else if k == out {
                own[k] = 1.0;
            }
            total += own[k];
        }
        for part in own.iter_mut() {
            *part /= total;
        }
    }
    shares
}

/// `landscape:catchment`: the cells that drain to `cell` along the D8 directions, itself
/// included, in patch order.
pub fn catchment(grid: &Grid, elevation: &[f64], cell: usize) -> Result<Vec<usize>, Error> {
    FlowDirections::new(grid, elevation)?.catchment(grid, cell)
}

/// `landscape:basins`: a number for each drainage basin (see [`FlowDirections::basins`]).
pub fn basins(grid: &Grid, elevation: &[f64], out: &mut [f64]) -> Result<(), Error> {
    grid.check("the output", out)?;
    FlowDirections::new(grid, elevation)?.basins(grid, out)
}
