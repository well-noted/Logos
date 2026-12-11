//! Wind data for the wind erosion module (`logos_landscape::wind`): where wind records come
//! from, a record as a table, what the module takes from it, and carrying one place's wind to
//! another.
//!
//! - [`sources`]: the sources (license, what a press sends, whether a key is needed), the
//!   address of a request, the reading of what comes back, and which source to prefer.
//! - [`fetch`]: named, opt-in presses over the real-place fetches' transport, a cache that
//!   works offline, and pinned files.
//! - [`series`]: a wind record as a CSV of observations; each month's mean speed, Weibull shape
//!   and rose.
//! - [`transfer`]: using one place's wind at another: raw, rescaled or quantile mapped, with
//!   the directions kept, turned or mapped, and the warnings and recipe that go with it.
//! - [`dictionary`]: the `dictionary.toml` beside a series file.
//!
//! Nothing here opens a connection or draws a random number.

pub mod dictionary;
pub mod fetch;
pub mod series;
pub mod sources;
pub mod transfer;

pub use series::{Month, Place, Record, Series};
pub use sources::{WindSource, WindSourceInfo};
pub use transfer::{Direction, Recipe, Speed, Transferred, transfer};
