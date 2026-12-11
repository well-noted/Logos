//! Erosion and deposition: how much sediment the water can carry at each cell, the change in
//! elevation where that capacity grows or shrinks along the flow, soil creep, and a whole year
//! of landscape change in one step.
//!
//! The yearly step follows `r.landscape.evol` (Ullah, Barton and Mitasova), the GRASS add-on
//! that succeeded the MedLand project's LandDyn script, in the form GRASS 8.5 runs it. It is
//! written from the add-on's manual, which gives its transport equations as map algebra, from
//! Mitasova et al. (1996, 2013), and from the maps the add-on writes when asked to keep them.
//! No code of the add-on or of GRASS was read. One year:
//!
//! 1. **Flow accumulation** `A`, in cells, each cell counting for its flow share (the part of
//!    its rain that runs off): multiple flow directions with hollows crossed by a least-cost
//!    search ([`Method::LeastCost`]), which is what `r.watershed` gives the add-on.
//! 2. **Transport capacity** `T` at each cell, in kg per meter per second, by one of three laws
//!    ([`Law`]), from `A`, the slope `g` (rise over run, from Horn's derivatives) and the
//!    cell's factors K (soil), C (cover) and P (practice).
//! 3. **Net change**: the sediment flux is `T` along the downslope direction,
//!    `(Tx, Ty) = T × (-zx, -zy) / g`; where it grows downstream the cell erodes, where it
//!    shrinks sediment is laid down: `-(∂Tx/∂x + ∂Ty/∂y)`, in kg per square meter per second,
//!    with the same 3 × 3 derivatives as the slope.
//! 4. **Meters**: divided by the soil's density; for the two storm laws also multiplied by the
//!    seconds of peak flow in a year (storms × storm length × the share of a storm at peak).
//! 5. **The soil cap**: a cell can't erode below the bedrock: it loses at most the soil it has
//!    (elevation minus bedrock). A cell with no soil at all stays exactly as it is: the add-on
//!    as it runs drops what would be laid down on bare rock, though its manual says it is kept.
//!    [`Options::deposit_on_bare_rock`] keeps it.
//! 6. **Fixed edges**: a cell whose change can't be computed (its 3 × 3 window, or a
//!    neighbor's, reaches past the edge of the world or a cell without data) keeps its
//!    elevation. In a world with edges those are the two outermost rings of cells, as in the
//!    add-on. (With the grid's edge estimates on, the outermost ring has a slope and so a
//!    transport capacity, and only that ring stays fixed.) A cell where Manning's coefficient
//!    or the density has no value has no answer either, and stays fixed with its neighbors.
//!
//! The add-on does not balance sediment. The step reports a balance ([`Moved`]) whose terms are
//! counted separately: the changes made to the cells, the sediment carried through the edges of
//! the region that changed (the fixed rings and cells without data are outside it), and what the
//! soil cap held back. They agree to rounding because the net change is a difference of fluxes
//! across the cells' edges, so what one cell loses through an edge its neighbor gains.
//!
//! Powers with a real exponent are `exp(y ln x)` (0 for a base of 0), so every implementation
//! gets the same bits.

use crate::grid::{Error, Grid};
use crate::hydro::{self, Method};
use crate::strict;
use crate::terrain::Window;
use crate::water::Field;

/// The weight of a cubic meter of water in newtons, as the add-on's manual has it (it calls it
/// the hydrostatic pressure of water).
pub const WATER_WEIGHT: f64 = 9810.0;

/// The add-on's constant for the depth at peak flow under a symmetrical unit hydrograph.
pub const PEAK_FLOW: f64 = 0.595;

/// The weight of a cubic meter of water in newtons as the LandDyn script has it (standard
/// gravity times 1000).
pub const STREAM_WEIGHT: f64 = 9806.65;

/// An exponent of a transport law: one number, or a number that changes in a straight line
/// between two thresholds of the quantity it is scaled by (flow accumulation in cells for `m`,
/// slope in degrees for `n`) and stays level outside them. The add-on's `"thresh1,m1,thresh2,m2"`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Exponent {
    Fixed(f64),
    Scaled {
        from: f64,
        at_from: f64,
        to: f64,
        at_to: f64,
    },
}

impl Exponent {
    /// The add-on's default for `m`: 2 up to 10 cells of flow accumulation, falling to 1 at 100.
    pub const M: Exponent = Exponent::Scaled {
        from: 10.0,
        at_from: 2.0,
        to: 100.0,
        at_to: 1.0,
    };

    /// The add-on's default for `n`: 2 up to a slope of 10 degrees, falling to 0.5 at 45.
    pub const N: Exponent = Exponent::Scaled {
        from: 10.0,
        at_from: 2.0,
        to: 45.0,
        at_to: 0.5,
    };

    fn check(&self, what: &str) -> Result<(), Error> {
        let fine = match *self {
            Exponent::Fixed(value) => value.is_finite(),
            Exponent::Scaled {
                from,
                at_from,
                to,
                at_to,
            } => [from, at_from, to, at_to].iter().all(|v| v.is_finite()) && from < to,
        };
        if fine {
            Ok(())
        } else {
            Err(Error::Argument(format!(
                "the exponent {what} must be a number, or two thresholds in rising order with \
                 a number for each"
            )))
        }
    }

    /// The exponent where the scaling quantity is `x`.
    pub fn at(&self, x: f64) -> f64 {
        match *self {
            Exponent::Fixed(value) => value,
            Exponent::Scaled {
                from,
                at_from,
                to,
                at_to,
            } => {
                if x <= from {
                    at_from
                } else if x >= to {
                    at_to
                } else {
                    at_from + (at_to - at_from) * (x - from) / (to - from)
                }
            }
        }
    }
}

/// `x^y` for `x >= 0`: `exp(y ln x)`, and 0 for `x = 0`.
fn raise(x: f64, y: f64) -> f64 {
    if x > 0.0 {
        strict::exp(y * strict::log(x))
    } else {
        0.0
    }
}

/// A transport law: how much sediment the flow at a cell can carry, from the flow accumulation
/// `A` (cells) and the slope `g` (rise over run). `Kt` below is `K × C × P`.
#[derive(Clone, Copy, Debug)]
pub enum Law<'a> {
    /// Stream power: `Kt × (1 / N) × 9810 × h^m × g^n`, with the depth of flow at the storm's
    /// peak `h = (rain / 1000) × A / (0.595 × storm seconds)`. `m` scales with `A`, `n` with
    /// the slope in degrees. The add-on's default.
    StreamPower {
        /// The rain of an erosive storm, mm.
        rain: f64,
        /// The length of a storm, seconds.
        storm_seconds: f64,
        /// Manning's coefficient `N`.
        manning: Field<'a>,
        m: Exponent,
        n: Exponent,
    },
    /// Shear stress: `Kt × (9810 × h × g)^n`, with `h` as for stream power. As the add-on's
    /// manual writes it, `n` scales with the flow accumulation `A`, not with the slope.
    ShearStress {
        rain: f64,
        storm_seconds: f64,
        n: Exponent,
    },
    /// USPED (Mitasova et al. 1996): `R × Kt × (A × cell size)^m × (sin β)^n`, with `β` the
    /// slope angle. `m` scales with `A`, `n` with the slope in degrees.
    ///
    /// The result is used as kilograms per meter per year, as the add-on uses it: nothing
    /// converts R and K from their published units (tonnes and hectares), in which the same
    /// numbers would mean a tenth as much. The add-on's manual says USPED "will vastly over
    /// predict" in channels; on the MedLand-GRASS example's terrain it moved a hundred times what stream power
    /// did.
    Usped {
        /// The rainfall factor R.
        r: Field<'a>,
        m: Exponent,
        n: Exponent,
    },
}

impl Law<'_> {
    fn check(&self, grid: &Grid) -> Result<(), Error> {
        let storm = |rain: f64, seconds: f64| {
            if rain.is_finite() && rain >= 0.0 && seconds.is_finite() && seconds > 0.0 {
                Ok(())
            } else {
                Err(Error::Argument(format!(
                    "a storm needs rain of 0 mm or more and a length of more than 0 seconds, \
                     not {rain} mm in {seconds} s"
                )))
            }
        };
        match self {
            Law::StreamPower {
                rain,
                storm_seconds,
                manning,
                m,
                n,
            } => {
                storm(*rain, *storm_seconds)?;
                manning.check_positive(grid, "Manning's coefficient")?;
                m.check("m")?;
                n.check("n")
            }
            Law::ShearStress {
                rain,
                storm_seconds,
                n,
            } => {
                storm(*rain, *storm_seconds)?;
                n.check("n")
            }
            Law::Usped { r, m, n } => {
                r.check(grid, "the rainfall factor R")?;
                m.check("m")?;
                n.check("n")
            }
        }
    }

    /// The capacity at `cell`, where the accumulation is `a` and the slope `g`, before `Kt`.
    fn capacity(&self, grid: &Grid, cell: usize, a: f64, g: f64) -> f64 {
        let degrees = strict::to_degrees(strict::atan(g));
        match self {
            Law::StreamPower {
                rain,
                storm_seconds,
                manning,
                m,
                n,
            } => {
                let depth = (rain / 1000.0) * a / (PEAK_FLOW * storm_seconds);
                1.0 / manning.at(grid, cell)
                    * WATER_WEIGHT
                    * raise(depth, m.at(a))
                    * raise(g, n.at(degrees))
            }
            Law::ShearStress {
                rain,
                storm_seconds,
                n,
            } => {
                let depth = (rain / 1000.0) * a / (PEAK_FLOW * storm_seconds);
                raise(WATER_WEIGHT * depth * g, n.at(a))
            }
            Law::Usped { r, m, n } => {
                let sine = g / (1.0 + g * g).sqrt();
                r.at(grid, cell) * raise(a * grid.cell_size(), m.at(a)) * raise(sine, n.at(degrees))
            }
        }
    }
}

/// The transport capacity at each cell, in kg per meter per second (per year for USPED):
/// `K × C × P` times the law's capacity. NODATA where the cell has no slope (its 3 × 3 window
/// is not whole), where the accumulation or Manning's coefficient is missing, and where the
/// capacity is too large for a number.
#[allow(clippy::too_many_arguments)]
pub fn transport_capacity<'a>(
    grid: &Grid,
    elevation: &[f64],
    accumulation: &[f64],
    k: impl Into<Field<'a>>,
    c: impl Into<Field<'a>>,
    p: impl Into<Field<'a>>,
    law: &Law,
    out: &mut [f64],
) -> Result<(), Error> {
    let (k, c, p) = (k.into(), c.into(), p.into());
    grid.check("the elevation", elevation)?;
    grid.check("the flow accumulation", accumulation)?;
    grid.check("the output", out)?;
    k.check(grid, "the soil factor K")?;
    c.check(grid, "the cover factor C")?;
    p.check(grid, "the practice factor P")?;
    law.check(grid)?;
    let (x, y) = flux(grid, elevation, accumulation, k, c, p, law);
    for (slot, (tx, ty)) in out.iter_mut().zip(x.iter().zip(&y)) {
        *slot = if grid.is_missing(*tx) {
            grid.nodata
        } else {
            (tx * tx + ty * ty).sqrt()
        };
    }
    Ok(())
}

/// The sediment flux at capacity, as its east and north components; NODATA where there is none.
fn flux(
    grid: &Grid,
    elevation: &[f64],
    accumulation: &[f64],
    k: Field,
    c: Field,
    p: Field,
    law: &Law,
) -> (Vec<f64>, Vec<f64>) {
    let mut east = vec![grid.nodata; grid.len()];
    let mut north = vec![grid.nodata; grid.len()];
    for row in 0..grid.height() {
        for col in 0..grid.width() {
            let cell = grid.index(row, col);
            let a = accumulation[cell];
            let Some(window) = Window::at(grid, elevation, row, col) else {
                continue;
            };
            let no_roughness = match law {
                Law::StreamPower { manning, .. } => manning.is_missing_at(grid, cell),
                _ => false,
            };
            if grid.is_missing(a) || no_roughness {
                continue;
            }
            let (zx, zy) = window.gradient(grid.cell_size());
            let g = (zx * zx + zy * zy).sqrt();
            if g == 0.0 {
                east[cell] = 0.0;
                north[cell] = 0.0;
                continue;
            }
            let capacity = k.at(grid, cell)
                * c.at(grid, cell)
                * p.at(grid, cell)
                * law.capacity(grid, cell, a, g);
            if capacity.is_finite() {
                // Along the downslope direction, (-zx, -zy) / g.
                east[cell] = capacity * (0.0 - zx) / g;
                north[cell] = capacity * (0.0 - zy) / g;
            }
        }
    }
    (east, north)
}

/// The net change the flux gives, in the flux's units per meter: `-(∂Tx/∂x + ∂Ty/∂y)`,
/// negative where the cell erodes. NODATA where the 3 × 3 window of fluxes is not whole.
///
/// Beside it, for each cell with a change, the flux out through each of its edges, in the order
/// north, east, south, west, from Horn's differences written edge by edge
/// ([`Window::edges`]): in exact arithmetic the change is minus their sum. They are computed
/// separately from the change, so the sediment account ([`Moved`]) checks the change rather
/// than restating it. 0 where the cell has no change.
fn convergence(grid: &Grid, east: &[f64], north: &[f64]) -> (Vec<f64>, Vec<[f64; 4]>) {
    let mut out = vec![grid.nodata; grid.len()];
    let mut edges = vec![[0.0; 4]; grid.len()];
    // The windows here are of the flux, where "missing" means no flux was computed, whatever
    // the grid's edge estimates say about elevations.
    let mut strict_edges = grid.clone();
    strict_edges.edge_estimates = false;
    for row in 0..grid.height() {
        for col in 0..grid.width() {
            let (Some(wx), Some(wy)) = (
                Window::at(&strict_edges, east, row, col),
                Window::at(&strict_edges, north, row, col),
            ) else {
                continue;
            };
            let along_x = wx.gradient(grid.cell_size()).0;
            let along_y = wy.gradient(grid.cell_size()).1;
            let change = 0.0 - (along_x + along_y);
            if change.is_finite() {
                let cell = grid.index(row, col);
                out[cell] = change;
                let [n, e, s, w] = Window::edges(&wx, &wy, grid.cell_size());
                edges[cell] = [n, e, 0.0 - s, 0.0 - w];
            }
        }
    }
    (out, edges)
}

/// The change a year's transport asks of each cell, in meters, before the soil cap, with what
/// the sediment account needs: for each cell with a change, the factor that turns its flux into
/// meters and the flux out through each of its edges ([`convergence`]).
struct Wanted {
    change: Vec<f64>,
    factor: Vec<f64>,
    edges: Vec<[f64; 4]>,
}

/// What erosion needs to know about the soil and the climate besides the surface.
#[derive(Clone, Copy, Debug)]
pub struct Erosion<'a> {
    pub law: Law<'a>,
    /// The soil erodibility factor K.
    pub k: Field<'a>,
    /// The cover factor C.
    pub c: Field<'a>,
    /// The practice factor P.
    pub p: Field<'a>,
    /// The soil's density, kg per cubic meter, to turn mass into depth.
    pub density: Field<'a>,
    /// Erosive storms in a year. Not used by USPED, whose R factor is already per year.
    pub storms: f64,
    /// The share of a storm's length at peak flow. Not used by USPED.
    pub peak: f64,
}

impl Erosion<'_> {
    fn check(&self, grid: &Grid) -> Result<(), Error> {
        self.law.check(grid)?;
        self.k.check(grid, "the soil factor K")?;
        self.c.check(grid, "the cover factor C")?;
        self.p.check(grid, "the practice factor P")?;
        self.density.check_positive(grid, "the soil's density")?;
        if !(self.storms.is_finite()
            && self.storms >= 0.0
            && self.peak.is_finite()
            && self.peak >= 0.0)
        {
            return Err(Error::Argument(format!(
                "the number of storms and the share of a storm at peak flow must be 0 or more, \
                 not {} and {}",
                self.storms, self.peak
            )));
        }
        Ok(())
    }

    /// The seconds the flux acts for in a year: 1 for USPED (its flux is per year).
    fn seconds(&self) -> f64 {
        match self.law {
            Law::StreamPower { storm_seconds, .. } | Law::ShearStress { storm_seconds, .. } => {
                self.peak * storm_seconds * self.storms
            }
            Law::Usped { .. } => 1.0,
        }
    }

    /// `landscape:stream-power` and `landscape:usped`: the net change in elevation of a year,
    /// in meters, negative where the surface erodes and positive where sediment is laid down,
    /// from the surface and its flow accumulation (in cells): steps 2 to 4 of the module's
    /// description, with no cap by the soil. NODATA where it can't be computed: where the
    /// 3 × 3 window of a cell or of one of its neighbors is not whole, or the density has no
    /// value there. A density or a Manning's coefficient of 0 is refused.
    pub fn net_change(
        &self,
        grid: &Grid,
        elevation: &[f64],
        accumulation: &[f64],
        out: &mut [f64],
    ) -> Result<(), Error> {
        grid.check("the elevation", elevation)?;
        grid.check("the flow accumulation", accumulation)?;
        grid.check("the output", out)?;
        self.check(grid)?;
        out.copy_from_slice(&self.wanted(grid, elevation, accumulation).change);
        Ok(())
    }

    /// [`Erosion::net_change`] with the sediment account's inputs, after the checks.
    // A cell's index reads several grids at once.
    #[allow(clippy::needless_range_loop)]
    fn wanted(&self, grid: &Grid, elevation: &[f64], accumulation: &[f64]) -> Wanted {
        let (east, north) = flux(
            grid,
            elevation,
            accumulation,
            self.k,
            self.c,
            self.p,
            &self.law,
        );
        let (change, edges) = convergence(grid, &east, &north);
        let seconds = self.seconds();
        let mut wanted = Wanted {
            change: vec![grid.nodata; grid.len()],
            factor: vec![0.0; grid.len()],
            edges,
        };
        for cell in 0..grid.len() {
            let density = self.density.at(grid, cell);
            if !(grid.is_missing(change[cell])
                || self.density.is_missing_at(grid, cell)
                || density <= 0.0)
            {
                wanted.change[cell] = change[cell] * seconds / density;
                wanted.factor[cell] = seconds / density;
            }
        }
        wanted
    }
}

/// How [`erosion_step`] routes a year's flow and treats bare rock.
#[derive(Clone, Copy, Debug)]
pub struct Options<'a> {
    /// The flow method; the add-on's is [`Method::LeastCost`] with its `convergence` (5).
    pub method: Method,
    /// How much of each cell's rain runs off, in percent (the add-on's `flowcontrib`): the
    /// cell's weight in the flow accumulation is this over 100.
    pub flow_share: Field<'a>,
    /// Route on elevations rounded to whole millimeters, as `r.watershed` does. The slopes and
    /// everything else still use the elevations as they are.
    pub millimeters: bool,
    /// Keep sediment laid down on a cell with no soil. The add-on's manual says it is kept; the
    /// add-on as GRASS 8.5 runs it leaves such a cell exactly as it was (seen on a terrain with
    /// bare cells: all 53 that should have gained sediment kept their elevation). Off, the
    /// default, is the add-on as it runs.
    pub deposit_on_bare_rock: bool,
}

impl Default for Options<'_> {
    fn default() -> Self {
        Options {
            method: Method::LeastCost(5.0),
            flow_share: Field::Even(100.0),
            millimeters: false,
            deposit_on_bare_rock: false,
        }
    }
}

/// What a year of erosion moved, in cubic meters, with an account of where the difference
/// between erosion and deposition went.
///
/// The account is a check, not a definition: `eroded` and `deposited` add up the changes made
/// to the cells, while `exported` and `mismatch` add up fluxes across the edges between cells,
/// and `capped`, `dropped` and `limited` what each rule took away or added at the cell it
/// acted on. In exact arithmetic
///
/// ```text
/// eroded + capped + limited + mismatch = deposited + dropped + exported
/// ```
///
/// (equivalently `eroded = deposited + exported + clamped`, with the clamps' share
/// `dropped - capped - limited - mismatch`), because the change a cell gets is minus the sum of
/// the fluxes out through its four edges, and a flux out of one cell is a flux into its
/// neighbor. [`Moved::residual`] is what is left of the balance after rounding.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moved {
    /// Soil taken from cells that lost elevation.
    pub eroded: f64,
    /// Sediment laid down on cells that gained elevation.
    pub deposited: f64,
    /// Sediment carried out through the edge of the region where a change was computed (out
    /// of a cell with a change into a neighbor without one, such as the fixed outer rings, a
    /// cell without data or one whose density is missing), less what was carried in. 0 in a
    /// world that wraps both ways and has data everywhere. Can be negative.
    pub exported: f64,
    /// Erosion the soil cap held back: what the transport asked of a cell beyond the soil it
    /// has, and all of it on bare rock.
    pub capped: f64,
    /// Sediment the transport would have laid down on bare rock and that was not, as the add-on
    /// runs; 0 with [`Options::deposit_on_bare_rock`].
    pub dropped: f64,
    /// What [`landdyn_step`]'s limiter added, less what it took away (it shrinks the largest
    /// erosion, which adds, and the largest deposition, which takes away); 0 for
    /// [`erosion_step`] and without the limiter.
    pub limited: f64,
    /// Sediment made (or lost, below 0) at edges where the two cells' updates turn the flux
    /// between them into meters with different factors: a density that differs between them,
    /// or, in [`landdyn_step`], cells in different zones of flow accumulation, which use
    /// different laws. 0 in [`erosion_step`] with one density for the whole world.
    pub mismatch: f64,
}

impl Moved {
    /// `(eroded + capped + limited + mismatch) - (deposited + dropped + exported)`: 0 in exact
    /// arithmetic, and the balance's rounding in the step's.
    pub fn residual(&self) -> f64 {
        (self.eroded + self.capped + self.limited + self.mismatch)
            - (self.deposited + self.dropped + self.exported)
    }
}

/// `landscape:erosion-step`: one year of erosion and deposition, in place (the module's
/// description has the steps). `elevation` is changed; `bedrock` is the surface below which
/// nothing erodes (a cell with no bedrock value is not capped). `change`, when given, receives
/// the change applied to each cell (0 where the cell stayed fixed, NODATA where it has no
/// data). A cell without data is written back as NODATA.
pub fn erosion_step(
    grid: &Grid,
    elevation: &mut [f64],
    bedrock: &[f64],
    erosion: &Erosion,
    options: &Options,
    change: Option<&mut [f64]>,
) -> Result<Moved, Error> {
    grid.check("the elevation", elevation)?;
    grid.check("the bedrock", bedrock)?;
    if let Some(change) = change.as_deref() {
        grid.check("the change", change)?;
    }
    options.flow_share.check(grid, "the flow share")?;
    erosion.check(grid)?;
    // 1: the flow accumulation, each cell weighing its flow share.
    let accumulation = routed(grid, elevation, options)?;
    // 2 to 4: the change the transport law asks for.
    let wanted = erosion.wanted(grid, elevation, &accumulation);
    // 5 and 6: the soil cap, and the cells that stay fixed.
    Ok(apply(
        grid, elevation, bedrock, &wanted, None, options, change,
    ))
}

/// The year's flow accumulation: each cell weighing its flow share, by the options' method.
fn routed(grid: &Grid, elevation: &[f64], options: &Options) -> Result<Vec<f64>, Error> {
    let len = grid.len();
    let surface: Vec<f64> = if options.millimeters {
        elevation
            .iter()
            .map(|&z| {
                if grid.is_missing(z) {
                    z
                } else {
                    (z * 1000.0).round() / 1000.0
                }
            })
            .collect()
    } else {
        elevation.to_vec()
    };
    let weights: Vec<f64> = (0..len)
        .map(|cell| options.flow_share.at(grid, cell) / 100.0)
        .collect();
    let mut accumulation = vec![0.0; len];
    hydro::flow_accumulation_weighted(grid, &surface, options.method, &weights, &mut accumulation)?;
    Ok(accumulation)
}

/// Adds the wanted change to the elevation, with the soil cap and the bare-rock rule, leaving
/// the cells with no wanted change as they are. `limited` is the change after a limiter, when
/// there is one. Gives what moved, with its account ([`Moved`]).
// A cell's index reads several grids at once.
#[allow(clippy::needless_range_loop)]
fn apply(
    grid: &Grid,
    elevation: &mut [f64],
    bedrock: &[f64],
    wanted: &Wanted,
    limited: Option<&[f64]>,
    options: &Options,
    mut change: Option<&mut [f64]>,
) -> Moved {
    let area = grid.cell_size() * grid.cell_size();
    // The cells that get a change: the region whose edges the account is about.
    let inside =
        |cell: usize| !grid.is_missing(elevation[cell]) && !grid.is_missing(wanted.change[cell]);
    let mut moved = edge_account(grid, wanted, &inside, area);
    for cell in 0..grid.len() {
        let z = elevation[cell];
        let mut applied = 0.0;
        if grid.is_missing(z) {
            // A cell without data is written back as NODATA, so no NaN stays in the variable.
            elevation[cell] = grid.nodata;
        } else if !grid.is_missing(wanted.change[cell]) {
            let asked = limited.map_or(wanted.change[cell], |limited| limited[cell]);
            moved.limited += (asked - wanted.change[cell]) * area;
            applied = asked;
            if !grid.is_missing(bedrock[cell]) {
                let soil = z - bedrock[cell];
                if soil <= 0.0 {
                    // Bare rock: nothing to erode, and (as the scripts run) nothing gained.
                    if applied < 0.0 || !options.deposit_on_bare_rock {
                        applied = 0.0;
                    }
                } else if 0.0 - applied > soil {
                    applied = 0.0 - soil;
                }
            }
            if applied != asked {
                if asked < 0.0 {
                    moved.capped += (applied - asked) * area;
                } else {
                    moved.dropped += (asked - applied) * area;
                }
            }
            if applied < 0.0 {
                moved.eroded -= applied * area;
            } else {
                moved.deposited += applied * area;
            }
            elevation[cell] = z + applied;
        }
        if let Some(change) = change.as_deref_mut() {
            change[cell] = if grid.is_missing(z) {
                grid.nodata
            } else {
                applied
            };
        }
    }
    moved
}

/// The account's terms that come from fluxes across edges: `exported`, through the edges of
/// the region `inside` (the cells that get a change), and `mismatch`, at edges inside it where
/// the cells on the two sides turn the flux between them into meters differently. Each edge
/// inside the region is visited once, from the cell to its west or north.
fn edge_account(grid: &Grid, wanted: &Wanted, inside: &impl Fn(usize) -> bool, area: f64) -> Moved {
    let mut moved = Moved::default();
    for cell in (0..grid.len()).filter(|&cell| inside(cell)) {
        for (side, out) in wanted.edges[cell].into_iter().enumerate() {
            // The volume leaving `cell` through this edge, as its own update counts it.
            let volume = wanted.factor[cell] * out * area;
            match grid.neighbor(cell, 2 * side) {
                Some(next) if inside(next) => {
                    // East (1) and south (2) only, so each edge counts once. What the neighbor
                    // gains through it is minus what it counts as leaving.
                    if side == 1 || side == 2 {
                        let back = wanted.factor[next] * wanted.edges[next][(side + 2) % 4] * area;
                        moved.mismatch -= volume + back;
                    }
                }
                _ => moved.exported += volume,
            }
        }
    }
    moved
}

/// The settings of [`landdyn_step`], with the values of the MedLand reconstruction's main case
/// as defaults where it has them.
#[derive(Clone, Copy, Debug)]
pub struct LandDyn<'a> {
    /// The rainfall factor R (4.54).
    pub r: f64,
    /// The soil erodibility factor K (0.42).
    pub k: Field<'a>,
    /// The cover factor C.
    pub c: Field<'a>,
    /// The soil's density, kg per cubic meter (1250).
    pub density: Field<'a>,
    /// The soil creep constant kappa (1). See [`landdyn_step`] on its unit.
    pub kappa: f64,
    /// The channels' transport coefficient Kt (0.0001).
    pub kt: f64,
    /// The exponent of the shear stress in channels (1.5, for bedload).
    pub load_exponent: f64,
    /// The rain of a storm, mm (20.61).
    pub rain: f64,
    /// Storms in a year (25).
    pub storms: f64,
    /// The length of a storm, seconds (24 hours).
    pub storm_seconds: f64,
    /// The mean speed of flowing water, m/s (1.4): it sets the "hydrologic instant".
    pub speed: f64,
    /// The three values of the weighted flow accumulation where the process changes: creep
    /// below the first, sheetwash from it, rills from the second, channels from the third
    /// (0.09, 0.65 and 2.2).
    pub cutoffs: [f64; 3],
    /// The exponents `(m, n)` of sheetwash (1, 1).
    pub sheetwash: (f64, f64),
    /// The exponents `(m, n)` of rills and gullies (1.6, 1.3).
    pub rills: (f64, f64),
    /// Whether the soft-knee limiter is applied (it is).
    pub limiter: bool,
}

impl Default for LandDyn<'_> {
    fn default() -> Self {
        LandDyn {
            r: 4.54,
            k: Field::Even(0.42),
            c: Field::Even(0.005),
            density: Field::Even(1250.0),
            kappa: 1.0,
            kt: 0.0001,
            load_exponent: 1.5,
            rain: 20.61,
            storms: 25.0,
            storm_seconds: 86_400.0,
            speed: 1.4,
            cutoffs: [0.09, 0.65, 2.2],
            sheetwash: (1.0, 1.0),
            rills: (1.6, 1.3),
            limiter: true,
        }
    }
}

impl LandDyn<'_> {
    fn check(&self, grid: &Grid) -> Result<(), Error> {
        self.k.check(grid, "the soil factor K")?;
        self.c.check(grid, "the cover factor C")?;
        self.density.check_positive(grid, "the soil's density")?;
        let numbers = [
            self.r,
            self.kappa,
            self.kt,
            self.load_exponent,
            self.rain,
            self.storms,
            self.sheetwash.0,
            self.sheetwash.1,
            self.rills.0,
            self.rills.1,
        ];
        let [first, second, third] = self.cutoffs;
        let fine = numbers.iter().all(|v| v.is_finite() && *v >= 0.0)
            && self.storm_seconds.is_finite()
            && self.storm_seconds > 0.0
            && self.speed.is_finite()
            && self.speed > 0.0
            && first <= second
            && second <= third;
        if fine {
            Ok(())
        } else {
            Err(Error::Argument(
                "the LandDyn settings must be numbers of 0 or more, with a storm length and a \
                 water speed above 0 and the three cutoffs in rising order"
                    .into(),
            ))
        }
    }
}

/// The value in place `round(n × percent / 100)` of `sorted` (ascending, places counted from 1,
/// halves rounded up, at least the first): the percentile as GRASS's `r.univar -e` computes it.
fn percentile(sorted: &[f64], percent: f64) -> f64 {
    let place = (sorted.len() as f64 * percent / 100.0 + 0.5) as usize;
    sorted[place.clamp(1, sorted.len()) - 1]
}

/// The soft-knee limiter (Ullah 2012, Appendix A.3) on a year's changes, in place. The
/// erosion values (below 0) beyond their first quartile are rescaled in a straight line so that
/// the first quartile stays and the largest erosion becomes the 1st percentile; the deposition
/// values beyond their third quartile likewise, the largest becoming the 99th percentile.
/// Everything between the two quartiles is left as it is. NODATA cells are not counted.
pub fn soft_knee(grid: &Grid, change: &mut [f64]) {
    let mut erosion: Vec<f64> = change
        .iter()
        .copied()
        .filter(|&v| !grid.is_missing(v) && v < 0.0)
        .collect();
    let mut deposition: Vec<f64> = change
        .iter()
        .copied()
        .filter(|&v| !grid.is_missing(v) && v > 0.0)
        .collect();
    erosion.sort_by(f64::total_cmp);
    deposition.sort_by(f64::total_cmp);
    // (knee, where the extreme goes, the extreme) for each side.
    let lower = (!erosion.is_empty()).then(|| {
        (
            percentile(&erosion, 25.0),
            percentile(&erosion, 1.0),
            erosion[0],
        )
    });
    let upper = (!deposition.is_empty()).then(|| {
        (
            percentile(&deposition, 75.0),
            percentile(&deposition, 99.0),
            deposition[deposition.len() - 1],
        )
    });
    for value in change.iter_mut() {
        if grid.is_missing(*value) {
            continue;
        }
        if let Some((knee, target, extreme)) = lower
            && *value < knee
        {
            *value = knee + (*value - knee) * (target - knee) / (extreme - knee);
        } else if let Some((knee, target, extreme)) = upper
            && *value > knee
        {
            *value = knee + (*value - knee) * (target - knee) / (extreme - knee);
        }
    }
}

/// A year of erosion and deposition as the LandDyn script of the MedLand project computed it
/// (the GRASS 6 `r.landscape.evol` of Ullah and Barton, which the MedLand reconstruction's main
/// case runs): a second method beside [`erosion_step`], in place, with the same options.
///
/// It differs from the later add-on in using a different process in each zone of the
/// landscape, and in the limiter:
///
/// 1. **Flow accumulation** `A`, each cell counting for its flow share, as in [`erosion_step`].
/// 2. **Four fluxes**, each along the downslope direction, over the whole world, with `β` the
///    slope angle and `L` the cell size:
///    - soil creep: `kappa × sin β`;
///    - sheetwash: `R × K × C × (A × L)^m × (sin β)^n` with `(m, n)` = (1, 1) (USPED);
///    - rills and gullies: the same with (1.6, 1.3);
///    - channels: `Kt × (9806.65 × h × sin β)^1.5`, the shear stress of water of depth
///      `h = (rain / 1000) × A / (0.595 × t)`, where `t` is the storm's length in "hydrologic
///      instants", `storm seconds / (speed × L)`.
/// 3. **The change each flux gives**: minus its divergence, in meters by
///    - creep: as it is (so `kappa` acts as meters a year, though the script's option names it
///      meters per thousand years);
///    - sheetwash and rills: times `100 / density` (the script's 0.1 over the density in tonnes
///      per cubic meter, a thousand times what the units of R and K call for);
///    - channels: times `storms × 0.25 × t / density`.
/// 4. **Zones.** Each cell takes the change of one process, by its `A`: creep below the first
///    cutoff, sheetwash from it, rills from the second, channels from the third.
/// 5. **The soft-knee limiter** ([`soft_knee`]).
/// 6. **The soil cap and the fixed edges**, as in [`erosion_step`]: a cell loses at most its
///    soil, a cell with no soil stays as it is, and the two outer rings of a world with edges
///    don't change (only the outermost with the grid's edge estimates on).
///
/// The limiter decides this method's totals: it brings the largest quarter of the erosion
/// values down to about the first quartile, so a year's erosion follows what ordinary slopes
/// lose, whatever the channels and gullies were asked to lose.
pub fn landdyn_step(
    grid: &Grid,
    elevation: &mut [f64],
    bedrock: &[f64],
    settings: &LandDyn,
    options: &Options,
    change: Option<&mut [f64]>,
) -> Result<Moved, Error> {
    grid.check("the elevation", elevation)?;
    grid.check("the bedrock", bedrock)?;
    if let Some(change) = change.as_deref() {
        grid.check("the change", change)?;
    }
    options.flow_share.check(grid, "the flow share")?;
    settings.check(grid)?;
    let wanted = landdyn_change(
        grid,
        elevation,
        &routed(grid, elevation, options)?,
        settings,
    );
    let limited = settings.limiter.then(|| {
        let mut limited = wanted.change.clone();
        soft_knee(grid, &mut limited);
        limited
    });
    Ok(apply(
        grid,
        elevation,
        bedrock,
        &wanted,
        limited.as_deref(),
        options,
        change,
    ))
}

/// Steps 2 to 4 of [`landdyn_step`]: the change each cell's process asks for, before the
/// limiter; NODATA where it can't be computed.
// A cell's index reads several grids at once.
#[allow(clippy::needless_range_loop)]
fn landdyn_change(
    grid: &Grid,
    elevation: &[f64],
    accumulation: &[f64],
    settings: &LandDyn,
) -> Wanted {
    let len = grid.len();
    let size = grid.cell_size();
    let instants = settings.storm_seconds / (settings.speed * size);
    // The four fluxes, as east and north components.
    let mut fluxes = vec![(vec![grid.nodata; len], vec![grid.nodata; len]); 4];
    for row in 0..grid.height() {
        for col in 0..grid.width() {
            let cell = grid.index(row, col);
            let a = accumulation[cell];
            let Some(window) = Window::at(grid, elevation, row, col) else {
                continue;
            };
            if grid.is_missing(a) {
                continue;
            }
            let (zx, zy) = window.gradient(size);
            let g = (zx * zx + zy * zy).sqrt();
            let sine = g / (1.0 + g * g).sqrt();
            let erodible = settings.r * settings.k.at(grid, cell) * settings.c.at(grid, cell);
            let depth = (settings.rain / 1000.0) * a / (PEAK_FLOW * instants);
            let capacities = [
                settings.kappa * sine,
                erodible
                    * raise(a * size, settings.sheetwash.0)
                    * raise(sine, settings.sheetwash.1),
                erodible * raise(a * size, settings.rills.0) * raise(sine, settings.rills.1),
                settings.kt * raise(STREAM_WEIGHT * depth * sine, settings.load_exponent),
            ];
            for (flux, capacity) in fluxes.iter_mut().zip(capacities) {
                if g == 0.0 {
                    flux.0[cell] = 0.0;
                    flux.1[cell] = 0.0;
                } else if capacity.is_finite() {
                    flux.0[cell] = capacity * (0.0 - zx) / g;
                    flux.1[cell] = capacity * (0.0 - zy) / g;
                }
            }
        }
    }
    let changes: Vec<(Vec<f64>, Vec<[f64; 4]>)> = fluxes
        .iter()
        .map(|(east, north)| convergence(grid, east, north))
        .collect();
    let [first, second, third] = settings.cutoffs;
    let mut wanted = Wanted {
        change: vec![grid.nodata; len],
        factor: vec![0.0; len],
        edges: vec![[0.0; 4]; len],
    };
    for cell in 0..len {
        let a = accumulation[cell];
        if grid.is_missing(a) || settings.density.is_missing_at(grid, cell) {
            continue;
        }
        let density = settings.density.at(grid, cell);
        let (process, factor) = if a < first {
            (0, 1.0)
        } else if a < second {
            (1, 100.0 / density)
        } else if a < third {
            (2, 100.0 / density)
        } else {
            (3, settings.storms * 0.25 * instants / density)
        };
        let change = changes[process].0[cell];
        if !grid.is_missing(change) {
            wanted.change[cell] = change * factor;
            wanted.factor[cell] = factor;
            wanted.edges[cell] = changes[process].1[cell];
        }
    }
    wanted
}

/// `landscape:hillslope-diffusion`: the change in elevation from soil creep over `dt` years,
/// in meters: linear diffusion, `dz/dt = κ ∇²z` (Culling 1960), with `kappa` in square meters
/// per year. Each cell exchanges soil with its four edge neighbors,
/// `κ dt / L² × ((z_n - z) + (z_e - z) + (z_s - z) + (z_w - z))`, and with nothing past an
/// edge of the world or a cell without data, so the changes add up to zero: creep moves soil
/// and makes none. The model adds the change to its elevation. One explicit step: it is stable
/// while `κ dt / L²` is at most a quarter, and refused beyond that.
pub fn hillslope_diffusion(
    grid: &Grid,
    elevation: &[f64],
    kappa: f64,
    dt: f64,
    out: &mut [f64],
) -> Result<(), Error> {
    grid.check("the elevation", elevation)?;
    grid.check("the output", out)?;
    if !(kappa.is_finite() && kappa >= 0.0 && dt.is_finite() && dt >= 0.0) {
        return Err(Error::Argument(format!(
            "the diffusivity and the time step must be 0 or more, not {kappa} and {dt}"
        )));
    }
    let rate = kappa * dt / (grid.cell_size() * grid.cell_size());
    if rate > 0.25 {
        return Err(Error::Argument(format!(
            "the diffusion step is too long to be stable: kappa x dt / cell size squared is \
             {rate}, and must be at most 0.25. Take shorter steps."
        )));
    }
    for (cell, slot) in out.iter_mut().enumerate() {
        let z = elevation[cell];
        if grid.is_missing(z) {
            *slot = grid.nodata;
            continue;
        }
        let mut sum = 0.0;
        for k in [0, 2, 4, 6] {
            if let Some(n) = grid.neighbor(cell, k)
                && !grid.is_missing(elevation[n])
            {
                sum += elevation[n] - z;
            }
        }
        *slot = rate * sum;
    }
    Ok(())
}
