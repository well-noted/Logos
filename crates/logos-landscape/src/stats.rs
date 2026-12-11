//! Spatial statistics on patch grids.
//!
//! The implementation follows Moran's I: `I = (n / W) * (sum wij zi zj) /
//! (sum zi²)`, where `z` is the value minus the mean and `W` is the sum of
//! the directed neighbor weights (Moran 1950; Cliff and Ord 1981, *Spatial Processes*).

use crate::{Error, Grid};

/// Which patch neighbors contribute to Moran's I.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Neighborhood {
    /// The four cells sharing an edge.
    Rook,
    /// All eight cells sharing an edge or a corner.
    Queen,
}

impl Neighborhood {
    fn includes(self, direction: usize) -> bool {
        match self {
            Neighborhood::Rook => direction.is_multiple_of(2),
            Neighborhood::Queen => direction < 8,
        }
    }
}

/// Moran's I for a patch value field.
///
/// Missing cells are omitted from the mean and from neighbor pairs. Wrapping
/// is taken from [`Grid::wrapping`]. Each available direction is one unit
/// weight, including distinct directions that meet the same cell in a narrow
/// wrapping grid. A present patch with no present neighbors still counts in `n`. Fewer than
/// two patches with data, a constant field and a grid with no neighboring pair are errors.
pub fn morans_i(grid: &Grid, values: &[f64], neighborhood: Neighborhood) -> Result<f64, Error> {
    grid.check("values", values)?;

    let present: Vec<bool> = values
        .iter()
        .map(|&value| !grid.is_missing(value))
        .collect();
    let n = present.iter().filter(|&&value| value).count();
    if n < 2 {
        return Err(Error::Argument(
            "Moran's I needs at least two patches with data".into(),
        ));
    }

    let mean = values
        .iter()
        .zip(&present)
        .filter_map(|(&value, &has_data)| has_data.then_some(value))
        .sum::<f64>()
        / n as f64;
    let deviations: Vec<f64> = values
        .iter()
        .zip(&present)
        .map(
            |(&value, &has_data)| {
                if has_data { value - mean } else { 0.0 }
            },
        )
        .collect();
    // Equal values have no variance. Compare the values themselves: the mean of equal values
    // such as 0.1 can differ from them in the last place, leaving a sum of squares near 1e-33
    // rather than exactly zero.
    let (low, high) = values
        .iter()
        .zip(&present)
        .filter_map(|(&value, &has_data)| has_data.then_some(value))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
            (low.min(value), high.max(value))
        });
    let denominator = deviations.iter().map(|&z| z * z).sum::<f64>();
    if low == high || denominator == 0.0 {
        return Err(Error::Argument(
            "Moran's I is undefined for a constant field".into(),
        ));
    }

    let mut weight_sum = 0usize;
    let mut numerator = 0.0;
    for cell in 0..grid.len() {
        if !present[cell] {
            continue;
        }
        for direction in 0..8 {
            if !neighborhood.includes(direction) {
                continue;
            }
            if let Some(neighbor) = grid.neighbor(cell, direction)
                && present[neighbor]
            {
                weight_sum += 1;
                numerator += deviations[cell] * deviations[neighbor];
            }
        }
    }
    if weight_sum == 0 {
        return Err(Error::Argument(
            "Moran's I needs at least one pair of neighboring patches with data".into(),
        ));
    }

    Ok(n as f64 / weight_sum as f64 * numerator / denominator)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkerboard_is_minus_one_with_rook_neighbors() {
        let grid = Grid::new(3, 3, 1.0).unwrap();
        let values = [0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0];
        // Hand calculation: z = -4/9 on the five 0 cells and 5/9 on the four 1 cells, so
        // sum z^2 = 20/9. All 24 directed rook links join a 0 cell to a 1 cell, each with
        // product -20/81, so the sum of wij zi zj is -480/81 and
        // I = (9/24) (-480/81) / (180/81) = -1.
        assert!((morans_i(&grid, &values, Neighborhood::Rook).unwrap() + 1.0).abs() < 1e-14);
    }

    #[test]
    fn constant_gradient_has_positive_rook_autocorrelation() {
        let grid = Grid::new(3, 3, 1.0).unwrap();
        let values = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
        // Hand calculation for 0..8 in a 3x3 grid: W = 24, sum zi*zj = 80,
        // sum zi² = 60, and I = (9/24) * (80/60) = 1/2.
        assert_eq!(morans_i(&grid, &values, Neighborhood::Rook).unwrap(), 0.5);
    }

    #[test]
    fn wrapping_changes_the_neighbor_pairs() {
        let grid = Grid::new(3, 3, 1.0).unwrap().wrapping(true, true);
        let values = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
        // Hand calculation: rows are 3-cycles with pair sums 26, -1 and 26 and columns have
        // -6, -9 and -6, so the undirected sum is 30 and the directed sum is 60; every cell
        // has four links, so W = 36. With sum z^2 = 60, I = (9/36) (60/60) = 1/4.
        assert_eq!(morans_i(&grid, &values, Neighborhood::Rook).unwrap(), 0.25);
    }

    #[test]
    fn queen_includes_diagonals() {
        let grid = Grid::new(3, 3, 1.0).unwrap();
        let values = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
        // Hand calculation: the two diagonal directions cancel (-6 + 6), so the directed
        // sum stays 80; W = 40 and I = (9/40) (80/60) = 0.3.
        let i = morans_i(&grid, &values, Neighborhood::Queen).unwrap();
        assert!((i - 0.3).abs() < 1e-15, "{i}");
    }

    #[test]
    fn queen_checkerboard_is_minus_nineteen_hundredths() {
        // z as in the rook checkerboard (sum z^2 = 180/81). The 40 queen links give a
        // weighted sum of -152/81, so I = (9/40) (-152/180) = -0.19.
        let grid = Grid::new(3, 3, 1.0).unwrap();
        let values = [0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0];
        let i = morans_i(&grid, &values, Neighborhood::Queen).unwrap();
        assert!((i + 0.19).abs() < 1e-14, "{i}");
    }

    #[test]
    fn a_missing_cell_leaves_the_mean_and_the_links() {
        // Gradient 0..8 with the center missing: the mean is still 4 and the center's z was 0,
        // so sum z^2 = 60 and the sum of wij zi zj = 80; the center's 8 directed rook links are
        // gone, so W = 16 and n = 8: I = (8/16) (80/60) = 2/3.
        let grid = Grid::new(3, 3, 1.0).unwrap();
        let values = [0.0, 1.0, 2.0, 3.0, f64::NAN, 5.0, 6.0, 7.0, 8.0];
        let i = morans_i(&grid, &values, Neighborhood::Rook).unwrap();
        assert!((i - 2.0 / 3.0).abs() < 1e-14, "{i}");
    }

    #[test]
    fn undefined_cases_are_errors() {
        let grid = Grid::new(3, 3, 1.0).unwrap();
        // A constant field, including one whose mean is not exactly the value.
        assert!(morans_i(&grid, &[0.1; 9], Neighborhood::Rook).is_err());
        assert!(morans_i(&grid, &[2.0; 9], Neighborhood::Rook).is_err());
        // Fewer than two patches with data.
        let mut one = [f64::NAN; 9];
        one[0] = 1.0;
        assert!(morans_i(&grid, &one, Neighborhood::Rook).is_err());
        // Two patches that are not neighbors.
        let mut apart = [f64::NAN; 9];
        apart[0] = 1.0;
        apart[8] = 2.0;
        assert!(morans_i(&grid, &apart, Neighborhood::Rook).is_err());
    }
}
