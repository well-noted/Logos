//! The `landscape` extension's primitives: terrain, flow, cost and
//! visibility, water, erosion and wind on patch variables, and the real-place world a model's
//! folder holds, with its eras.
//!
//! The work is `logos-landscape`'s and `logos-geo`'s: this module reads the patch variables a
//! primitive names into one number per patch, calls the crate's function, and writes the
//! result back. Patches are numbered row by row from the top-left patch, which is the crate's
//! cell order, so a patch's number is its cell. `landscape/primitives.toml` is the
//! specification; `tests/landscape.rs` holds every primitive to its crate function bit for bit.
//!
//! **A patch variable is passed by name**, as `diffuse` and `gis:apply-raster` take one. Where a
//! primitive takes "a number or a patch variable", a variable's name alone is the variable, and
//! anything else is run for a number. In a settings list (`landscape:erosion-step`,
//! `landscape:wind-step`), a string value names a patch variable.
//!
//! **A value that is not a number** in a patch variable read as an input is a patch without
//! data. Outputs are numbers; a patch without data gets the NODATA value, never NaN.
//!
//! **Reporters only read** (`report.rs`): a reporter may be asked again and again, by a monitor, a
//! plot pen, `with`, `map` or `of`. They are written against a shared `&World` and cannot change
//! it. The steps that move water, soil or wind are commands, and the pure reporters
//! `landscape:last-water-lost`, `landscape:last-erosion` and `landscape:last-wind` give what
//! each reported.
//!
//! **The world** (`landscape:load-world` and the primitives after it) is read from `logos.toml`
//! and `data/` in the model's folder by `logos_geo::place::open`. Nothing here fetches.

use std::cell::RefCell;
use std::sync::Arc;

use logos_geo::place::open::{Cell, Descriptor, LayerData, Loaded};
use logos_landscape::erosion::{self, Erosion, Exponent, LandDyn};
use logos_landscape::hydro::{self, Method};
use logos_landscape::walkers::{self, Uniform, Walkers};
use logos_landscape::water::{self, Field, Water};
use logos_landscape::wind::{self, BarrierLaw, Barriers, Edge, Outputs, Surface, Weather};
use logos_landscape::{Boundary, Grid, cost, terrain, wind_field};

use crate::code::{AgentVar, Node};
use crate::eval::{Env, Error, Exec, Flow, Machine, Result};
use crate::rng::Draws;
use crate::value::{AgentSet, PatchId, Value};
use crate::world::PatchVar;

use super::Prim;

mod report;
use report::{Arg, View};

/// A `landscape:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LandscapeOp {
    SetCellSize,
    CellSize,
    SetNodata,
    SetBoundary,
    SetEdgeEstimates,
    SetEarthCurvature,
    SetOutlets,
    Info,
    Slope,
    Aspect,
    Curvature,
    Hillshade,
    FillDepressions,
    WetnessIndex,
    FlowDirection,
    FlowAccumulation,
    FlowAccumulationWeighted,
    Catchment,
    Basins,
    CostDistance,
    WalkingTime,
    CostPath,
    Viewshed,
    Visible,
    WaterStep,
    StableDt,
    Discharge,
    Infiltrate,
    RunoffCurveNumber,
    Usped,
    StreamPower,
    HillslopeDiffusion,
    ErosionStep,
    WindFactors,
    WindStep,
    WindRoseFrom,
    WindTerrainFactor,
    LastWaterLost,
    LastErosion,
    LastWind,
    LoadWorld,
    UseEraSet,
    EraSet,
    Layers,
    ApplyLayer,
    LayerLines,
    LayerProperty,
    Series,
    SeriesTotal,
    SeriesYears,
    WorldEra,
    LayerEra,
    LayerBasis,
    LayerConfidence,
    ErasMixed,
}

const NAMES: &[(&str, LandscapeOp)] = &[
    ("landscape:set-cell-size", LandscapeOp::SetCellSize),
    ("landscape:cell-size", LandscapeOp::CellSize),
    ("landscape:set-nodata", LandscapeOp::SetNodata),
    ("landscape:set-boundary", LandscapeOp::SetBoundary),
    (
        "landscape:set-edge-estimates",
        LandscapeOp::SetEdgeEstimates,
    ),
    (
        "landscape:set-earth-curvature",
        LandscapeOp::SetEarthCurvature,
    ),
    ("landscape:set-outlets", LandscapeOp::SetOutlets),
    ("landscape:info", LandscapeOp::Info),
    ("landscape:slope", LandscapeOp::Slope),
    ("landscape:aspect", LandscapeOp::Aspect),
    ("landscape:curvature", LandscapeOp::Curvature),
    ("landscape:hillshade", LandscapeOp::Hillshade),
    ("landscape:fill-depressions", LandscapeOp::FillDepressions),
    ("landscape:wetness-index", LandscapeOp::WetnessIndex),
    ("landscape:flow-direction", LandscapeOp::FlowDirection),
    ("landscape:flow-accumulation", LandscapeOp::FlowAccumulation),
    (
        "landscape:flow-accumulation-weighted",
        LandscapeOp::FlowAccumulationWeighted,
    ),
    ("landscape:catchment", LandscapeOp::Catchment),
    ("landscape:basins", LandscapeOp::Basins),
    ("landscape:cost-distance", LandscapeOp::CostDistance),
    ("landscape:walking-time", LandscapeOp::WalkingTime),
    ("landscape:cost-path", LandscapeOp::CostPath),
    ("landscape:viewshed", LandscapeOp::Viewshed),
    ("landscape:visible?", LandscapeOp::Visible),
    ("landscape:water-step", LandscapeOp::WaterStep),
    ("landscape:stable-dt", LandscapeOp::StableDt),
    ("landscape:discharge", LandscapeOp::Discharge),
    ("landscape:infiltrate", LandscapeOp::Infiltrate),
    (
        "landscape:runoff-curve-number",
        LandscapeOp::RunoffCurveNumber,
    ),
    ("landscape:usped", LandscapeOp::Usped),
    ("landscape:stream-power", LandscapeOp::StreamPower),
    (
        "landscape:hillslope-diffusion",
        LandscapeOp::HillslopeDiffusion,
    ),
    ("landscape:erosion-step", LandscapeOp::ErosionStep),
    ("landscape:wind-factors", LandscapeOp::WindFactors),
    ("landscape:wind-step", LandscapeOp::WindStep),
    ("landscape:wind-rose-from", LandscapeOp::WindRoseFrom),
    (
        "landscape:wind-terrain-factor",
        LandscapeOp::WindTerrainFactor,
    ),
    ("landscape:last-water-lost", LandscapeOp::LastWaterLost),
    ("landscape:last-erosion", LandscapeOp::LastErosion),
    ("landscape:last-wind", LandscapeOp::LastWind),
    ("landscape:load-world", LandscapeOp::LoadWorld),
    ("landscape:use-era-set", LandscapeOp::UseEraSet),
    ("landscape:era-set", LandscapeOp::EraSet),
    ("landscape:layers", LandscapeOp::Layers),
    ("landscape:apply-layer", LandscapeOp::ApplyLayer),
    ("landscape:layer-lines", LandscapeOp::LayerLines),
    ("landscape:layer-property", LandscapeOp::LayerProperty),
    ("landscape:series", LandscapeOp::Series),
    ("landscape:series-total", LandscapeOp::SeriesTotal),
    ("landscape:series-years", LandscapeOp::SeriesYears),
    ("landscape:world-era", LandscapeOp::WorldEra),
    ("landscape:layer-era", LandscapeOp::LayerEra),
    ("landscape:layer-basis", LandscapeOp::LayerBasis),
    ("landscape:layer-confidence", LandscapeOp::LayerConfidence),
    ("landscape:eras-mixed?", LandscapeOp::ErasMixed),
];

impl LandscapeOp {
    /// The `landscape:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<LandscapeOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| *n)
            .expect("every op has a name")
    }

    /// Every primitive's name, for the tests that hold this table to the specification.
    pub fn names() -> impl Iterator<Item = &'static str> {
        NAMES.iter().map(|(n, _)| *n)
    }

    /// What a reporter does besides read the model's patch variables, as
    /// `landscape/primitives.toml` declares in its `effects` key: `"none"`, or `"reads-files"`
    /// where it may read `logos.toml` and the layers' files of the model's folder (once, kept in
    /// a cache that `landscape:load-world` and `clear-all` drop). No reporter draws random
    /// numbers or changes the world: `report.rs` cannot. `None` for a command.
    pub fn effects(self) -> Option<&'static str> {
        use LandscapeOp::*;
        if self.is_command() {
            return None;
        }
        Some(match self {
            WindRoseFrom | LastWaterLost | LastErosion | LastWind => "none",
            _ => "reads-files",
        })
    }

    /// Whether it is a command (the others report a value).
    pub fn is_command(self) -> bool {
        use LandscapeOp::*;
        matches!(
            self,
            SetCellSize
                | SetNodata
                | SetBoundary
                | SetEdgeEstimates
                | SetEarthCurvature
                | SetOutlets
                | Slope
                | Aspect
                | Curvature
                | Hillshade
                | FillDepressions
                | WetnessIndex
                | FlowDirection
                | FlowAccumulation
                | FlowAccumulationWeighted
                | Basins
                | CostDistance
                | WalkingTime
                | Discharge
                | Infiltrate
                | RunoffCurveNumber
                | Usped
                | StreamPower
                | HillslopeDiffusion
                | WaterStep
                | ErosionStep
                | WindStep
                | WindFactors
                | WindTerrainFactor
                | LoadWorld
                | UseEraSet
                | ApplyLayer
        )
    }
}

/// Which method made the last water step, for `landscape:discharge`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Stepped {
    #[default]
    Inertial,
    Walkers,
}

/// The extension's state for a model: its settings, the water between steps, and the world
/// its folder holds.
#[derive(Debug)]
pub struct State {
    /// `landscape:set-cell-size`, when it was called.
    cell_size: Option<f64>,
    nodata: f64,
    boundary: Boundary,
    edge_estimates: bool,
    earth_curvature: bool,
    outlets: Vec<usize>,
    water: Water,
    walkers: Walkers,
    stepped: Stepped,
    /// `landscape:use-era-set`, when it was called: it stands in for the TOML's current set.
    era_set: Option<String>,
    /// What the extension has read of the model's folder: the one thing a reporter may keep.
    cache: RefCell<Cache>,
    /// The size of the model's world when the water last moved and the outlets were marked.
    size: Option<(usize, usize)>,
    /// What the last steps reported, for `landscape:last-water-lost`, `last-erosion` and
    /// `last-wind`: 0 before a step.
    last_water_lost: f64,
    last_erosion: [f64; 7],
    last_wind: [f64; 6],
}

impl Default for State {
    fn default() -> Self {
        State {
            cell_size: None,
            nodata: -9999.0,
            boundary: Boundary::Open,
            edge_estimates: false,
            earth_curvature: false,
            outlets: Vec::new(),
            water: Water::new(),
            walkers: Walkers::new(),
            stepped: Stepped::Inertial,
            era_set: None,
            cache: RefCell::new(Cache::default()),
            size: None,
            last_water_lost: 0.0,
            last_erosion: [0.0; 7],
            last_wind: [0.0; 6],
        }
    }
}

impl State {
    /// `clear-all`: the water between steps goes, as the patches' own values do, and the
    /// model's folder is read again when next asked for. The settings and the era set stay, as
    /// the `gis` extension's transformation does: a model sets them before or after it clears.
    pub(crate) fn cleared(&mut self) {
        self.water.reset();
        self.walkers.reset();
        self.stepped = Stepped::Inertial;
        self.cache.borrow_mut().clear();
        self.last_water_lost = 0.0;
        self.last_erosion = [0.0; 7];
        self.last_wind = [0.0; 6];
    }
}

/// The model's folder as the extension has read it. A reporter that needs it reads the folder
/// once and keeps the answer here; `landscape:load-world` and `clear-all` drop it, so a change
/// to the files shows only after one of them. It is the only thing a reporter may change in
/// the extension's [`State`]: they are given a shared `&State`, and this is behind a `RefCell`.
#[derive(Debug, Default)]
pub(super) struct Cache {
    /// The world of the model's folder, once a primitive has read it.
    world: Option<Arc<Descriptor>>,
    /// The model's folder was looked in and holds no world.
    no_world: bool,
}

impl Cache {
    fn clear(&mut self) {
        *self = Cache::default();
    }
}

/// What a year of `landscape:erosion-step` gives: its account, and the change in elevation
/// with the patch variable it goes to, when the settings name one.
type Year = (erosion::Moved, Option<(PatchVar, Vec<f64>)>);

/// The extension's errors read "Extension exception: ...".
fn failed(e: impl std::fmt::Display) -> Error {
    Error::runtime(format!("Extension exception: {e}"))
}

/// A parameter that is one number or a value per patch, kept while a crate function borrows
/// it.
#[derive(Debug, Clone)]
enum Param {
    Even(f64),
    Each(Vec<f64>),
}

impl Param {
    fn field(&self) -> Field<'_> {
        match self {
            Param::Even(x) => Field::Even(*x),
            Param::Each(values) => Field::Varied(values),
        }
    }
}

/// The model's random numbers, for the walkers.
struct Random<'a>(&'a mut crate::rng::Generator);

impl Uniform for Random<'_> {
    fn uniform(&mut self) -> f64 {
        self.0.next_double()
    }
}

/// A settings list as its pairs, each used at most once.
struct Settings {
    what: &'static str,
    pairs: Vec<(String, Value, bool)>,
}

impl Settings {
    fn new(what: &'static str, list: &crate::value::List) -> Result<Settings> {
        let mut pairs = Vec::new();
        for item in list.to_vec() {
            let pair = match &item {
                Value::List(pair) => pair.to_vec(),
                _ => Vec::new(),
            };
            match pair.as_slice() {
                [Value::String(name), value] => {
                    let name = name.to_ascii_lowercase();
                    if pairs.iter().any(|(n, _, _)| *n == name) {
                        return Err(failed(format!("{what} name \"{name}\" twice")));
                    }
                    pairs.push((name, value.clone(), false));
                }
                _ => {
                    return Err(failed(format!(
                        "{what} are a list of [name value] pairs, such as [[\"k\" 0.3] [\"c\" \
                         \"cover-factor\"]]"
                    )));
                }
            }
        }
        Ok(Settings { what, pairs })
    }

    fn take(&mut self, name: &str) -> Option<Value> {
        let pair = self.pairs.iter_mut().find(|(n, _, _)| n == name)?;
        pair.2 = true;
        Some(pair.1.clone())
    }

    fn number(&mut self, name: &str) -> Result<Option<f64>> {
        match self.take(name) {
            None => Ok(None),
            Some(Value::Number(n)) => Ok(Some(n)),
            Some(_) => Err(failed(format!("{}: \"{name}\" is a number", self.what))),
        }
    }

    fn number_or(&mut self, name: &str, default: f64) -> Result<f64> {
        Ok(self.number(name)?.unwrap_or(default))
    }

    fn boolean(&mut self, name: &str) -> Result<Option<bool>> {
        match self.take(name) {
            None => Ok(None),
            Some(Value::Boolean(b)) => Ok(Some(b)),
            Some(_) => Err(failed(format!(
                "{}: \"{name}\" is true or false",
                self.what
            ))),
        }
    }

    fn string(&mut self, name: &str) -> Result<Option<Arc<str>>> {
        match self.take(name) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s)),
            Some(_) => Err(failed(format!("{}: \"{name}\" is a string", self.what))),
        }
    }

    fn numbers(&mut self, name: &str, count: usize) -> Result<Option<Vec<f64>>> {
        let Some(value) = self.take(name) else {
            return Ok(None);
        };
        let numbers: Option<Vec<f64>> = match &value {
            Value::List(items) => items.to_vec().iter().map(Value::as_number).collect(),
            _ => None,
        };
        match numbers {
            Some(numbers) if numbers.len() == count => Ok(Some(numbers)),
            _ => Err(failed(format!(
                "{}: \"{name}\" is a list of {count} numbers",
                self.what
            ))),
        }
    }

    /// Fails when a pair was given that the primitive doesn't know: a misspelled name would
    /// otherwise leave its default in place without a word.
    fn done(&self) -> Result<()> {
        match self.pairs.iter().find(|(_, _, used)| !used) {
            None => Ok(()),
            Some((name, _, _)) => Err(failed(format!(
                "{} have no \"{name}\" (for this method)",
                self.what
            ))),
        }
    }
}

/// An exponent of a transport law: a number, or `[threshold value threshold value]`.
fn exponent(value: &Value, name: &str) -> Result<Exponent> {
    let numbers: Option<Vec<f64>> = match value {
        Value::Number(n) => return Ok(Exponent::Fixed(*n)),
        Value::List(items) => items.to_vec().iter().map(Value::as_number).collect(),
        _ => None,
    };
    match numbers.as_deref() {
        Some([from, at_from, to, at_to]) => Ok(Exponent::Scaled {
            from: *from,
            at_from: *at_from,
            to: *to,
            at_to: *at_to,
        }),
        _ => Err(failed(format!(
            "the exponent {name} is a number or a list [threshold {name} threshold {name}]"
        ))),
    }
}

/// A flow method: `"d8"`, `["mfd" p]` or `["least-cost" p]`.
fn flow_method(value: &Value) -> Result<Method> {
    let wrong =
        || failed("the flow method is \"d8\", [\"mfd\" p] or [\"least-cost\" p], with p a number");
    match value {
        Value::String(s) if s.eq_ignore_ascii_case("d8") => Ok(Method::D8),
        Value::List(items) => match items.to_vec().as_slice() {
            [Value::String(s), Value::Number(p)] if s.eq_ignore_ascii_case("mfd") => {
                Ok(Method::Mfd(*p))
            }
            [Value::String(s), Value::Number(p)] if s.eq_ignore_ascii_case("least-cost") => {
                Ok(Method::LeastCost(*p))
            }
            _ => Err(wrong()),
        },
        _ => Err(wrong()),
    }
}

/// A heading of the wind in degrees as its number 0 to 7.
fn heading_number(degrees: f64) -> Result<usize> {
    let k = degrees / 45.0;
    if (0.0..8.0).contains(&k) && k == k.trunc() {
        Ok(k as usize)
    } else {
        Err(failed(format!(
            "a wind heading is 0, 45, 90, ..., 315 degrees (where the wind comes from), not \
             {degrees}"
        )))
    }
}

fn cell_value(cell: &Cell) -> Value {
    match cell {
        Cell::Number(n) => Value::Number(*n),
        Cell::Text(s) => Value::String(Arc::from(s.as_str())),
    }
}

impl Machine<'_> {
    fn landscape(&mut self) -> &mut State {
        self.io.landscape.get_or_insert_with(Box::default)
    }

    /// The model as a reporter sees it, and the extension's state: the world is only borrowed
    /// to read.
    fn landscape_split(&mut self) -> (View<'_>, &mut State) {
        let io: &mut crate::eval::Io = &mut *self.io;
        let state = &mut **io.landscape.get_or_insert_with(Box::default);
        let view = View {
            world: &*self.world,
            directory: io.directory.as_deref(),
            gis: io.gis.as_ref(),
        };
        (view, state)
    }

    /// The world as the crate's grid, with the extension's settings. In a world of another size
    /// than the one the water last moved in, the water between steps and the marked outlets,
    /// which are patches by number, are another world's, and go.
    fn landscape_grid(&mut self) -> Result<Grid> {
        let t = *self.world.topology();
        let size = (t.width() as usize, t.height() as usize);
        let state = self.landscape();
        if state.size.is_some_and(|before| before != size) {
            state.water.reset();
            state.walkers.reset();
            state.outlets.clear();
        }
        state.size = Some(size);
        let (view, state) = self.landscape_split();
        view.grid(state)
    }

    /// The patch variable named at input `i`.
    fn landscape_variable(&self, prim: Prim, args: &[Node], i: usize) -> Result<PatchVar> {
        match args.get(i) {
            Some(Node::Var(AgentVar::Patch(var))) => Ok(*var),
            _ => Err(Error::runtime(format!(
                "{} expected a patch variable as input {}",
                prim.name(),
                i + 1
            ))),
        }
    }

    /// A patch variable's values in patch order; a value that is not a number is NaN, a
    /// patch without data.
    fn landscape_column(&self, var: PatchVar) -> Vec<f64> {
        report::column(&*self.world, var)
    }

    fn landscape_read(&self, prim: Prim, args: &[Node], i: usize) -> Result<Vec<f64>> {
        Ok(self.landscape_column(self.landscape_variable(prim, args, i)?))
    }

    /// Writes one number per patch to a patch variable. A NaN is not written: it is what a
    /// patch whose value was not a number was read as, where a primitive that changes a
    /// variable in place left that patch alone; the patch keeps what it held.
    fn landscape_write(&mut self, var: PatchVar, values: &[f64]) -> Result<()> {
        for (i, &x) in values.iter().enumerate() {
            if x.is_nan() {
                continue;
            }
            let id = PatchId(i as u32);
            if !self.world.set_patch_number(id, var, x) {
                self.world.set_patch(id, var, Value::Number(x))?;
            }
        }
        Ok(())
    }

    /// The patch variable a settings list or a string names.
    fn landscape_named(&self, name: &str) -> Result<PatchVar> {
        self.world
            .patch_var(&name.to_ascii_lowercase())
            .or_else(|| self.world.patch_var(&name.to_ascii_uppercase()))
            .ok_or_else(|| failed(format!("there is no patch variable named {name}")))
    }

    /// A number or a patch variable at input `i`.
    fn landscape_param(&mut self, prim: Prim, args: &[Node], i: usize, env: Env) -> Result<Param> {
        match args.get(i) {
            Some(Node::Var(AgentVar::Patch(var))) => Ok(Param::Each(self.landscape_column(*var))),
            _ => Ok(Param::Even(self.number_arg(prim, args, i, env)?)),
        }
    }

    /// A setting that is a number or a string naming a patch variable.
    fn landscape_setting(&self, settings: &mut Settings, name: &str) -> Result<Option<Param>> {
        match settings.take(name) {
            None => Ok(None),
            Some(Value::Number(n)) => Ok(Some(Param::Even(n))),
            Some(Value::String(s)) => Ok(Some(Param::Each(
                self.landscape_column(self.landscape_named(&s)?),
            ))),
            Some(_) => Err(failed(format!(
                "{}: \"{name}\" is a number or a string that names a patch variable",
                settings.what
            ))),
        }
    }

    fn landscape_setting_or(
        &self,
        settings: &mut Settings,
        name: &str,
        default: f64,
    ) -> Result<Param> {
        Ok(self
            .landscape_setting(settings, name)?
            .unwrap_or(Param::Even(default)))
    }

    /// A setting that names the patch variable an output goes to.
    fn landscape_output(&self, settings: &mut Settings, name: &str) -> Result<Option<PatchVar>> {
        match settings.string(name)? {
            None => Ok(None),
            Some(variable) => Ok(Some(self.landscape_named(&variable)?)),
        }
    }

    /// The patch at input `i`, as its cell.
    /// The patches of the patch set at input `i`, as cells in patch order.
    fn landscape_patches(
        &mut self,
        prim: Prim,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<Vec<usize>> {
        let mut cells: Vec<usize> = match self.agentset_arg(prim, args, i, env)? {
            AgentSet::Patches => (0..self.world.patch_count()).collect(),
            AgentSet::PatchList(ids) => ids.iter().map(|id| id.0 as usize).collect(),
            other => {
                return Err(self.type_error(prim, "a patch agentset", &Value::AgentSet(other)));
            }
        };
        cells.sort_unstable();
        cells.dedup();
        Ok(cells)
    }

    // ---- The world of the model's folder -------------------------------------------------------

    /// The world's description; an error where the model's folder holds none.
    fn landscape_world(&mut self) -> Result<Arc<Descriptor>> {
        let (view, state) = self.landscape_split();
        view.world(state)
    }

    fn landscape_load(&mut self, name: &str) -> Result<(Arc<Descriptor>, Loaded)> {
        let (view, state) = self.landscape_split();
        view.load(state, name)
    }

    /// Fails unless the model's world is the folder's: the same size and the same corner.
    fn landscape_fits(&self, world: &Descriptor) -> Result<()> {
        View {
            world: &*self.world,
            directory: self.io.directory.as_deref(),
            gis: self.io.gis.as_ref(),
        }
        .fits(world)
    }

    // ---- Settings lists ------------------------------------------------------------------------

    /// `landscape:erosion-step`'s settings: the year's step by the add-on's method or by the
    /// LandDyn script, and where the change goes.
    fn landscape_erosion_step(
        &mut self,
        grid: &Grid,
        elevation: &mut [f64],
        bedrock: &[f64],
        list: &crate::value::List,
    ) -> Result<Year> {
        let mut settings = Settings::new("the erosion settings", list)?;
        let method = settings.string("method")?;
        let method = method.as_deref().unwrap_or("evol").to_ascii_lowercase();
        let flow = match settings.take("flow") {
            Some(value) => flow_method(&value)?,
            None => Method::LeastCost(5.0),
        };
        let flow_share = self.landscape_setting_or(&mut settings, "flow-share", 100.0)?;
        let options = erosion::Options {
            method: flow,
            flow_share: flow_share.field(),
            millimeters: settings.boolean("millimeters")?.unwrap_or(false),
            deposit_on_bare_rock: settings.boolean("deposit-on-bare-rock")?.unwrap_or(false),
        };
        let change_to = self.landscape_output(&mut settings, "change")?;
        let mut change = change_to.map(|_| vec![0.0; grid.len()]);
        let moved = match method.as_str() {
            "evol" => {
                let equation = settings.string("equation")?;
                let equation = equation
                    .as_deref()
                    .unwrap_or("stream-power")
                    .to_ascii_lowercase();
                // The soil, the cover and the storms are the model's to give: nothing stands
                // in for one left out. The practice factor is 1 (none) unless given, and the
                // exponents are the add-on's.
                if !["stream-power", "shear-stress", "usped"].contains(&equation.as_str()) {
                    return Err(failed(format!(
                        "the erosion equation is \"stream-power\", \"shear-stress\" or \"usped\", \
                         not \"{equation}\""
                    )));
                }
                let missing = |name: &str| {
                    failed(format!(
                        "the erosion settings need \"{name}\" for the equation \"{equation}\""
                    ))
                };
                let need = |m: &Self, settings: &mut Settings, name: &str| -> Result<Param> {
                    m.landscape_setting(settings, name)?
                        .ok_or_else(|| missing(name))
                };
                let number = |settings: &mut Settings, name: &str| -> Result<f64> {
                    settings.number(name)?.ok_or_else(|| missing(name))
                };
                let k = need(self, &mut settings, "k")?;
                let c = need(self, &mut settings, "c")?;
                let p = self.landscape_setting_or(&mut settings, "p", 1.0)?;
                let density = need(self, &mut settings, "density")?;
                // (The shear stress equation has no m: one given for it is refused below.)
                let m = match (equation != "shear-stress")
                    .then(|| settings.take("m"))
                    .flatten()
                {
                    Some(value) => exponent(&value, "m")?,
                    None => Exponent::M,
                };
                let n = match settings.take("n") {
                    Some(value) => exponent(&value, "n")?,
                    None => Exponent::N,
                };
                let (manning, r);
                let (law, storms, peak) = match equation.as_str() {
                    "stream-power" => {
                        manning = need(self, &mut settings, "manning")?;
                        (
                            erosion::Law::StreamPower {
                                rain: number(&mut settings, "rain-mm")?,
                                storm_seconds: number(&mut settings, "storm-seconds")?,
                                manning: manning.field(),
                                m,
                                n,
                            },
                            number(&mut settings, "storms")?,
                            number(&mut settings, "peak")?,
                        )
                    }
                    "shear-stress" => (
                        erosion::Law::ShearStress {
                            rain: number(&mut settings, "rain-mm")?,
                            storm_seconds: number(&mut settings, "storm-seconds")?,
                            n,
                        },
                        number(&mut settings, "storms")?,
                        number(&mut settings, "peak")?,
                    ),
                    _ => {
                        r = need(self, &mut settings, "r")?;
                        (erosion::Law::Usped { r: r.field(), m, n }, 0.0, 0.0)
                    }
                };
                let erosion = Erosion {
                    law,
                    k: k.field(),
                    c: c.field(),
                    p: p.field(),
                    density: density.field(),
                    storms,
                    peak,
                };
                settings.done()?;
                erosion::erosion_step(
                    grid,
                    elevation,
                    bedrock,
                    &erosion,
                    &options,
                    change.as_deref_mut(),
                )
            }
            "landdyn" => {
                let defaults = LandDyn::default();
                let k = self.landscape_setting(&mut settings, "k")?;
                let c = self.landscape_setting(&mut settings, "c")?;
                let density = self.landscape_setting(&mut settings, "density")?;
                let pair = |numbers: Option<Vec<f64>>, default: (f64, f64)| match numbers {
                    Some(numbers) => (numbers[0], numbers[1]),
                    None => default,
                };
                let landdyn = LandDyn {
                    r: settings.number_or("r", defaults.r)?,
                    k: k.as_ref().map_or(defaults.k, Param::field),
                    c: c.as_ref().map_or(defaults.c, Param::field),
                    density: density.as_ref().map_or(defaults.density, Param::field),
                    kappa: settings.number_or("kappa", defaults.kappa)?,
                    kt: settings.number_or("kt", defaults.kt)?,
                    load_exponent: settings.number_or("load-exponent", defaults.load_exponent)?,
                    rain: settings.number_or("rain-mm", defaults.rain)?,
                    storms: settings.number_or("storms", defaults.storms)?,
                    storm_seconds: settings.number_or("storm-seconds", defaults.storm_seconds)?,
                    speed: settings.number_or("speed", defaults.speed)?,
                    cutoffs: match settings.numbers("cutoffs", 3)? {
                        Some(numbers) => [numbers[0], numbers[1], numbers[2]],
                        None => defaults.cutoffs,
                    },
                    sheetwash: pair(settings.numbers("sheetwash", 2)?, defaults.sheetwash),
                    rills: pair(settings.numbers("rills", 2)?, defaults.rills),
                    limiter: settings.boolean("limiter")?.unwrap_or(defaults.limiter),
                };
                settings.done()?;
                erosion::landdyn_step(
                    grid,
                    elevation,
                    bedrock,
                    &landdyn,
                    &options,
                    change.as_deref_mut(),
                )
            }
            other => {
                return Err(failed(format!(
                    "the erosion method is \"evol\" or \"landdyn\", not \"{other}\""
                )));
            }
        }
        .map_err(failed)?;
        Ok((moved, change_to.zip(change)))
    }

    /// Runs `run` with the wind's surface, weather and options as a settings list gives them.
    /// What the list doesn't name is as `Weather::new` and `Surface::bare` have it.
    fn landscape_wind<T>(
        &mut self,
        grid: &Grid,
        settings: &mut Settings,
        run: impl FnOnce(
            &Surface,
            &Weather,
            &wind::Options,
        ) -> std::result::Result<T, logos_landscape::Error>,
    ) -> Result<T> {
        let what = settings.what;
        let need = |m: &Self, settings: &mut Settings, name: &str| -> Result<Param> {
            m.landscape_setting(settings, name)?
                .ok_or_else(|| failed(format!("{what} need \"{name}\"")))
        };
        // The weather.
        let speed = need(self, settings, "speed")?;
        let rose = settings
            .numbers("rose", 8)?
            .ok_or_else(|| failed(format!("{what} need \"rose\", a list of 8 shares")))?;
        let days = settings
            .number("days")?
            .ok_or_else(|| failed(format!("{what} need \"days\"")))?;
        let roughness_length = self.landscape_setting(settings, "roughness-length")?;
        let factors: Option<Vec<Param>> = match settings.take("heading-factors") {
            None => None,
            Some(Value::List(items)) if items.len() == 8 => Some(
                items
                    .to_vec()
                    .iter()
                    .map(|item| match item {
                        Value::Number(n) => Ok(Param::Even(*n)),
                        Value::String(s) => {
                            Ok(Param::Each(self.landscape_column(self.landscape_named(s)?)))
                        }
                        _ => Err(failed(format!(
                            "{what}: \"heading-factors\" is a list of 8 numbers or patch \
                             variables' names"
                        ))),
                    })
                    .collect::<Result<_>>()?,
            ),
            Some(_) => {
                return Err(failed(format!(
                    "{what}: \"heading-factors\" is a list of 8 numbers or patch variables' names"
                )));
            }
        };
        let mut shares = [0.0; 8];
        shares.copy_from_slice(&rose);
        let mut weather = Weather::new(speed.field(), shares, days);
        if let Some(bins) = settings.number("bins")? {
            if !(bins >= 1.0 && bins == bins.trunc() && bins <= 1e9) {
                return Err(failed(format!("{what}: \"bins\" is a whole number from 1")));
            }
            weather.bins = bins as usize;
        }
        weather.weibull_k = settings.number_or("weibull-k", weather.weibull_k)?;
        weather.rain = settings.number_or("rain", weather.rain)?;
        weather.rain_days = settings.number_or("rain-days", weather.rain_days)?;
        weather.temperature = settings.number_or("temperature", weather.temperature)?;
        weather.solar = settings.number_or("solar", weather.solar)?;
        if let Some(length) = &roughness_length {
            weather.roughness_length = length.field();
        }
        weather.threshold = settings.number_or("threshold", weather.threshold)?;
        weather.air_density = settings.number_or("air-density", weather.air_density)?;
        weather.pe_index = settings.number("pe-index")?;
        weather.evaporation_coefficient =
            settings.number_or("evaporation-coefficient", weather.evaporation_coefficient)?;
        if let Some(factors) = &factors {
            weather.heading_factor = Some(std::array::from_fn(|k| factors[k].field()));
        }
        // The law, which decides what the ground needs.
        let mut options = wind::Options::default();
        if let Some(law) = settings.string("law")? {
            options.law = wind::Law::from_name(&law.to_ascii_lowercase()).map_err(failed)?;
        }
        // The ground.
        let erodible = self.landscape_setting(settings, "erodible")?;
        let texture = |m: &Self, settings: &mut Settings, name: &str| -> Result<Param> {
            match m.landscape_setting(settings, name)? {
                Some(param) => Ok(param),
                // With the erodible fraction given, the texture plays no part in it; nor does
                // it under the Chepil law, which takes the erodibility index.
                None if erodible.is_some() || options.law == wind::Law::ChepilWeq => {
                    Ok(Param::Even(0.0))
                }
                None => Err(failed(format!(
                    "{what} need \"sand\", \"silt\" and \"clay\", or \"erodible\""
                ))),
            }
        };
        let sand = texture(self, settings, "sand")?;
        let silt = texture(self, settings, "silt")?;
        let clay = texture(self, settings, "clay")?;
        let mut optional = |name: &str| self.landscape_setting(settings, name);
        let organic_matter = optional("organic-matter")?;
        let caco3 = optional("caco3")?;
        let crust = optional("crust")?;
        let available = optional("available")?;
        let density = optional("density")?;
        let fine_share = optional("fine-share")?;
        let cover = optional("cover")?;
        let residue_cover = optional("residue-cover")?;
        let silhouette = optional("silhouette")?;
        let ridge_height = optional("ridge-height")?;
        let ridge_spacing = optional("ridge-spacing")?;
        let ridge_angle = optional("ridge-angle")?;
        let ridge_heading = optional("ridge-heading")?;
        let random_roughness = optional("random-roughness")?;
        let wetness = optional("wetness")?;
        let snow = optional("snow")?;
        let shelter = optional("shelter")?;
        let barrier_height = optional("barrier-height")?;
        let erodibility_index = optional("erodibility-index")?;
        let ridge_factor = optional("ridge-factor")?;
        let given_barrier_law = settings.pairs.iter().any(|(n, _, _)| n == "barrier-law");
        let barrier_law = match settings.take("barrier-law") {
            None => BarrierLaw::Linear {
                max_cut: 1.0,
                reach: wind::BARRIER_REACH,
            },
            Some(Value::List(items)) => match items.to_vec().as_slice() {
                [
                    Value::String(s),
                    Value::Number(max_cut),
                    Value::Number(reach),
                ] if s.eq_ignore_ascii_case("linear") => BarrierLaw::Linear {
                    max_cut: *max_cut,
                    reach: *reach,
                },
                [Value::String(s), Value::Number(percent)]
                    if s.eq_ignore_ascii_case("optical-density") =>
                {
                    BarrierLaw::OpticalDensity { percent: *percent }
                }
                _ => {
                    return Err(failed(format!(
                        "{what}: \"barrier-law\" is [\"linear\" largest-cut reach] or \
                         [\"optical-density\" percent]"
                    )));
                }
            },
            Some(_) => {
                return Err(failed(format!(
                    "{what}: \"barrier-law\" is [\"linear\" largest-cut reach] or \
                     [\"optical-density\" percent]"
                )));
            }
        };
        let mut surface = Surface::bare(sand.field(), silt.field(), clay.field());
        if let Some(param) = &organic_matter {
            surface.organic_matter = param.field();
        }
        if let Some(param) = &caco3 {
            surface.caco3 = param.field();
        }
        if let Some(param) = &fine_share {
            surface.fine_share = param.field();
        }
        if let Some(param) = &cover {
            surface.cover = param.field();
        }
        if let Some(param) = &residue_cover {
            surface.residue_cover = param.field();
        }
        if let Some(param) = &silhouette {
            surface.silhouette = param.field();
        }
        if let Some(param) = &ridge_height {
            surface.ridge_height = param.field();
        }
        if let Some(param) = &ridge_spacing {
            surface.ridge_spacing = param.field();
        }
        if let Some(param) = &ridge_angle {
            surface.ridge_angle = param.field();
        }
        if let Some(param) = &random_roughness {
            surface.random_roughness = param.field();
        }
        if let Some(param) = &snow {
            surface.snow = param.field();
        }
        if let Some(param) = &shelter {
            surface.shelter = param.field();
        }
        surface.erodible = erodible.as_ref().map(Param::field);
        surface.crust = crust.as_ref().map(Param::field);
        surface.available = available.as_ref().map(Param::field);
        surface.density = density.as_ref().map(Param::field);
        surface.ridge_heading = ridge_heading.as_ref().map(Param::field);
        surface.wetness = wetness.as_ref().map(Param::field);
        surface.erodibility_index = erodibility_index.as_ref().map(Param::field);
        surface.ridge_factor = ridge_factor.as_ref().map(Param::field);
        if barrier_height.is_none() && given_barrier_law {
            return Err(failed(format!(
                "{what}: \"barrier-law\" needs \"barrier-height\", the barriers it is the law of"
            )));
        }
        surface.barriers = barrier_height.as_ref().map(|height| Barriers {
            height: height.field(),
            law: barrier_law,
        });
        // The other options.
        options.edge = match settings.take("edge") {
            None => Edge::Open,
            Some(Value::String(s)) if s.eq_ignore_ascii_case("open") => Edge::Open,
            Some(Value::List(items)) => match items.to_vec().as_slice() {
                [Value::String(s), Value::Number(fetch)] if s.eq_ignore_ascii_case("supply") => {
                    Edge::Supply { fetch: *fetch }
                }
                _ => {
                    return Err(failed(format!(
                        "{what}: \"edge\" is \"open\" or [\"supply\" fetch-in-meters]"
                    )));
                }
            },
            Some(_) => {
                return Err(failed(format!(
                    "{what}: \"edge\" is \"open\" or [\"supply\" fetch-in-meters]"
                )));
            }
        };
        options.period_days = settings.number_or("period-days", options.period_days)?;
        let _ = grid;
        // Every name is read by now: one left over is not a setting, and is refused before
        // any soil moves.
        settings.done()?;
        run(&surface, &weather, &options).map_err(failed)
    }

    // ---- Commands ------------------------------------------------------------------------------

    pub(super) fn exec_landscape(&mut self, op: LandscapeOp, args: &[Node], env: Env) -> Exec {
        use LandscapeOp::*;
        let prim = Prim::Landscape(op);
        match op {
            SetCellSize => return self.set_cell_size(prim, args, env),
            SetNodata => {
                let value = self.number_arg(prim, args, 0, env)?;
                self.landscape().nodata = value;
            }
            SetBoundary => return self.set_boundary(prim, args, env),
            SetEdgeEstimates => {
                let on = self.bool_arg(prim, args, 0, env)?;
                self.landscape().edge_estimates = on;
            }
            SetEarthCurvature => {
                let on = self.bool_arg(prim, args, 0, env)?;
                self.landscape().earth_curvature = on;
            }
            SetOutlets => {
                let cells = self.landscape_patches(prim, args, 0, env)?;
                let t = *self.world.topology();
                let state = self.landscape();
                state.outlets = cells;
                // Cells are numbered for this size of world: in another one they are stale.
                state.size = Some((t.width() as usize, t.height() as usize));
            }
            Slope | Aspect | FillDepressions | FlowDirection | Basins => {
                return self.terrain_layer(prim, op, args);
            }
            Curvature => return self.curvature(prim, args, env),
            Hillshade => return self.hillshade(prim, args, env),
            WetnessIndex => return self.wetness_index(prim, args),
            FlowAccumulation | FlowAccumulationWeighted => {
                return self.flow_accumulation(prim, op, args, env);
            }
            CostDistance | WalkingTime => return self.cost_distance(prim, op, args, env),
            Discharge => return self.discharge(prim, args),
            Infiltrate => return self.infiltrate(prim, args, env),
            RunoffCurveNumber => return self.runoff_curve_number(prim, args, env),
            Usped => return self.usped(prim, args, env),
            StreamPower => return self.stream_power(prim, args, env),
            HillslopeDiffusion => return self.hillslope_diffusion(prim, args, env),
            WindFactors => return self.wind_factors(prim, args, env),
            WindTerrainFactor => return self.wind_terrain_factor(prim, args, env),
            LoadWorld => {
                // Read again: the folder may have changed since the last setup.
                self.landscape().cache.borrow_mut().clear();
                let world = self.landscape_world()?;
                self.landscape_fits(&world)?;
            }
            UseEraSet => return self.use_era_set(prim, args, env),
            ApplyLayer => return self.apply_layer(prim, args, env),
            WaterStep => return self.water_step(prim, args, env),
            ErosionStep => return self.erosion_step(prim, args, env),
            WindStep => return self.wind_step(prim, args, env),
            _ => unreachable!("{op:?} is a reporter"),
        }
        Ok(Flow::Next)
    }

    fn set_cell_size(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        let size = self.number_arg(prim, args, 0, env)?;
        if !(size.is_finite() && size > 0.0) {
            return Err(failed(format!(
                "the cell size must be a positive number, not {size}"
            )));
        }
        self.landscape().cell_size = Some(size);
        Ok(Flow::Next)
    }

    fn set_boundary(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        let name = self.string_arg(prim, args, 0, env)?;
        self.landscape().boundary = match name.to_ascii_lowercase().as_str() {
            "open" => Boundary::Open,
            "closed" => Boundary::Closed,
            other => {
                return Err(failed(format!(
                    "the boundary is \"open\" or \"closed\", not \"{other}\""
                )));
            }
        };
        Ok(Flow::Next)
    }

    fn terrain_layer(&mut self, prim: Prim, op: LandscapeOp, args: &[Node]) -> Exec {
        use LandscapeOp::*;
        let grid = self.landscape_grid()?;
        let elevation = self.landscape_read(prim, args, 0)?;
        let out_var = self.landscape_variable(prim, args, 1)?;
        let mut out = vec![0.0; grid.len()];
        match op {
            Slope => terrain::slope(&grid, &elevation, &mut out),
            Aspect => terrain::aspect(&grid, &elevation, &mut out),
            FillDepressions => hydro::fill_depressions(&grid, &elevation, &mut out),
            FlowDirection => hydro::flow_direction(&grid, &elevation, &mut out),
            _ => hydro::basins(&grid, &elevation, &mut out),
        }
        .map_err(failed)?;
        self.landscape_write(out_var, &out)?;
        Ok(Flow::Next)
    }

    fn curvature(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        let grid = self.landscape_grid()?;
        let elevation = self.landscape_read(prim, args, 0)?;
        let kind = self.string_arg(prim, args, 1, env)?;
        let kind = terrain::Curvature::from_name(&kind.to_ascii_lowercase()).map_err(failed)?;
        let out_var = self.landscape_variable(prim, args, 2)?;
        let mut out = vec![0.0; grid.len()];
        terrain::curvature(&grid, &elevation, kind, &mut out).map_err(failed)?;
        self.landscape_write(out_var, &out)?;
        Ok(Flow::Next)
    }

    fn hillshade(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        let grid = self.landscape_grid()?;
        let elevation = self.landscape_read(prim, args, 0)?;
        let azimuth = self.number_arg(prim, args, 1, env)?;
        let altitude = self.number_arg(prim, args, 2, env)?;
        let out_var = self.landscape_variable(prim, args, 3)?;
        let mut out = vec![0.0; grid.len()];
        terrain::hillshade(&grid, &elevation, azimuth, altitude, &mut out).map_err(failed)?;
        self.landscape_write(out_var, &out)?;
        Ok(Flow::Next)
    }

    fn wetness_index(&mut self, prim: Prim, args: &[Node]) -> Exec {
        let grid = self.landscape_grid()?;
        let accumulation = self.landscape_read(prim, args, 0)?;
        let slope = self.landscape_read(prim, args, 1)?;
        let out_var = self.landscape_variable(prim, args, 2)?;
        let mut out = vec![0.0; grid.len()];
        terrain::wetness_index(&grid, &accumulation, &slope, &mut out).map_err(failed)?;
        self.landscape_write(out_var, &out)?;
        Ok(Flow::Next)
    }

    fn flow_accumulation(&mut self, prim: Prim, op: LandscapeOp, args: &[Node], env: Env) -> Exec {
        use LandscapeOp::*;
        let grid = self.landscape_grid()?;
        let elevation = self.landscape_read(prim, args, 0)?;
        let method = self.arg(args, 1, env)?;
        let method = flow_method(&method)?;
        let mut out = vec![0.0; grid.len()];
        let out_var = if op == FlowAccumulation {
            hydro::flow_accumulation(&grid, &elevation, method, &mut out).map_err(failed)?;
            self.landscape_variable(prim, args, 2)?
        } else {
            let weight = self.landscape_read(prim, args, 2)?;
            hydro::flow_accumulation_weighted(&grid, &elevation, method, &weight, &mut out)
                .map_err(failed)?;
            self.landscape_variable(prim, args, 3)?
        };
        self.landscape_write(out_var, &out)?;
        Ok(Flow::Next)
    }

    fn cost_distance(&mut self, prim: Prim, op: LandscapeOp, args: &[Node], env: Env) -> Exec {
        use LandscapeOp::*;
        let grid = self.landscape_grid()?;
        let surface = self.landscape_read(prim, args, 0)?;
        let sources = self.landscape_patches(prim, args, 1, env)?;
        let out_var = self.landscape_variable(prim, args, 2)?;
        let mut out = vec![0.0; grid.len()];
        if op == CostDistance {
            cost::cost_distance(&grid, &surface, &sources, &mut out)
        } else {
            cost::walking_time(&grid, &surface, &sources, &mut out)
        }
        .map_err(failed)?;
        self.landscape_write(out_var, &out)?;
        Ok(Flow::Next)
    }

    fn discharge(&mut self, prim: Prim, args: &[Node]) -> Exec {
        let grid = self.landscape_grid()?;
        let out_var = self.landscape_variable(prim, args, 0)?;
        let mut out = vec![0.0; grid.len()];
        let state = self.landscape();
        match state.stepped {
            Stepped::Inertial => state.water.discharge(&grid, &mut out),
            Stepped::Walkers => state.walkers.discharge(&grid, &mut out),
        }
        .map_err(failed)?;
        self.landscape_write(out_var, &out)?;
        Ok(Flow::Next)
    }

    fn infiltrate(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        let grid = self.landscape_grid()?;
        let depth_var = self.landscape_variable(prim, args, 0)?;
        let capacity_var = self.landscape_variable(prim, args, 1)?;
        let mut depth = self.landscape_column(depth_var);
        let mut capacity = self.landscape_column(capacity_var);
        let rate = self.landscape_param(prim, args, 2, env)?;
        let dt = self.number_arg(prim, args, 3, env)?;
        water::infiltrate(&grid, &mut depth, &mut capacity, rate.field(), dt).map_err(failed)?;
        self.landscape_write(depth_var, &depth)?;
        self.landscape_write(capacity_var, &capacity)?;
        Ok(Flow::Next)
    }

    fn runoff_curve_number(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        let grid = self.landscape_grid()?;
        let rain = self.landscape_param(prim, args, 0, env)?;
        let curve_number = self.landscape_param(prim, args, 1, env)?;
        let out_var = self.landscape_variable(prim, args, 2)?;
        let mut out = vec![0.0; grid.len()];
        water::runoff_curve_number(&grid, rain.field(), curve_number.field(), &mut out)
            .map_err(failed)?;
        self.landscape_write(out_var, &out)?;
        Ok(Flow::Next)
    }

    fn usped(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        let grid = self.landscape_grid()?;
        let elevation = self.landscape_read(prim, args, 0)?;
        let accumulation = self.landscape_read(prim, args, 1)?;
        let r = self.landscape_param(prim, args, 2, env)?;
        let k = self.landscape_param(prim, args, 3, env)?;
        let c = self.landscape_param(prim, args, 4, env)?;
        let p = self.landscape_param(prim, args, 5, env)?;
        let m = self.arg(args, 6, env)?;
        let n = self.arg(args, 7, env)?;
        let density = self.landscape_param(prim, args, 8, env)?;
        let out_var = self.landscape_variable(prim, args, 9)?;
        let erosion = Erosion {
            law: erosion::Law::Usped {
                r: r.field(),
                m: exponent(&m, "m")?,
                n: exponent(&n, "n")?,
            },
            k: k.field(),
            c: c.field(),
            p: p.field(),
            density: density.field(),
            storms: 0.0,
            peak: 0.0,
        };
        let mut out = vec![0.0; grid.len()];
        erosion
            .net_change(&grid, &elevation, &accumulation, &mut out)
            .map_err(failed)?;
        self.landscape_write(out_var, &out)?;
        Ok(Flow::Next)
    }

    fn stream_power(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        let grid = self.landscape_grid()?;
        let elevation = self.landscape_read(prim, args, 0)?;
        let accumulation = self.landscape_read(prim, args, 1)?;
        let k = self.landscape_param(prim, args, 2, env)?;
        let c = self.landscape_param(prim, args, 3, env)?;
        let p = self.landscape_param(prim, args, 4, env)?;
        let rain = self.number_arg(prim, args, 5, env)?;
        let storms = self.number_arg(prim, args, 6, env)?;
        let storm_seconds = self.number_arg(prim, args, 7, env)?;
        let peak = self.number_arg(prim, args, 8, env)?;
        let manning = self.landscape_param(prim, args, 9, env)?;
        let m = self.arg(args, 10, env)?;
        let n = self.arg(args, 11, env)?;
        let density = self.landscape_param(prim, args, 12, env)?;
        let out_var = self.landscape_variable(prim, args, 13)?;
        let erosion = Erosion {
            law: erosion::Law::StreamPower {
                rain,
                storm_seconds,
                manning: manning.field(),
                m: exponent(&m, "m")?,
                n: exponent(&n, "n")?,
            },
            k: k.field(),
            c: c.field(),
            p: p.field(),
            density: density.field(),
            storms,
            peak,
        };
        let mut out = vec![0.0; grid.len()];
        erosion
            .net_change(&grid, &elevation, &accumulation, &mut out)
            .map_err(failed)?;
        self.landscape_write(out_var, &out)?;
        Ok(Flow::Next)
    }

    fn hillslope_diffusion(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        let grid = self.landscape_grid()?;
        let elevation = self.landscape_read(prim, args, 0)?;
        let kappa = self.number_arg(prim, args, 1, env)?;
        let dt = self.number_arg(prim, args, 2, env)?;
        let out_var = self.landscape_variable(prim, args, 3)?;
        let mut out = vec![0.0; grid.len()];
        erosion::hillslope_diffusion(&grid, &elevation, kappa, dt, &mut out).map_err(failed)?;
        self.landscape_write(out_var, &out)?;
        Ok(Flow::Next)
    }

    fn wind_factors(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        let grid = self.landscape_grid()?;
        let list = self.list_arg(prim, args, 0, env)?;
        let heading = heading_number(self.number_arg(prim, args, 1, env)?)?;
        let qmax_var = self.landscape_variable(prim, args, 2)?;
        let s_var = self.landscape_variable(prim, args, 3)?;
        let mut settings = Settings::new("the wind settings", &list)?;
        // The outputs of the step play no part in the factors.
        for name in ["loss", "deposit", "dust", "transport", "change"] {
            settings.take(name);
        }
        let mut qmax = vec![0.0; grid.len()];
        let mut s = vec![0.0; grid.len()];
        self.landscape_wind(&grid, &mut settings, |surface, weather, options| {
            wind::factors(&grid, surface, weather, options, heading, &mut qmax, &mut s)
        })?;
        settings.done()?;
        self.landscape_write(qmax_var, &qmax)?;
        self.landscape_write(s_var, &s)?;
        Ok(Flow::Next)
    }

    fn wind_terrain_factor(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        let grid = self.landscape_grid()?;
        let elevation = self.landscape_read(prim, args, 0)?;
        let heading = heading_number(self.number_arg(prim, args, 1, env)?)?;
        let out_var = self.landscape_variable(prim, args, 2)?;
        let mut out = vec![0.0; grid.len()];
        wind_field::terrain_factor(&grid, &elevation, heading, &mut out).map_err(failed)?;
        self.landscape_write(out_var, &out)?;
        Ok(Flow::Next)
    }

    fn use_era_set(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        let name = self.string_arg(prim, args, 0, env)?;
        // An empty name goes back to the TOML's current set.
        let set = (!name.is_empty()).then(|| name.to_string());
        let known = self.landscape().cache.borrow().world.clone();
        if let (Some(set), Some(world)) = (&set, &known) {
            world.check_era_set(set).map_err(failed)?;
        }
        self.landscape().era_set = set;
        Ok(Flow::Next)
    }

    fn apply_layer(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        let name = self.string_arg(prim, args, 0, env)?;
        let var = self.landscape_variable(prim, args, 1)?;
        let (world, loaded) = self.landscape_load(&name)?;
        let nodata = self.landscape().nodata;
        match loaded.data {
            LayerData::Grid(values) => {
                let values: Vec<f64> = values
                    .iter()
                    .map(|&v| if v.is_finite() { v } else { nodata })
                    .collect();
                self.landscape_write(var, &values)?;
            }
            LayerData::Column(values) => {
                for (i, cell) in values.iter().enumerate() {
                    self.world
                        .set_patch(PatchId(i as u32), var, cell_value(cell))?;
                }
            }
            LayerData::Lines(lines) => {
                // A patch on a line takes the layer's property of the line, or the
                // line's number from 1; where lines cross, the first in the file. Other
                // patches get 0.
                let property = world.layer(&name).map_err(failed)?.property.clone();
                let mut values = vec![Value::ZERO; self.world.patch_count()];
                for (number, line) in lines.iter().enumerate().rev() {
                    let value = match &property {
                        None => Value::Number((number + 1) as f64),
                        Some(property) => line
                            .properties
                            .iter()
                            .find(|(name, _)| name == property)
                            .map(|(_, cell)| cell_value(cell))
                            .ok_or_else(|| {
                                failed(format!(
                                    "line {} of the layer \"{name}\" has no property \
                                     \"{property}\"",
                                    number + 1
                                ))
                            })?,
                    };
                    for &cell in &line.cells {
                        values[cell] = value.clone();
                    }
                }
                for (i, value) in values.into_iter().enumerate() {
                    self.world.set_patch(PatchId(i as u32), var, value)?;
                }
            }
            LayerData::Rows { .. } => {
                return Err(failed(format!(
                    "the layer \"{name}\" is a table ({}), not a value per patch: read \
                     it with landscape:series, or give the layer a column",
                    loaded.file
                )));
            }
        }
        Ok(Flow::Next)
    }

    fn water_step(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        // A step that does not complete leaves nothing to report: zero, not the one before.
        self.landscape().last_water_lost = 0.0;
        let grid = self.landscape_grid()?;
        let elevation = self.landscape_read(prim, args, 0)?;
        let depth_var = self.landscape_variable(prim, args, 1)?;
        let mut depth = self.landscape_column(depth_var);
        let rain = self.landscape_param(prim, args, 2, env)?;
        let infiltration = self.landscape_param(prim, args, 3, env)?;
        let manning = self.landscape_param(prim, args, 4, env)?;
        let dt = self.number_arg(prim, args, 5, env)?;
        if args.len() > 7 {
            return Err(failed(
                "landscape:water-step takes one method after its six inputs, not more",
            ));
        }
        let method = match args.get(6) {
            Some(_) => Some(self.arg(args, 6, env)?),
            None => None,
        };
        let wrong = || {
            failed(
                "the water method is \"inertial\" or [\"walkers\" [name value] ...], \
                 with the names diffusion, deep, deep-factor, per-cell, release and crowd",
            )
        };
        let walkers: Option<walkers::Settings> = match &method {
            None => None,
            Some(Value::String(s)) if s.eq_ignore_ascii_case("inertial") => None,
            Some(Value::String(s)) if s.eq_ignore_ascii_case("walkers") => {
                Some(walkers::Settings::default())
            }
            Some(Value::List(items)) => match items.to_vec().split_first() {
                Some((Value::String(s), pairs)) if s.eq_ignore_ascii_case("walkers") => {
                    let list = crate::value::List::from(pairs.to_vec());
                    let mut given = Settings::new("the walkers' settings", &list)?;
                    let mut settings = walkers::Settings::default();
                    settings.diffusion = given.number_or("diffusion", settings.diffusion)?;
                    settings.deep = given.number_or("deep", settings.deep)?;
                    settings.deep_factor = given.number_or("deep-factor", settings.deep_factor)?;
                    let whole = |x: f64| -> Result<u32> {
                        if x >= 0.0 && x == x.trunc() && x <= f64::from(u32::MAX) {
                            Ok(x as u32)
                        } else {
                            Err(failed("the walkers' per-cell and crowd are whole numbers"))
                        }
                    };
                    settings.per_cell =
                        whole(given.number_or("per-cell", f64::from(settings.per_cell))?)?;
                    settings.release = given.number_or("release", settings.release)?;
                    settings.crowd = whole(given.number_or("crowd", f64::from(settings.crowd))?)?;
                    given.done()?;
                    Some(settings)
                }
                _ => return Err(wrong()),
            },
            Some(_) => return Err(wrong()),
        };
        let balance = match walkers {
            None => {
                let state = self.landscape();
                state.stepped = Stepped::Inertial;
                state.water.step(
                    &grid,
                    &elevation,
                    &mut depth,
                    rain.field(),
                    infiltration.field(),
                    manning.field(),
                    dt,
                )
            }
            Some(settings) => {
                let state = self.io.landscape.get_or_insert_with(Box::default);
                state.stepped = Stepped::Walkers;
                let mut random = Random(self.world.rng());
                state.walkers.step(
                    &grid,
                    &elevation,
                    &mut depth,
                    rain.field(),
                    infiltration.field(),
                    manning.field(),
                    dt,
                    &settings,
                    &mut random,
                )
            }
        }
        .map_err(failed)?;
        self.landscape_write(depth_var, &depth)?;
        self.landscape().last_water_lost = balance.left;
        Ok(Flow::Next)
    }

    fn erosion_step(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        self.landscape().last_erosion = [0.0; 7];
        let grid = self.landscape_grid()?;
        let elevation_var = self.landscape_variable(prim, args, 0)?;
        let mut elevation = self.landscape_column(elevation_var);
        let bedrock = self.landscape_read(prim, args, 1)?;
        let list = self.list_arg(prim, args, 2, env)?;
        let (moved, change) =
            self.landscape_erosion_step(&grid, &mut elevation, &bedrock, &list)?;
        self.landscape_write(elevation_var, &elevation)?;
        if let Some((var, change)) = change {
            self.landscape_write(var, &change)?;
        }
        self.landscape().last_erosion = [
            moved.eroded,
            moved.deposited,
            moved.exported,
            moved.capped,
            moved.dropped,
            moved.limited,
            moved.mismatch,
        ];
        Ok(Flow::Next)
    }

    fn wind_step(&mut self, prim: Prim, args: &[Node], env: Env) -> Exec {
        self.landscape().last_wind = [0.0; 6];
        let grid = self.landscape_grid()?;
        let list = self.list_arg(prim, args, 0, env)?;
        let mut settings = Settings::new("the wind settings", &list)?;
        let names = ["loss", "deposit", "dust", "transport", "change"];
        let mut targets: Vec<Option<(PatchVar, Vec<f64>)>> = Vec::new();
        for name in names {
            targets.push(
                self.landscape_output(&mut settings, name)?
                    .map(|var| (var, vec![0.0; grid.len()])),
            );
        }
        let balance = {
            let mut slices = targets
                .iter_mut()
                .map(|t| t.as_mut().map(|(_, v)| &mut v[..]));
            let outputs = Outputs {
                loss: slices.next().flatten(),
                deposit: slices.next().flatten(),
                dust: slices.next().flatten(),
                transport: slices.next().flatten(),
                change: slices.next().flatten(),
            };
            self.landscape_wind(&grid, &mut settings, |surface, weather, options| {
                wind::step(&grid, surface, weather, options, outputs)
            })?
        };
        settings.done()?;
        for (var, values) in targets.into_iter().flatten() {
            self.landscape_write(var, &values)?;
        }
        self.landscape().last_wind = balance.report();
        Ok(Flow::Next)
    }

    // ---- Reporters -----------------------------------------------------------------------------

    pub(super) fn eval_landscape(
        &mut self,
        op: LandscapeOp,
        args: &[Node],
        env: Env,
    ) -> Result<Value> {
        // The inputs are run here, where the machine can; the reporter then gets them, and a
        // shared view of the world, and nothing else to work with.
        let mut given = Vec::with_capacity(args.len());
        for (i, node) in args.iter().enumerate() {
            given.push(match node {
                Node::Var(AgentVar::Patch(var)) => Arg::Var(*var),
                _ => Arg::Val(self.arg(args, i, env)?),
            });
        }
        let (view, state) = self.landscape_split();
        report::report(&view, &*state, op, &given)
    }
}
