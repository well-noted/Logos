//! The native engine: NetLogo's world, random numbers and interpreter, written from NetLogo's
//! documentation, behavior observed in NetLogo, and research into how it works, not ported
//! from its source.
//!
//! The one rule that keeps the crate honest: with the same seed, a model gives the same numbers,
//! pictures and error messages as NetLogo 7.0.4. Every module below serves that rule, and every
//! faster path (closures, the JIT, parallel mode, the GPU) must give the same results as the
//! plain tree interpreter.
//!
//! The modules, in the order a reader needs them:
//!
//! - **Values and the world.** [`value`] (the values a model works with), [`topology`] (the
//!   world's size, edges and wrapping), [`world`] (turtles, patches and links as columns of
//!   arrays), [`color`] and [`dump`] (colors, and values as NetLogo prints them).
//! - **Random numbers and math.** [`rng`] (MT19937, and the counter-based generator for
//!   parallel runs), [`random`] (the draws NetLogo's random primitives make, in NetLogo's order),
//!   [`strict`] (Java's `StrictMath` as fdlibm computes it, bit for bit).
//! - **Compiling.** [`compile`] turns the `logos-syntax` parse into the tree of [`code`], with
//!   every name resolved, and [`fold`] folds constants as NetLogo's compiler does.
//! - **Running.** [`eval`] interprets the tree with the primitives of [`prims`]; [`closure`]
//!   compiles hot procedures into Rust closures (and, with the `jit` feature, into machine code
//!   through Cranelift) that take the same steps in the same order; [`model`] holds a model's
//!   program, world and interface values, and is what callers open.
//! - **Primitives.** [`prims`] has one module for each family: agents, links, lists, strings,
//!   files, plots, the extensions (`gis`, `nw`, `py`, `sr`, `llm`, `landscape`, `sound`, `vid`
//!   and others), and the event queue that stands in for `logos-time.nls`. [`plots`] keeps
//!   plots and pens.
//! - **More cores and the GPU.** [`parallel`] runs asks whose agents cannot affect one another
//!   on several threads with the same results for any thread count. [`diffusion`] is the
//!   arithmetic of `diffuse` and `diffuse4`, and [`gpu`] (the `gpu` feature) runs it on a GPU
//!   with the same bits.
//! - **Around the engine.** [`platform`] (clock and date, lent by the page in a web build),
//!   [`mouse`] (the mouse primitives' input from the host's view, and its journal for replays),
//!   [`gate`] (the statistical gate that compares this engine's distributions with NetLogo's),
//!   [`profile`] (the `profile` feature) and [`test_hooks`] (the `test-hooks` feature, for
//!   tests only).
//!
//! The public surface is what is re-exported at the end of this file: [`Model`] and its
//! interface types, [`World`], [`Value`], the generator and the primitives' host traits. The
//! other `pub mod`s are public for the crates and tests that work below that level.

pub mod closure;
pub mod code;
pub mod color;
mod columns;
pub mod compile;
pub mod diffusion;
pub mod dump;
pub mod eval;
mod fold;
pub mod gate;
#[cfg(feature = "gpu")]
pub mod gpu;
mod memo;
pub mod model;
pub mod mouse;
pub mod parallel;
pub mod platform;
pub mod plots;
pub mod prims;
#[cfg(feature = "profile")]
pub mod profile;
pub mod random;
pub mod rng;
pub use logos_strictmath as strict;
#[cfg(feature = "test-hooks")]
pub mod test_hooks;
pub mod topology;
pub mod value;
pub mod world;

pub use model::{EveryTimes, Interface, JitReport, Model, ModelError, NativeBlock, Plot};
pub use mouse::{MouseEntry, MouseInput, MouseState};
pub use parallel::{Parallel, ParallelMode, ParallelStats};
pub use prims::{
    ChildError, ModelOpener, MovieError, Opened, Picture, PythonSetting, SoundEvent, VideoHost,
    VideoSource,
};
pub use rng::MersenneTwister;
pub use topology::Topology;
pub use value::{Agent, AgentSet, BreedId, LinkKey, PatchId, Value, Who};
pub use world::{Layout, World, WorldError};
