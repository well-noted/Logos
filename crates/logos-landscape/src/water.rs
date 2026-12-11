//! Water on the surface: an explicit cellular automaton that a model steps, with infiltration
//! and event runoff beside it.
//!
//! **The water step** is the local inertial form of the shallow water equations of Bates,
//! Horritt and Fewtrell (2010), on the four edges of each cell, with one change to how friction
//! is taken. The state is the water depth
//! `h` of each cell (the model's variable) and the flow `q` across each edge, in m² per second
//! (kept here between steps, in [`Water`]). One step of `dt` seconds:
//!
//! 1. **Rain** adds `rain × dt / 3 600 000` meters to every cell (`rain` in mm per hour).
//! 2. **Infiltration** takes `infiltration × dt / 3 600 000` meters from every cell, or what
//!    is there if that is less.
//! 3. **Flows.** For the edge between a cell `a` and its neighbor `b` to the east or the south,
//!    with bed elevations `z`, water surfaces `η = z + h`, and the depth water can flow through
//!    `hf = max(η_a, η_b) - max(z_a, z_b)`:
//!
//!    ```text
//!    c  = q - g hf dt (η_b - η_a) / L          the flow with gravity and no friction
//!    b  = g dt n² / hf^(7/3)                   the friction
//!    q' = 2c / (1 + sqrt(1 + 4 b |c|))
//!    ```
//!
//!    with `L` the cell size, `g` = 9.80665 m/s², `n` the mean of the two cells' Manning
//!    coefficients, and `hf^(7/3)` taken as `hf × hf × exp(ln(hf) / 3)`. `q'` is 0 where `hf`
//!    is not positive. Positive `q` runs east or south. No water crosses an edge of the world
//!    that doesn't wrap, or the edge of a cell without data.
//!
//!    `q'` is the solution of `q' (1 + b |q'|) = c`: the paper's update with the friction taken
//!    wholly at the new time. The paper takes `|q|` at the old time, `q' = c / (1 + b |q|)`.
//!    Both settle at the same steady flow, Manning's (`q = hf^(5/3) sqrt(S) / n`), but where
//!    friction rules (thin water on a steep slope, which is what rain on a hillside is) the
//!    paper's form swings from one side of that flow to the other every step and hardly comes
//!    to rest, while this form approaches it from one side. On the valley test grid the paper's
//!    form gave a fifth of the depth that Manning's equation and `r.sim.water` give.
//! 4. **No cell gives more than it has.** Where the flows out of a cell over the step would
//!    take more than the water in it, they are all scaled down by the same factor so that they
//!    take exactly what is there. (The paper's scheme can otherwise drive a depth below zero.)
//! 5. **Depths** change by `(dt / L) × ((q_west - q_east) + (q_north - q_south))`.
//! 6. **Outlets.** The water standing in an outlet cell ([`Grid::outlet_mask`]: under the open
//!    boundary every cell on an edge that doesn't wrap or beside a cell without data, and any
//!    marked cell) leaves the world, "as into a cell infinitely low": the cell ends the step
//!    dry, and its water is counted as having left.
//!
//! Every sum is taken in the order written, so the step gives the same bits everywhere. It
//! conserves water to rounding: rain in = change in storage + infiltrated + left. A depth that
//! rounding leaves a hair below 0 after step 5 is set to 0, and the water that makes is
//! counted ([`Balance::clamped`]) and bounded ([`CLAMP_BOUND`]): the clamp never stands in for
//! the scaling of step 4.
//!
//! The largest stable step is the Courant condition of the paper,
//! `0.7 × L / sqrt(g × the largest depth)` ([`stable_dt`]).
//!
//! `r.sim.water` in GRASS solves a related equation by random walkers (Mitasova et al. 2004).
//! This scheme has no randomness; the two are compared by pattern only (`tests/grass.rs`).

use crate::grid::{Error, Grid};
use crate::strict;

/// Standard gravity, m/s².
pub const GRAVITY: f64 = 9.806_65;

/// The Courant factor of [`stable_dt`], the upper end of the range Bates et al. (2010) give.
pub const COURANT: f64 = 0.7;

/// Millimeters per hour in meters per second: divide by this.
const MM_PER_HOUR: f64 = 3_600_000.0;

/// A parameter that is one number for the whole world or a value per cell (a patch variable).
#[derive(Clone, Copy, Debug)]
pub enum Field<'a> {
    Even(f64),
    Varied(&'a [f64]),
}

impl From<f64> for Field<'_> {
    fn from(value: f64) -> Self {
        Field::Even(value)
    }
}

impl<'a> From<&'a [f64]> for Field<'a> {
    fn from(values: &'a [f64]) -> Self {
        Field::Varied(values)
    }
}

impl<'a> From<&'a Vec<f64>> for Field<'a> {
    fn from(values: &'a Vec<f64>) -> Self {
        Field::Varied(values)
    }
}

impl Field<'_> {
    /// Checks the size and that no value is negative. A missing value in a varied field is
    /// allowed; [`Field::at`] reads it as 0.
    pub(crate) fn check(&self, grid: &Grid, what: &'static str) -> Result<(), Error> {
        match *self {
            Field::Even(value) => {
                if !(value.is_finite() && value >= 0.0) {
                    return Err(Error::Argument(format!(
                        "{what} must be 0 or more, not {value}"
                    )));
                }
            }
            Field::Varied(values) => {
                grid.check(what, values)?;
                if let Some(cell) =
                    (0..values.len()).find(|&i| !grid.is_missing(values[i]) && values[i] < 0.0)
                {
                    return Err(Error::Argument(format!(
                        "{what} must be 0 or more: patch number {cell} has {}",
                        values[cell]
                    )));
                }
            }
        }
        Ok(())
    }

    /// Checks, after [`Field::check`], that no value is 0: for a value that is divided by.
    pub(crate) fn check_positive(&self, grid: &Grid, what: &'static str) -> Result<(), Error> {
        self.check(grid, what)?;
        let zero = match *self {
            Field::Even(value) => (value == 0.0).then_some(None),
            Field::Varied(values) => (0..values.len()).find(|&i| values[i] == 0.0).map(Some),
        };
        match zero {
            None => Ok(()),
            Some(None) => Err(Error::Argument(format!("{what} must be more than 0"))),
            Some(Some(cell)) => Err(Error::Argument(format!(
                "{what} must be more than 0: patch number {cell} has 0"
            ))),
        }
    }

    /// Whether the value at `cell` is missing (never, for one number).
    pub(crate) fn is_missing_at(&self, grid: &Grid, cell: usize) -> bool {
        match *self {
            Field::Even(_) => false,
            Field::Varied(values) => grid.is_missing(values[cell]),
        }
    }

    /// The value at `cell`; a missing value reads as 0.
    pub(crate) fn at(&self, grid: &Grid, cell: usize) -> f64 {
        match *self {
            Field::Even(value) => value,
            Field::Varied(values) if grid.is_missing(values[cell]) => 0.0,
            Field::Varied(values) => values[cell],
        }
    }
}

/// What one water step moved, in cubic meters.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Balance {
    /// Rain that fell.
    pub rain: f64,
    /// Water that infiltrated.
    pub infiltrated: f64,
    /// Water that left the world at its outlets. This is what `landscape:last-water-lost` reports after a `landscape:water-step`.
    pub left: f64,
    /// Water the step made by setting a depth that came out below 0 to 0. In exact
    /// arithmetic step 4 leaves every depth at 0 or more, so this is rounding: rain = change in
    /// storage + infiltrated + left - clamped. 0 for the random walkers.
    pub clamped: f64,
    /// The largest share of a cell's turnover that the clamp added in this step: the depth it
    /// raised to 0 over the cell's depth before the flows plus `dt / L` times the sum of the
    /// sizes of the flows across its four edges. At most [`CLAMP_BOUND`].
    pub worst_clamp: f64,
}

/// The most the clamp to 0 of the water step adds to a cell, as a share of the cell's turnover
/// ([`Balance::worst_clamp`]): eight times the machine epsilon, about 1.8e-15. The outflows
/// that step 4 scales to take exactly what a cell holds come out within a few roundings of it
/// (a sum of at most four flows, a product and a quotient for the factor, a product for each
/// flow, and three sums and a product for the change), each a relative error of at most half
/// the epsilon of the values involved; this bounds their sum with room to spare. Checked on
/// random terrains in `tests/properties.rs`.
pub const CLAMP_BOUND: f64 = 8.0 * f64::EPSILON;

/// The flows of the water step, kept between steps: the momentum of the water.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Water {
    /// The world's width and height in the last step; 0 before the first.
    shape: (usize, usize),
    /// Which cells were inside the world (had an elevation) in the last step; empty before
    /// the first.
    inside: Vec<bool>,
    /// The flow across each cell's east edge, m²/s, positive eastward.
    east: Vec<f64>,
    /// The flow across each cell's south edge, m²/s, positive southward.
    south: Vec<f64>,
}

impl Water {
    /// Still water: no flow anywhere.
    pub fn new() -> Water {
        Water::default()
    }

    /// Forgets the flows (for `clear-all`, or when a model sets the depths afresh).
    pub fn reset(&mut self) {
        *self = Water::default();
    }

    /// `landscape:water-step`: advances `depth` (meters) by `dt` seconds on the bed `elevation`
    /// (see the module's description). `rain` and `infiltration` are in mm per hour, `manning`
    /// is Manning's roughness coefficient; each is a number or a value per cell, where a
    /// missing value counts as 0.
    ///
    /// A cell without an elevation is outside the world: its depth is written as NODATA. A
    /// missing depth on a cell with an elevation counts as dry. A negative depth, rain,
    /// infiltration or roughness is refused, and so is rain too heavy for a number to hold.
    /// The flows start from rest when this is the first step or the world's width or height
    /// has changed.
    #[allow(clippy::too_many_arguments)]
    pub fn step<'a>(
        &mut self,
        grid: &Grid,
        elevation: &[f64],
        depth: &mut [f64],
        rain: impl Into<Field<'a>>,
        infiltration: impl Into<Field<'a>>,
        manning: impl Into<Field<'a>>,
        dt: f64,
    ) -> Result<Balance, Error> {
        let (rain, infiltration, manning) = (rain.into(), infiltration.into(), manning.into());
        grid.check("the elevation", elevation)?;
        grid.check("the water depth", depth)?;
        rain.check(grid, "the rain")?;
        infiltration.check(grid, "the infiltration")?;
        manning.check(grid, "Manning's coefficient")?;
        if !(dt.is_finite() && dt >= 0.0) {
            return Err(Error::Argument(format!(
                "the time step must be 0 or more seconds, not {dt}"
            )));
        }
        let len = grid.len();
        let wet: Vec<bool> = elevation.iter().map(|&z| !grid.is_missing(z)).collect();
        if let Some(cell) = (0..len).find(|&i| wet[i] && depth[i] < 0.0 && depth[i] != grid.nodata)
        {
            return Err(Error::Argument(format!(
                "a water depth can't be negative: patch number {cell} has {}",
                depth[cell]
            )));
        }
        if self.shape != (grid.width(), grid.height()) {
            self.shape = (grid.width(), grid.height());
            self.east = vec![0.0; len];
            self.south = vec![0.0; len];
        }
        self.inside.clone_from(&wet);
        let cell_size = grid.cell_size();
        let area = cell_size * cell_size;
        let mut balance = Balance::default();

        // 1 and 2: rain and infiltration.
        let mut h = vec![0.0; len];
        for i in 0..len {
            if !wet[i] {
                continue;
            }
            let before = if grid.is_missing(depth[i]) {
                0.0
            } else {
                depth[i]
            };
            let fallen = rain.at(grid, i) * dt / MM_PER_HOUR;
            let standing = before + fallen;
            if !standing.is_finite() {
                return Err(Error::Argument(format!(
                    "the rain is too heavy for a number to hold: patch number {i} would stand \
                     {standing} m deep"
                )));
            }
            let wanted = infiltration.at(grid, i) * dt / MM_PER_HOUR;
            let taken = if wanted < standing { wanted } else { standing };
            h[i] = standing - taken;
            balance.rain += fallen * area;
            balance.infiltrated += taken * area;
        }

        // 3: the flow across each cell's east and south edge.
        for (k, flows) in [(2, &mut self.east), (4, &mut self.south)] {
            for a in 0..len {
                let old = flows[a];
                flows[a] = 0.0;
                let Some(b) = grid.neighbor(a, k) else {
                    continue;
                };
                if !wet[a] || !wet[b] || a == b {
                    continue;
                }
                let (za, zb) = (elevation[a], elevation[b]);
                let (surface_a, surface_b) = (za + h[a], zb + h[b]);
                let through = surface_a.max(surface_b) - za.max(zb);
                if through <= 0.0 {
                    continue;
                }
                let free = old - GRAVITY * through * dt * (surface_b - surface_a) / cell_size;
                if free == 0.0 {
                    continue;
                }
                let n = (manning.at(grid, a) + manning.at(grid, b)) / 2.0;
                let power = through * through * strict::exp(strict::log(through) / 3.0);
                let friction = GRAVITY * dt * (n * n) / power;
                let flow = 2.0 * free / (1.0 + (1.0 + 4.0 * friction * free.abs()).sqrt());
                if flow.is_finite() {
                    flows[a] = flow;
                }
            }
        }

        // 4: scale the flows out of a cell that would take more than it holds.
        let per_flow = dt / cell_size;
        let mut scale = vec![1.0; len];
        for i in 0..len {
            if !wet[i] {
                continue;
            }
            let (west, north) = self.inflows(grid, i);
            let mut out = 0.0;
            for leaving in [-west, self.east[i], -north, self.south[i]] {
                if leaving > 0.0 {
                    out += leaving;
                }
            }
            let taken = out * per_flow;
            if taken > h[i] {
                scale[i] = h[i] / taken;
            }
        }
        for (k, flows) in [(2, &mut self.east), (4, &mut self.south)] {
            for a in 0..len {
                // The cell the water comes from: `a` for a flow east or south, else the
                // neighbor.
                if flows[a] > 0.0 {
                    flows[a] *= scale[a];
                } else if flows[a] < 0.0
                    && let Some(b) = grid.neighbor(a, k)
                {
                    flows[a] *= scale[b];
                }
            }
        }

        // 5 and 6: the new depths, and the outlets.
        let outlets = grid.outlet_mask(elevation);
        for i in 0..len {
            if !wet[i] {
                depth[i] = grid.nodata;
                continue;
            }
            let (west, north) = self.inflows(grid, i);
            let change = ((west - self.east[i]) + (north - self.south[i])) * per_flow;
            let after = h[i] + change;
            let after = if after > 0.0 {
                after
            } else {
                if after < 0.0 {
                    balance.clamped -= after * area;
                    let turnover = h[i]
                        + (west.abs() + self.east[i].abs() + north.abs() + self.south[i].abs())
                            * per_flow;
                    let share = (0.0 - after) / turnover;
                    if share > balance.worst_clamp {
                        balance.worst_clamp = share;
                    }
                }
                0.0
            };
            if outlets[i] {
                balance.left += after * area;
                depth[i] = 0.0;
            } else {
                depth[i] = after;
            }
        }
        Ok(balance)
    }

    /// The flows into cell `i` across its west and its north edge (the neighbors' east and
    /// south flows); 0 where there is no neighbor.
    fn inflows(&self, grid: &Grid, i: usize) -> (f64, f64) {
        let from = |k: usize, flows: &[f64]| match grid.neighbor(i, k) {
            Some(n) if n != i => flows[n],
            _ => 0.0,
        };
        (from(6, &self.east), from(0, &self.south))
    }

    /// `landscape:discharge`: the discharge through each cell in the last step, in cubic
    /// meters per second: the cell size times the length of the flow vector, whose east
    /// component is the mean of the flows across the cell's west and east edges and whose south
    /// component the mean across its north and south edges. 0 everywhere before any step;
    /// NODATA where the last step's elevation had no data.
    pub fn discharge(&self, grid: &Grid, out: &mut [f64]) -> Result<(), Error> {
        grid.check("the output", out)?;
        if self.shape != (grid.width(), grid.height()) {
            out.fill(0.0);
            return Ok(());
        }
        for (i, slot) in out.iter_mut().enumerate() {
            if !self.inside[i] {
                *slot = grid.nodata;
                continue;
            }
            let (west, north) = self.inflows(grid, i);
            let east = (west + self.east[i]) / 2.0;
            let south = (north + self.south[i]) / 2.0;
            *slot = grid.cell_size() * (east * east + south * south).sqrt();
        }
        Ok(())
    }
}

/// `landscape:stable-dt`: the largest stable time step for these depths, in seconds:
/// `0.7 × cell size / sqrt(g × the largest depth)`, and at most `limit` (which is the answer
/// when the world is dry).
pub fn stable_dt(grid: &Grid, depth: &[f64], limit: f64) -> Result<f64, Error> {
    grid.check("the water depth", depth)?;
    if !(limit.is_finite() && limit > 0.0) {
        return Err(Error::Argument(format!(
            "the limit of the time step must be a positive number of seconds, not {limit}"
        )));
    }
    let mut deepest = 0.0;
    for &h in depth {
        if !grid.is_missing(h) && h > deepest {
            deepest = h;
        }
    }
    if deepest == 0.0 {
        return Ok(limit);
    }
    let stable = COURANT * grid.cell_size() / (GRAVITY * deepest).sqrt();
    Ok(if stable < limit { stable } else { limit })
}

/// `landscape:infiltrate`: moves water from the surface into the soil: from each cell's
/// `depth` (meters) the least of what is there, what the soil can still take (`capacity`,
/// meters of water, which goes down by what it takes) and `rate × dt` (`rate` in mm per hour,
/// `dt` in seconds). Gives the volume moved, in cubic meters. A cell where the depth or the
/// capacity is missing or not positive is left alone.
pub fn infiltrate<'a>(
    grid: &Grid,
    depth: &mut [f64],
    capacity: &mut [f64],
    rate: impl Into<Field<'a>>,
    dt: f64,
) -> Result<f64, Error> {
    let rate = rate.into();
    grid.check("the water depth", depth)?;
    grid.check("the soil's capacity", capacity)?;
    rate.check(grid, "the infiltration rate")?;
    if !(dt.is_finite() && dt >= 0.0) {
        return Err(Error::Argument(format!(
            "the time step must be 0 or more seconds, not {dt}"
        )));
    }
    let area = grid.cell_size() * grid.cell_size();
    let mut moved = 0.0;
    for i in 0..grid.len() {
        let (h, room) = (depth[i], capacity[i]);
        if grid.is_missing(h) || grid.is_missing(room) || h <= 0.0 || room <= 0.0 {
            continue;
        }
        let mut take = rate.at(grid, i) * dt / MM_PER_HOUR;
        if h < take {
            take = h;
        }
        if room < take {
            take = room;
        }
        depth[i] = h - take;
        capacity[i] = room - take;
        moved += take * area;
    }
    Ok(moved)
}

/// `landscape:runoff-curve-number`: the runoff depth of a storm, in millimeters, by the SCS
/// curve number method (USDA NRCS 1986, TR-55). With `P` the storm's rain in millimeters and
/// `CN` the curve number: `S = 25400 / CN - 254`, `Ia = 0.2 S`, and the runoff is
/// `(P - Ia)² / (P - Ia + S)` where `P` is more than `Ia`, else 0. For models that step in
/// years and don't route water. NODATA where the rain or the curve number is missing; a curve
/// number must be more than 0 and at most 100.
pub fn runoff_curve_number<'a>(
    grid: &Grid,
    rain: impl Into<Field<'a>>,
    curve_number: impl Into<Field<'a>>,
    out: &mut [f64],
) -> Result<(), Error> {
    let (rain, curve_number) = (rain.into(), curve_number.into());
    grid.check("the output", out)?;
    rain.check(grid, "the rain")?;
    curve_number.check(grid, "the curve number")?;
    let missing = |field: &Field, i: usize| match *field {
        Field::Even(_) => false,
        Field::Varied(values) => grid.is_missing(values[i]),
    };
    // Every curve number is checked before anything is written.
    for i in 0..grid.len() {
        let cn = curve_number.at(grid, i);
        if !missing(&curve_number, i) && !(cn > 0.0 && cn <= 100.0) {
            return Err(Error::Argument(format!(
                "a curve number must be more than 0 and at most 100: patch number {i} has {cn}"
            )));
        }
    }
    for (i, slot) in out.iter_mut().enumerate() {
        if missing(&rain, i) || missing(&curve_number, i) {
            *slot = grid.nodata;
            continue;
        }
        let (p, cn) = (rain.at(grid, i), curve_number.at(grid, i));
        let storage = 25400.0 / cn - 254.0;
        let before_runoff = 0.2 * storage;
        *slot = if p > before_runoff {
            let excess = p - before_runoff;
            excess * excess / (excess + storage)
        } else {
            0.0
        };
    }
    Ok(())
}
