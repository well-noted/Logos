//! Real places: everything that turns an area
//! on the map into a world of patches, short of the engine.
//!
//! - [`region`]: the area's outline, its UTM zone and area, its patch counts at a patch size,
//!   and the NetLogo size classes.
//! - [`import`]: the import step: fetch what was approved, resample, write the world and its
//!   record in `logos.toml`.
//! - [`input`]: typed coordinates (decimal degrees, minutes and seconds, UTM), rectangles from
//!   corners, and the area, patch count and download estimate shown beside a region.
//! - [`geotiff`]: reading GeoTIFFs with their georeference tags.
//! - [`grid`]: reprojecting and resampling a source onto a world's patch grid.
//! - [`sources`]: the elevation, land-cover and waterway data sets (Copernicus GLO-30, ESA
//!   WorldCover, OpenStreetMap): which tiles cover an area, their URLs, licenses and notices.
//! - [`dto`]: the region picker's requests and answers as plain data for the app.
//! - [`chirps`]: monthly rain for an area from the CHIRPS v2 and v3 global files, read by byte
//!   ranges, with a polite fetcher and the series written into a model's `data/series`.
//! - [`fetch`]: named, opt-in fetches that report their size before downloading and record
//!   each file's SHA-256. The network is behind the [`fetch::Transport`] trait; nothing here
//!   opens a connection.
//! - [`osm`]: OpenStreetMap roads and lakes: the queries, reading the answers, the
//!   distance-to-road raster and the lake mask.
//! - [`open`]: opening a world from its folder: `logos.toml`'s `[landscape.*]` tables, era sets,
//!   and each layer's file placed on the patches. Nothing in it fetches.
//! - [`world`]: writing the world's files (ASCII grids with `.prj`, GeoJSON, the class table,
//!   `ATTRIBUTION.md`) and the provenance record for `logos.toml`.

pub mod chirps;
pub mod download;
pub mod dto;
pub mod fetch;
pub mod geotiff;
pub mod gpcc;
pub mod grid;
pub mod import;
pub mod input;
pub mod open;
pub mod osm;
pub mod rainsources;
pub mod region;
pub mod sources;
pub mod us;
pub mod yearvalue;
pub mod world;
