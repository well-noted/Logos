//! BehaviorSpace experiments for Logos: run them on either engine and write NetLogo's output
//! formats, plus the analysis tools that work on experiment results.
//!
//! The modules fall into four groups:
//!
//! - **Running an experiment.** `behaviorspace` parses the experiment definitions stored in
//!   `.nlogox` files, `runner` (`load_experiment`, `run_experiment`) runs them through the bridge,
//!   `native` runs them on the native engine, and `results` keeps a results folder so an
//!   interrupted experiment can be resumed. `provenance` records what a run depended on.
//! - **Output.** `table` and `parquet` write the results (`table` the way NetLogo 7.0.4's
//!   headless BehaviorSpace does), `dump` reads values as NetLogo prints them, and `report`,
//!   `classroom` and `assignment` build the classroom experiment, its report and the assignment
//!   package.
//! - **Designing and fitting.** `design` (factorial, Latin hypercube, Sobol, Morris), `calibration`,
//!   `optim`, `surrogate`, `replication`, `common_random_numbers`, `effects` and `measuring`.
//! - **Measures over results.** `inequality`, `dfa`, `aoristic` and `archaeology` take numbers in
//!   and give numbers back, with no engine and no files; `compare` runs one experiment on both
//!   engines and applies the statistical gate; `llm` and `replies` record and replay the language
//!   model calls an experiment makes.
//!
//! The one rule: what this crate writes in NetLogo's formats matches NetLogo 7.0.4's text for
//! text, and a measure is a pure function of its inputs, so the same inputs give the same
//! numbers on any computer. The crate sits on `logos-bridge-client` and `logos-engine-native`.

pub mod aoristic;
pub mod archaeology;
pub mod assignment;
pub mod behaviorspace;
pub mod calibration;
pub mod classroom;
pub mod common_random_numbers;
pub mod compare;
pub mod design;
pub mod dfa;
pub mod dump;
pub mod effects;
pub mod inequality;
pub mod llm;
pub mod measuring;
pub mod native;
pub mod parquet;
/// Protected inputs and the egress scan, from `logos-protected-data`.
pub use logos_protected_data as protected;
pub mod provenance;
pub mod optim;
pub mod replication;
pub mod replies;
pub mod report;
pub mod results;
pub mod runner;
pub use logos_interface::sdm;
pub mod surrogate;
pub mod table;

pub use behaviorspace::{
    Experiment, ExperimentError, RunSettings, find_experiment, parse_experiments,
};
pub use runner::{
    ExperimentOutcome, ExperimentSource, RunOptions, RunOutcome, RunnerError, load_experiment,
    run_experiment,
};
