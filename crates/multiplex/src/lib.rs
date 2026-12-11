//! Multiplex networks, for the `multiplex` extension: one set of nodes joined by several kinds
//! of link, each kind a layer. The multiplex design note is the design;
//! `multiplex/primitives.toml` is the specification of the extension's primitives, and a test
//! here keeps the two in step with [`PRIMITIVES`].
//!
//! The crate knows nothing of the engine: a [`Multiplex`] is the nodes' who numbers, the
//! layers (each a link breed's links, as ends and weights, in link order) and each layer's
//! attributes. The native engine builds one from the context's turtles and links and calls
//! these functions (`logos-engine-native`'s `prims/multiplex.rs`).
//!
//! - [`network`]: the multiplex, its layers, attributes, groups and settings.
//! - [`node`]: measures of one node across the layers: the layers it is active in, its
//!   overlapping and aggregate degree, strengths and participation.
//! - [`pair`]: overlaps of two nodes or two layers, and the Spearman correlation between
//!   layers' node strengths, by two tie methods.
//! - [`whole`]: interconnectedness (Baggio et al. 2016, equation 2) and components.
//! - [`removal`]: removing nodes, layers and groups, the cascades, ranking targets, snapshots.
//! - [`curve`]: robustness curves, random and targeted.
//! - [`rng`]: the draws the random experiments make, and a seeded generator for the tests.
//! - [`edgelist`]: reading and writing extended edge lists and layer keys.
//! - [`synthetic`]: the test networks with known answers.
//! - [`corpus`]: the seeded test network as files, and the curves recorded on it.
//! - [`alaska`]: the replication of Baggio et al. (2016) on the three Alaska networks, which
//!   are read from outside the repository.
//!
//! **The same bits everywhere.** Every implementation, in Rust or in Java, must give the same
//! results bit for bit, so each measure fixes the order of its arithmetic: nodes in who order, layers in
//! context order, links in link order, and each formula as its function's documentation
//! writes it. Counts are whole numbers and most measures are one division of two of them. The
//! only function beyond the four operations is the square root, which is correctly rounded in
//! both languages.
//!
//! **Sources.** Each measure is written from the paper its documentation names; the article
//! (Baggio, BurnSilver, Arenas, Magdanz, Kofinas and De Domenico 2016, PNAS 113(48):
//! 13708-13713) is paraphrased, not copied. No code of muxViz or any other network library was
//! read.

pub mod alaska;
pub mod corpus;
pub mod curve;
pub mod edgelist;
pub mod network;
pub mod node;
pub mod pair;
pub mod removal;
pub mod rng;
pub mod robinson;
pub mod synthetic;
pub mod whole;

pub use curve::{Point, Targeting, Unit};
pub use network::{Cascade, Direction, Edge, Error, Layer, Method, Multiplex};
pub use node::{evenness, shannon_diversity, simpson_diversity};
pub use pair::{average_ranks, spearman};
pub use removal::{Criterion, Experiment};
pub use rng::{Draws, MersenneTwister, shuffle};
pub use robinson::{brainerd_robinson_matrix, is_robinson, robinson_order};

/// The extension's primitives this crate implements, each with the function that does its
/// work. `multiplex/primitives.toml` lists the same pairs (`name` and `rust`) for the
/// primitives whose `native` is `"done"`; `tests/specification.rs` fails when the two differ.
pub const PRIMITIVES: &[(&str, &str)] = &[
    ("multiplex:set-context", "network::Multiplex::new"),
    (
        "multiplex:set-layer-attributes",
        "network::Multiplex::set_layer_attributes",
    ),
    ("multiplex:set-activity", "network::Multiplex::set_activity"),
    (
        "multiplex:set-correlation-method",
        "network::Multiplex::set_correlation_method",
    ),
    ("multiplex:layers", "network::Multiplex::layer_names"),
    ("multiplex:layers-where", "network::Multiplex::layers_where"),
    ("multiplex:groups", "network::Multiplex::groups"),
    ("multiplex:info", "network::Multiplex::info"),
    ("multiplex:import-edgelist", "edgelist::EdgeList::parse"),
    ("multiplex:export-edgelist", "edgelist::EdgeList::write"),
    ("multiplex:layer-count", "node::Multiplex::layer_count"),
    ("multiplex:degree", "node::Multiplex::degree"),
    (
        "multiplex:aggregate-degree",
        "node::Multiplex::aggregate_degree",
    ),
    ("multiplex:strength", "node::Multiplex::strength"),
    ("multiplex:strengths", "node::Multiplex::strengths"),
    ("multiplex:participation", "node::Multiplex::participation"),
    (
        "multiplex:weighted-participation",
        "node::Multiplex::weighted_participation",
    ),
    ("multiplex:removed?", "node::Multiplex::is_removed"),
    ("multiplex:pair-overlap", "pair::Multiplex::pair_overlap"),
    ("multiplex:layer-overlap", "pair::Multiplex::layer_overlap"),
    ("multiplex:edge-overlap", "pair::Multiplex::edge_overlap"),
    (
        "multiplex:layer-correlation",
        "pair::Multiplex::layer_correlation",
    ),
    (
        "multiplex:correlation-matrix",
        "pair::Multiplex::correlation_matrix",
    ),
    (
        "multiplex:interconnectedness",
        "whole::Multiplex::interconnectedness",
    ),
    (
        "multiplex:relative-interconnectedness",
        "whole::Multiplex::relative_interconnectedness",
    ),
    ("multiplex:components", "whole::Multiplex::components"),
    (
        "multiplex:largest-component-share",
        "whole::Multiplex::largest_component_share",
    ),
    ("multiplex:set-cascade", "network::Multiplex::set_cascade"),
    ("multiplex:remove-nodes", "removal::Multiplex::remove_nodes"),
    (
        "multiplex:remove-layers",
        "removal::Multiplex::remove_layers",
    ),
    ("multiplex:remove-group", "removal::Multiplex::remove_group"),
    ("multiplex:rank-nodes", "removal::Multiplex::rank_nodes"),
    ("multiplex:rank-groups", "removal::Multiplex::rank_groups"),
    ("multiplex:snapshot", "removal::Multiplex::snapshot"),
    ("multiplex:restore", "removal::Multiplex::restore"),
    (
        "multiplex:robustness-curve",
        "curve::Multiplex::robustness_curve",
    ),
];
