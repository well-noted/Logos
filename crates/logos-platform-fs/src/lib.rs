//! The file reads the engine and the places make (`csv:from-file`, `file-open`, the landscape's
//! files, the multiplex's edge files), in one place.
//!
//! On a computer this is `std::fs` itself (`read` and `read_to_string` are re-exports) with
//! three one-line helpers, [`exists`], [`is_file`] and [`is_dir`], that are `Path`'s own
//! methods. Nothing about a run on the desktop changes.
//!
//! In a web page (`wasm32`) there is no file system, so the files the page was exported with
//! are a table in memory ([`table::Table`]), set once by [`install`], and a read finds a file
//! there by its path under [`ROOT`], the folder the page gives the model. A file that is not in
//! the table is "not included in this web page", said as such.
//!
//! The table's code is compiled everywhere so its tests run on the desktop.

pub mod table;

/// The folder a web page gives a model as its own: file names in the model's code are found
/// here, as they are found in the model's folder on a computer.
pub const ROOT: &str = "/model";

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::*;
