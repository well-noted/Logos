//! Slope, aspect, curvature, hillshade and the wetness index: one pass over the grid each, every
//! cell from its 3×3 window.
//!
//! The window around a cell `e`, with north up:
//!
//! ```text
//! a b c
//! d e f
//! g h i
//! ```
//!
//! First derivatives are Horn's (1981) weighted differences, with `L` the cell size, x to the
//! east and y to the north:
//!
//! ```text
//! zx = ((c + 2f + i) - (a + 2d + g)) / 8L
//! zy = ((a + 2b + c) - (g + 2h + i)) / 8L
//! ```
//!
//! Second derivatives are second differences along each of the three rows (or columns) of the
//! window, weighted 1, 4, 1. These are the weights `r.slope.aspect`'s `dxx`, `dyy` and `dxy`
//! outputs showed on a grid with one raised cell (GRASS 8.5.0, run as a program):
//!
//! ```text
//! zxx = ((a - 2b + c) + 4(d - 2e + f) + (g - 2h + i)) / 6L²
//! zyy = ((a - 2d + g) + 4(b - 2e + h) + (c - 2f + i)) / 6L²
//! zxy = ((c + g) - (a + i)) / 4L²
//! ```
//!
//! Every sum is taken left to right as written, which fixes the bits. A cell with a neighbor
//! that is missing or past an edge gives NODATA, unless the grid's `edge_estimates` is on, when
//! the missing neighbor counts as the center value (what `r.slope.aspect -e` does).

use crate::grid::{Error, Grid};
use crate::strict;

/// The derivatives at one cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Window {
    /// The center value and the eight neighbors in the order of [`crate::NEIGHBORS`].
    e: f64,
    n: [f64; 8],
}

impl Window {
    /// The window of the cell at (`row`, `col`), or `None` where the operator has no result.
    pub(crate) fn at(grid: &Grid, z: &[f64], row: usize, col: usize) -> Option<Window> {
        let e = z[grid.index(row, col)];
        if grid.is_missing(e) {
            return None;
        }
        let mut n = [e; 8];
        for (k, slot) in n.iter_mut().enumerate() {
            match grid.neighbor_at(row, col, k) {
                Some(j) if !grid.is_missing(z[j]) => *slot = z[j],
                _ if grid.edge_estimates => {}
                _ => return None,
            }
        }
        Some(Window { e, n })
    }

    /// `(zx, zy)`: the rise per meter to the east and to the north.
    pub(crate) fn gradient(&self, cell_size: f64) -> (f64, f64) {
        let [b, c, f, i, h, g, d, a] = self.n;
        let eight = 8.0 * cell_size;
        let zx = ((c + 2.0 * f + i) - (a + 2.0 * d + g)) / eight;
        let zy = ((a + 2.0 * b + c) - (g + 2.0 * h + i)) / eight;
        (zx, zy)
    }

    /// Horn's first differences written as differences across the cell's four edges: for a
    /// field along x (`along_x`) and one along y (`along_y`), `[north, east, south, west]` with
    ///
    /// ```text
    /// east  = ((b + c) + 2(e + f) + (h + i)) / 8L     the two columns that meet at the east edge
    /// west  = ((a + b) + 2(d + e) + (g + h)) / 8L
    /// north = ((d + a) + 2(e + b) + (f + c)) / 8L     the two rows that meet at the north edge
    /// south = ((d + g) + 2(e + h) + (f + i)) / 8L
    /// ```
    ///
    /// so that, in exact arithmetic, `zx = east - west` for `along_x` and `zy = north - south`
    /// for `along_y`. The neighbor across an edge computes that edge from the same six values,
    /// paired the same way, so it gets the same bits.
    ///
    /// The yearly erosion step uses this to account for its sediment: what a cell loses through
    /// an edge its neighbor gains, so only the edges of the computed region, and edges where two
    /// cells' updates use different factors, can make or lose any (see `erosion::Moved`).
    pub(crate) fn edges(along_x: &Window, along_y: &Window, cell_size: f64) -> [f64; 4] {
        let eight = 8.0 * cell_size;
        let [b, c, f, i, h, g, d, a] = along_x.n;
        let e = along_x.e;
        let east = ((b + c) + 2.0 * (e + f) + (h + i)) / eight;
        let west = ((a + b) + 2.0 * (d + e) + (g + h)) / eight;
        let [b, c, f, i, h, g, d, a] = along_y.n;
        let e = along_y.e;
        let north = ((d + a) + 2.0 * (e + b) + (f + c)) / eight;
        let south = ((d + g) + 2.0 * (e + h) + (f + i)) / eight;
        [north, east, south, west]
    }

    /// `(zxx, zyy, zxy)`.
    fn second(&self, cell_size: f64) -> (f64, f64, f64) {
        let [b, c, f, i, h, g, d, a] = self.n;
        let e = self.e;
        let square = cell_size * cell_size;
        let zxx =
            ((a - 2.0 * b + c) + 4.0 * (d - 2.0 * e + f) + (g - 2.0 * h + i)) / (6.0 * square);
        let zyy =
            ((a - 2.0 * d + g) + 4.0 * (b - 2.0 * e + h) + (c - 2.0 * f + i)) / (6.0 * square);
        let zxy = ((c + g) - (a + i)) / (4.0 * square);
        (zxx, zyy, zxy)
    }
}

/// Fills `out` cell by cell from each cell's window; NODATA where there is no window, where
/// `f` gives `None`, and where the result is not a finite number (elevations so large that
/// their sums overflow).
fn stencil(
    grid: &Grid,
    elevation: &[f64],
    out: &mut [f64],
    f: impl Fn(&Window) -> Option<f64>,
) -> Result<(), Error> {
    grid.check("the elevation", elevation)?;
    grid.check("the output", out)?;
    for row in 0..grid.height() {
        for col in 0..grid.width() {
            out[grid.index(row, col)] = Window::at(grid, elevation, row, col)
                .and_then(|w| f(&w))
                .filter(|value| value.is_finite())
                .unwrap_or(grid.nodata);
        }
    }
    Ok(())
}

/// `landscape:slope`: the slope in degrees, `atan(sqrt(zx² + zy²))`.
pub fn slope(grid: &Grid, elevation: &[f64], out: &mut [f64]) -> Result<(), Error> {
    let cell = grid.cell_size();
    stencil(grid, elevation, out, |w| {
        let (zx, zy) = w.gradient(cell);
        Some(strict::to_degrees(strict::atan((zx * zx + zy * zy).sqrt())))
    })
}

/// `landscape:aspect`: the direction the surface falls toward, as a NetLogo heading in
/// `[0, 360)`: 0 faces north, 90 east. NODATA where the cell is flat (both derivatives 0).
pub fn aspect(grid: &Grid, elevation: &[f64], out: &mut [f64]) -> Result<(), Error> {
    let cell = grid.cell_size();
    stencil(grid, elevation, out, |w| {
        let (zx, zy) = w.gradient(cell);
        if zx == 0.0 && zy == 0.0 {
            return None;
        }
        // Downhill is (-zx, -zy); a heading is measured from north toward east. `0.0 - z`
        // rather than `-z` so a zero stays positive and due north comes out as 0, not -0.
        let heading = strict::to_degrees(strict::atan2(0.0 - zx, 0.0 - zy));
        let heading = if heading < 0.0 {
            heading + 360.0
        } else {
            heading
        };
        Some(if heading >= 360.0 { 0.0 } else { heading })
    })
}

/// Which curvature `landscape:curvature` gives. All are in 1/m, positive where the surface is
/// convex (a ridge or a hilltop) and negative where it is concave (a valley or a hollow), and 0
/// where the cell is flat. With `p = zx² + zy²` and `q = p + 1` (Mitasova and Hofierka 1993):
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curvature {
    /// Along the slope line, in the vertical plane:
    /// `-(zxx zx² + 2 zxy zx zy + zyy zy²) / (p q sqrt(q))`. `r.slope.aspect`'s `pcurvature`.
    Profile,
    /// Of the contour line, in the horizontal plane:
    /// `-(zxx zy² - 2 zxy zx zy + zyy zx²) / (p sqrt(p))`.
    Plan,
    /// Across the slope line, in the plane normal to the surface:
    /// `-(zxx zy² - 2 zxy zx zy + zyy zx²) / (p sqrt(q))`. `r.slope.aspect`'s `tcurvature`.
    Tangential,
}

impl Curvature {
    /// The kind a model names: `"profile"`, `"plan"` or `"tangential"`.
    pub fn from_name(name: &str) -> Result<Curvature, Error> {
        match name {
            "profile" => Ok(Curvature::Profile),
            "plan" => Ok(Curvature::Plan),
            "tangential" => Ok(Curvature::Tangential),
            other => Err(Error::Argument(format!(
                "the curvature must be \"profile\", \"plan\" or \"tangential\", not \"{other}\""
            ))),
        }
    }
}

/// `landscape:curvature`.
pub fn curvature(
    grid: &Grid,
    elevation: &[f64],
    kind: Curvature,
    out: &mut [f64],
) -> Result<(), Error> {
    let cell = grid.cell_size();
    stencil(grid, elevation, out, |w| {
        let (zx, zy) = w.gradient(cell);
        let p = zx * zx + zy * zy;
        if p == 0.0 {
            return Some(0.0);
        }
        let (zxx, zyy, zxy) = w.second(cell);
        let q = p + 1.0;
        Some(match kind {
            Curvature::Profile => {
                let along = zxx * (zx * zx) + 2.0 * zxy * zx * zy + zyy * (zy * zy);
                0.0 - along / (p * q * q.sqrt())
            }
            Curvature::Plan | Curvature::Tangential => {
                let across = zxx * (zy * zy) - 2.0 * zxy * zx * zy + zyy * (zx * zx);
                let root = if kind == Curvature::Plan { p } else { q };
                0.0 - across / (p * root.sqrt())
            }
        })
    })
}

/// A partial derivative of the surface, for checks and for the erosion primitives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Partial {
    /// The rise per meter to the east.
    X,
    /// The rise per meter to the north.
    Y,
    Xx,
    Yy,
    Xy,
}

/// Writes one partial derivative of the surface, as the module's formulas give it.
pub fn partial(
    grid: &Grid,
    elevation: &[f64],
    which: Partial,
    out: &mut [f64],
) -> Result<(), Error> {
    let cell = grid.cell_size();
    stencil(grid, elevation, out, |w| {
        Some(match which {
            Partial::X => w.gradient(cell).0,
            Partial::Y => w.gradient(cell).1,
            Partial::Xx => w.second(cell).0,
            Partial::Yy => w.second(cell).1,
            Partial::Xy => w.second(cell).2,
        })
    })
}

/// `landscape:hillshade`: how brightly the sun lights each cell, 0 (in shadow) to 255 (facing
/// the sun), not rounded. `azimuth` is the heading toward the sun and `altitude` its angle
/// above the horizon, both in degrees. It is the cosine of the angle between the surface normal
/// `(-zx, -zy, 1)` and the direction to the sun (Horn 1981), times 255, with 0 where the cell
/// faces away. A cell doesn't shade its neighbors.
pub fn hillshade(
    grid: &Grid,
    elevation: &[f64],
    azimuth: f64,
    altitude: f64,
    out: &mut [f64],
) -> Result<(), Error> {
    if !azimuth.is_finite() {
        return Err(Error::Argument(format!(
            "the sun's azimuth must be a number, not {azimuth}"
        )));
    }
    if !(0.0..=90.0).contains(&altitude) {
        return Err(Error::Argument(format!(
            "the sun's altitude must be between 0 and 90 degrees, not {altitude}"
        )));
    }
    let zenith = strict::to_radians(90.0 - altitude);
    let toward = strict::to_radians(azimuth);
    let up = strict::cos(zenith);
    let east = strict::sin(zenith) * strict::sin(toward);
    let north = strict::sin(zenith) * strict::cos(toward);
    let cell = grid.cell_size();
    stencil(grid, elevation, out, |w| {
        let (zx, zy) = w.gradient(cell);
        let lit = (up - east * zx - north * zy) / (1.0 + zx * zx + zy * zy).sqrt();
        Some(if lit > 0.0 { 255.0 * lit } else { 0.0 })
    })
}

/// `landscape:wetness-index`: the topographic wetness index `ln(a / tan β)` (Beven and Kirkby
/// 1979), where `a` is the upslope area per meter of contour, `accumulation × cell size` (the
/// accumulation counts cells, and a cell's contour is one cell wide), and `β` the slope in
/// degrees, with `tan β = sin β / cos β`.
///
/// NODATA where either input is missing, where the accumulation is not positive, and where the
/// slope is 0 (the index has no finite value there) or 90 or more. A model that wants a value
/// on flat ground gives the slope a floor before calling.
pub fn wetness_index(
    grid: &Grid,
    accumulation: &[f64],
    slope: &[f64],
    out: &mut [f64],
) -> Result<(), Error> {
    grid.check("the flow accumulation", accumulation)?;
    grid.check("the slope", slope)?;
    grid.check("the output", out)?;
    let cell = grid.cell_size();
    for i in 0..grid.len() {
        let (acc, beta) = (accumulation[i], slope[i]);
        out[i] = grid.nodata;
        if grid.is_missing(acc) || grid.is_missing(beta) || acc <= 0.0 {
            continue;
        }
        if !(beta > 0.0 && beta < 90.0) {
            continue;
        }
        let radians = strict::to_radians(beta);
        let tan = strict::sin(radians) / strict::cos(radians);
        let index = strict::log(acc * cell / tan);
        if index.is_finite() {
            out[i] = index;
        }
    }
    Ok(())
}
