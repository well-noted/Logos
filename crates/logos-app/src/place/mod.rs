//! Real places: a model made from a place on the map, and the land data that place brings.
//!
//! A place model starts from a box and a patch size (`newplace`), or a place is given to a model
//! already open (`modelplace`). The data panel then fetches what the model reads: elevation
//! (`realplaces`, or `opendata` with the user's own key), rain (`realrain` for CHIRPS, `gpccrain`
//! for GPCC, `rainsrc` to judge the sources for a place), and roads and lakes. Connecting each kind
//! of data to the model's code is its own module (`elevmodel`, `roadlake`, `rainlayer`), and
//! `placeshow` makes the model's Interface say what it has.
//!
//! Every module here writes into the model's folder and `logos.toml`; none of them changes the
//! world a run computes except through the files the model reads.

pub(crate) mod elevmodel;
pub(crate) mod gpccrain;
pub(crate) mod modelplace;
pub(crate) mod newplace;
pub(crate) mod opendata;
pub(crate) mod placeshow;
pub(crate) mod rainlayer;
pub(crate) mod rainsrc;
pub(crate) mod realplaces;
pub(crate) mod realrain;
pub(crate) mod roadlake;
