//! Landscape processes on grids, for the `landscape` extension: terrain analysis, where water
//! flows, travel cost and visibility. `landscape/primitives.toml` is the specification of the
//! extension's primitives, and a test here keeps it in step with [`PRIMITIVES`].
//!
//! The crate knows nothing of the engine: a primitive takes a [`Grid`] (the world's size, cell
//! size, wrapping and settings) and slices of one `f64` per cell, row by row from the top-left
//! cell, which is NetLogo's patch order. The native engine reads and writes patch variables
//! around these calls.
//!
//! - [`terrain`]: slope, aspect, curvature, hillshade and the wetness index.
//! - [`hydro`]: depression filling, D8 flow directions, flow accumulation (D8 or multiple flow
//!   directions), catchments and basins.
//! - [`cost`]: cost distance, walking time and least-cost paths.
//! - [`view`]: lines of sight and viewsheds.
//! - [`erosion`]: transport capacity, net erosion and deposition, soil creep, and a year of
//!   landscape change in one step.
//! - [`walkers`]: the water step by random walkers, as a model's choice beside the default.
//! - [`water`]: the water step (rain, infiltration and flow between cells), event runoff.
//! - [`wind`]: wind erosion: soil lifted, carried along the wind and laid down, with an account
//!   of every kilogram.
//! - [`wind_field`]: a local wind field from terrain, for the wind erosion.
//! - [`ascii`]: reading and writing grids as text, for the test grids and the GRASS references.
//! - [`synthetic`]: the test grids with known answers, and the wind module's test worlds.
//! - [`corpus`]: the test grids as files, and the list of GRASS runs that make the references.
//!
//! **The same bits everywhere.** A NetLogo extension in Java is to give the same results bit
//! for bit, so each primitive fixes the order of its arithmetic, visits neighbors in the order
//! of [`NEIGHBORS`], and takes its logarithms, exponentials and trigonometry from [`strict`]
//! (fdlibm, which Java's `StrictMath` is defined by) rather than from the platform. No primitive
//! draws random numbers.
//!
//! **Sources.** Each algorithm is written from the paper its documentation names. GRASS GIS is
//! run as a separate program to make reference outputs (`tools/landscape/grass_refs.py`); no
//! GRASS code was read. The wind erosion is written from the papers of the Wind Erosion
//! Equation and its revision; the source of the programs WEPS, SWEEP and RWEQ was not read.

pub mod ascii;
pub mod corpus;
pub mod cost;
pub mod erosion;
pub mod grid;
pub mod hydro;
pub mod stats;
// The same crate as the engine's `strict`, so the two can't differ: the landscape primitives'
// results are defined with these functions.
pub use logos_strictmath as strict;
pub mod synthetic;
pub mod terrain;
pub mod view;
pub mod walkers;
pub mod water;
pub mod wind;
pub mod wind_field;

pub use grid::{Boundary, Error, Grid, HEADINGS, NEIGHBORS};
pub use stats::{morans_i, Neighborhood};
pub use water::Field;

/// The extension's primitives this crate implements, each with the function that does its
/// work. `landscape/primitives.toml` lists the same pairs (`name` and `rust`) for the primitives
/// whose `native-cpu` is `"done"`; `tests/specification.rs` fails when the two differ.
pub const PRIMITIVES: &[(&str, &str)] = &[
    ("landscape:slope", "terrain::slope"),
    ("landscape:aspect", "terrain::aspect"),
    ("landscape:curvature", "terrain::curvature"),
    ("landscape:hillshade", "terrain::hillshade"),
    ("landscape:fill-depressions", "hydro::fill_depressions"),
    ("landscape:wetness-index", "terrain::wetness_index"),
    ("landscape:flow-direction", "hydro::flow_direction"),
    ("landscape:flow-accumulation", "hydro::flow_accumulation"),
    (
        "landscape:flow-accumulation-weighted",
        "hydro::flow_accumulation_weighted",
    ),
    ("landscape:catchment", "hydro::catchment"),
    ("landscape:basins", "hydro::basins"),
    ("landscape:cost-distance", "cost::cost_distance"),
    ("landscape:walking-time", "cost::walking_time"),
    ("landscape:cost-path", "cost::cost_path"),
    ("landscape:viewshed", "view::viewshed"),
    ("landscape:visible?", "view::visible"),
    ("landscape:water-step", "water::Water::step"),
    ("landscape:stable-dt", "water::stable_dt"),
    ("landscape:discharge", "water::Water::discharge"),
    ("landscape:infiltrate", "water::infiltrate"),
    (
        "landscape:runoff-curve-number",
        "water::runoff_curve_number",
    ),
    ("landscape:usped", "erosion::Erosion::net_change"),
    ("landscape:stream-power", "erosion::Erosion::net_change"),
    (
        "landscape:hillslope-diffusion",
        "erosion::hillslope_diffusion",
    ),
    ("landscape:erosion-step", "erosion::erosion_step"),
    ("landscape:wind-factors", "wind::factors"),
    ("landscape:wind-step", "wind::step"),
    ("landscape:wind-rose-from", "wind::Rose::from_directions"),
    (
        "landscape:wind-terrain-factor",
        "wind_field::terrain_factor",
    ),
];
