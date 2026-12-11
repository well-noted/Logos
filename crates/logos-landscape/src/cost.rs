//! Travel over the grid: least accumulated cost, least walking time, and the path back to where
//! the cost was counted from.
//!
//! Both surfaces come from Dijkstra's algorithm (1959) on the graph that joins each cell to its
//! eight neighbors. A cell's value is the least sum, over all paths from a source, of the steps'
//! costs added in the order they are walked from the source, so it doesn't depend on the order
//! cells of equal cost are taken in.
//!
//! - **Cost distance**: a step between two cells costs the mean of their costs (per meter) times
//!   the step's length, the cell size or the cell size times the square root of 2. That is
//!   `r.cost`'s rule without its knight's moves, except that `r.cost` counts a step's length in
//!   cells, so its values are these divided by the cell size.
//! - **Walking time**: a step from a cell to a neighbor takes its length divided by Tobler's
//!   (1993) hiking speed on the step's own slope `s` (rise over length, negative downhill),
//!   `6 exp(-3.5 |s + 0.05|)` km/h: fastest on a gentle descent, about 5 km/h on the level. In
//!   seconds that is `0.6 × length × exp(3.5 |s + 0.05|)`. Uphill and downhill differ, and the
//!   time is counted walking away from the sources.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::grid::{Error, Grid};
use crate::strict;

/// A cost that orders totally, for the priority queue; never NaN.
#[derive(Clone, Copy, PartialEq)]
struct Sum(f64);

impl Eq for Sum {}

impl PartialOrd for Sum {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Sum {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// Dijkstra's algorithm from `sources` over the cells of `usable`. `step(from, to, k)` is the
/// cost of the step from `from` to its neighbor `to` in direction `k`. Unreached and unusable
/// cells get NODATA.
fn spread(
    grid: &Grid,
    usable: &[bool],
    sources: &[usize],
    out: &mut [f64],
    step: impl Fn(usize, usize, usize) -> f64,
) -> Result<(), Error> {
    grid.check("the output", out)?;
    for &source in sources {
        grid.check_cell("a source", source)?;
    }
    let mut best = vec![f64::INFINITY; grid.len()];
    let mut settled = vec![false; grid.len()];
    let mut open = BinaryHeap::new();
    for &source in sources {
        if usable[source] && best[source] != 0.0 {
            best[source] = 0.0;
            open.push(Reverse((Sum(0.0), source)));
        }
    }
    while let Some(Reverse((Sum(so_far), cell))) = open.pop() {
        if settled[cell] {
            continue;
        }
        settled[cell] = true;
        for k in 0..8 {
            let Some(n) = grid.neighbor(cell, k) else {
                continue;
            };
            if !usable[n] || settled[n] {
                continue;
            }
            let through = so_far + step(cell, n, k);
            if through < best[n] {
                best[n] = through;
                open.push(Reverse((Sum(through), n)));
            }
        }
    }
    for (slot, (&value, &reached)) in out.iter_mut().zip(best.iter().zip(&settled)) {
        *slot = if reached { value } else { grid.nodata };
    }
    Ok(())
}

/// `landscape:cost-distance`: the least accumulated cost of reaching each cell from the nearest
/// of `sources` (patch numbers), 0 at the sources. `cost` is the cost of crossing a cell, per
/// meter; it must not be negative. A cell with no cost can't be crossed or started from. NODATA
/// where there is no cost and where no source can be reached from.
pub fn cost_distance(
    grid: &Grid,
    cost: &[f64],
    sources: &[usize],
    out: &mut [f64],
) -> Result<(), Error> {
    grid.check("the cost", cost)?;
    let usable: Vec<bool> = cost.iter().map(|&c| !grid.is_missing(c)).collect();
    if let Some(cell) = (0..grid.len()).find(|&i| usable[i] && cost[i] < 0.0) {
        return Err(Error::Argument(format!(
            "a cost can't be negative: patch number {cell} has {}",
            cost[cell]
        )));
    }
    spread(grid, &usable, sources, out, |from, to, k| {
        (cost[from] + cost[to]) / 2.0 * grid.step_length(k)
    })
}

/// `landscape:walking-time`: the least time in seconds to walk to each cell from the nearest
/// of `sources` (patch numbers), by Tobler's hiking function on each step's own slope. NODATA
/// where there is no elevation and where no source can be walked from.
pub fn walking_time(
    grid: &Grid,
    elevation: &[f64],
    sources: &[usize],
    out: &mut [f64],
) -> Result<(), Error> {
    grid.check("the elevation", elevation)?;
    let usable: Vec<bool> = elevation.iter().map(|&z| !grid.is_missing(z)).collect();
    spread(grid, &usable, sources, out, |from, to, k| {
        let length = grid.step_length(k);
        let slope = (elevation[to] - elevation[from]) / length;
        0.6 * length * strict::exp(3.5 * (slope + 0.05).abs())
    })
}

/// `landscape:cost-path`: the cells from `cell` down the accumulated surface `distance` (a
/// result of [`cost_distance`] or [`walking_time`]) to a source, `cell` first. Each step goes
/// to the neighbor with the steepest descent of the surface, `(d - d_neighbor) / step length`;
/// of equally steep neighbors, to the one with the lowest patch number.
///
/// Where no neighbor is lower but the surface is level (cells that cost nothing to cross make
/// such stretches), the path crosses the level stretch in the fewest steps to a cell that has a
/// lower neighbor: of the cells reached in the same number of steps, the one with the lowest
/// patch number, and each step back from it to the lowest-numbered cell one step nearer.
///
/// The path ends where the surface can fall no further, which on such a surface is a source or
/// a cell that costs nothing to reach from one. Empty where `cell` has no value.
///
/// The primitive sees only the accumulated surface, not the costs it was made from. Where the
/// cost per meter is the same everywhere, the steepest descent is the least-cost path and ends
/// at the source the cost was counted from. Where costs differ it follows the surface closely
/// but is not always the cheapest path, and with several sources it can end at another source
/// than the nearest by cost: with costs 1, 1, 1, 1.8, 0 along a row and sources at both ends,
/// the middle cell is 2 from the first source and 2.3 from the last, yet the surface falls
/// faster toward the last.
pub fn cost_path(grid: &Grid, distance: &[f64], cell: usize) -> Result<Vec<usize>, Error> {
    grid.check("the accumulated cost", distance)?;
    grid.check_cell("the path's patch", cell)?;
    let mut path = Vec::new();
    if grid.is_missing(distance[cell]) {
        return Ok(path);
    }
    let mut at = cell;
    loop {
        path.push(at);
        if let Some(n) = steepest_lower(grid, distance, at) {
            at = n;
        } else if let Some(mut across) = across_level(grid, distance, at) {
            at = across.pop().expect("a way across has a last cell");
            path.extend(across);
        } else {
            return Ok(path);
        }
    }
}

/// The neighbor of `at` with the steepest descent of the surface, if any is lower.
fn steepest_lower(grid: &Grid, distance: &[f64], at: usize) -> Option<usize> {
    let mut steepest = 0.0;
    let mut next = None;
    for k in 0..8 {
        let Some(n) = grid.neighbor(at, k) else {
            continue;
        };
        if grid.is_missing(distance[n]) {
            continue;
        }
        let descent = (distance[at] - distance[n]) / grid.step_length(k);
        if descent > steepest || (descent == steepest && next.is_some_and(|other| n < other)) {
            steepest = descent;
            next = Some(n);
        }
    }
    next
}

/// From `at`, which has no lower neighbor: the cells to walk, over cells of the same value, to
/// the nearest cell that has one, that cell last. `None` when the level stretch has no way
/// down.
fn across_level(grid: &Grid, distance: &[f64], at: usize) -> Option<Vec<usize>> {
    let level = distance[at];
    let mut came_from = std::collections::BTreeMap::new();
    came_from.insert(at, at);
    let mut ring = vec![at];
    loop {
        // The next ring, each cell remembered with the lowest-numbered cell that reaches it.
        let mut next = Vec::new();
        for &from in &ring {
            for k in 0..8 {
                if let Some(n) = grid.neighbor(from, k)
                    && distance[n] == level
                    && !came_from.contains_key(&n)
                {
                    came_from.insert(n, from);
                    next.push(n);
                }
            }
        }
        if next.is_empty() {
            return None;
        }
        next.sort_unstable();
        if let Some(&way_down) = next
            .iter()
            .find(|&&c| steepest_lower(grid, distance, c).is_some())
        {
            let mut back = vec![way_down];
            while came_from[back.last().expect("not empty")] != at {
                back.push(came_from[back.last().expect("not empty")]);
            }
            back.reverse();
            return Some(back);
        }
        ring = next;
    }
}
