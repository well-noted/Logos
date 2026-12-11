//! What can be seen from where: a line of sight between two cells, and the viewshed of a cell.
//!
//! The method is R3 of Franklin and Ray (1994): one exact line of sight to each target. The
//! terrain is the surface through the cell centers, straight between neighboring centers along
//! the rows and along the columns. The sight line runs from the observer's center, raised by the
//! eye height, to the target's center, raised by the target height. It is checked wherever it
//! crosses a line of centers, a column of them or a row of them: there the terrain's height is
//! the interpolation between the two centers on either side of the crossing (or the cell's own
//! elevation where the line passes through a center). The target is visible unless the terrain
//! is higher than the sight line at some crossing strictly between the two cells.
//!
//! Every position along the line is a ratio of whole numbers, so the checks are the same
//! arithmetic everywhere: at crossing `i` of `n`, the line's height is
//! `h0 + (h1 - h0) × (i / n)`, and the terrain between centers `a` and `b`, a fraction
//! `r / n` of the way from `a`, is `a + (b - a) × (r / n)`.
//!
//! The sight line is not tested where it crosses cell edges: halfway between two centers an
//! edge has no elevation of its own to interpolate from, so the crossings used here are those
//! of the lines of centers, where the interpolation is between two given elevations. `r.viewshed` agrees with it except at the edge of what is visible
//! (`tests/grass.rs`).
//!
//! A cell without data doesn't block the view (where one of the two centers beside a crossing
//! has no data, the other's elevation is used) and can't be seen or seen from. In a world that
//! wraps, the line takes the shorter way around; when both ways are the same length it goes
//! east, or south.
//!
//! With the grid's `earth_curvature` on, everything at a distance `d` from the observer is
//! lowered by `d² / 2R`, with `R` = 6 371 000 m: the drop of a sphere's surface below the
//! observer's horizontal plane. Refraction is not allowed for.

use crate::grid::{Error, Grid};

/// The earth's mean radius in meters, for the curvature correction.
pub const EARTH_RADIUS: f64 = 6_371_000.0;

/// The whole-cell offset from `from` to `to` along a dimension of `size` cells: the shorter
/// way around when it wraps, the positive way when both are as long.
fn offset(from: usize, to: usize, size: usize, wrap: bool) -> i64 {
    let direct = to as i64 - from as i64;
    if !wrap {
        return direct;
    }
    let size = size as i64;
    let forward = direct.rem_euclid(size);
    if forward * 2 <= size {
        forward
    } else {
        forward - size
    }
}

/// The view from one cell: the observer's place and eye level, with what the line-of-sight
/// test needs.
struct Observer<'a> {
    grid: &'a Grid,
    elevation: &'a [f64],
    row: usize,
    col: usize,
    eye: f64,
}

impl Observer<'_> {
    /// The elevation of the cell `dc` columns and `dr` rows from the observer, or `None` where
    /// it has no data.
    fn terrain(&self, dc: i64, dr: i64) -> Option<f64> {
        let (w, h) = (self.grid.width() as i64, self.grid.height() as i64);
        let col = (self.col as i64 + dc).rem_euclid(w) as usize;
        let row = (self.row as i64 + dr).rem_euclid(h) as usize;
        let z = self.elevation[self.grid.index(row, col)];
        (!self.grid.is_missing(z)).then_some(z)
    }

    /// How far everything at `meters` from the observer is lowered for the earth's curvature.
    fn drop(&self, meters: f64) -> f64 {
        if self.grid.earth_curvature {
            meters * meters / (2.0 * EARTH_RADIUS)
        } else {
            0.0
        }
    }

    /// Whether a point `target_height` above the cell `dc` columns and `dr` rows away can be
    /// seen. The cell itself must have data.
    fn sees(&self, dc: i64, dr: i64, target_height: f64) -> bool {
        let Some(z) = self.terrain(dc, dr) else {
            return false;
        };
        let cell = self.grid.cell_size();
        let length = cell * ((dc * dc + dr * dr) as f64).sqrt();
        let target = z + target_height - self.drop(length);
        // The crossings of the columns of centers, then of the rows of centers. `along` runs
        // over the dimension that is stepped through one cell at a time, `across` over the
        // other.
        for (along, across, columns) in [(dc, dr, true), (dr, dc, false)] {
            let n = along.abs();
            let sign = along.signum();
            for i in 1..n {
                let whole = (across * i).div_euclid(n);
                let rest = (across * i).rem_euclid(n);
                let at = |across: i64| {
                    if columns {
                        self.terrain(i * sign, across)
                    } else {
                        self.terrain(across, i * sign)
                    }
                };
                let ground = if rest == 0 {
                    at(whole)
                } else {
                    match (at(whole), at(whole + 1)) {
                        (Some(a), Some(b)) => Some(a + (b - a) * (rest as f64 / n as f64)),
                        (a, b) => a.or(b),
                    }
                };
                let Some(ground) = ground else {
                    continue;
                };
                let part = i as f64 / n as f64;
                let line = self.eye + (target - self.eye) * part;
                if ground - self.drop(length * part) > line {
                    return false;
                }
            }
        }
        true
    }
}

fn check_height(what: &str, height: f64) -> Result<(), Error> {
    if height.is_finite() {
        Ok(())
    } else {
        Err(Error::Argument(format!(
            "{what} must be a number, not {height}"
        )))
    }
}

fn observer<'a>(
    grid: &'a Grid,
    elevation: &'a [f64],
    from: usize,
    eye_height: f64,
) -> Result<Option<Observer<'a>>, Error> {
    grid.check("the elevation", elevation)?;
    grid.check_cell("the observer's patch", from)?;
    check_height("the eye height", eye_height)?;
    let z = elevation[from];
    Ok((!grid.is_missing(z)).then(|| Observer {
        grid,
        elevation,
        row: grid.row(from),
        col: grid.col(from),
        eye: z + eye_height,
    }))
}

/// `landscape:visible?`: whether a point `target_height` meters above cell `to` can be seen
/// from `eye_height` meters above cell `from`. A cell sees itself. False where either cell has
/// no data.
pub fn visible(
    grid: &Grid,
    elevation: &[f64],
    from: usize,
    to: usize,
    eye_height: f64,
    target_height: f64,
) -> Result<bool, Error> {
    grid.check_cell("the target's patch", to)?;
    check_height("the target height", target_height)?;
    let Some(observer) = observer(grid, elevation, from, eye_height)? else {
        return Ok(false);
    };
    let dc = offset(observer.col, grid.col(to), grid.width(), grid.wrap_x);
    let dr = offset(observer.row, grid.row(to), grid.height(), grid.wrap_y);
    Ok(observer.sees(dc, dr, target_height))
}

/// `landscape:viewshed`: the cells within `radius` meters of `from` (center to center) that
/// can be seen from `eye_height` meters above it, each as a point `target_height` meters above
/// its own surface; in patch order, `from` itself included. `radius` may be infinite. Empty
/// where `from` has no data.
pub fn viewshed(
    grid: &Grid,
    elevation: &[f64],
    from: usize,
    eye_height: f64,
    target_height: f64,
    radius: f64,
) -> Result<Vec<usize>, Error> {
    check_height("the target height", target_height)?;
    if radius.is_nan() || radius < 0.0 {
        return Err(Error::Argument(format!(
            "the radius must be 0 or more, not {radius}"
        )));
    }
    let Some(observer) = observer(grid, elevation, from, eye_height)? else {
        return Ok(Vec::new());
    };
    let cell = grid.cell_size();
    let mut seen = Vec::new();
    for to in 0..grid.len() {
        let dc = offset(observer.col, grid.col(to), grid.width(), grid.wrap_x);
        let dr = offset(observer.row, grid.row(to), grid.height(), grid.wrap_y);
        let length = cell * ((dc * dc + dr * dr) as f64).sqrt();
        if length <= radius && observer.sees(dc, dr, target_height) {
            seen.push(to);
        }
    }
    Ok(seen)
}
