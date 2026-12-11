//! An ESRI ASCII grid with its georeference: what the landscape workflow writes as
//! `data/elevation.asc` (with a `.prj` beside it).

use logos_landscape::Grid;

/// A grid read from an `.asc` file.
#[derive(Clone, Debug)]
pub struct GeoGrid {
    pub grid: Grid,
    /// Row by row from the top-left cell.
    pub values: Vec<f64>,
    /// The x of the west edge and the y of the south edge, in the grid's projection.
    pub xll: f64,
    pub yll: f64,
}

impl GeoGrid {
    pub fn parse(text: &str) -> Result<GeoGrid, String> {
        let (mut cols, mut rows, mut cell, mut xll, mut yll, mut nodata) =
            (None, None, None, None, None, -9999.0);
        let mut centered = (false, false);
        let mut values = Vec::new();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let Some(first) = words.next() else { continue };
            if first.starts_with(|c: char| c.is_ascii_alphabetic()) {
                let key = first.to_ascii_lowercase();
                let value: f64 = words
                    .next()
                    .ok_or_else(|| format!("the header line \"{line}\" has no value"))?
                    .parse()
                    .map_err(|_| format!("the header line \"{line}\" has no number"))?;
                match key.as_str() {
                    "ncols" => cols = Some(value as usize),
                    "nrows" => rows = Some(value as usize),
                    "cellsize" => cell = Some(value),
                    "xllcorner" => xll = Some(value),
                    "yllcorner" => yll = Some(value),
                    "xllcenter" => {
                        xll = Some(value);
                        centered.0 = true;
                    }
                    "yllcenter" => {
                        yll = Some(value);
                        centered.1 = true;
                    }
                    "nodata_value" => nodata = value,
                    _ => {}
                }
            } else {
                for w in std::iter::once(first).chain(words) {
                    values.push(
                        w.parse::<f64>()
                            .map_err(|_| format!("\"{w}\" is not a number"))?,
                    );
                }
            }
        }
        let (cols, rows) = (cols.ok_or("no ncols")?, rows.ok_or("no nrows")?);
        let cell = cell.ok_or("no cellsize")?;
        if values.len() != cols * rows {
            return Err(format!(
                "the grid says {cols} x {rows} but holds {} values",
                values.len()
            ));
        }
        let mut xll = xll.ok_or("no xllcorner")?;
        let mut yll = yll.ok_or("no yllcorner")?;
        if centered.0 {
            xll -= cell / 2.0;
        }
        if centered.1 {
            yll -= cell / 2.0;
        }
        let mut grid = Grid::new(cols, rows, cell).map_err(|e| e.to_string())?;
        grid.nodata = nodata;
        Ok(GeoGrid {
            grid,
            values,
            xll,
            yll,
        })
    }

    /// The (x, y) of the center of `cell` in the grid's projection.
    pub fn center(&self, cell: usize) -> (f64, f64) {
        let (row, col) = (self.grid.row(cell), self.grid.col(cell));
        let cs = self.grid.cell_size();
        (
            self.xll + (col as f64 + 0.5) * cs,
            self.yll + (self.grid.height() as f64 - row as f64 - 0.5) * cs,
        )
    }

    /// The cell that holds (x, y), if the point is inside the grid.
    pub fn cell_at(&self, x: f64, y: f64) -> Option<usize> {
        let cs = self.grid.cell_size();
        let col = ((x - self.xll) / cs).floor();
        let up = ((y - self.yll) / cs).floor();
        let row = self.grid.height() as f64 - 1.0 - up;
        if col < 0.0
            || row < 0.0
            || col >= self.grid.width() as f64
            || row >= self.grid.height() as f64
        {
            return None;
        }
        Some(self.grid.index(row as usize, col as usize))
    }
}
