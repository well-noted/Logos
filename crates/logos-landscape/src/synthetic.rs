//! The synthetic test grids: small surfaces whose answers are known, each with the world it is
//! tested in. `examples/make_grids.rs` writes them to `corpus/landscape/grids/` for GRASS to run
//! on, and a test checks the files are these grids.
//!
//! The wind erosion module's worlds are apart, in [`wind_cases`]: they are not elevations and
//! GRASS has nothing to say about them.
//!
//! Every grid is 24 cells across and 18 down (not square, so a transposed index shows), with
//! 10 m cells. `x` and `y` below are a cell center's meters east of the west edge and north of
//! the south edge.

use crate::grid::Grid;
use crate::strict;

pub const WIDTH: usize = 24;
pub const HEIGHT: usize = 18;
pub const CELL: f64 = 10.0;

/// A test grid.
#[derive(Clone, Debug)]
pub struct Case {
    pub name: &'static str,
    pub grid: Grid,
    pub elevation: Vec<f64>,
}

/// The plane's rise per meter to the east and to the north.
pub const PLANE_EAST: f64 = 0.07;
pub const PLANE_NORTH: f64 = -0.11;
/// The cone's fall per meter away from its apex, which is at the middle of the grid.
pub const CONE_FALL: f64 = 0.5;

fn surface(f: impl Fn(f64, f64, usize, usize) -> f64) -> Vec<f64> {
    let mut values = Vec::with_capacity(WIDTH * HEIGHT);
    for row in 0..HEIGHT {
        for col in 0..WIDTH {
            let x = (col as f64 + 0.5) * CELL;
            let y = (HEIGHT as f64 - row as f64 - 0.5) * CELL;
            values.push(f(x, y, row, col));
        }
    }
    values
}

fn sin_deg(degrees: f64) -> f64 {
    strict::sin(strict::to_radians(degrees))
}

fn cos_deg(degrees: f64) -> f64 {
    strict::cos(strict::to_radians(degrees))
}

fn bell(x: f64, y: f64, cx: f64, cy: f64, sigma: f64) -> f64 {
    let (dx, dy) = (x - cx, y - cy);
    strict::exp(-(dx * dx + dy * dy) / (2.0 * sigma * sigma))
}

/// A surface that repeats across both edges, for the worlds that wrap.
fn waves() -> Vec<f64> {
    surface(|_, _, row, col| {
        let (c, r) = (col as f64, row as f64);
        50.0 + 10.0 * sin_deg(15.0 * c)
            + 6.0 * cos_deg(20.0 * r)
            + 3.0 * sin_deg(30.0 * c + 20.0 * r)
    })
}

/// The test grids, in a fixed order.
pub fn cases() -> Vec<Case> {
    let plain = || Grid::new(WIDTH, HEIGHT, CELL).expect("a valid grid");
    let mut cases = Vec::new();
    let mut add = |name, grid: Grid, elevation: Vec<f64>| {
        cases.push(Case {
            name,
            grid,
            elevation,
        })
    };

    // A tilted plane: slope, aspect and hillshade are the same everywhere and known exactly.
    add(
        "plane",
        plain(),
        surface(|x, y, _, _| 50.0 + PLANE_EAST * x + PLANE_NORTH * y),
    );

    // A cone with its apex between the four middle cells: the slope is the same everywhere
    // away from the apex, and the aspect points away from it.
    add(
        "cone",
        plain(),
        surface(|x, y, _, _| {
            let (dx, dy) = (x - 120.0, y - 90.0);
            200.0 - CONE_FALL * (dx * dx + dy * dy).sqrt()
        }),
    );

    // A V-shaped valley whose floor runs south down column 12.
    add(
        "valley",
        plain(),
        surface(|x, y, _, _| 100.0 + 0.2 * (x - 125.0).abs() + 0.05 * y),
    );

    // A Gaussian hill with its top at the center of the cell in row 9, column 11.
    add(
        "hill",
        plain(),
        surface(|x, y, _, _| 100.0 + 50.0 * bell(x, y, 115.0, 85.0, 50.0)),
    );

    // A tilted plane with a closed hollow in it: something to fill.
    add(
        "pit",
        plain(),
        surface(|x, y, _, _| 60.0 + 0.05 * x + 0.03 * y - 12.0 * bell(x, y, 95.0, 105.0, 30.0)),
    );

    // A flat floor inside a rim, with one gap in the rim (row 17, column 6) and a block of
    // higher ground on the floor: the flat drains only through the gap.
    add(
        "flat",
        plain(),
        surface(|_, _, row, col| {
            let rim = row == 0 || row == HEIGHT - 1 || col == 0 || col == WIDTH - 1;
            if rim && !(row == HEIGHT - 1 && col == 6) {
                10.0
            } else if !rim && col >= 18 && (5..=12).contains(&row) {
                8.0
            } else {
                5.0
            }
        }),
    );

    // An uneven slope with several hollows.
    add(
        "rough",
        plain(),
        surface(|x, y, row, col| {
            let (c, r) = (col as f64, row as f64);
            100.0
                + 0.02 * x
                + 0.015 * y
                + 5.0 * sin_deg(37.0 * c + 11.0 * r) * cos_deg(29.0 * r - 13.0 * c)
                + 2.0 * sin_deg(71.0 * c + 53.0 * r)
        }),
    );

    // An uneven slope with cells without data: a block inside, one single cell (as NaN, the
    // others as -9999) and the whole west column.
    add(
        "holes",
        plain(),
        surface(|x, y, row, col| {
            let (c, r) = (col as f64, row as f64);
            if col == 0 || ((6..8).contains(&row) && (9..12).contains(&col)) {
                -9999.0
            } else if row == 12 && col == 18 {
                f64::NAN
            } else {
                80.0 + 0.04 * x
                    + 0.06 * y
                    + 4.0 * sin_deg(40.0 * c + 17.0 * r)
                    + 3.0 * cos_deg(23.0 * c - 31.0 * r)
            }
        }),
    );

    // The repeating surface in a world with edges, in one that wraps east-west, and in one that
    // wraps both ways. The last has no edge, so its lowest cell is marked as the outlet.
    let surface = waves();
    add("waves", plain(), surface.clone());
    add(
        "waves-wrap-x",
        plain().wrapping(true, false),
        surface.clone(),
    );
    let mut torus = plain().wrapping(true, true);
    let lowest = (0..surface.len())
        .min_by(|&a, &b| surface[a].total_cmp(&surface[b]))
        .expect("a grid has cells");
    torus.outlets = vec![lowest];
    add("waves-torus", torus, surface);

    cases
}

/// A cost surface to travel over, with the cells the cost is counted from.
#[derive(Clone, Debug)]
pub struct CostCase {
    pub name: &'static str,
    pub grid: Grid,
    pub cost: Vec<f64>,
    pub sources: Vec<usize>,
}

/// The synthetic cost surfaces, in a fixed order.
pub fn cost_cases() -> Vec<CostCase> {
    let grid = Grid::new(WIDTH, HEIGHT, CELL).expect("a valid grid");
    let uneven = surface(|_, _, row, col| {
        let (c, r) = (col as f64, row as f64);
        // Between 0.5 and 3.5 per meter, with a small patch that costs nothing.
        if (8..10).contains(&row) && (16..18).contains(&col) {
            0.0
        } else {
            2.0 + 1.5 * sin_deg(40.0 * c + 25.0 * r) * cos_deg(35.0 * r)
        }
    });
    let mut walled = uneven.clone();
    for row in 0..HEIGHT {
        // A wall down column 12 with a gap at its foot, and a diagonal line of cells without a
        // cost that a path can only pass corner to corner.
        if row <= 13 {
            walled[grid.index(row, 12)] = -9999.0;
        }
        if row >= 14 {
            walled[grid.index(row, row - 9)] = -9999.0;
        }
    }
    vec![
        CostCase {
            name: "cost-even",
            grid: grid.clone(),
            cost: vec![1.0; WIDTH * HEIGHT],
            sources: vec![grid.index(4, 5)],
        },
        CostCase {
            name: "cost-uneven",
            grid: grid.clone(),
            cost: uneven,
            sources: vec![grid.index(4, 5), grid.index(13, 19)],
        },
        CostCase {
            name: "cost-walled",
            grid: grid.clone(),
            cost: walled,
            sources: vec![grid.index(4, 5)],
        },
    ]
}

/// The case with this name.
pub fn case(name: &str) -> Case {
    cases()
        .into_iter()
        .find(|case| case.name == name)
        .unwrap_or_else(|| panic!("there is no test grid named {name}"))
}

/// `values` with one more ring of cells around it where the world wraps, holding the cells
/// from the other side: a grid for a program that knows nothing of wrapping, whose results for
/// 3×3 operators on the inner cells are the wrapped world's. Gives the values, the columns and
/// the rows.
pub fn padded(grid: &Grid, values: &[f64]) -> (Vec<f64>, usize, usize) {
    let (w, h) = (grid.width(), grid.height());
    let px = usize::from(grid.wrap_x);
    let py = usize::from(grid.wrap_y);
    let (cols, rows) = (w + 2 * px, h + 2 * py);
    let mut out = Vec::with_capacity(cols * rows);
    for row in 0..rows {
        for col in 0..cols {
            let r = (row + h - py) % h;
            let c = (col + w - px) % w;
            out.push(values[r * w + c]);
        }
    }
    (out, cols, rows)
}

/// The cell size of the wind test worlds, meters: shorter than RWEQ's critical field length on
/// bare ground, so that a field takes several cells to fill the wind.
pub const WIND_CELL: f64 = 50.0;

/// A test world for the wind erosion module ([`crate::wind`]): ground with a known answer along
/// the wind.
#[derive(Clone, Debug)]
pub struct WindCase {
    pub name: &'static str,
    pub grid: Grid,
    /// Canopy cover, 0 to 1: 0 is plowed ground, [`GRASS_COVER`] is grass.
    pub cover: Vec<f64>,
    /// The height of a barrier in each cell, meters; 0 where there is none.
    pub barrier: Vec<f64>,
    /// The fetch of plowed ground outside the upwind edge, meters, if the world has one.
    pub fetch: Option<f64>,
}

/// The canopy cover of the grass in the wind test worlds.
pub const GRASS_COVER: f64 = 0.9;
/// The columns of the plowed strip in the `plowed-strip` world: from the first to before the
/// second.
pub const STRIP: (usize, usize) = (8, 16);
/// The column of the barrier in the `barrier` world, and its height in meters.
pub const BARRIER_COLUMN: usize = 6;
pub const BARRIER_HEIGHT: f64 = 10.0;
/// The fetch of the `edge-supply` world, meters.
pub const SUPPLY_FETCH: f64 = 500.0;

/// The wind test worlds, in a fixed order, each 24 cells across and 18 down with 50 m cells:
///
/// - `plowed-strip`: grass with a strip of plowed ground running north to south, eight cells
///   wide. A west or east wind fills over the strip and drops its load on the grass beyond.
/// - `barrier`: plowed ground with a line of trees 10 m tall running north to south.
/// - `edge-supply`: plowed ground, with 500 m more of the same outside the upwind edge.
pub fn wind_cases() -> Vec<WindCase> {
    let grid = Grid::new(WIDTH, HEIGHT, WIND_CELL).expect("a valid grid");
    let len = WIDTH * HEIGHT;
    let strip: Vec<f64> = (0..len)
        .map(|cell| {
            let col = cell % WIDTH;
            if (STRIP.0..STRIP.1).contains(&col) {
                0.0
            } else {
                GRASS_COVER
            }
        })
        .collect();
    let trees: Vec<f64> = (0..len)
        .map(|cell| {
            if cell % WIDTH == BARRIER_COLUMN {
                BARRIER_HEIGHT
            } else {
                0.0
            }
        })
        .collect();
    vec![
        WindCase {
            name: "plowed-strip",
            grid: grid.clone(),
            cover: strip,
            barrier: vec![0.0; len],
            fetch: None,
        },
        WindCase {
            name: "barrier",
            grid: grid.clone(),
            cover: vec![0.0; len],
            barrier: trees,
            fetch: None,
        },
        WindCase {
            name: "edge-supply",
            grid,
            cover: vec![0.0; len],
            barrier: vec![0.0; len],
            fetch: Some(SUPPLY_FETCH),
        },
    ]
}

/// One of the wind test worlds by name.
pub fn wind_case(name: &str) -> WindCase {
    wind_cases()
        .into_iter()
        .find(|case| case.name == name)
        .unwrap_or_else(|| panic!("no wind test world is called {name}"))
}
