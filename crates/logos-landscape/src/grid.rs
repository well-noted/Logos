//! The grid every primitive works on: its size, cell size, which edges wrap, what counts as a
//! missing value, and the extension's settings.
//!
//! Values are kept apart from the grid, as `&[f64]` slices of `width * height` numbers, row by
//! row from the top-left cell. That is NetLogo's patch order (patch 0 is the top-left patch), so
//! "patch number" in the specification is the index into the slice. Row 0 is the north edge.

use std::fmt;

/// The eight neighbors in the order every primitive visits them: NetLogo headings 0, 45, ...,
/// 315 (north, north-east, east, and so on clockwise), as `(columns to the east, rows to the
/// south)`. The order is part of the specification: sums over neighbors are taken in it, and
/// ties between neighbors go to the first in it.
pub const NEIGHBORS: [(isize, isize); 8] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];

/// The heading of each neighbor in [`NEIGHBORS`], in degrees.
pub const HEADINGS: [f64; 8] = [0.0, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0];

/// What happens to water at an edge of the world that doesn't wrap
/// (`landscape:set-boundary`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boundary {
    /// Water leaves across the edge, as into a cell infinitely low. The default.
    Open,
    /// The edge is a wall.
    Closed,
}

/// What can go wrong in a primitive. Each becomes the extension's error message.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// A slice doesn't have one value per cell.
    Size {
        what: &'static str,
        expected: usize,
        found: usize,
    },
    /// An argument is out of range; the text says which and why.
    Argument(String),
    /// Depression filling found no cell water can leave from.
    NoOutlet,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Size {
                what,
                expected,
                found,
            } => write!(
                f,
                "{what} has {found} values, but the world has {expected} patches"
            ),
            Error::Argument(text) => f.write_str(text),
            Error::NoOutlet => f.write_str(
                "water has nowhere to leave this world: no patch is marked as an outlet, and \
                 the boundary gives none (it is closed, or the world wraps both ways and every \
                 patch has data). Mark outlets with landscape:set-outlets, or use \
                 landscape:set-boundary \"open\" in a world with an edge or a patch without \
                 data.",
            ),
        }
    }
}

impl std::error::Error for Error {}

/// A world of square cells and the extension's settings for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    width: usize,
    height: usize,
    cell_size: f64,
    diagonal: f64,
    /// The west and east edges are joined.
    pub wrap_x: bool,
    /// The north and south edges are joined.
    pub wrap_y: bool,
    /// The value that marks a missing cell, beside NaN and the infinities
    /// (`landscape:set-nodata`). Outputs at missing cells are this value, never NaN.
    pub nodata: f64,
    /// `landscape:set-boundary`.
    pub boundary: Boundary,
    /// `landscape:set-edge-estimates`: a 3×3 operator takes a missing neighbor as the center
    /// value instead of giving no result.
    pub edge_estimates: bool,
    /// `landscape:set-earth-curvature`: lines of sight allow for the earth's curvature.
    pub earth_curvature: bool,
    /// `landscape:set-outlets`: cells water leaves from, beside those the boundary gives. A
    /// number that is not a cell of the world, or a cell without data, marks nothing.
    pub outlets: Vec<usize>,
}

impl Grid {
    /// A world `width` cells across and `height` down, with cells `cell_size` meters wide, that
    /// doesn't wrap, with the default settings: NODATA is -9999, the boundary is open, no edge
    /// estimates, no earth curvature and no marked outlets.
    pub fn new(width: usize, height: usize, cell_size: f64) -> Result<Grid, Error> {
        if width == 0 || height == 0 {
            return Err(Error::Argument("the world needs at least one patch".into()));
        }
        if !(cell_size.is_finite() && cell_size > 0.0) {
            return Err(Error::Argument(format!(
                "the cell size must be a positive number, not {cell_size}"
            )));
        }
        Ok(Grid {
            width,
            height,
            cell_size,
            diagonal: cell_size * std::f64::consts::SQRT_2,
            wrap_x: false,
            wrap_y: false,
            nodata: -9999.0,
            boundary: Boundary::Open,
            edge_estimates: false,
            earth_curvature: false,
            outlets: Vec::new(),
        })
    }

    /// The same world with its wrapping set.
    pub fn wrapping(mut self, wrap_x: bool, wrap_y: bool) -> Grid {
        self.wrap_x = wrap_x;
        self.wrap_y = wrap_y;
        self
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// The number of cells.
    pub fn len(&self) -> usize {
        self.width * self.height
    }

    /// Never true: a world has at least one cell.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// The cell size in meters.
    pub fn cell_size(&self) -> f64 {
        self.cell_size
    }

    /// The index of the cell in `row` (0 is the north edge) and `col` (0 is the west edge).
    pub fn index(&self, row: usize, col: usize) -> usize {
        row * self.width + col
    }

    pub fn row(&self, index: usize) -> usize {
        index / self.width
    }

    pub fn col(&self, index: usize) -> usize {
        index % self.width
    }

    /// Whether a value stands for "no data": NaN, an infinity or the NODATA value. (A NetLogo
    /// number is never infinite; counting an infinity as missing keeps NaN out of every result.)
    pub fn is_missing(&self, value: f64) -> bool {
        !value.is_finite() || value == self.nodata
    }

    /// The cell next to (`row`, `col`) in direction `k` of [`NEIGHBORS`]: across a wrapping edge
    /// it is the cell on the other side; past an edge that doesn't wrap there is none.
    pub fn neighbor_at(&self, row: usize, col: usize, k: usize) -> Option<usize> {
        let (dc, dr) = NEIGHBORS[k];
        let c = step(col, dc, self.width, self.wrap_x)?;
        let r = step(row, dr, self.height, self.wrap_y)?;
        Some(r * self.width + c)
    }

    /// The cell next to cell `index` in direction `k`.
    pub fn neighbor(&self, index: usize, k: usize) -> Option<usize> {
        self.neighbor_at(index / self.width, index % self.width, k)
    }

    /// The distance in meters between a cell's center and its neighbor's in direction `k`: the
    /// cell size, or the cell size times the square root of 2 on a diagonal.
    pub fn step_length(&self, k: usize) -> f64 {
        if k.is_multiple_of(2) {
            self.cell_size
        } else {
            self.diagonal
        }
    }

    /// Checks that `values` has one value per cell.
    pub fn check(&self, what: &'static str, values: &[f64]) -> Result<(), Error> {
        if values.len() == self.len() {
            Ok(())
        } else {
            Err(Error::Size {
                what,
                expected: self.len(),
                found: values.len(),
            })
        }
    }

    /// Checks that `cell` is a cell of this world.
    pub fn check_cell(&self, what: &'static str, cell: usize) -> Result<(), Error> {
        if cell < self.len() {
            Ok(())
        } else {
            Err(Error::Argument(format!(
                "{what} is patch number {cell}, but the world has {} patches",
                self.len()
            )))
        }
    }

    /// For each cell, whether water leaves the world from it. Under the open boundary that is
    /// every cell with data that lies on an edge that doesn't wrap or has a neighbor without
    /// data (a missing cell counts as outside the world); under either boundary, the cells
    /// marked as outlets that have data.
    pub fn outlet_mask(&self, elevation: &[f64]) -> Vec<bool> {
        let mut mask = vec![false; self.len()];
        if self.boundary == Boundary::Open {
            for row in 0..self.height {
                for col in 0..self.width {
                    let i = self.index(row, col);
                    if self.is_missing(elevation[i]) {
                        continue;
                    }
                    mask[i] = (0..8).any(|k| match self.neighbor_at(row, col, k) {
                        None => true,
                        Some(n) => self.is_missing(elevation[n]),
                    });
                }
            }
        }
        for &cell in &self.outlets {
            if cell < self.len() && !self.is_missing(elevation[cell]) {
                mask[cell] = true;
            }
        }
        mask
    }
}

/// One step of `delta` (-1, 0 or 1) from `at` along a dimension of `size` cells.
fn step(at: usize, delta: isize, size: usize, wrap: bool) -> Option<usize> {
    match delta {
        0 => Some(at),
        1 if at + 1 < size => Some(at + 1),
        1 => wrap.then_some(0),
        _ if at > 0 => Some(at - 1),
        _ => wrap.then_some(size - 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbors_follow_the_headings_and_the_wrapping() {
        let grid = Grid::new(4, 3, 10.0).unwrap();
        // The middle of the top row: nothing to the north.
        assert_eq!(grid.neighbor(1, 0), None);
        assert_eq!(grid.neighbor(1, 2), Some(2));
        assert_eq!(grid.neighbor(1, 4), Some(5));
        assert_eq!(grid.neighbor(1, 5), Some(4));
        assert_eq!(grid.neighbor(0, 6), None);
        let torus = grid.clone().wrapping(true, true);
        assert_eq!(torus.neighbor(1, 0), Some(9));
        assert_eq!(torus.neighbor(0, 6), Some(3));
        assert_eq!(torus.neighbor(0, 7), Some(11));
        assert_eq!(torus.neighbor(11, 3), Some(0));
        let tube = grid.wrapping(true, false);
        assert_eq!(tube.neighbor(0, 6), Some(3));
        assert_eq!(tube.neighbor(0, 7), None);
    }

    #[test]
    fn step_lengths_and_missing_values() {
        let grid = Grid::new(2, 2, 30.0).unwrap();
        assert_eq!(grid.step_length(0), 30.0);
        assert_eq!(grid.step_length(3), 30.0 * std::f64::consts::SQRT_2);
        assert!(grid.is_missing(f64::NAN) && grid.is_missing(-9999.0));
        assert!(!grid.is_missing(0.0));
        assert!(Grid::new(0, 2, 1.0).is_err());
        assert!(Grid::new(2, 2, 0.0).is_err());
        assert!(Grid::new(2, 2, f64::NAN).is_err());
        assert!(grid.check("elevation", &[0.0; 3]).is_err());
    }

    #[test]
    fn outlets_are_open_edges_gaps_and_marked_cells() {
        let mut grid = Grid::new(5, 5, 1.0).unwrap();
        let mut z = vec![1.0; 25];
        let mask = grid.outlet_mask(&z);
        assert_eq!(mask.iter().filter(|&&m| m).count(), 16);
        assert!(!mask[12]);
        grid.boundary = Boundary::Closed;
        assert!(grid.outlet_mask(&z).iter().all(|&m| !m));
        grid.outlets = vec![12];
        assert!(grid.outlet_mask(&z)[12]);
        // In a world that wraps both ways only a gap in the data makes outlets.
        let mut torus = Grid::new(5, 5, 1.0).unwrap().wrapping(true, true);
        assert!(torus.outlet_mask(&z).iter().all(|&m| !m));
        z[0] = f64::NAN;
        let mask = torus.outlet_mask(&z);
        assert_eq!(mask.iter().filter(|&&m| m).count(), 8);
        assert!(mask[24] && mask[4] && mask[20] && !mask[0]);
        torus.boundary = Boundary::Closed;
        assert!(torus.outlet_mask(&z).iter().all(|&m| !m));
    }
}
