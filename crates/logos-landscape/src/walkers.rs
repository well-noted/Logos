//! A second way to move water: random walkers, in the style of the path sampling method of
//! `r.sim.water` in GRASS (Mitas and Mitasova 1998; Mitasova et al. 2004), as a model's choice
//! beside the default water step of [`crate::water`].
//!
//! The water is carried by walkers, each a point with a volume. One step of `dt` seconds:
//!
//! 1. **The model's depths are taken over.** Where a cell's depth is not what its walkers hold
//!    (the model changed it, or this is the first step), the cell's walkers are scaled to it,
//!    or one walker is put at a random point of the cell. Water the model adds or takes this
//!    way is the model's own: it is not in the step's account of rain, infiltration and water
//!    that left. The same goes for a cell whose elevation has lost its data: its walkers are
//!    dropped.
//! 2. **Rain** falls as new walkers: in each cell, `per_cell` walkers at random points, sharing
//!    the cell's rain of the step (`rain × dt / 3 600 000` meters over the cell). With
//!    `release` below 1 a cell releases its walkers only with that probability, each then
//!    carrying `1 / release` times as much, which keeps the number of walkers down on large
//!    grids at the price of more noise.
//! 3. **Infiltration** takes `infiltration × dt / 3 600 000` meters from each cell, or what is
//!    there, from its walkers in proportion.
//! 4. **Each walker moves.** Its cell's depth `h` is what the cell's walkers hold. It drifts
//!    down the terrain's slope (Horn's derivatives of the bed, as `r.sim.water` takes its `dx`
//!    and `dy` from the elevation) at Manning's speed, `h^(2/3) sqrt(slope) / n`, and takes a
//!    random step beside it: on each axis a normal deviate times `sqrt(ε h^(2/3) dt)`, with `ε`
//!    the diffusion constant. This is the diffusion term of the published equation,
//!    `-(ε / 2) ∇² h^(5/3) + ∇ · (h v) = rain`, which lets water get over small pits. Where the
//!    water is deeper than `deep` (`hmax` in GRASS), `ε` is multiplied by `deep_factor`
//!    (`halpha`), so ponds spread and spill.
//! 5. **Leaving.** A walker that steps off an edge of the world that doesn't wrap, onto a cell
//!    without data, or into an outlet cell has left the world, under the open boundary. Under
//!    the closed boundary a step off the world or onto a cell without data is not taken.
//! 6. **Crowded cells are thinned.** Walkers gather where water does, and in a pond their
//!    number would grow with every step of rain. In a cell that holds more than `crowd` walkers
//!    at the end of a step, the two lightest are joined (of equally light walkers, the oldest
//!    first) until `crowd` are left: the pair becomes one walker with both volumes, at the
//!    point between them weighted by volume. No water is made or lost by it. The depth of a
//!    cell is as steady as its walkers are many: with `n` walkers in a cell it wavers by about
//!    `1 / sqrt(n)` from step to step and from seed to seed.
//! 7. **Depths** are what the walkers of each cell hold, over the cell's area.
//!
//! **Random numbers.** This is the one primitive that draws them. The model's generator is
//! passed in, so a run repeats exactly with its seed, and the draws are part of the
//! specification: two per new walker, in patch order one per cell with
//! rain when `release` is below 1, then two per new walker two per walker that
//! still holds water after steps 1 to 3, oldest first. Normal deviates are Box and Muller's, both of a pair used (east, then south):
//! `sqrt(-2 ln(1 - u1))` times the cosine and the sine of `2π u2`.
//!
//! **The slope at the world's edge.** A walker needs a slope in every cell, so a neighbor past
//! an edge or without data counts as the cell's own elevation (the grid's edge estimates, always
//! on here). That makes the slope of a cell on an edge read as less than it is, and in a world
//! one cell wide as half. Under the open boundary those cells are outlets and it doesn't
//! matter; a walled world a few cells wide moves its water more slowly than it should.
//!
//! **What is not `r.sim.water`.** The published method is written for the steady state and
//! counts walkers in `h^(5/3)`; this one steps in real time, with each walker carrying a volume
//! of water, so that it fits a model's time step and conserves water exactly as the default
//! step does. `r.sim.water`'s averaging of the flow direction in deep water (`hbeta`) is not
//! built. The results are compared with GRASS's by pattern (`tests/grass.rs`).

// A cell's index reads several per-cell arrays at once here.
#![allow(clippy::needless_range_loop)]

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::grid::{Boundary, Error, Grid};
use crate::strict;
use crate::terrain::Window;
use crate::water::{Balance, Field};

/// Millimeters per hour in meters per second: divide by this.
const MM_PER_HOUR: f64 = 3_600_000.0;

/// A source of random numbers: the model's generator.
pub trait Uniform {
    /// The next number, at least 0 and less than 1.
    fn uniform(&mut self) -> f64;
}

/// A small generator for tests and examples (SplitMix64; Steele, Lea and Flood 2014). The
/// engine passes NetLogo's own generator instead.
#[derive(Clone, Debug)]
pub struct SplitMix(pub u64);

impl Uniform for SplitMix {
    fn uniform(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The settings of the walker method, with `r.sim.water`'s defaults where it has the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// The diffusion constant `ε` (`diffusion_coeff`, 0.8).
    pub diffusion: f64,
    /// The depth beyond which diffusion grows, meters (`hmax`, 0.3).
    pub deep: f64,
    /// What `ε` is multiplied by in water deeper than `deep` (`halpha`, 4).
    pub deep_factor: f64,
    /// Walkers a cell releases for a step's rain (1).
    pub per_cell: u32,
    /// The probability that a cell releases its walkers in a step, more than 0 and at most 1
    /// (1). Each then carries `1 / release` times as much.
    pub release: f64,
    /// The most walkers a cell keeps (64); 0 for no limit. In a cell with more at the end of
    /// a step the two lightest are joined until this many are left.
    pub crowd: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            diffusion: 0.8,
            deep: 0.3,
            deep_factor: 4.0,
            per_cell: 1,
            release: 1.0,
            crowd: 64,
        }
    }
}

impl Settings {
    fn check(&self) -> Result<(), Error> {
        let fine = self.diffusion.is_finite()
            && self.diffusion >= 0.0
            && self.deep.is_finite()
            && self.deep >= 0.0
            && self.deep_factor.is_finite()
            && self.deep_factor >= 0.0
            && self.per_cell >= 1
            && self.release > 0.0
            && self.release <= 1.0;
        if fine {
            Ok(())
        } else {
            Err(Error::Argument(
                "the walkers' settings need a diffusion, a deep-water depth and factor of 0 or \
                 more, at least 1 walker per cell, and a release probability above 0 and at most 1"
                    .into(),
            ))
        }
    }
}

/// A walker's volume as an ordering key; volumes are never NaN.
#[derive(Clone, Copy, PartialEq)]
struct Weight(f64);

impl Eq for Weight {}

impl PartialOrd for Weight {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Weight {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// One walker: where it is, in meters east of the world's west edge and south of its north
/// edge, and the water it carries, in cubic meters.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Walker {
    x: f64,
    y: f64,
    volume: f64,
}

/// The walkers of a world, kept between steps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Walkers {
    shape: (usize, usize),
    walkers: Vec<Walker>,
    /// The discharge through each cell in the last step, cubic meters per second.
    discharge: Vec<f64>,
}

impl Walkers {
    /// No walkers yet.
    pub fn new() -> Walkers {
        Walkers::default()
    }

    /// How many walkers there are.
    pub fn count(&self) -> usize {
        self.walkers.len()
    }

    /// Forgets the walkers (for `clear-all`).
    pub fn reset(&mut self) {
        *self = Walkers::default();
    }

    /// The cell a point is in, or `None` when it is off the world.
    fn cell_of(grid: &Grid, x: f64, y: f64) -> Option<usize> {
        let size = grid.cell_size();
        if !(x >= 0.0 && y >= 0.0) {
            return None;
        }
        let (col, row) = ((x / size) as usize, (y / size) as usize);
        (col < grid.width() && row < grid.height()).then(|| grid.index(row, col))
    }

    /// The water each cell's walkers hold, cubic meters, added in the walkers' order.
    fn volumes(&self, grid: &Grid) -> Vec<f64> {
        let mut volumes = vec![0.0; grid.len()];
        for walker in &self.walkers {
            if let Some(cell) = Walkers::cell_of(grid, walker.x, walker.y) {
                volumes[cell] += walker.volume;
            }
        }
        volumes
    }

    /// A new walker at a random point of `cell`: two draws, east then south.
    fn release(&mut self, grid: &Grid, cell: usize, volume: f64, random: &mut dyn Uniform) {
        let size = grid.cell_size();
        let x = (grid.col(cell) as f64 + random.uniform()) * size;
        let y = (grid.row(cell) as f64 + random.uniform()) * size;
        self.walkers.push(Walker { x, y, volume });
    }

    /// `landscape:water-step` with the walker method: advances `depth` (meters) by `dt`
    /// seconds (see the module's description). The arguments are those of
    /// [`crate::water::Water::step`], with the model's random numbers and the method's
    /// settings; Manning's coefficient must be more than 0, and have a value wherever the
    /// elevation has.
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
        settings: &Settings,
        random: &mut dyn Uniform,
    ) -> Result<Balance, Error> {
        let (rain, infiltration, manning) = (rain.into(), infiltration.into(), manning.into());
        grid.check("the elevation", elevation)?;
        grid.check("the water depth", depth)?;
        rain.check(grid, "the rain")?;
        infiltration.check(grid, "the infiltration")?;
        manning.check_positive(grid, "Manning's coefficient")?;
        settings.check()?;
        if !(dt.is_finite() && dt >= 0.0) {
            return Err(Error::Argument(format!(
                "the time step must be 0 or more seconds, not {dt}"
            )));
        }
        let len = grid.len();
        let inside: Vec<bool> = elevation.iter().map(|&z| !grid.is_missing(z)).collect();
        if let Some(cell) = (0..len).find(|&i| inside[i] && manning.is_missing_at(grid, i)) {
            return Err(Error::Argument(format!(
                "Manning's coefficient has no value at patch number {cell}, which the walkers \
                 need for their speed"
            )));
        }
        if let Some(cell) =
            (0..len).find(|&i| inside[i] && depth[i] < 0.0 && depth[i] != grid.nodata)
        {
            return Err(Error::Argument(format!(
                "a water depth can't be negative: patch number {cell} has {}",
                depth[cell]
            )));
        }
        if self.shape != (grid.width(), grid.height()) {
            self.shape = (grid.width(), grid.height());
            self.walkers.clear();
        }
        let size = grid.cell_size();
        let area = size * size;
        let mut balance = Balance::default();

        // 1: the walkers follow the model's depths.
        let held = self.volumes(grid);
        let mut factor = vec![1.0; len];
        let mut adrift = false;
        for cell in 0..len {
            let wanted = if !inside[cell] || grid.is_missing(depth[cell]) {
                0.0
            } else {
                depth[cell]
            };
            // The depth as the last step wrote it, to the bit, when nothing has changed.
            let now = held[cell] / area;
            if now == wanted {
                continue;
            }
            if now > 0.0 {
                factor[cell] = wanted / now;
                adrift = true;
            } else {
                self.release(grid, cell, wanted * area, random);
            }
        }
        if adrift {
            for walker in &mut self.walkers {
                if let Some(cell) = Walkers::cell_of(grid, walker.x, walker.y) {
                    walker.volume *= factor[cell];
                }
            }
        }

        // 2: rain.
        for cell in 0..len {
            if !inside[cell] {
                continue;
            }
            let fallen = rain.at(grid, cell) * dt / MM_PER_HOUR * area;
            if fallen <= 0.0 {
                continue;
            }
            if !fallen.is_finite() {
                return Err(Error::Argument(format!(
                    "the rain is too heavy for a number to hold: patch number {cell}"
                )));
            }
            // With a release probability the cell's rain comes in fewer, heavier lots: the
            // same on average. The account of the rain is what the walkers were given.
            let mut lot = fallen;
            if settings.release < 1.0 {
                if random.uniform() >= settings.release {
                    continue;
                }
                lot = fallen / settings.release;
            }
            balance.rain += lot;
            let share = lot / f64::from(settings.per_cell);
            for _ in 0..settings.per_cell {
                self.release(grid, cell, share, random);
            }
        }

        // 3: infiltration, and each cell's depth.
        let mut held = self.volumes(grid);
        let mut factor = vec![1.0; len];
        for cell in 0..len {
            let wanted = infiltration.at(grid, cell) * dt / MM_PER_HOUR * area;
            if wanted <= 0.0 || held[cell] <= 0.0 {
                continue;
            }
            let taken = if wanted < held[cell] {
                wanted
            } else {
                held[cell]
            };
            factor[cell] = (held[cell] - taken) / held[cell];
            balance.infiltrated += taken;
            held[cell] -= taken;
        }
        for walker in &mut self.walkers {
            if let Some(cell) = Walkers::cell_of(grid, walker.x, walker.y) {
                walker.volume *= factor[cell];
            }
        }

        // Walkers the model or the infiltration emptied are gone before any is moved, so every
        // walker that is left draws its two numbers.
        self.walkers.retain(|walker| walker.volume > 0.0);

        // 4 and 5: each walker moves, or leaves.
        let outlets = grid.outlet_mask(elevation);
        let mut sloped = grid.clone();
        sloped.edge_estimates = true;
        let gradient: Vec<Option<(f64, f64)>> = (0..len)
            .map(|cell| {
                Window::at(&sloped, elevation, grid.row(cell), grid.col(cell))
                    .map(|window| window.gradient(size))
            })
            .collect();
        let open = grid.boundary == Boundary::Open;
        let (east_edge, south_edge) = (grid.width() as f64 * size, grid.height() as f64 * size);
        let mut moved_east = vec![0.0; len];
        let mut moved_south = vec![0.0; len];
        for walker in &mut self.walkers {
            if walker.volume <= 0.0 {
                walker.volume = 0.0;
                continue;
            }
            let Some(cell) = Walkers::cell_of(grid, walker.x, walker.y) else {
                balance.left += walker.volume;
                walker.volume = 0.0;
                continue;
            };
            // Two draws for every walker, whatever becomes of it.
            let (u1, u2) = (random.uniform(), random.uniform());
            let Some((zx, zy)) = gradient[cell] else {
                // Its cell has lost its data since the last step.
                balance.left += walker.volume;
                walker.volume = 0.0;
                continue;
            };
            let h = held[cell] / area;
            let (mut east, mut south) = (0.0, 0.0);
            if h > 0.0 {
                let two_thirds = strict::exp(strict::log(h) * (2.0 / 3.0));
                let slope = (zx * zx + zy * zy).sqrt();
                if slope > 0.0 {
                    let speed = two_thirds * slope.sqrt() / manning.at(grid, cell);
                    // Downhill is (-zx, -zy) in east and north; south is minus north.
                    east = speed * dt * (0.0 - zx) / slope;
                    south = speed * dt * zy / slope;
                }
                let constant = if h > settings.deep {
                    settings.diffusion * settings.deep_factor
                } else {
                    settings.diffusion
                };
                let spread = (constant * two_thirds * dt).sqrt();
                let radius = (-2.0 * strict::log(1.0 - u1)).sqrt();
                let angle = std::f64::consts::TAU * u2;
                east += spread * radius * strict::cos(angle);
                south += spread * radius * strict::sin(angle);
            }
            let (mut x, mut y) = (walker.x + east, walker.y + south);
            // Around a wrapping edge. A point a hair west of the west edge rounds to the east
            // edge itself, which is the west edge again.
            if grid.wrap_x {
                x = x.rem_euclid(east_edge);
                if x >= east_edge {
                    x = 0.0;
                }
            }
            if grid.wrap_y {
                y = y.rem_euclid(south_edge);
                if y >= south_edge {
                    y = 0.0;
                }
            }
            let landed = Walkers::cell_of(grid, x, y).filter(|&to| inside[to]);
            match landed {
                Some(to) => {
                    walker.x = x;
                    walker.y = y;
                    moved_east[cell] += walker.volume * east;
                    moved_south[cell] += walker.volume * south;
                    if outlets[to] {
                        balance.left += walker.volume;
                        walker.volume = 0.0;
                    }
                }
                None if open => {
                    moved_east[cell] += walker.volume * east;
                    moved_south[cell] += walker.volume * south;
                    balance.left += walker.volume;
                    walker.volume = 0.0;
                }
                // A wall: the step is not taken.
                None => {}
            }
        }
        self.walkers.retain(|walker| walker.volume > 0.0);

        // 6: crowded cells are thinned.
        if settings.crowd > 0 {
            let crowd = settings.crowd as usize;
            let mut count = vec![0usize; len];
            for walker in &self.walkers {
                if let Some(cell) = Walkers::cell_of(grid, walker.x, walker.y) {
                    count[cell] += 1;
                }
            }
            // The walkers of each crowded cell, lightest first (of equally light, oldest first).
            let mut crowded: Vec<BinaryHeap<Reverse<(Weight, usize)>>> = Vec::new();
            let mut heap_of = vec![usize::MAX; len];
            for (index, walker) in self.walkers.iter().enumerate() {
                let Some(cell) = Walkers::cell_of(grid, walker.x, walker.y) else {
                    continue;
                };
                if count[cell] <= crowd {
                    continue;
                }
                if heap_of[cell] == usize::MAX {
                    heap_of[cell] = crowded.len();
                    crowded.push(BinaryHeap::new());
                }
                crowded[heap_of[cell]].push(Reverse((Weight(walker.volume), index)));
            }
            for mut heap in crowded {
                while heap.len() > crowd {
                    let Reverse((_, a)) = heap.pop().expect("more than the limit");
                    let Reverse((_, b)) = heap.pop().expect("more than the limit");
                    // The older of the two stays, with both volumes, at the point between them
                    // weighted by volume.
                    let (keep, gone) = if a < b { (a, b) } else { (b, a) };
                    let other = self.walkers[gone];
                    let kept = &mut self.walkers[keep];
                    let both = kept.volume + other.volume;
                    kept.x = (kept.x * kept.volume + other.x * other.volume) / both;
                    kept.y = (kept.y * kept.volume + other.y * other.volume) / both;
                    kept.volume = both;
                    self.walkers[gone].volume = 0.0;
                    heap.push(Reverse((Weight(both), keep)));
                }
            }
            self.walkers.retain(|walker| walker.volume > 0.0);
        }

        // 7: the depths, and the discharge of the step.
        let held = self.volumes(grid);
        self.discharge = vec![0.0; len];
        for cell in 0..len {
            if !inside[cell] {
                depth[cell] = grid.nodata;
                self.discharge[cell] = grid.nodata;
                continue;
            }
            depth[cell] = held[cell] / area;
            if dt > 0.0 {
                let (east, south) = (moved_east[cell], moved_south[cell]);
                self.discharge[cell] = (east * east + south * south).sqrt() / (size * dt);
            }
        }
        Ok(balance)
    }

    /// `landscape:discharge` for the walker method: the discharge through each cell in the
    /// last step, in cubic meters per second: the water its walkers carried times how far they
    /// went, as a vector sum, over the cell size and the time step. 0 before any step.
    pub fn discharge(&self, grid: &Grid, out: &mut [f64]) -> Result<(), Error> {
        grid.check("the output", out)?;
        if self.discharge.len() == out.len() && self.shape == (grid.width(), grid.height()) {
            out.copy_from_slice(&self.discharge);
        } else {
            out.fill(0.0);
        }
        Ok(())
    }
}
