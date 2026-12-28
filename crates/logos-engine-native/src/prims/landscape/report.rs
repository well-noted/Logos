//! The `landscape` extension's reporters, which can only read.
//!
//! A reporter may be asked again and again, by a monitor, a plot pen, `with`, `map` or `of`, so
//! none may change anything a model can see. The way it is made impossible here is by type:
//! [`report`] is given a [`View`], whose only way to the model's world is a shared `&World`, and a
//! shared `&State` of the extension's settings. The one thing it may keep is behind a `RefCell`
//! in that state: a cache of the parsed `logos.toml` of the model's folder (read once, dropped
//! by `landscape:load-world` and `clear-all`, and so stale until then if the file changes). Code
//! in this module that tried to set a patch variable, make an agent, draw a random number or
//! change a setting would not compile. The three
//! primitives that change the world (the water, erosion and wind steps) are commands, with the
//! pure reporters `landscape:last-water-lost`, `landscape:last-erosion` and
//! `landscape:last-wind` for what they report.
//!
//! What each reporter does besides read patch variables is declared in
//! `landscape/primitives.toml` as `effects`, and checked there and in the engine's tests:
//! `none`, or `reads-files` for the reporters that may read the model's folder (`logos.toml`
//! and the layers' files) through the cache above.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use logos_geo::GisSpace;
use logos_geo::place::open::{Descriptor, LayerData, Loaded};
use logos_landscape::hydro;
use logos_landscape::wind::Rose;
use logos_landscape::{Boundary, Grid, cost, view as sight, water};

use crate::dump::describe;
use crate::eval::Result;
use crate::value::{AgentSet, PatchId, Value};
use crate::world::{PatchVar, World};

use super::{LandscapeOp, State, cell_value, failed};

/// One input of a reporter, as the engine hands it over: the patch variable a model named
/// (a patch variable's name alone, as `diffuse` takes one), or a value.
pub(super) enum Arg {
    Var(PatchVar),
    Val(Value),
}

/// What a reporter is allowed to see of the model: its world to read, and where its folder is.
pub(super) struct View<'a> {
    pub(super) world: &'a World,
    pub(super) directory: Option<&'a Path>,
    pub(super) gis: Option<&'a GisSpace>,
}

/// The marked outlets, in a world of this size: cells are numbered for the size they were
/// marked in, so in another one they are stale and none counts.
pub(super) fn outlets_now(state: &State, size: (usize, usize)) -> &[usize] {
    if state.size.is_some_and(|marked| marked != size) {
        &[]
    } else {
        &state.outlets
    }
}

/// A patch variable's values in patch order; a value that is not a number is NaN, a patch
/// without data.
pub(super) fn column(world: &World, var: PatchVar) -> Vec<f64> {
    if let Some(numbers) = world.patch_numbers(var) {
        return numbers.to_vec();
    }
    (0..world.patch_count())
        .map(|i| {
            world
                .patch_number(PatchId(i as u32), var)
                .unwrap_or(f64::NAN)
        })
        .collect()
}

impl View<'_> {
    /// A file name in the model's folder.
    pub(super) fn path(&self, name: &str) -> PathBuf {
        match self.directory {
            Some(dir) => dir.join(name),
            None => PathBuf::from(name),
        }
    }

    pub(super) fn column(&self, var: PatchVar) -> Vec<f64> {
        column(self.world, var)
    }

    /// The cell size in meters: from the world's `gis` envelope when the model has one, else
    /// `landscape:set-cell-size`, else the patch size of the world in the model's folder, else 1.
    pub(super) fn cell_size(&self, state: &State) -> Result<f64> {
        let t = *self.world.topology();
        if let Some(gis) = self.gis
            && gis.transformation.is_some()
            && let Ok(e) = gis.world_envelope()
        {
            let across = (e.max_x - e.min_x) / f64::from(t.width());
            let down = (e.max_y - e.min_y) / f64::from(t.height());
            if (across - down).abs() > 1e-9 * across.abs().max(down.abs()) {
                return Err(failed(format!(
                    "the world's gis envelope gives patches {across} m across and {down} m \
                     down; the landscape extension needs square patches"
                )));
            }
            return Ok(across);
        }
        if let Some(size) = state.cell_size {
            return Ok(size);
        }
        Ok(self
            .world_if_any(state)?
            .map_or(1.0, |world| world.place.patch_size_m))
    }

    /// The world as the crate's grid, with the extension's settings. It changes nothing: the
    /// water and the marked outlets of a world of another size are dropped by the commands
    /// (`Machine::landscape_grid`).
    pub(super) fn grid(&self, state: &State) -> Result<Grid> {
        let t = *self.world.topology();
        let cell_size = self.cell_size(state)?;
        let mut grid = Grid::new(t.width() as usize, t.height() as usize, cell_size)
            .map_err(failed)?
            .wrapping(t.wrap_x, t.wrap_y);
        grid.nodata = state.nodata;
        grid.boundary = state.boundary;
        grid.edge_estimates = state.edge_estimates;
        grid.earth_curvature = state.earth_curvature;
        grid.outlets = outlets_now(state, (t.width() as usize, t.height() as usize)).to_vec();
        Ok(grid)
    }

    /// The world's description, read from `logos.toml` in the model's folder on first use and
    /// kept; none where the folder holds no world.
    pub(super) fn world_if_any(&self, state: &State) -> Result<Option<Arc<Descriptor>>> {
        let mut cache = state.cache.borrow_mut();
        if let Some(world) = &cache.world {
            return Ok(Some(world.clone()));
        }
        if cache.no_world {
            return Ok(None);
        }
        let folder = self.path("");
        let Some(descriptor) = Descriptor::read_optional(&folder).map_err(failed)? else {
            cache.no_world = true;
            return Ok(None);
        };
        let descriptor = Arc::new(descriptor);
        if let Some(set) = &state.era_set {
            descriptor.check_era_set(set).map_err(failed)?;
        }
        cache.world = Some(descriptor.clone());
        Ok(Some(descriptor))
    }

    /// The world's description; an error where the model's folder holds none.
    pub(super) fn world(&self, state: &State) -> Result<Arc<Descriptor>> {
        self.world_if_any(state)?.ok_or_else(|| {
            failed(format!(
                "{} has no [landscape] tables: this model's folder holds no world",
                self.path("logos.toml").display()
            ))
        })
    }

    /// A layer's file for the era set in force, placed on the patches.
    pub(super) fn load(&self, state: &State, name: &str) -> Result<(Arc<Descriptor>, Loaded)> {
        let world = self.world(state)?;
        self.fits(&world)?;
        let set = state.era_set.clone();
        let loaded = world.load(name, set.as_deref()).map_err(failed)?;
        Ok((world, loaded))
    }

    /// Fails unless the model's world is the folder's: the same size and the same corner.
    pub(super) fn fits(&self, world: &Descriptor) -> Result<()> {
        let t = *self.world.topology();
        let p = &world.place;
        if t.width() as usize == p.width
            && t.height() as usize == p.height
            && i64::from(t.min_pxcor) == p.min_pxcor
            && i64::from(t.min_pycor) == p.min_pycor
        {
            return Ok(());
        }
        Err(failed(format!(
            "the world in this model's folder is {} by {} patches, from patch {} {}; the \
             model's world is {} by {}, from patch {} {}. Set the model's world to match \
             (resize-world {} {} {} {})",
            p.width,
            p.height,
            p.min_pxcor,
            p.min_pycor,
            t.width(),
            t.height(),
            t.min_pxcor,
            t.min_pycor,
            p.min_pxcor,
            p.min_pxcor.saturating_add(p.width as i64 - 1),
            p.min_pycor,
            p.min_pycor.saturating_add(p.height as i64 - 1)
        )))
    }

    /// A type error in the extension's words, as `Machine::type_error` says it.
    fn type_error(&self, expected: &str, got: &Value) -> crate::eval::Error {
        failed(format!(
            "Expected this input to be {expected} but got {} instead.",
            describe(self.world, got)
        ))
    }
}

fn patch_set(mut cells: Vec<usize>) -> Value {
    cells.sort_unstable();
    cells.dedup();
    let ids: Vec<PatchId> = cells.into_iter().map(|c| PatchId(c as u32)).collect();
    Value::AgentSet(AgentSet::PatchList(Arc::from(ids)))
}

fn var(args: &[Arg], i: usize, name: &str) -> Result<PatchVar> {
    match args.get(i) {
        Some(Arg::Var(var)) => Ok(*var),
        _ => Err(failed(format!(
            "{name} expected a patch variable as input {}",
            i + 1
        ))),
    }
}

fn value(args: &[Arg], i: usize) -> Result<&Value> {
    match args.get(i) {
        Some(Arg::Val(value)) => Ok(value),
        _ => Err(failed("missing input")),
    }
}

fn number(view: &View, args: &[Arg], i: usize) -> Result<f64> {
    match value(args, i)? {
        Value::Number(n) => Ok(*n),
        other => Err(view.type_error("a number", other)),
    }
}

fn string(view: &View, args: &[Arg], i: usize) -> Result<Arc<str>> {
    match value(args, i)? {
        Value::String(s) => Ok(s.clone()),
        other => Err(view.type_error("a string", other)),
    }
}

fn patch(view: &View, args: &[Arg], i: usize) -> Result<usize> {
    match value(args, i)? {
        Value::Patch(id) => Ok(id.0 as usize),
        other => Err(view.type_error("a patch", other)),
    }
}

/// Runs the reporter `op` on its inputs. It reads the model through `view` and the
/// extension's settings and cache through `state`, and changes nothing a model can see.
pub(super) fn report(view: &View, state: &State, op: LandscapeOp, args: &[Arg]) -> Result<Value> {
    use LandscapeOp::*;
    let name = op.name();
    Ok(match op {
        CellSize => Value::Number(view.cell_size(state)?),
        Info => {
            let cell_size = view.cell_size(state)?;
            let pair =
                |name: &str, value: Value| Value::list(vec![Value::String(Arc::from(name)), value]);
            Value::list(vec![
                pair("implementation", Value::String(Arc::from("native-cpu"))),
                pair("cell-size", Value::Number(cell_size)),
                pair("nodata", Value::Number(state.nodata)),
                pair(
                    "boundary",
                    Value::String(Arc::from(match state.boundary {
                        Boundary::Open => "open",
                        Boundary::Closed => "closed",
                    })),
                ),
                pair("edge-estimates", Value::Boolean(state.edge_estimates)),
                pair("earth-curvature", Value::Boolean(state.earth_curvature)),
                pair(
                    "outlets",
                    Value::Number(
                        outlets_now(state, {
                            let t = *view.world.topology();
                            (t.width() as usize, t.height() as usize)
                        })
                        .len() as f64,
                    ),
                ),
            ])
        }
        Catchment => {
            let grid = view.grid(state)?;
            let elevation = view.column(var(args, 0, name)?);
            let cell = patch(view, args, 1)?;
            patch_set(hydro::catchment(&grid, &elevation, cell).map_err(failed)?)
        }
        CostPath => {
            let grid = view.grid(state)?;
            let distance = view.column(var(args, 0, name)?);
            let cell = patch(view, args, 1)?;
            let path = cost::cost_path(&grid, &distance, cell).map_err(failed)?;
            Value::list(
                path.into_iter()
                    .map(|c| Value::Patch(PatchId(c as u32)))
                    .collect(),
            )
        }
        Viewshed => {
            let grid = view.grid(state)?;
            let elevation = view.column(var(args, 0, name)?);
            let from = patch(view, args, 1)?;
            let eye = number(view, args, 2)?;
            let target = number(view, args, 3)?;
            let radius = number(view, args, 4)?;
            patch_set(
                sight::viewshed(&grid, &elevation, from, eye, target, radius).map_err(failed)?,
            )
        }
        Visible => {
            let grid = view.grid(state)?;
            let elevation = view.column(var(args, 0, name)?);
            let from = patch(view, args, 1)?;
            let to = patch(view, args, 2)?;
            let eye = number(view, args, 3)?;
            let target = number(view, args, 4)?;
            Value::Boolean(
                sight::visible(&grid, &elevation, from, to, eye, target).map_err(failed)?,
            )
        }
        StableDt => {
            let grid = view.grid(state)?;
            let depth = view.column(var(args, 0, name)?);
            let limit = number(view, args, 1)?;
            Value::Number(water::stable_dt(&grid, &depth, limit).map_err(failed)?)
        }
        WindRoseFrom => {
            let Value::List(list) = value(args, 0)? else {
                return Err(view.type_error("a list", value(args, 0)?));
            };
            let directions: Vec<f64> = list
                .to_vec()
                .iter()
                .map(|v| match v {
                    Value::Number(n) => Ok(*n),
                    other => Err(view.type_error("a number", other)),
                })
                .collect::<Result<_>>()?;
            let rose = Rose::from_directions(&directions).map_err(failed)?;
            Value::list(rose.0.into_iter().map(Value::Number).collect())
        }
        // What the last step reported: 0, or zeros, before there was one.
        LastWaterLost => Value::Number(state.last_water_lost),
        LastErosion => Value::list(
            state
                .last_erosion
                .iter()
                .map(|v| Value::Number(*v))
                .collect(),
        ),
        LastWind => Value::list(state.last_wind.iter().map(|v| Value::Number(*v)).collect()),
        EraSet => {
            let set = match state.era_set.clone() {
                Some(set) => Some(set),
                None => view.world(state)?.era_set.clone(),
            };
            Value::String(Arc::from(set.unwrap_or_default()))
        }
        Layers => {
            let world = view.world(state)?;
            Value::list(
                world
                    .layers
                    .iter()
                    .map(|l| Value::String(Arc::from(l.name.as_str())))
                    .collect(),
            )
        }
        LayerLines | LayerProperty => {
            let layer = string(view, args, 0)?;
            let property = match op {
                LayerProperty => Some(string(view, args, 1)?),
                _ => None,
            };
            let (_, loaded) = view.load(state, &layer)?;
            let LayerData::Lines(lines) = loaded.data else {
                return Err(failed(format!(
                    "the layer \"{layer}\" ({}) is not a layer of lines",
                    loaded.file
                )));
            };
            Value::list(
                lines
                    .iter()
                    .map(|line| match &property {
                        None => Value::list(
                            line.cells
                                .iter()
                                .map(|&c| Value::Patch(PatchId(c as u32)))
                                .collect(),
                        ),
                        // A line without the property reports "".
                        Some(property) => line
                            .properties
                            .iter()
                            .find(|(name, _)| **name == **property)
                            .map(|(_, cell)| cell_value(cell))
                            .unwrap_or_else(|| Value::String(Arc::from(""))),
                    })
                    .collect(),
            )
        }
        Series => {
            let layer = string(view, args, 0)?;
            let world = view.world(state)?;
            let set = state.era_set.clone();
            let loaded = world.load(&layer, set.as_deref()).map_err(failed)?;
            let LayerData::Rows { header, rows } = loaded.data else {
                return Err(failed(format!(
                    "the layer \"{layer}\" ({}) is not a series or a table",
                    loaded.file
                )));
            };
            let mut out = vec![Value::list(
                header
                    .iter()
                    .map(|h| Value::String(Arc::from(h.as_str())))
                    .collect(),
            )];
            out.extend(
                rows.iter()
                    .map(|row| Value::list(row.iter().map(cell_value).collect())),
            );
            Value::list(out)
        }
        SeriesTotal | SeriesYears => {
            let layer = string(view, args, 0)?;
            let world = view.world(state)?;
            let set = state.era_set.clone();
            let loaded = world.load(&layer, set.as_deref()).map_err(failed)?;
            let LayerData::Rows { header, rows } = loaded.data else {
                return Err(failed(format!(
                    "the layer \"{layer}\" ({}) is not a series or a table",
                    loaded.file
                )));
            };
            let file = loaded.file.clone();
            let in_layer = |e: String| failed(format!("the layer \"{layer}\" ({file}): {e}"));
            if op == SeriesYears {
                let (first, last) =
                    logos_geo::place::yearvalue::years(&header, &rows).map_err(in_layer)?;
                Value::list(vec![
                    Value::Number(first as f64),
                    Value::Number(last as f64),
                ])
            } else {
                let year = number(view, args, 1)?;
                if year.fract() != 0.0 || !(1.0..=9999.0).contains(&year) {
                    return Err(failed(format!("{name}: {year} is not a whole year")));
                }
                Value::Number(
                    logos_geo::place::yearvalue::year_total(&header, &rows, year as i32)
                        .map_err(in_layer)?,
                )
            }
        }
        WorldEra => {
            let world = view.world(state)?;
            Value::Number(world.era.ok_or_else(|| {
                failed("this world has no era: [landscape.world] in logos.toml gives none")
            })?)
        }
        LayerEra => {
            let layer = string(view, args, 0)?;
            let world = view.world(state)?;
            let set = state.era_set.clone();
            Value::Number(
                world
                    .era_of(&layer, set.as_deref())
                    .map_err(failed)?
                    .ok_or_else(|| {
                        failed(format!(
                            "\"{layer}\" has no one era: its layers' eras differ, or the \
                             world gives none"
                        ))
                    })?,
            )
        }
        LayerBasis | LayerConfidence => {
            let layer = string(view, args, 0)?;
            let world = view.world(state)?;
            let set = state.era_set.clone();
            let info = world.layer(&layer).map_err(failed)?;
            let variant = world.variant(info, set.as_deref()).map_err(failed)?;
            if op == LayerBasis {
                Value::String(Arc::from(variant.basis.unwrap_or_default()))
            } else {
                Value::Number(variant.confidence.ok_or_else(|| {
                    failed(format!(
                        "logos.toml records no confidence for the layer \"{layer}\""
                    ))
                })?)
            }
        }
        ErasMixed => {
            let world = view.world(state)?;
            let set = state.era_set.clone();
            Value::Boolean(world.eras_mixed(set.as_deref()).map_err(failed)?)
        }
        _ => unreachable!("{op:?} is a command"),
    })
}
