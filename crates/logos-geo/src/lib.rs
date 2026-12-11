//! Geospatial operations for the native engine, compatible with NetLogo's `gis`
//! extension.
//!
//! - [`Envelope`] and [`Transformation`]: GIS envelopes and the mapping between GIS and NetLogo
//!   coordinates (`gis:set-transformation`, `gis:set-world-envelope` and their `-ds` forms).
//! - [`Crs`]: coordinate systems read from `.prj` files (WKT) and transforms between them
//!   (`gis:load-coordinate-system`, `gis:project-lat-lon`).
//! - [`VectorDataset`]: point, line and polygon features with properties, the feature queries
//!   (`gis:find-features` and the others), centroids, vertex lists and spatial relationships.
//! - [`SpatialIndex`]: an R-tree over feature envelopes for envelope, point, distance and
//!   nearest-feature queries.
//! - [`Raster`]: raster cells, sampling methods, resampling, convolution and cell-by-cell algebra.
//! - [`GisSpace`]: the NetLogo world seen from GIS space: patch and turtle geometry, locations,
//!   `gis:intersecting`, `gis:apply-coverage`, `gis:apply-raster` and `gis:raster-sample`.
//! - [`io`]: shapefiles, GeoJSON and ESRI ASCII grids.
//! - [`wind`]: wind records as tables, what the wind erosion module takes from them, and using
//!   one place's wind at another.
//!
//! Written from the gis extension's documentation and from its observed behavior, not from its
//! source. Where the documentation leaves a detail open, the choice is noted at the function;
//! the recorded outputs from NetLogo (`tests/gis/`) decide them.
//!
//! The native engine's `gis:` primitives call this crate (`prims/gis.rs` in
//! `logos-engine-native`).

pub mod crs;
pub mod envelope;
pub mod index;
pub mod io;
pub mod java;
pub mod place;
pub mod point_pattern;
pub mod raster;
pub mod space;
pub mod store;
pub mod vector;
pub mod wind;

/// The geometry types this crate works with, for its callers.
pub use geo;

pub use crs::Crs;
pub use envelope::{Envelope, Transformation};
pub use index::SpatialIndex;
pub use io::{Dataset, load_dataset};
pub use point_pattern::{ripley_k, ripley_l};
pub use raster::{Raster, SamplingMethod};
pub use space::{GisSpace, World};
pub use vector::{Feature, ShapeType, Value, VectorDataset};

/// What can go wrong in this crate.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
    #[error("{path}: {message}")]
    Format { path: String, message: String },
    #[error("coordinate system: {0}")]
    Crs(String),
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// The length of (`dx`, `dy`): the square root of the sum of squares, which IEEE 754 rounds the
/// same way everywhere (the system's `hypot` need not), so a place is cut into the same steps on
/// every computer and in a web page.
pub(crate) fn length(dx: f64, dy: f64) -> f64 {
    (dx * dx + dy * dy).sqrt()
}
