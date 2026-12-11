//! Shareable derivatives of protected data files.
//!
//! A data file whose dictionary (`<name>.dictionary.toml`) marks columns with a `transform`
//! is turned into `<name>.derived.csv` and `<name>.derived.dictionary.toml`:
//!
//! - `drop`: the column is left out.
//! - `coarsen`: coordinates snapped to the centre of their grid cell ([`coarsen`]).
//! - `pseudonymize`: values replaced by keyed HMAC-SHA256 pseudonyms ([`pseudonym`]).
//! - `aggregate`: rows grouped by the other kept columns, these columns summed, a `count`
//!   added, and groups of fewer than `min_cell` rows suppressed (only their number, and the
//!   number of rows in them, go into the derived dictionary).
//!
//! Everything is deterministic: no clock (the caller passes the date), no global
//! randomness (the pseudonym key is made once from the operating system's random source and
//! kept in `data/private/pseudonym.key`), groups in byte order of their keys. No error
//! message carries a cell's value. The raw file is only read.

pub mod coarsen;
pub mod constants;
pub mod error;
pub mod protect;
pub mod pseudonym;
pub mod spec;
pub mod table;

pub use constants::Class;
pub use error::ProtectError;
pub use protect::{Derived, Origin, Written, derived_dictionary, protect, protect_file};
pub use pseudonym::PseudonymKey;
pub use spec::{DictionarySpec, Transform, parse_dictionary};
pub use table::Table;
