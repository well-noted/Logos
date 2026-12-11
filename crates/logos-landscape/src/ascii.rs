//! Grids as text: ESRI ASCII grids (what NetLogo's `gis` extension loads) and the ASCII form
//! GRASS's `r.out.ascii` writes. For the test grids and the recorded GRASS references; the
//! engine reads model files through `logos-geo`.

use crate::grid::Grid;

/// A grid read from text.
#[derive(Clone, Debug, PartialEq)]
pub struct AsciiGrid {
    pub cols: usize,
    pub rows: usize,
    pub cell_size: f64,
    /// The file's NODATA value (`NODATA_value` or `null:`), when it names one.
    pub nodata: Option<f64>,
    /// Row by row from the top-left cell.
    pub values: Vec<f64>,
}

/// Reads an ESRI ASCII grid (`ncols`, `nrows`, `cellsize`, `NODATA_value` header lines) or a
/// GRASS ASCII raster (`north:`, `south:`, `east:`, `west:`, `rows:`, `cols:`, `null:`).
pub fn read(text: &str) -> Result<AsciiGrid, String> {
    let mut cols = None;
    let mut rows = None;
    let mut cell_size = None;
    let mut nodata = None;
    let (mut east, mut west) = (None, None);
    let mut values = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let Some(first) = words.next() else {
            continue;
        };
        if first.starts_with(|c: char| c.is_ascii_alphabetic())
            && !matches!(first.to_ascii_lowercase().as_str(), "nan" | "inf")
        {
            let key = first.trim_end_matches(':').to_ascii_lowercase();
            let value = words
                .next()
                .ok_or_else(|| format!("the header line \"{line}\" has no value"))?;
            let number = || number(value).ok_or_else(|| format!("\"{value}\" is not a number"));
            match key.as_str() {
                "ncols" | "cols" => cols = Some(number()? as usize),
                "nrows" | "rows" => rows = Some(number()? as usize),
                "cellsize" => cell_size = Some(number()?),
                "nodata_value" | "null" => nodata = Some(number()?),
                "east" => east = Some(number()?),
                "west" => west = Some(number()?),
                _ => {}
            }
        } else {
            for word in std::iter::once(first).chain(words) {
                values.push(number(word).ok_or_else(|| format!("\"{word}\" is not a number"))?);
            }
        }
    }
    let cols = cols.ok_or("the grid has no column count")?;
    let rows = rows.ok_or("the grid has no row count")?;
    let cell_size = match (cell_size, east, west) {
        (Some(size), _, _) => size,
        (None, Some(east), Some(west)) => (east - west) / cols as f64,
        _ => return Err("the grid has no cell size".into()),
    };
    if values.len() != cols * rows {
        return Err(format!(
            "the grid has {} values for {cols} columns and {rows} rows",
            values.len()
        ));
    }
    Ok(AsciiGrid {
        cols,
        rows,
        cell_size,
        nodata,
        values,
    })
}

fn number(word: &str) -> Option<f64> {
    match word.to_ascii_lowercase().as_str() {
        "nan" | "-nan" | "+nan" => Some(f64::NAN),
        _ => word.parse().ok(),
    }
}

/// Writes values as an ESRI ASCII grid with its lower-left corner at (0, 0). Every number is
/// written in the shortest form that reads back as the same `f64`; a missing value is written
/// as the grid's NODATA value.
pub fn write(grid: &Grid, values: &[f64]) -> String {
    write_rows(
        grid.width(),
        grid.height(),
        grid.cell_size(),
        grid.nodata,
        values,
    )
}

/// As [`write`], for any size.
pub fn write_rows(cols: usize, rows: usize, cell_size: f64, nodata: f64, values: &[f64]) -> String {
    let mut text = format!(
        "ncols {cols}\nnrows {rows}\nxllcorner 0\nyllcorner 0\ncellsize {cell_size}\nNODATA_value {nodata}\n"
    );
    for row in values.chunks(cols) {
        let line: Vec<String> = row
            .iter()
            .map(|&v| {
                if v.is_nan() {
                    nodata.to_string()
                } else {
                    v.to_string()
                }
            })
            .collect();
        text.push_str(&line.join(" "));
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_headers_read_and_a_written_grid_reads_back() {
        let esri = "ncols 3\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 10\nNODATA_value -9999\n1 2.5 -9999\n4 5 6e-3\n";
        let grid = read(esri).unwrap();
        assert_eq!((grid.cols, grid.rows, grid.cell_size), (3, 2, 10.0));
        assert_eq!(grid.nodata, Some(-9999.0));
        assert_eq!(grid.values, [1.0, 2.5, -9999.0, 4.0, 5.0, 0.006]);
        let grass = "north: 20\nsouth: 0\neast: 30\nwest: 0\nrows: 2\ncols: 3\nnull: -9999\n1 2.5 -9999 \n4 5 0.006 \n";
        assert_eq!(read(grass).unwrap(), grid);
        let world = Grid::new(3, 2, 10.0).unwrap();
        let values = [0.1 + 0.2, f64::NAN, 1e-300, -0.0, 123456789.125, 3.0];
        let back = read(&write(&world, &values)).unwrap();
        assert_eq!(back.values[0].to_bits(), values[0].to_bits());
        assert_eq!(back.values[1], -9999.0);
        assert_eq!(&back.values[2..], &values[2..]);
        assert!(read("ncols 2\nnrows 2\ncellsize 1\n1 2 3\n").is_err());
        assert!(read("ncols 1\nnrows 1\ncellsize 1\nx\n").is_err());
        assert!(read("ncols 1\nnrows 1\ncellsize 1\nnan\n").unwrap().values[0].is_nan());
    }
}
