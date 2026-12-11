//! A local wind field from a regional wind: what the wind from each heading is multiplied by
//! at each cell, from the lie of the land. The grids go to the wind erosion step as
//! [`crate::wind::Weather::heading_factor`].
//!
//! **The method** is the oldest one there is: air treated as an ideal fluid sliding over
//! gentle ground, in the plane of the wind. A rise in the ground speeds the wind over it and
//! slows it at its foot. For ground of height `z(x)` along the wind, with slopes small against
//! 1, the wind at the surface differs from the wind far away by the share
//!
//! ```text
//! Δu / U (x) = (1 / π) ∫ z'(ξ) / (x - ξ) dξ
//! ```
//!
//! (the principal value: thin-airfoil theory, which is also the outer layer of Jackson and
//! Hunt's 1975 theory of flow over a low hill). For a ridge of the shape
//! `z = H a² / (a² + x²)` this is `(H a / (a² + x²)) × ((a² - x²) / (a² + x²))`: the wind is
//! faster by `H / a` on the crest, unchanged at a distance `a` either side, and slower beyond,
//! which is equation 20 of Fryrear, Chen and Lester (2001), RWEQ's own speed-up over a hill.
//! `tests/wind_field.rs` holds the two together.
//!
//! Here the integral is a sum along each line of cells the wind blows along
//! ([`crate::wind`]'s lines): each step between two neighbors on the line adds its rise over
//! the distance from the cell to the step's middle. The ground past the ends of a line counts
//! as level.
//!
//! **What it is not.** It is not a flow model. Each line is taken as a ridge that runs forever
//! across the wind, so an isolated hill is given more speed-up than it has; the wind does not
//! go round anything, is not channeled, and does not separate, so a lee slope is sheltered
//! only as much as the slowing at a hill's foot, and the result is the same for a wind from
//! the opposite heading. Slopes steep against 1 are outside the theory: the share is kept
//! within -1 to 1, so a factor is within 0 to 2. It gives the exposed ridge and the sheltered
//! hollow, and their order.
//!
//! The sums are taken in a fixed order with no logarithm or trigonometry, so the same bits
//! come out everywhere.

use crate::grid::{Error, Grid};
use crate::wind::{check_heading, check_not_endless, for_each_line};

/// `landscape:wind-terrain-factor`: for the wind from `heading` (0 to 7, for 0, 45, ..., 315
/// degrees; the primitive takes the degrees), what the regional wind is multiplied by at each
/// cell of the surface `elevation` (meters): 1 on level ground, more on a crest, less in a
/// hollow and at the foot of a rise, within 0 to 2 (the module's description). A cell without
/// an elevation gets NODATA and ends the lines it is on, as the world's edge does.
pub fn terrain_factor(
    grid: &Grid,
    elevation: &[f64],
    heading: usize,
    out: &mut [f64],
) -> Result<(), Error> {
    check_heading(heading)?;
    grid.check("the elevation", elevation)?;
    grid.check("the wind factor", out)?;
    check_not_endless(grid, heading)?;
    let inside: Vec<bool> = elevation.iter().map(|&z| !grid.is_missing(z)).collect();
    for (cell, &within) in inside.iter().enumerate() {
        if !within {
            out[cell] = grid.nodata;
        }
    }
    let length = grid.step_length(heading);
    for_each_line(grid, heading, &inside, |line| {
        for (i, &cell) in line.iter().enumerate() {
            let mut sum = 0.0;
            for j in 0..line.len() - 1 {
                let rise = elevation[line[j + 1]] - elevation[line[j]];
                sum += rise / ((i as f64 - (j as f64 + 0.5)) * length);
            }
            let share = (sum / std::f64::consts::PI).clamp(-1.0, 1.0);
            out[cell] = 1.0 + share;
        }
    });
    Ok(())
}

/// The eight grids of [`terrain_factor`], one for each heading in order, for
/// [`crate::wind::Weather::heading_factor`].
pub fn terrain_factors(grid: &Grid, elevation: &[f64]) -> Result<[Vec<f64>; 8], Error> {
    let mut grids: [Vec<f64>; 8] = std::array::from_fn(|_| vec![0.0; grid.len()]);
    for (heading, out) in grids.iter_mut().enumerate() {
        terrain_factor(grid, elevation, heading, out)?;
    }
    Ok(grids)
}
