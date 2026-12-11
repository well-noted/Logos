//! The `gis` extension's primitives, run by the `logos-geo` crate.
//!
//! A model's GIS state, the world's envelope and transformation, the coordinate system and the
//! coverage thresholds, is a [`GisSpace`] for the model's world, made on the first `gis:`
//! primitive. Datasets, rasters, features and vertices are values of their own
//! ([`GisObject`]); envelopes and locations are lists of numbers, as in the extension. File
//! names are found in the model's folder ([`crate::Model::set_directory`]).
//!
//! What each primitive does is the extension's documentation and its observed behavior, as
//! `logos-geo` has them (`crates/logos-geo/tests/gis_match.rs` compares it with values
//! recorded from NetLogo 7.0.4, and `crates/logos-native-bridge/tests/gis.rs` the primitives
//! that make agents, datasets of agents, files and WMS pictures). Two differences are kept on
//! purpose: `gis:apply-raster` is a correct resample onto the patch grid, and
//! `gis:intersects?` with a dataset of overlapping polygons is answered feature by feature.
//!
//! How the extension makes agents of features, datasets of agents and files of datasets is from
//! research into its source (the facts, no code):
//!
//! - `gis:create-turtles-from-points` makes a turtle of the breed for each point of each feature
//!   (each point of a multipoint), and `gis:create-turtles-inside-polygon` as many as asked at
//!   random points inside a polygon feature. Each new turtle draws its color from the 14 base
//!   colors, heads 0 and goes to its point's place in the world; for a point outside the world
//!   it stays at the origin with nothing more set (NetLogo warns). Properties go into the
//!   variables of the same name (upper case, spaces as hyphens; the manual forms add pairs of a
//!   property and a variable), but for `breed`, `xcor` and `ycor`; a color may be a color's
//!   name, and `hidden?` "true", 1 or 0. The commands then run as `ask` runs them, with or
//!   without commands, for every turtle of the breed (from points) or every new turtle (inside
//!   a polygon).
//! - A random point inside a polygon takes three draws: one for a triangle, weighted by its
//!   area, two for the place in it. The extension's triangles are the Tinfour library's, which
//!   aren't reproduced: the draws stay in step with NetLogo's, the points differ.
//! - `gis:turtle-dataset` and `gis:link-dataset` take the agents' variables (and their breed's,
//!   when all share one) as properties: numbers and strings as they are, a breed by its name in
//!   lower case, anything else as Java writes it (`turtle 0`, `false`, `[1.0, 2.0]`). A link is
//!   a line from its first end to its second. `gis:patch-dataset` is a raster over the world,
//!   with no value where a patch's isn't a number.
//! - `gis:store-dataset` writes the files as `logos_geo::store` notes.
//! - `gis:import-wms-drawing` asks the server for the world's envelope at the drawing's size
//!   (from 50 to 2000 pixels each way), the query in `java.util.HashMap`'s order and characters
//!   other than letters, digits and a URI's punctuation escaped. NetLogo's request fails before
//!   it is sent when the address has an escape in it, and so does this one. The picture goes
//!   into the drawing at its top left corner, unscaled, as opaque as 255 less the transparency.
//! - `gis:apply-coverages` gets its patch variables as values in NetLogo 7.0.4, so it fails:
//!   the observer can't read a patch variable.
//! - The `gis:myworld-` primitives talk to the MyWorld GIS application on this computer's port
//!   8328. With nothing there they fail as NetLogo does; the native engine doesn't speak the
//!   application's protocol.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

use logos_geo::geo::Geometry;
use logos_geo::store::{Stored, store_dataset};
use logos_geo::{
    Crs, Envelope, Feature, GisSpace, Raster, SamplingMethod, ShapeType, Value as GeoValue,
    VectorDataset, vector,
};

use crate::code::{AgentVar, Node, Stmt};
use crate::eval::{Env, Error, Exec, Flow, Machine, Result};
use crate::rng::Draws;
use crate::value::{Agent, AgentKind, AgentSet, BreedId, Value, Who};
use crate::world::{DrawEvent, GisPath, TurtleVar};

use super::Prim;

/// A value of the gis extension.
pub enum GisObject {
    /// A vector dataset (`gis:load-dataset` of a shapefile or GeoJSON).
    Vector(Arc<VectorDataset>),
    /// A raster dataset; `gis:set-raster-value` and `gis:set-sampling-method` change it in
    /// place, as in the extension.
    Raster(Box<Mutex<Raster>>),
    /// One feature of a vector dataset, by its place in the dataset.
    Feature(Arc<VectorDataset>, usize),
    /// A point in GIS coordinates: a vertex of a feature, or a centroid.
    Vertex(f64, f64),
}

/// Two gis values are equal only if they are the same one, as in NetLogo.
impl PartialEq for GisObject {
    fn eq(&self, other: &GisObject) -> bool {
        std::ptr::eq(self, other)
    }
}

impl fmt::Debug for GisObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.type_name())
    }
}

impl GisObject {
    /// The kind of value, as `gis:type-of` reports it (VECTOR and RASTER from the extension's
    /// documentation; no recording has `gis:type-of`).
    pub fn type_name(&self) -> &'static str {
        match self {
            GisObject::Vector(_) => "VECTOR",
            GisObject::Raster(_) => "RASTER",
            GisObject::Feature(..) => "FEATURE",
            GisObject::Vertex(..) => "VERTEX",
        }
    }

    /// The value as `print` and `export-world` show it, in the extension's `{{gis:...}}` form:
    /// a dataset's kind and a space, nothing more (NetLogo 7.0.4, measured: points, lines,
    /// polygons and a raster alike, `tests/world_file_tables.rs`). The forms of a feature
    /// and a vertex are not checked against NetLogo's.
    pub fn display(&self) -> String {
        match self {
            GisObject::Vector(_) => "{{gis:VectorDataset }}".into(),
            GisObject::Raster(_) => "{{gis:RasterDataset }}".into(),
            GisObject::Feature(..) => "{{gis:VectorFeature}}".into(),
            GisObject::Vertex(..) => "{{gis:Vertex}}".into(),
        }
    }
}

/// A `gis:` primitive the engine runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GisOp {
    LoadCoordinateSystem,
    LoadDataset,
    SetTransformation,
    SetTransformationDs,
    SetWorldEnvelope,
    SetWorldEnvelopeDs,
    WorldEnvelope,
    EnvelopeOf,
    EnvelopeUnionOf,
    TypeOf,
    ShapeTypeOf,
    PropertyNames,
    FeatureListOf,
    PropertyValue,
    VertexListsOf,
    LocationOf,
    CentroidOf,
    ProjectLatLon,
    FindFeatures,
    FindOneFeature,
    FindLessThan,
    FindGreaterThan,
    FindRange,
    PropertyMinimum,
    PropertyMaximum,
    RelationshipOf,
    Intersects,
    Contains,
    ContainedBy,
    HaveRelationship,
    Intersecting,
    CoverageMinimumThreshold,
    CoverageMaximumThreshold,
    SetCoverageMinimumThreshold,
    SetCoverageMaximumThreshold,
    ApplyCoverage,
    WidthOf,
    HeightOf,
    MinimumOf,
    MaximumOf,
    RasterValue,
    SetRasterValue,
    SamplingMethodOf,
    SetSamplingMethod,
    RasterSample,
    ApplyRaster,
    Resample,
    Convolve,
    CreateRaster,
    DrawingColor,
    SetDrawingColor,
    Draw,
    Fill,
    Paint,
    SetCoordinateSystem,
    ProjectLatLonFromEllipsoid,
    RasterWorldEnvelope,
    StoreDataset,
    TurtleDataset,
    LinkDataset,
    PatchDataset,
    SetPropertyValue,
    CreateTurtlesFromPoints,
    CreateTurtlesFromPointsManual,
    CreateTurtlesInsidePolygon,
    CreateTurtlesInsidePolygonManual,
    RandomPointInside,
    ApplyCoverages,
    ImportWmsDrawing,
    MyworldLayers,
    MyworldGetDataset,
    MyworldSendDataset,
}

/// The primitives by name.
const NAMES: &[(&str, GisOp)] = &[
    ("gis:load-coordinate-system", GisOp::LoadCoordinateSystem),
    ("gis:load-dataset", GisOp::LoadDataset),
    ("gis:set-transformation", GisOp::SetTransformation),
    ("gis:set-transformation-ds", GisOp::SetTransformationDs),
    ("gis:set-world-envelope", GisOp::SetWorldEnvelope),
    ("gis:set-world-envelope-ds", GisOp::SetWorldEnvelopeDs),
    ("gis:world-envelope", GisOp::WorldEnvelope),
    ("gis:envelope-of", GisOp::EnvelopeOf),
    ("gis:envelope-union-of", GisOp::EnvelopeUnionOf),
    ("gis:type-of", GisOp::TypeOf),
    ("gis:shape-type-of", GisOp::ShapeTypeOf),
    ("gis:property-names", GisOp::PropertyNames),
    ("gis:feature-list-of", GisOp::FeatureListOf),
    ("gis:property-value", GisOp::PropertyValue),
    ("gis:vertex-lists-of", GisOp::VertexListsOf),
    ("gis:location-of", GisOp::LocationOf),
    ("gis:centroid-of", GisOp::CentroidOf),
    ("gis:project-lat-lon", GisOp::ProjectLatLon),
    ("gis:find-features", GisOp::FindFeatures),
    ("gis:find-one-feature", GisOp::FindOneFeature),
    ("gis:find-less-than", GisOp::FindLessThan),
    ("gis:find-greater-than", GisOp::FindGreaterThan),
    ("gis:find-range", GisOp::FindRange),
    ("gis:property-minimum", GisOp::PropertyMinimum),
    ("gis:property-maximum", GisOp::PropertyMaximum),
    ("gis:relationship-of", GisOp::RelationshipOf),
    ("gis:intersects?", GisOp::Intersects),
    ("gis:contains?", GisOp::Contains),
    ("gis:contained-by?", GisOp::ContainedBy),
    ("gis:have-relationship?", GisOp::HaveRelationship),
    ("gis:intersecting", GisOp::Intersecting),
    (
        "gis:coverage-minimum-threshold",
        GisOp::CoverageMinimumThreshold,
    ),
    (
        "gis:coverage-maximum-threshold",
        GisOp::CoverageMaximumThreshold,
    ),
    (
        "gis:set-coverage-minimum-threshold",
        GisOp::SetCoverageMinimumThreshold,
    ),
    (
        "gis:set-coverage-maximum-threshold",
        GisOp::SetCoverageMaximumThreshold,
    ),
    ("gis:apply-coverage", GisOp::ApplyCoverage),
    ("gis:width-of", GisOp::WidthOf),
    ("gis:height-of", GisOp::HeightOf),
    ("gis:minimum-of", GisOp::MinimumOf),
    ("gis:maximum-of", GisOp::MaximumOf),
    ("gis:raster-value", GisOp::RasterValue),
    ("gis:set-raster-value", GisOp::SetRasterValue),
    ("gis:sampling-method-of", GisOp::SamplingMethodOf),
    ("gis:set-sampling-method", GisOp::SetSamplingMethod),
    ("gis:raster-sample", GisOp::RasterSample),
    ("gis:apply-raster", GisOp::ApplyRaster),
    ("gis:resample", GisOp::Resample),
    ("gis:convolve", GisOp::Convolve),
    ("gis:create-raster", GisOp::CreateRaster),
    ("gis:drawing-color", GisOp::DrawingColor),
    ("gis:set-drawing-color", GisOp::SetDrawingColor),
    ("gis:draw", GisOp::Draw),
    ("gis:fill", GisOp::Fill),
    ("gis:paint", GisOp::Paint),
    ("gis:set-coordinate-system", GisOp::SetCoordinateSystem),
    (
        "gis:project-lat-lon-from-ellipsoid",
        GisOp::ProjectLatLonFromEllipsoid,
    ),
    ("gis:raster-world-envelope", GisOp::RasterWorldEnvelope),
    ("gis:store-dataset", GisOp::StoreDataset),
    ("gis:turtle-dataset", GisOp::TurtleDataset),
    ("gis:link-dataset", GisOp::LinkDataset),
    ("gis:patch-dataset", GisOp::PatchDataset),
    ("gis:set-property-value", GisOp::SetPropertyValue),
    (
        "gis:create-turtles-from-points",
        GisOp::CreateTurtlesFromPoints,
    ),
    (
        "gis:create-turtles-from-points-manual",
        GisOp::CreateTurtlesFromPointsManual,
    ),
    (
        "gis:create-turtles-inside-polygon",
        GisOp::CreateTurtlesInsidePolygon,
    ),
    (
        "gis:create-turtles-inside-polygon-manual",
        GisOp::CreateTurtlesInsidePolygonManual,
    ),
    ("gis:random-point-inside", GisOp::RandomPointInside),
    ("gis:apply-coverages", GisOp::ApplyCoverages),
    ("gis:import-wms-drawing", GisOp::ImportWmsDrawing),
    ("gis:myworld-layers", GisOp::MyworldLayers),
    ("gis:myworld-get-dataset", GisOp::MyworldGetDataset),
    ("gis:myworld-send-dataset", GisOp::MyworldSendDataset),
];

impl GisOp {
    /// The `gis:` primitive with this name (lower case), if the engine has it.
    pub fn from_name(name: &str) -> Option<GisOp> {
        NAMES.iter().find(|(n, _)| *n == name).map(|(_, op)| *op)
    }

    /// The name, upper case as NetLogo writes it in messages.
    pub fn name(self) -> String {
        NAMES
            .iter()
            .find(|(_, op)| *op == self)
            .map(|(n, _)| n.to_ascii_uppercase())
            .unwrap_or_default()
    }

    /// Whether it is a command (the others report a value).
    pub fn is_command(self) -> bool {
        use GisOp::*;
        matches!(
            self,
            LoadCoordinateSystem
                | SetTransformation
                | SetTransformationDs
                | SetWorldEnvelope
                | SetWorldEnvelopeDs
                | SetCoverageMinimumThreshold
                | SetCoverageMaximumThreshold
                | ApplyCoverage
                | SetRasterValue
                | SetSamplingMethod
                | ApplyRaster
                | SetDrawingColor
                | Draw
                | Fill
                | Paint
                | SetCoordinateSystem
                | StoreDataset
                | SetPropertyValue
                | CreateTurtlesFromPoints
                | CreateTurtlesFromPointsManual
                | CreateTurtlesInsidePolygon
                | CreateTurtlesInsidePolygonManual
                | ApplyCoverages
                | ImportWmsDrawing
                | MyworldSendDataset
        )
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The extension's errors read "Extension exception: ...".
fn failed(e: impl fmt::Display) -> Error {
    Error::runtime(format!("Extension exception: {e}"))
}

fn gis_value(object: GisObject) -> Value {
    Value::Gis(Arc::new(object))
}

fn envelope_value(e: Envelope) -> Value {
    Value::list(e.to_list().into_iter().map(Value::Number).collect())
}

fn location_value(point: Option<(f64, f64)>) -> Value {
    match point {
        Some((x, y)) => Value::list(vec![Value::Number(x), Value::Number(y)]),
        None => Value::list(Vec::new()),
    }
}

/// A property value as the extension reports it; an empty field is an empty string.
fn property(v: &GeoValue) -> Value {
    match v {
        GeoValue::Number(n) => Value::Number(*n),
        GeoValue::Text(s) => Value::string(s),
        GeoValue::Bool(b) => Value::Boolean(*b),
        GeoValue::Missing => Value::string(""),
    }
}

/// What a relationship primitive compares: a geometry, or a whole vector dataset.
enum Shape {
    Geometry(Geometry<f64>),
    Dataset(Arc<VectorDataset>),
}

impl Machine<'_> {
    /// The model's GIS state, made for its world on first use.
    fn gis(&mut self) -> &mut GisSpace {
        let t = *self.world.topology();
        self.io.gis.get_or_insert_with(|| {
            GisSpace::new(logos_geo::World::new(
                t.min_pxcor,
                t.max_pxcor,
                t.min_pycor,
                t.max_pycor,
            ))
        })
    }

    fn gis_arg(&mut self, prim: Prim, args: &[Node], i: usize, env: Env) -> Result<Arc<GisObject>> {
        match self.arg(args, i, env)? {
            Value::Gis(g) => Ok(g),
            other => Err(self.type_error(prim, "a gis value", &other)),
        }
    }

    fn vector_arg(
        &mut self,
        prim: Prim,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<Arc<VectorDataset>> {
        match &*self.gis_arg(prim, args, i, env)? {
            GisObject::Vector(d) => Ok(d.clone()),
            other => Err(failed(format!(
                "not a VectorDataset: {}",
                other.type_name()
            ))),
        }
    }

    fn feature_arg(
        &mut self,
        prim: Prim,
        args: &[Node],
        i: usize,
        env: Env,
    ) -> Result<(Arc<VectorDataset>, usize)> {
        match &*self.gis_arg(prim, args, i, env)? {
            GisObject::Feature(d, k) => Ok((d.clone(), *k)),
            other => Err(failed(format!(
                "not a VectorFeature: {}",
                other.type_name()
            ))),
        }
    }

    /// A raster input, and what to do with it.
    fn with_raster<T>(
        &mut self,
        prim: Prim,
        args: &[Node],
        i: usize,
        env: Env,
        f: impl FnOnce(&mut Self, &mut Raster) -> Result<T>,
    ) -> Result<T> {
        let g = self.gis_arg(prim, args, i, env)?;
        let GisObject::Raster(r) = &*g else {
            return Err(failed(format!("not a RasterDataset: {}", g.type_name())));
        };
        let mut r = lock(r);
        f(self, &mut r)
    }

    fn envelope_arg(&mut self, prim: Prim, args: &[Node], i: usize, env: Env) -> Result<Envelope> {
        let list = self.list_arg(prim, args, i, env)?;
        self.envelope_of_list(prim, &list.to_vec())
    }

    fn envelope_of_list(&self, prim: Prim, list: &[Value]) -> Result<Envelope> {
        let numbers: Vec<f64> = list
            .iter()
            .map(|v| self.number_of(prim, v))
            .collect::<Result<_>>()?;
        match <[f64; 4]>::try_from(numbers) {
            Ok(four) => Ok(Envelope::from_list(four)),
            Err(_) => Err(failed("an envelope is a list of four numbers")),
        }
    }

    /// A string input that names a property, or a value to compare with one.
    fn property_arg(&mut self, prim: Prim, args: &[Node], i: usize, env: Env) -> Result<GeoValue> {
        match self.arg(args, i, env)? {
            Value::Number(n) => Ok(GeoValue::Number(n)),
            Value::String(s) => Ok(GeoValue::Text(s.to_string())),
            Value::Boolean(b) => Ok(GeoValue::Bool(b)),
            other => Err(self.type_error(prim, "a number or string", &other)),
        }
    }

    /// A patch variable input, as `gis:apply-coverage` and `gis:apply-raster` name one.
    fn patch_variable(
        &self,
        prim: Prim,
        args: &[Node],
        i: usize,
    ) -> Result<crate::world::PatchVar> {
        match args.get(i) {
            Some(Node::Var(AgentVar::Patch(var))) => Ok(*var),
            _ => Err(Error::runtime(format!(
                "{} expected a patch variable",
                prim.name()
            ))),
        }
    }

    /// The geometry a relationship primitive or `gis:envelope-of` takes from a value.
    fn shape_of(&mut self, v: &Value) -> Result<Shape> {
        Ok(match v {
            Value::Gis(g) => match &**g {
                GisObject::Vector(d) => Shape::Dataset(d.clone()),
                GisObject::Feature(d, k) => Shape::Geometry(d.features[*k].geometry.clone()),
                GisObject::Vertex(x, y) => {
                    Shape::Geometry(Geometry::Point(logos_geo::geo::Point::new(*x, *y)))
                }
                GisObject::Raster(_) => {
                    return Err(failed("a RasterDataset has no geometry"));
                }
            },
            Value::Turtle(w) => {
                let (x, y) = self
                    .world
                    .turtle_xy(*w)
                    .ok_or_else(|| Error::runtime("That turtle is dead."))?;
                Shape::Geometry(self.gis().turtle_geometry(x, y).map_err(failed)?)
            }
            Value::Patch(p) => {
                let (x, y) = self.world.topology().patch_coords(*p);
                Shape::Geometry(self.gis().patch_geometry(x, y).map_err(failed)?)
            }
            Value::Link(k) => {
                let ends = (self.world.turtle_xy(k.end1), self.world.turtle_xy(k.end2));
                let (Some(from), Some(to)) = ends else {
                    return Err(Error::runtime("That link is dead."));
                };
                Shape::Geometry(self.gis().link_geometry(from, to).map_err(failed)?)
            }
            other => {
                return Err(failed(format!(
                    "not a gis value or an agent: {}",
                    crate::dump::dump(self.world, other, true)
                )));
            }
        })
    }

    fn geometry_arg(&mut self, args: &[Node], i: usize, env: Env) -> Result<Geometry<f64>> {
        let v = self.arg(args, i, env)?;
        match self.shape_of(&v)? {
            Shape::Geometry(g) => Ok(g),
            Shape::Dataset(_) => Err(failed("expected a feature, not a whole dataset")),
        }
    }

    pub(crate) fn exec_gis(&mut self, op: GisOp, args: &[Node], env: Env) -> Exec {
        let prim = Prim::Gis(op);
        match op {
            GisOp::SetDrawingColor => {
                let color = self.arg(args, 0, env)?;
                self.io.gis_color = Some(color);
            }
            GisOp::Draw | GisOp::Fill => {
                let data = self.gis_arg(prim, args, 0, env)?;
                let width = self.number_arg(prim, args, 1, env)?;
                let geometries: Vec<Geometry<f64>> = match &*data {
                    GisObject::Vector(d) => d.features.iter().map(|f| f.geometry.clone()).collect(),
                    GisObject::Feature(d, k) => vec![d.features[*k].geometry.clone()],
                    _ => return Err(failed("not a VectorDataset or a VectorFeature")),
                };
                let t = *self.gis().transformation().map_err(failed)?;
                let mut paths = Vec::new();
                let mut points = Vec::new();
                for g in &geometries {
                    shapes_of(g, &|x, y| t.to_netlogo(x, y), &mut paths, &mut points);
                }
                let fill = op == GisOp::Fill;
                if fill {
                    // A filled line has no area.
                    paths.retain(|(_, closed)| *closed);
                }
                let color = self.io.gis_color.clone().unwrap_or(Value::ZERO);
                self.world.draw(DrawEvent::Shapes {
                    paths,
                    points,
                    color,
                    width,
                    fill,
                });
            }
            GisOp::Paint => {
                let data = self.gis_arg(prim, args, 0, env)?;
                let transparency = self.number_arg(prim, args, 1, env)?;
                let GisObject::Raster(r) = &*data else {
                    return Err(failed("not a RasterDataset"));
                };
                let raster = lock(r).clone();
                let t = *self.gis().transformation().map_err(failed)?;
                let event = painted(&raster, transparency, &|x, y| t.to_netlogo(x, y))?;
                self.world.draw(event);
            }
            GisOp::LoadCoordinateSystem => {
                let name = self.string_arg(prim, args, 0, env)?;
                let path = self.path(&name);
                let wkt = logos_platform_fs::read_to_string(&path)
                    .map_err(|e| failed(format!("cannot read {}: {e}", path.display())))?;
                self.gis().crs = Some(Crs::from_wkt(&wkt).map_err(failed)?);
            }
            GisOp::SetTransformation | GisOp::SetTransformationDs => {
                let gis = self.envelope_arg(prim, args, 0, env)?;
                let netlogo = self.envelope_arg(prim, args, 1, env)?;
                let space = self.gis();
                if op == GisOp::SetTransformation {
                    space.set_transformation(gis, netlogo)
                } else {
                    space.set_transformation_ds(gis, netlogo)
                }
                .map_err(failed)?;
            }
            GisOp::SetWorldEnvelope | GisOp::SetWorldEnvelopeDs => {
                let gis = self.envelope_arg(prim, args, 0, env)?;
                let space = self.gis();
                if op == GisOp::SetWorldEnvelope {
                    space.set_world_envelope(gis)
                } else {
                    space.set_world_envelope_ds(gis)
                }
                .map_err(failed)?;
            }
            GisOp::SetCoverageMinimumThreshold => {
                let n = self.number_arg(prim, args, 0, env)?;
                self.gis().coverage_minimum_threshold = n;
            }
            GisOp::SetCoverageMaximumThreshold => {
                let n = self.number_arg(prim, args, 0, env)?;
                self.gis().coverage_maximum_threshold = n;
            }
            GisOp::ApplyCoverage => {
                let dataset = self.vector_arg(prim, args, 0, env)?;
                let name = self.string_arg(prim, args, 1, env)?;
                let var = self.patch_variable(prim, args, 2)?;
                let values = self.gis().apply_coverage(&dataset, &name).map_err(failed)?;
                self.set_patches(var, values.iter().map(property))?;
            }
            GisOp::ApplyRaster => {
                let var = self.patch_variable(prim, args, 1)?;
                let values = self.with_raster(prim, args, 0, env, |m, r| {
                    m.gis().apply_raster(r).map_err(failed)
                })?;
                self.set_patches(var, values.into_iter().map(Value::Number))?;
            }
            GisOp::SetRasterValue => {
                let x = self.number_arg(prim, args, 1, env)?;
                let y = self.number_arg(prim, args, 2, env)?;
                let value = self.number_arg(prim, args, 3, env)?;
                self.with_raster(prim, args, 0, env, |_, r| {
                    r.set_value(x as i64, y as i64, value).map_err(failed)
                })?;
            }
            GisOp::SetSamplingMethod => {
                let name = self.string_arg(prim, args, 1, env)?;
                let method = SamplingMethod::from_name(&name)
                    .ok_or_else(|| failed(format!("unknown sampling method: {name}")))?;
                self.with_raster(prim, args, 0, env, |_, r| {
                    r.sampling_method = method;
                    Ok(())
                })?;
            }
            GisOp::SetCoordinateSystem => {
                let wkt = match self.arg(args, 0, env)? {
                    Value::String(s) => s.to_string(),
                    Value::List(list) => wkt_of_list(&list.to_vec())?,
                    other => return Err(self.type_error(prim, "a string or list", &other)),
                };
                self.gis().crs = Some(Crs::from_wkt(&wkt).map_err(failed)?);
            }
            GisOp::StoreDataset => {
                let data = self.gis_arg(prim, args, 0, env)?;
                let name = self.string_arg(prim, args, 1, env)?;
                let path = self.path(&name).to_string_lossy().into_owned();
                let crs = self.gis().crs.clone();
                let date = dbase_date();
                match &*data {
                    GisObject::Vector(d) => {
                        store_dataset(Stored::Vector(d), &path, crs.as_ref(), date)
                    }
                    GisObject::Raster(r) => {
                        store_dataset(Stored::Raster(&lock(r)), &path, crs.as_ref(), date)
                    }
                    other => return Err(failed(format!("not a dataset {}", other.display()))),
                }
                .map_err(failed)?;
            }
            GisOp::SetPropertyValue => {
                let (d, k) = self.feature_arg(prim, args, 0, env)?;
                let key = self.string_arg(prim, args, 1, env)?.to_uppercase();
                let Some(column) = d.property_index(&key) else {
                    return Err(failed(format!("feature does not have property '{key}'")));
                };
                // A value takes the place of one of its kind only.
                let current = d.features[k].property(column);
                let value = match self.arg(args, 2, env)? {
                    Value::String(s) if matches!(current, Some(GeoValue::Text(_))) => {
                        GeoValue::Text(s.to_string())
                    }
                    Value::String(_) => {
                        return Err(failed("Tried to set a string property to a number value"));
                    }
                    Value::Number(n) if matches!(current, Some(GeoValue::Number(_))) => {
                        GeoValue::Number(n)
                    }
                    Value::Number(_) => {
                        return Err(failed("Tried to set a numeric property to a string value"));
                    }
                    other => return Err(self.type_error(prim, "a number or string", &other)),
                };
                d.features[k].set_property(column, value);
            }
            GisOp::CreateTurtlesFromPoints | GisOp::CreateTurtlesFromPointsManual => {
                self.turtles_from_points(op, args, env)?;
            }
            GisOp::CreateTurtlesInsidePolygon | GisOp::CreateTurtlesInsidePolygonManual => {
                self.turtles_inside_polygon(op, args, env)?;
            }
            GisOp::ApplyCoverages => {
                self.vector_arg(prim, args, 0, env)?;
                let properties = self.list_arg(prim, args, 1, env)?;
                if properties.len() + 2 != args.len() {
                    return Err(failed(
                        "number of properties must match the number of patch variables",
                    ));
                }
                // The variables come as their values, which the observer can't read; a patch's
                // or a turtle's can, but the extension then fails to use them as variables.
                for i in 2..args.len() {
                    self.arg(args, i, env)?;
                }
                return Err(failed(
                    "gis:apply-coverages gets values in place of patch variables",
                ));
            }
            GisOp::ImportWmsDrawing => self.import_wms_drawing(args, env)?,
            GisOp::MyworldSendDataset => return Err(myworld()),
            _ => {
                return Err(Error::runtime(format!(
                    "{} is a reporter, not a command",
                    op.name()
                )));
            }
        }
        Ok(Flow::Next)
    }

    /// Sets a patch variable of every patch, in `sort patches` order (top row first, left to
    /// right), as `logos-geo` gives the values.
    fn set_patches(
        &mut self,
        var: crate::world::PatchVar,
        values: impl Iterator<Item = Value>,
    ) -> Result<()> {
        let t = *self.world.topology();
        let coords = (t.min_pycor..=t.max_pycor)
            .rev()
            .flat_map(move |y| (t.min_pxcor..=t.max_pxcor).map(move |x| (x, y)));
        for ((x, y), value) in coords.zip(values) {
            let id = t.patch_id(x, y).expect("a patch of the world");
            self.world.set_patch(id, var, value)?;
        }
        Ok(())
    }

    pub(crate) fn eval_gis(&mut self, op: GisOp, args: &[Node], env: Env) -> Result<Value> {
        let prim = Prim::Gis(op);
        Ok(match op {
            GisOp::DrawingColor => self.io.gis_color.clone().unwrap_or(Value::ZERO),
            GisOp::LoadDataset => {
                let name = self.string_arg(prim, args, 0, env)?;
                let path = self.path(&name);
                let crs = self.gis().crs.clone();
                match logos_geo::load_dataset(&path, crs.as_ref()).map_err(failed)? {
                    logos_geo::Dataset::Vector(d) => gis_value(GisObject::Vector(Arc::new(d))),
                    logos_geo::Dataset::Raster(r) => {
                        gis_value(GisObject::Raster(Box::new(Mutex::new(r))))
                    }
                }
            }
            GisOp::WorldEnvelope => envelope_value(self.gis().world_envelope().map_err(failed)?),
            GisOp::EnvelopeOf => {
                let v = self.arg(args, 0, env)?;
                envelope_value(match &v {
                    Value::Gis(g) => match &**g {
                        GisObject::Vector(d) => d.envelope(),
                        GisObject::Raster(r) => lock(r).envelope,
                        GisObject::Feature(d, k) => Envelope::of(&d.features[*k].geometry),
                        GisObject::Vertex(x, y) => Envelope::new(*x, *x, *y, *y),
                    },
                    Value::Patch(p) => {
                        let (x, y) = self.world.topology().patch_coords(*p);
                        self.gis().patch_envelope(x, y).map_err(failed)?
                    }
                    other => match self.shape_of(other)? {
                        Shape::Geometry(g) => Envelope::of(&g),
                        Shape::Dataset(d) => d.envelope(),
                    },
                })
            }
            GisOp::EnvelopeUnionOf => {
                let mut union = Envelope::empty();
                for i in 0..args.len() {
                    union = union.union(self.envelope_arg(prim, args, i, env)?);
                }
                envelope_value(union)
            }
            GisOp::TypeOf => {
                let g = self.gis_arg(prim, args, 0, env)?;
                Value::string(g.type_name())
            }
            GisOp::ShapeTypeOf => {
                let d = self.vector_arg(prim, args, 0, env)?;
                Value::string(d.shape_type.name())
            }
            GisOp::PropertyNames => {
                let d = self.vector_arg(prim, args, 0, env)?;
                Value::list(d.property_names.iter().map(|n| Value::string(n)).collect())
            }
            GisOp::FeatureListOf => {
                let d = self.vector_arg(prim, args, 0, env)?;
                Value::list(
                    (0..d.features.len())
                        .map(|k| gis_value(GisObject::Feature(d.clone(), k)))
                        .collect(),
                )
            }
            GisOp::PropertyValue => {
                let (d, k) = self.feature_arg(prim, args, 0, env)?;
                let name = self.string_arg(prim, args, 1, env)?;
                match d.property_value(k, &name) {
                    Some(v) => property(&v),
                    None => return Err(failed(format!("no property named {name}"))),
                }
            }
            GisOp::VertexListsOf => {
                let (d, k) = self.feature_arg(prim, args, 0, env)?;
                Value::list(
                    d.vertex_lists(k)
                        .into_iter()
                        .map(|list| {
                            Value::list(
                                list.into_iter()
                                    .map(|(x, y)| gis_value(GisObject::Vertex(x, y)))
                                    .collect(),
                            )
                        })
                        .collect(),
                )
            }
            GisOp::LocationOf => {
                let g = self.gis_arg(prim, args, 0, env)?;
                let GisObject::Vertex(x, y) = *g else {
                    return Err(failed(format!("not a Vertex: {}", g.type_name())));
                };
                location_value(self.gis().location_of(x, y).map_err(failed)?)
            }
            GisOp::CentroidOf => {
                let (d, k) = self.feature_arg(prim, args, 0, env)?;
                let (x, y) = d
                    .centroid(k)
                    .ok_or_else(|| failed("the feature has no centroid"))?;
                gis_value(GisObject::Vertex(x, y))
            }
            GisOp::ProjectLatLon => {
                let lat = self.number_arg(prim, args, 0, env)?;
                let lon = self.number_arg(prim, args, 1, env)?;
                location_value(self.gis().project_lat_lon(lat, lon).map_err(failed)?)
            }
            GisOp::FindFeatures
            | GisOp::FindOneFeature
            | GisOp::FindLessThan
            | GisOp::FindGreaterThan
            | GisOp::FindRange => {
                let d = self.vector_arg(prim, args, 0, env)?;
                let name = self.string_arg(prim, args, 1, env)?;
                let value = self.property_arg(prim, args, 2, env)?;
                let found = match op {
                    GisOp::FindFeatures => d.find_features(&name, &value),
                    GisOp::FindOneFeature => d
                        .find_one_feature(&name, &value)
                        .map(|k| k.into_iter().collect()),
                    GisOp::FindLessThan => d.find_less_than(&name, &value),
                    GisOp::FindGreaterThan => d.find_greater_than(&name, &value),
                    _ => {
                        let max = self.property_arg(prim, args, 3, env)?;
                        d.find_range(&name, &value, &max)
                    }
                }
                .map_err(failed)?;
                let mut features = found
                    .into_iter()
                    .map(|k| gis_value(GisObject::Feature(d.clone(), k)));
                if op == GisOp::FindOneFeature {
                    features.next().unwrap_or(Value::Nobody)
                } else {
                    Value::list(features.collect())
                }
            }
            GisOp::PropertyMinimum | GisOp::PropertyMaximum => {
                let d = self.vector_arg(prim, args, 0, env)?;
                let name = self.string_arg(prim, args, 1, env)?;
                let found = if op == GisOp::PropertyMinimum {
                    d.property_minimum(&name)
                } else {
                    d.property_maximum(&name)
                }
                .map_err(failed)?;
                Value::Number(found.ok_or_else(|| failed(format!("no numbers in {name}")))?)
            }
            GisOp::RelationshipOf => {
                let a = self.geometry_arg(args, 0, env)?;
                let b = self.geometry_arg(args, 1, env)?;
                Value::string(&vector::relationship(&a, &b))
            }
            GisOp::Intersects => {
                let a = self.arg(args, 0, env)?;
                let b = self.arg(args, 1, env)?;
                let (a, b) = (self.shape_of(&a)?, self.shape_of(&b)?);
                Value::Boolean(match (a, b) {
                    (Shape::Geometry(a), Shape::Geometry(b)) => vector::intersects(&a, &b),
                    (Shape::Dataset(d), Shape::Geometry(g))
                    | (Shape::Geometry(g), Shape::Dataset(d)) => d.intersects(&g),
                    (Shape::Dataset(a), Shape::Dataset(b)) => {
                        b.features.iter().any(|f| a.intersects(&f.geometry))
                    }
                })
            }
            GisOp::Contains | GisOp::ContainedBy => {
                let a = self.geometry_arg(args, 0, env)?;
                let b = self.geometry_arg(args, 1, env)?;
                Value::Boolean(if op == GisOp::Contains {
                    vector::contains(&a, &b)
                } else {
                    vector::contained_by(&a, &b)
                })
            }
            GisOp::HaveRelationship => {
                let a = self.geometry_arg(args, 0, env)?;
                let b = self.geometry_arg(args, 1, env)?;
                let pattern = self.string_arg(prim, args, 2, env)?;
                Value::Boolean(vector::have_relationship(&a, &b, &pattern).map_err(failed)?)
            }
            GisOp::Intersecting => {
                // `patches gis:intersecting data`: the patches of the set that the data meets.
                let set = self.agentset_arg(prim, args, 0, env)?;
                if set.kind() != AgentKind::Patches {
                    return Err(self.type_error(prim, "a patch agentset", &Value::AgentSet(set)));
                }
                let data = self.arg(args, 1, env)?;
                let found = match self.shape_of(&data)? {
                    Shape::Geometry(g) => self.gis().intersecting_patches(&g),
                    Shape::Dataset(d) => self.gis().patches_intersecting_dataset(&d),
                }
                .map_err(failed)?;
                let t = *self.world.topology();
                let members = self.world.members(&set);
                let found: Vec<Agent> = found
                    .into_iter()
                    .filter_map(|(x, y)| t.patch_id(x, y))
                    .map(Agent::Patch)
                    .filter(|a| members.contains(a))
                    .collect();
                Value::AgentSet(super::agents::fixed_set(AgentKind::Patches, found))
            }
            GisOp::CoverageMinimumThreshold => Value::Number(self.gis().coverage_minimum_threshold),
            GisOp::CoverageMaximumThreshold => Value::Number(self.gis().coverage_maximum_threshold),
            GisOp::WidthOf => {
                self.with_raster(prim, args, 0, env, |_, r| Ok(Value::Number(r.width as f64)))?
            }
            GisOp::HeightOf => self.with_raster(prim, args, 0, env, |_, r| {
                Ok(Value::Number(r.height as f64))
            })?,
            GisOp::MinimumOf | GisOp::MaximumOf => {
                self.with_raster(prim, args, 0, env, |_, r| {
                    let found = if op == GisOp::MinimumOf {
                        r.minimum()
                    } else {
                        r.maximum()
                    };
                    found
                        .map(Value::Number)
                        .ok_or_else(|| failed("the raster has no values"))
                })?
            }
            GisOp::RasterValue => {
                let x = self.number_arg(prim, args, 1, env)?;
                let y = self.number_arg(prim, args, 2, env)?;
                self.with_raster(prim, args, 0, env, |_, r| {
                    r.value(x as i64, y as i64)
                        .map(Value::Number)
                        .ok_or_else(|| failed("Coordinate out of bounds!"))
                })?
            }
            GisOp::SamplingMethodOf => self.with_raster(prim, args, 0, env, |_, r| {
                Ok(Value::string(r.sampling_method.name()))
            })?,
            GisOp::RasterSample => {
                let at = self.arg(args, 1, env)?;
                let sample = self.with_raster(prim, args, 0, env, |m, r| match &at {
                    Value::Turtle(w) => {
                        let (x, y) = m
                            .world
                            .turtle_xy(*w)
                            .ok_or_else(|| Error::runtime("That turtle is dead."))?;
                        m.gis().raster_sample_point(r, x, y).map_err(failed)
                    }
                    Value::Patch(p) => {
                        let (x, y) = m.world.topology().patch_coords(*p);
                        m.gis().raster_sample_patch(r, x, y).map_err(failed)
                    }
                    Value::List(list) => {
                        let area = m.envelope_of_list(prim, &list.to_vec())?;
                        Ok(r.sample_area(area))
                    }
                    other => Err(m.type_error(prim, "a turtle, a patch or an envelope", other)),
                })?;
                Value::Number(sample)
            }
            GisOp::Resample => {
                let envelope = self.envelope_arg(prim, args, 1, env)?;
                let width = self.number_arg(prim, args, 2, env)?;
                let height = self.number_arg(prim, args, 3, env)?;
                let resampled = self.with_raster(prim, args, 0, env, |_, r| {
                    let method = r.sampling_method;
                    r.resample(envelope, width as usize, height as usize, method)
                        .map_err(failed)
                })?;
                gis_value(GisObject::Raster(Box::new(Mutex::new(resampled))))
            }
            GisOp::Convolve => {
                let rows = self.number_arg(prim, args, 1, env)?;
                let cols = self.number_arg(prim, args, 2, env)?;
                let kernel = self.list_arg(prim, args, 3, env)?;
                let kernel: Vec<f64> = kernel
                    .iter()
                    .map(|v| self.number_of(prim, v))
                    .collect::<Result<_>>()?;
                let key_col = self.number_arg(prim, args, 4, env)?;
                let key_row = self.number_arg(prim, args, 5, env)?;
                let convolved = self.with_raster(prim, args, 0, env, |_, r| {
                    r.convolve(
                        rows as usize,
                        cols as usize,
                        &kernel,
                        key_col as usize,
                        key_row as usize,
                    )
                    .map_err(failed)
                })?;
                gis_value(GisObject::Raster(Box::new(Mutex::new(convolved))))
            }
            GisOp::CreateRaster => {
                let width = self.number_arg(prim, args, 0, env)?;
                let height = self.number_arg(prim, args, 1, env)?;
                let envelope = self.envelope_arg(prim, args, 2, env)?;
                let raster = Raster::filled(width as usize, height as usize, envelope, 0.0)
                    .map_err(failed)?;
                gis_value(GisObject::Raster(Box::new(Mutex::new(raster))))
            }
            GisOp::ProjectLatLonFromEllipsoid => {
                let lat = self.number_arg(prim, args, 0, env)?;
                let lon = self.number_arg(prim, args, 1, env)?;
                let radius = self.number_arg(prim, args, 2, env)?;
                let inverse_flattening = self.number_arg(prim, args, 3, env)?;
                location_value(
                    self.gis()
                        .project_lat_lon_from_ellipsoid(lat, lon, radius, inverse_flattening)
                        .map_err(failed)?,
                )
            }
            GisOp::RasterWorldEnvelope => {
                let x = self.number_arg(prim, args, 1, env)?;
                let y = self.number_arg(prim, args, 2, env)?;
                let t = *self.world.topology();
                let (w, h) = (i64::from(t.width()), i64::from(t.height()));
                let e = self.with_raster(prim, args, 0, env, |_, r| {
                    Ok(r.world_envelope(x as i64, y as i64, w, h))
                })?;
                envelope_value(e)
            }
            GisOp::TurtleDataset => self.agent_dataset(prim, args, env, false)?,
            GisOp::LinkDataset => self.agent_dataset(prim, args, env, true)?,
            GisOp::PatchDataset => {
                let var = self.patch_variable(prim, args, 0)?;
                let envelope = self.gis().world_envelope().map_err(failed)?;
                let t = *self.world.topology();
                let values: Vec<f64> = (t.min_pycor..=t.max_pycor)
                    .rev()
                    .flat_map(|y| (t.min_pxcor..=t.max_pxcor).map(move |x| (x, y)))
                    .map(|(x, y)| {
                        let id = t.patch_id(x, y).expect("a patch of the world");
                        match self.world.get_patch(id, var) {
                            Value::Number(n) => n,
                            _ => f64::NAN,
                        }
                    })
                    .collect();
                let (w, h) = (t.width() as usize, t.height() as usize);
                let raster = Raster::from_values(w, h, envelope, values).map_err(failed)?;
                gis_value(GisObject::Raster(Box::new(Mutex::new(raster))))
            }
            GisOp::RandomPointInside => {
                let (d, k) = self.feature_arg(prim, args, 0, env)?;
                let triangles = polygon_triangles(&d, k)?;
                let rng = self.world.rng();
                let (x, y) = triangles.random_point(|| rng.next_double());
                gis_value(GisObject::Vertex(x, y))
            }
            GisOp::MyworldLayers | GisOp::MyworldGetDataset => return Err(myworld()),
            _ => {
                return Err(Error::runtime(format!(
                    "{} is a command, not a reporter",
                    op.name()
                )));
            }
        })
    }
}

/// The variables a feature-made turtle takes from the feature's properties: each property's
/// name (upper case) and the variable, in the order the extension sets them (its map's).
type Mapping = Vec<(String, TurtleVar)>;

impl Machine<'_> {
    /// The breed a turtle-making primitive makes: `turtles` or a breed; another turtle set fails
    /// as the extension fails.
    fn creation_breed(&mut self, prim: Prim, args: &[Node], i: usize, env: Env) -> Result<BreedId> {
        match self.agentset_arg(prim, args, i, env)? {
            AgentSet::Turtles => Ok(BreedId::TURTLES),
            AgentSet::TurtleBreed(b) => Ok(b),
            set if set.kind() == AgentKind::Turtles => {
                Err(failed("Expected breed, received non-breed turtleset"))
            }
            set => Err(self.type_error(prim, "a turtle agentset", &Value::AgentSet(set))),
        }
    }

    /// Which property sets which variable of a turtle of the breed (the module's notes): the
    /// properties named as variables, then the manual form's pairs.
    fn property_mapping(
        &self,
        breed: BreedId,
        properties: &[String],
        manual: Option<&[Value]>,
    ) -> Result<Mapping> {
        let names: Vec<String> = self
            .world
            .turtle_var_names(breed)
            .iter()
            .map(|n| n.to_uppercase())
            .collect();
        let var = |name: &str| self.world.turtle_var(breed, name);
        let mut put: Vec<(String, TurtleVar)> = Vec::new();
        let mut add = |key: String, v: TurtleVar| match put.iter_mut().find(|(k, _)| *k == key) {
            Some(entry) => entry.1 = v,
            None => put.push((key, v)),
        };
        for p in properties {
            let wanted = p.to_uppercase().replace(' ', "-");
            if names.contains(&wanted)
                && let Some(v) = var(&wanted)
            {
                add(p.to_uppercase(), v);
            }
        }
        const FORM: &str = "The variable mapping must be of the form: [[\"property-name\" \
                            \"turtle-variable-name\"] [\"property-name\" \"turtle-variable-name\"] \
                            (etc.)]";
        for pair in manual.unwrap_or(&[]) {
            let Value::List(pair) = pair else {
                return Err(failed(FORM));
            };
            let pair = pair.to_vec();
            let [Value::String(property), Value::String(variable)] = &pair[..] else {
                return Err(failed(FORM));
            };
            let variable = variable.to_uppercase();
            match var(&variable).filter(|_| names.contains(&variable)) {
                Some(v) => add(property.to_uppercase(), v),
                None => {
                    return Err(failed(format!(
                        "There is no variable {variable} defined. use turtles-own or \
                         <breeds>-own to define one."
                    )));
                }
            }
        }
        let order =
            logos_geo::java::hash_map_order(&put.iter().map(|(k, _)| k).collect::<Vec<_>>());
        Ok(order.into_iter().map(|i| put[i].clone()).collect())
    }

    /// A new turtle of the breed for a GIS point, as the extension makes one (the module's
    /// notes); `None` when the point is outside the world.
    fn gis_turtle(&mut self, breed: BreedId, (x, y): (f64, f64)) -> Result<Option<Who>> {
        let color = 5.0 + 10.0 * f64::from(self.world.rng().next_int(14));
        let who = self
            .world
            .create_turtle(breed, Value::Number(color), 0.0, (0.0, 0.0));
        let Some((mut nx, mut ny)) = self.gis().location_of(x, y).map_err(failed)? else {
            return Ok(None);
        };
        // The world's top and right edges belong to the patches past them, unless it wraps.
        let t = *self.world.topology();
        if !t.wrap_x && nx == f64::from(t.max_pxcor) + 0.5 {
            nx = nx.next_down();
        }
        if !t.wrap_y && ny == f64::from(t.max_pycor) + 0.5 {
            ny = ny.next_down();
        }
        let turtle = Agent::Turtle(who);
        self.set_var(AgentVar::Turtle(TurtleVar::Xcor), turtle, Value::Number(nx))?;
        self.set_var(AgentVar::Turtle(TurtleVar::Ycor), turtle, Value::Number(ny))?;
        Ok(Some(who))
    }

    /// A feature-made turtle's variables from the feature's properties (the module's notes).
    fn set_from_properties(
        &mut self,
        who: Who,
        mapping: &Mapping,
        dataset: &VectorDataset,
        feature: &Feature,
    ) -> Result<()> {
        for (key, var) in mapping {
            let value = match dataset
                .property_index(key)
                .and_then(|c| feature.property(c))
            {
                None | Some(GeoValue::Missing) => continue,
                Some(GeoValue::Number(n)) => Value::Number(n),
                Some(GeoValue::Text(s)) => Value::string(&s),
                Some(GeoValue::Bool(b)) => Value::Boolean(b),
            };
            let value = match (var, value) {
                (TurtleVar::Breed | TurtleVar::Xcor | TurtleVar::Ycor, _) => continue,
                (TurtleVar::Color | TurtleVar::LabelColor, Value::String(name)) => {
                    let Some((_, n)) = COLOR_NAMES.iter().find(|(c, _)| **c == *name) else {
                        return Err(failed(format!(
                            "{name} is not a supported color name. Only the default hues or \
                             netlogo color number representations are supported. see \
                             https://ccl.northwestern.edu/netlogo/docs/programming.html#colors \
                             for a list of default colors and a table of color number \
                             representations."
                        )));
                    };
                    Value::Number(*n)
                }
                (TurtleVar::Hidden, Value::String(s)) => {
                    // "true", or a number, 1 or 0: Java reads any other text as a number before
                    // it looks for "false", and fails.
                    if s.eq_ignore_ascii_case("true") {
                        Value::Boolean(true)
                    } else {
                        let n: f64 = s
                            .trim()
                            .parse()
                            .map_err(|_| failed(format!("For input string: \"{s}\"")))?;
                        if n == 1.0 {
                            Value::Boolean(true)
                        } else if n == 0.0 {
                            Value::Boolean(false)
                        } else {
                            return Err(failed(format!(
                                "{s} is not a supported boolean value. Only true/false or 0/1 \
                                 are accepted"
                            )));
                        }
                    }
                }
                (TurtleVar::Hidden, Value::Number(n)) if n == 1.0 || n == 0.0 => {
                    Value::Boolean(n == 1.0)
                }
                (TurtleVar::Hidden, Value::Number(n)) => {
                    return Err(failed(format!(
                        "{} is not a supported boolean value. Only true/false or 0/1 are \
                         accepted",
                        crate::dump::java_double(n)
                    )));
                }
                (_, value) => value,
            };
            self.set_var(AgentVar::Turtle(*var), Agent::Turtle(who), value)?;
        }
        Ok(())
    }

    /// `gis:create-turtles-from-points` and its manual form.
    fn turtles_from_points(&mut self, op: GisOp, args: &[Node], env: Env) -> Result<()> {
        let prim = Prim::Gis(op);
        let data = self.gis_arg(prim, args, 0, env)?;
        let GisObject::Vector(d) = &*data else {
            return Err(failed("Not a VectorDataset"));
        };
        if d.shape_type != ShapeType::Point {
            return Err(failed("Not a point dataset"));
        }
        let breed = self.creation_breed(prim, args, 1, env)?;
        let manual = op == GisOp::CreateTurtlesFromPointsManual;
        let pairs = if manual {
            Some(self.list_arg(prim, args, 2, env)?)
        } else {
            None
        };
        let pairs = pairs.map(|p| p.to_vec());
        let mapping = self.property_mapping(breed, &d.property_names, pairs.as_deref())?;
        for f in &d.features {
            for point in vector::vertex_lists(&f.geometry).into_iter().flatten() {
                if let Some(who) = self.gis_turtle(breed, point)? {
                    self.set_from_properties(who, &mapping, d, f)?;
                }
            }
        }
        let set = self.world.breed_set(breed);
        let members = self.world.members(&set);
        self.ask_members(members, block(args, if manual { 3 } else { 2 }), env)
    }

    /// `gis:create-turtles-inside-polygon` and its manual form.
    fn turtles_inside_polygon(&mut self, op: GisOp, args: &[Node], env: Env) -> Result<()> {
        let prim = Prim::Gis(op);
        let data = self.gis_arg(prim, args, 0, env)?;
        let GisObject::Feature(d, k) = &*data else {
            return Err(failed("Not a VectorFeature"));
        };
        if d.shape_type != ShapeType::Polygon {
            return Err(failed("Not a polygon feature"));
        }
        let breed = self.creation_breed(prim, args, 1, env)?;
        let count = self.number_arg(prim, args, 2, env)? as i32;
        let manual = op == GisOp::CreateTurtlesInsidePolygonManual;
        let pairs = if manual {
            Some(self.list_arg(prim, args, 3, env)?)
        } else {
            None
        };
        let pairs = pairs.map(|p| p.to_vec());
        let mapping = self.property_mapping(breed, &d.property_names, pairs.as_deref())?;
        let feature = &d.features[*k];
        let mut made = Vec::new();
        if count > 0 {
            let triangles = polygon_triangles(d, *k)?;
            for _ in 0..count {
                let rng = self.world.rng();
                let point = triangles.random_point(|| rng.next_double());
                if let Some(who) = self.gis_turtle(breed, point)? {
                    self.set_from_properties(who, &mapping, d, feature)?;
                    made.push(Agent::Turtle(who));
                }
            }
        }
        self.ask_members(made, block(args, if manual { 4 } else { 3 }), env)
    }

    /// `gis:turtle-dataset` (or `gis:link-dataset`, `links` true): the agents' places with
    /// their variables (the module's notes).
    fn agent_dataset(&mut self, prim: Prim, args: &[Node], env: Env, links: bool) -> Result<Value> {
        let set = self.agentset_arg(prim, args, 0, env)?;
        let wanted = if links {
            AgentKind::Links
        } else {
            AgentKind::Turtles
        };
        if set.kind() != wanted {
            let expected = if links {
                "a link agentset"
            } else {
                "a turtle agentset"
            };
            return Err(self.type_error(prim, expected, &Value::AgentSet(set)));
        }
        let members = self.world.members(&set);
        let breed_of = |m: &Self, a: &Agent| match a {
            Agent::Turtle(w) => m.world.turtle_breed(*w),
            Agent::Link(k) => Some(k.breed),
            _ => None,
        };
        let first = members.first().and_then(|a| breed_of(self, a));
        let shared = first.filter(|b| members.iter().all(|a| breed_of(self, a) == Some(*b)));
        let breed = shared.unwrap_or(if links {
            BreedId::LINKS
        } else {
            BreedId::TURTLES
        });
        let names: Vec<String> = if links {
            self.world.link_var_names(breed)
        } else {
            self.world.turtle_var_names(breed)
        }
        .iter()
        .map(|n| n.to_uppercase())
        .collect();
        let t = *self.gis().transformation().map_err(failed)?;
        let mut features = Vec::with_capacity(members.len());
        for a in &members {
            let mut values = Vec::with_capacity(names.len());
            for name in &names {
                let value = match a {
                    Agent::Turtle(w) => {
                        let var = self.world.turtle_var(breed, name).expect("its variable");
                        self.world.get_turtle(*w, var)?
                    }
                    Agent::Link(k) => {
                        let var = self.world.link_var(breed, name).expect("its variable");
                        self.world.get_link(*k, var)?
                    }
                    _ => unreachable!("turtles and links only"),
                };
                values.push(agent_property(self.world, &value));
            }
            let geometry = match a {
                Agent::Turtle(w) => {
                    let (x, y) = self.world.turtle_xy(*w).expect("a live turtle");
                    let (gx, gy) = t.to_gis(x, y);
                    Geometry::Point(logos_geo::geo::Point::new(gx, gy))
                }
                Agent::Link(k) => {
                    let ends = (self.world.turtle_xy(k.end1), self.world.turtle_xy(k.end2));
                    let (Some(from), Some(to)) = ends else {
                        return Err(Error::runtime("That link is dead."));
                    };
                    let line = logos_geo::geo::LineString::from(vec![
                        t.to_gis(from.0, from.1),
                        t.to_gis(to.0, to.1),
                    ]);
                    Geometry::MultiLineString(logos_geo::geo::MultiLineString::new(vec![line]))
                }
                _ => unreachable!("turtles and links only"),
            };
            features.push(Feature::new(geometry, values));
        }
        let shape_type = if links {
            ShapeType::Line
        } else {
            ShapeType::Point
        };
        let dataset = VectorDataset::new(shape_type, names, features, None);
        Ok(gis_value(GisObject::Vector(Arc::new(dataset))))
    }

    /// `gis:import-wms-drawing` (the module's notes).
    fn import_wms_drawing(&mut self, args: &[Node], env: Env) -> Result<()> {
        let prim = Prim::Gis(GisOp::ImportWmsDrawing);
        let server = self.string_arg(prim, args, 0, env)?;
        let srs = self.string_arg(prim, args, 1, env)?;
        let layers = self.string_arg(prim, args, 2, env)?;
        let transparency = self.number_arg(prim, args, 3, env)? as i32;
        if !(0..=255).contains(&transparency) {
            return Err(failed("transparency must be between 0 and 255"));
        }
        let envelope = self.gis().world_envelope().map_err(failed)?;
        let t = *self.world.topology();
        let ps = self.world.patch_size();
        let size = |n: i32| ((f64::from(n) * ps).round() as i64).clamp(50, 2000);
        let url = wms_url(
            &server,
            envelope,
            size(t.width()),
            size(t.height()),
            &srs,
            &layers,
        )?;
        let undecodable = || failed(format!("Unable to decode wms image downloaded from: {url}"));
        if url.contains('%') {
            return Err(undecodable());
        }
        let bytes = wms_download(&url)?;
        self.draw_picture(&bytes, transparency as u8)
            .map_err(|()| undecodable())
    }
}

/// The commands a primitive's block holds, or none.
fn block(args: &[Node], i: usize) -> &[Stmt] {
    match args.get(i) {
        Some(Node::Commands(block)) => block,
        _ => &[],
    }
}

/// A polygon feature's triangles, for random points inside it.
fn polygon_triangles(d: &VectorDataset, k: usize) -> Result<vector::Triangles> {
    if d.shape_type != ShapeType::Polygon {
        return Err(failed(
            "Tried to get a point inside of a non-polygon vector feature",
        ));
    }
    vector::Triangles::of(&d.features[k].geometry).ok_or_else(|| {
        failed(
            "There was an error trying to generate a point inside the following polygon. Points \
             can only be generated inside polygons with non-zero area *after* being projected \
             into the current coordinate system. Did all of your data import and project how you \
             expected it to?",
        )
    })
}

/// NetLogo's base colors by name, as a property may name a turtle's color.
const COLOR_NAMES: [(&str, f64); 16] = [
    ("gray", 5.0),
    ("red", 15.0),
    ("orange", 25.0),
    ("brown", 35.0),
    ("yellow", 45.0),
    ("green", 55.0),
    ("lime", 65.0),
    ("turquoise", 75.0),
    ("cyan", 85.0),
    ("sky", 95.0),
    ("blue", 105.0),
    ("violet", 115.0),
    ("magenta", 125.0),
    ("pink", 135.0),
    ("black", 0.0),
    ("white", 9.9),
];

/// An agent's variable as the extension keeps it in a dataset (the module's notes).
fn agent_property(world: &crate::world::World, v: &Value) -> GeoValue {
    match v {
        Value::Number(n) => GeoValue::Number(*n),
        Value::String(s) => GeoValue::Text(s.to_string()),
        Value::AgentSet(_) => GeoValue::Text(crate::dump::dump(world, v, false).to_lowercase()),
        other => GeoValue::Text(java_text(world, other)),
    }
}

/// A value as Java's `toString` writes it: `[1.0, 2.0]` for a list, `turtle 0` for a turtle.
fn java_text(world: &crate::world::World, v: &Value) -> String {
    match v {
        Value::Number(n) => crate::dump::java_double(*n),
        Value::List(items) => {
            let items: Vec<String> = items.iter().map(|i| java_text(world, i)).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Turtle(_) | Value::Patch(_) | Value::Link(_) => {
            let text = crate::dump::dump(world, v, false);
            text.trim_start_matches('(')
                .trim_end_matches(')')
                .to_string()
        }
        other => crate::dump::dump(world, other, false),
    }
}

/// A coordinate system given as a list (`gis:set-coordinate-system`), as WKT: each list a
/// keyword and its values, strings quoted.
fn wkt_of_list(list: &[Value]) -> Result<String> {
    let Some(Value::String(keyword)) = list.first() else {
        return Err(failed(
            "invalid projection argument: a list starts with a keyword",
        ));
    };
    let mut parts = Vec::with_capacity(list.len());
    for v in &list[1..] {
        parts.push(match v {
            Value::String(s) => format!("\"{s}\""),
            Value::Number(n) => n.to_string(),
            Value::List(l) => wkt_of_list(&l.to_vec())?,
            other => {
                return Err(failed(format!(
                    "invalid projection argument: {}",
                    other.type_name()
                )));
            }
        });
    }
    Ok(format!("{keyword}[{}]", parts.join(",")))
}

/// The date a `.dbf` header gets, as the extension writes today's (research into its source): the years since 1900 less 1900 again, the month from 0 and the day of the week from
/// Sunday.
fn dbase_date() -> [u8; 3] {
    use chrono::Datelike;
    let today = crate::platform::local_now();
    [
        (today.year() - 3800).rem_euclid(256) as u8,
        today.month0() as u8,
        today.weekday().num_days_from_sunday() as u8,
    ]
}

/// The WMS server's picture for `url`: the body of its 200 reply, or the error
/// `gis:import-wms-drawing` gives.
#[cfg(not(target_arch = "wasm32"))]
fn wms_download(url: &str) -> Result<Vec<u8>> {
    let undecodable = || failed(format!("Unable to decode wms image downloaded from: {url}"));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_recv_body(Some(std::time::Duration::from_secs(30)))
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(|_| undecodable())?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(failed(format!(
            "Unable to fetch wms image:\nhttp result code {status} ({}) (URL: {url})",
            reason_phrase(status)
        )));
    }
    response
        .body_mut()
        .with_config()
        .limit(256 << 20)
        .read_to_vec()
        .map_err(|_| undecodable())
}

/// A web page fetches nothing for the model (`crate::platform`).
#[cfg(target_arch = "wasm32")]
fn wms_download(_url: &str) -> Result<Vec<u8>> {
    Err(failed(crate::platform::not_in_a_web_page(
        "gis:import-wms-drawing",
    )))
}

/// The WMS request's address (the module's notes): the server's address without its query,
/// then its query's parameters and the request's, in `java.util.HashMap`'s order, escaped.
fn wms_url(
    server: &str,
    envelope: Envelope,
    width: i64,
    height: i64,
    srs: &str,
    layers: &str,
) -> Result<String> {
    let (base, query) = server.split_once('?').unwrap_or((server, ""));
    let base = base.split_once('#').map_or(base, |(b, _)| b);
    let query = query.split_once('#').map_or(query, |(q, _)| q);
    let mut params: Vec<(String, String)> = Vec::new();
    let mut put = |key: &str, value: String| match params.iter_mut().find(|(k, _)| k == key) {
        Some(entry) => entry.1 = value,
        None => params.push((key.to_string(), value)),
    };
    // Java decodes the query, then splits it, dropping a part's empty pieces at its end.
    let query = percent_decoded(query);
    for part in query.split('&').filter(|_| !query.is_empty()) {
        let mut pieces: Vec<&str> = part.split('=').collect();
        while pieces.last() == Some(&"") {
            pieces.pop();
        }
        let (Some(key), Some(value)) = (pieces.first(), pieces.get(1)) else {
            return Err(failed(format!(
                "Index 1 out of bounds for length {} (the server's address has {part:?})",
                pieces.len()
            )));
        };
        put(key, value.to_string());
    }
    let number = |x: f64| logos_geo::java::decimal(x, 5);
    put("Service", "wms".into());
    put("Version", "1.1.1".into());
    put("Request", "GetMap".into());
    put("SRS", srs.into());
    put("Layers", layers.into());
    put(
        "BBOX",
        format!(
            "{},{},{},{}",
            number(envelope.min_x),
            number(envelope.min_y),
            number(envelope.max_x),
            number(envelope.max_y)
        ),
    );
    put("Width", width.to_string());
    put("Height", height.to_string());
    put("Format", "image/jpeg".into());
    put("Styles", String::new());
    put("Transparent", "TRUE".into());
    let keys: Vec<&str> = params.iter().map(|(k, _)| k.as_str()).collect();
    let query: Vec<String> = logos_geo::java::hash_map_order(&keys)
        .into_iter()
        .map(|i| format!("{}={}", params[i].0, params[i].1))
        .collect();
    Ok(escaped_url(&format!("{base}?{}", query.join("&"))))
}

/// A URI's query value as Java's `URI.getQuery` gives it, its escapes decoded.
fn percent_decoded(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(h), Some(l)) = (
                bytes.get(i + 1).and_then(|b| hex(*b)),
                bytes.get(i + 2).and_then(|b| hex(*b)),
            )
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The extension's escaping of a whole address: letters, digits and a URI's punctuation stay,
/// anything else becomes `%` and its UTF-16 unit in lower-case hexadecimal, unpadded.
fn escaped_url(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for unit in s.encode_utf16() {
        let kept = char::from_u32(u32::from(unit)).filter(|c| {
            c.is_alphanumeric() || ";/?:@&=+$,%#".contains(*c) || "-_.!~*'()".contains(*c)
        });
        match kept {
            Some(c) => out.push(c),
            None => out.push_str(&format!("%{unit:x}")),
        }
    }
    out
}

/// An HTTP status's reason, as NetLogo's HTTP library names it in its message: HTTP/1.1's
/// names as that library spells them (404's "Not Found" is recorded; the others are not).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn reason_phrase(status: u16) -> &'static str {
    match status {
        100 => "Continue",
        101 => "Switching Protocols",
        201 => "Created",
        202 => "Accepted",
        203 => "Non Authoritative Information",
        204 => "No Content",
        205 => "Reset Content",
        206 => "Partial Content",
        300 => "Multiple Choices",
        301 => "Moved Permanently",
        302 => "Moved Temporarily",
        303 => "See Other",
        304 => "Not Modified",
        305 => "Use Proxy",
        307 => "Temporary Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        402 => "Payment Required",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        406 => "Not Acceptable",
        407 => "Proxy Authentication Required",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        411 => "Length Required",
        412 => "Precondition Failed",
        413 => "Request Too Long",
        414 => "Request-URI Too Long",
        415 => "Unsupported Media Type",
        416 => "Requested Range Not Satisfiable",
        417 => "Expectation Failed",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        505 => "Http Version Not Supported",
        _ => "",
    }
}

/// What a `gis:myworld-` primitive says: the connection to MyWorld GIS on this computer fails
/// as Java's does when nothing is there.
fn myworld() -> Error {
    match std::net::TcpStream::connect(("127.0.0.1", 8328)) {
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => failed(if cfg!(windows) {
            "Connection refused: connect"
        } else {
            "Connection refused"
        }),
        Err(e) => failed(e),
        Ok(_) => failed("the native engine doesn't speak MyWorld GIS's protocol"),
    }
}

/// A geometry's lines and polygon rings, in world coordinates by `to_world`, for `gis:draw`
/// and `gis:fill`: each line one open ring; each polygon its outer ring and its holes, closed;
/// points apart (research into the extension's source).
fn shapes_of(
    g: &Geometry<f64>,
    to_world: &dyn Fn(f64, f64) -> (f64, f64),
    paths: &mut Vec<GisPath>,
    points: &mut Vec<(f64, f64)>,
) {
    let ring = |coords: &mut dyn Iterator<Item = logos_geo::geo::Coord<f64>>| -> Vec<(f64, f64)> {
        coords.map(|c| to_world(c.x, c.y)).collect()
    };
    match g {
        Geometry::Point(p) => points.push(to_world(p.x(), p.y())),
        Geometry::MultiPoint(m) => points.extend(m.iter().map(|p| to_world(p.x(), p.y()))),
        Geometry::Line(l) => paths.push((
            vec![vec![
                to_world(l.start.x, l.start.y),
                to_world(l.end.x, l.end.y),
            ]],
            false,
        )),
        Geometry::LineString(l) => paths.push((vec![ring(&mut l.coords().copied())], false)),
        Geometry::MultiLineString(m) => {
            for l in m.iter() {
                paths.push((vec![ring(&mut l.coords().copied())], false));
            }
        }
        Geometry::Polygon(p) => {
            let mut rings = vec![ring(&mut p.exterior().coords().copied())];
            rings.extend(p.interiors().iter().map(|r| ring(&mut r.coords().copied())));
            paths.push((rings, true));
        }
        Geometry::MultiPolygon(m) => {
            for p in m.iter() {
                shapes_of(&Geometry::Polygon(p.clone()), to_world, paths, points);
            }
        }
        Geometry::GeometryCollection(c) => {
            for g in c.iter() {
                shapes_of(g, to_world, paths, points);
            }
        }
        Geometry::Rect(r) => shapes_of(&Geometry::Polygon(r.to_polygon()), to_world, paths, points),
        Geometry::Triangle(t) => {
            shapes_of(&Geometry::Polygon(t.to_polygon()), to_world, paths, points)
        }
    }
}

/// `gis:paint`: the raster as a picture in shades of gray, its lowest value black and its
/// highest white, `round((v - lowest) / (highest - lowest) * 255)`; every pixel then as
/// opaque as 255 less the transparency, a cell with no value black (research into the
/// extension's source, and NetLogo's recorded view). The picture covers the raster's
/// envelope in the world.
fn painted(
    raster: &Raster,
    transparency: f64,
    to_world: &dyn Fn(f64, f64) -> (f64, f64),
) -> Result<DrawEvent> {
    if !(0.0..=255.0).contains(&transparency) {
        return Err(failed("transparency must be an integer from 0 to 255"));
    }
    let alpha = 255.0 - transparency.trunc();
    let (lo, hi) = (raster.minimum(), raster.maximum());
    let mut rgba = Vec::with_capacity(raster.values.len() * 4);
    for v in &raster.values {
        if v.is_nan() {
            rgba.extend([0, 0, 0, alpha as u8]);
            continue;
        }
        let (lo, hi) = (lo.unwrap_or(*v), hi.unwrap_or(*v));
        let gray = (v - lo) * (1.0 / (hi - lo)) * 255.0;
        let gray = if gray.is_nan() {
            0.0
        } else {
            (gray + 0.5).floor()
        };
        let gray = gray.clamp(0.0, 255.0) as u8;
        rgba.extend([gray, gray, gray, alpha as u8]);
    }
    let e = raster.envelope;
    Ok(DrawEvent::Image {
        min: to_world(e.min_x, e.min_y),
        max: to_world(e.max_x, e.max_y),
        width: raster.width as u32,
        height: raster.height as u32,
        rgba: Arc::from(rgba),
    })
}
