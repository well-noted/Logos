//! Canal layers for the Hohokam irrigation model, whatever the region.
//!
//! The model reads its canals from `data/canals.geojson`. A region
//! with a traced layer gets that; any other region gets a layer derived from its terrain by
//! [`derive`], which uses the landscape crate's flow accumulation and least-cost paths. Both
//! write the same file, in the world's own projection with its `.prj` beside it, with a source,
//! a confidence and the method recorded for every feature.
//!
//! - [`derive`]: a candidate canal from a river intake down the gradient.
//! - [`geojson`]: the layer's writer.
//! - [`utm`]: longitude and latitude to UTM and back (WGS 84), for tracings made in degrees.
//! - [`asc`]: an ESRI ASCII grid with its georeference.
//! - [`seriation`]: frequency seriation of assemblages (`frequency_seriation`).

pub mod asc;
pub mod derive;
pub mod geojson;
pub mod seriation;
pub mod utm;
